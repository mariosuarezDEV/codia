//! Mensajes JSON con su longitud delante, como los usan el analizador (LSP) y el depurador (DAP).

use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::{Value, json};

use crate::proceso::{self, Grupo};

/// Ningún mensaje real se acerca: algo mayor es una salida dañada.
const MENSAJE_MAXIMO: usize = 256 * 1024 * 1024;

type AlResponder = Box<dyn FnOnce(Option<Value>) + Send>;

/// Lo que un mensaje recibido significa.
enum Entrante {
    Respuesta(i64, Option<Value>),
    /// Con `pregunta`, el otro lado espera que se le conteste a ella.
    Suceso {
        metodo: String,
        datos: Value,
        pregunta: Option<Value>,
    },
    Desconocido,
}

/// Cómo envuelve cada protocolo lo que se dicen.
pub struct Protocolo {
    nombre: &'static str,
    peticion: fn(i64, &str, Value) -> Value,
    respuesta: fn(&Value, Value) -> Value,
    entender: fn(Value) -> Entrante,
    /// Aviso con el que se renuncia a una respuesta.
    renunciar: Option<fn(i64) -> Value>,
}

pub const LSP: Protocolo = Protocolo {
    nombre: "lsp",
    peticion: |id, metodo, datos| json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": datos}),
    respuesta: |id, resultado| json!({"jsonrpc": "2.0", "id": id, "result": resultado}),
    entender: |mut mensaje| {
        let metodo = mensaje.get("method").and_then(Value::as_str).map(str::to_owned);
        let id = mensaje.get("id").cloned();
        match (metodo, id) {
            (Some(metodo), pregunta) => {
                Entrante::Suceso { metodo, datos: mensaje["params"].take(), pregunta }
            }
            (None, Some(id)) => id.as_i64().map_or(Entrante::Desconocido, |id| {
                Entrante::Respuesta(id, mensaje.get_mut("result").map(Value::take))
            }),
            (None, None) => Entrante::Desconocido,
        }
    },
    renunciar: Some(|id| aviso_lsp("$/cancelRequest", json!({"id": id}))),
};

/// La respuesta se entrega entera: también interesa por qué falló.
pub const DAP: Protocolo = Protocolo {
    nombre: "dap",
    peticion: |id, metodo, datos| json!({"seq": id, "type": "request", "command": metodo, "arguments": datos}),
    // Codia no ofrece nada al depurador: solo le contesta que no.
    respuesta: |pregunta, _| {
        json!({
            "seq": 0, "type": "response", "success": false,
            "request_seq": pregunta["seq"], "command": pregunta["command"],
        })
    },
    entender: |mut mensaje| {
        let texto = |clave: &str| mensaje[clave].as_str().unwrap_or_default().to_owned();
        match mensaje["type"].as_str() {
            Some("response") => mensaje["request_seq"]
                .as_i64()
                .map_or(Entrante::Desconocido, |id| Entrante::Respuesta(id, Some(mensaje))),
            Some("event") => Entrante::Suceso {
                metodo: texto("event"),
                datos: mensaje["body"].take(),
                pregunta: None,
            },
            Some("request") => Entrante::Suceso {
                metodo: texto("command"),
                datos: mensaje["arguments"].take(),
                pregunta: Some(mensaje),
            },
            _ => Entrante::Desconocido,
        }
    },
    renunciar: None,
};

fn aviso_lsp(metodo: &str, datos: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": metodo, "params": datos})
}

struct Compartido {
    protocolo: &'static Protocolo,
    salida: mpsc::Sender<Value>,
    /// Peticiones sin respuesta. `None` cuando el servidor se cerró.
    pendientes: Mutex<Option<HashMap<i64, AlResponder>>>,
    siguiente: AtomicI64,
}

/// Un mutex envenenado no impide seguir: estos datos nunca quedan a medias.
pub fn bloquear<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Compartido {
    fn pedir(&self, metodo: &str, datos: Value, al_responder: AlResponder) -> i64 {
        let id = self.siguiente.fetch_add(1, Ordering::Relaxed);
        let mut pendientes = bloquear(&self.pendientes);
        let Some(pendientes) = pendientes.as_mut() else {
            al_responder(None);
            return id;
        };
        pendientes.insert(id, al_responder);
        _ = self.salida.send((self.protocolo.peticion)(id, metodo, datos));
        id
    }

    fn responder(&self, id: i64, respuesta: Option<Value>) {
        let espera = bloquear(&self.pendientes).as_mut().and_then(|p| p.remove(&id));
        if let Some(espera) = espera {
            espera(respuesta);
        }
    }
}

/// Avisa al servidor si nadie espera ya la respuesta.
struct Consulta {
    id: i64,
    compartido: Arc<Compartido>,
}

impl Drop for Consulta {
    fn drop(&mut self) {
        let pendiente =
            bloquear(&self.compartido.pendientes).as_mut().and_then(|p| p.remove(&self.id));
        if pendiente.is_some()
            && let Some(renunciar) = self.compartido.protocolo.renunciar
        {
            _ = self.compartido.salida.send(renunciar(self.id));
        }
    }
}

/// Atiende lo que dice el servidor: método, datos y si espera respuesta.
pub type Atender = Box<dyn Fn(&str, Value) -> Value + Send>;

pub struct Conexion {
    compartido: Arc<Compartido>,
    al_terminar: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Conexion {
    /// Inicia un servidor LSP. El hilo devuelto termina cuando el servidor se cierra.
    pub fn iniciar(programa: &Path, atender: Atender) -> io::Result<(Self, JoinHandle<()>)> {
        let mut proceso = proceso::preparar(programa)
            .arg("--stdio")
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let grupo = Grupo::con(&proceso);
        let tubos = proceso.stdout.take().zip(proceso.stdin.take());
        let (lectura, escritura) = tubos.ok_or(io::ErrorKind::BrokenPipe)?;
        let cerrar = move || {
            // Cierra también los procesos que haya iniciado.
            drop(grupo);
            _ = proceso.kill();
            _ = proceso.wait();
        };
        Self::sobre(&LSP, lectura, escritura, atender, cerrar)
    }

    /// Usa un canal ya abierto. `cerrar` tiene que hacer que la lectura se acabe.
    pub fn sobre(
        protocolo: &'static Protocolo,
        lectura: impl Read + Send + 'static,
        mut escritura: impl Write + Send + 'static,
        atender: Atender,
        cerrar: impl FnOnce() + Send + 'static,
    ) -> io::Result<(Self, JoinHandle<()>)> {
        let (salida, por_enviar) = mpsc::channel::<Value>();
        // Escribe otro hilo: si el servidor está ocupado, el tubo se llena y habría que esperar.
        thread::Builder::new().name(format!("{}-escritura", protocolo.nombre)).spawn(
            move || {
                for mensaje in por_enviar {
                    let cuerpo = mensaje.to_string();
                    let trama = format!("Content-Length: {}\r\n\r\n{cuerpo}", cuerpo.len());
                    if escritura
                        .write_all(trama.as_bytes())
                        .and_then(|()| escritura.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            },
        )?;
        let compartido = Arc::new(Compartido {
            protocolo,
            salida,
            pendientes: Mutex::new(Some(HashMap::new())),
            siguiente: AtomicI64::new(1),
        });
        let hilo = thread::Builder::new().name(format!("{}-lectura", protocolo.nombre)).spawn({
            let compartido = compartido.clone();
            move || {
                let mut lectura = BufReader::new(lectura);
                loop {
                    match leer_mensaje(&mut lectura) {
                        Ok(Some(mensaje)) => despachar(mensaje, &compartido, &atender),
                        Ok(None) => break,
                        // Así acaba también cuando se cierra el programa del otro lado.
                        Err(error) if error.kind() == io::ErrorKind::ConnectionReset => break,
                        Err(error) => {
                            log::warn!("Mensaje {} no válido: {error}", protocolo.nombre);
                            break;
                        }
                    }
                }
                // Nadie contestará lo que falta: se libera a quien espera.
                let pendientes = bloquear(&compartido.pendientes).take();
                for espera in pendientes.into_iter().flat_map(HashMap::into_values) {
                    espera(None);
                }
            }
        })?;
        Ok((Self { compartido, al_terminar: Mutex::new(Some(Box::new(cerrar))) }, hilo))
    }

    /// Aviso LSP: no tiene respuesta.
    pub fn notificar(&self, metodo: &str, datos: Value) {
        _ = self.compartido.salida.send(aviso_lsp(metodo, datos));
    }

    /// `al_responder` recibe `None` si la conexión se cierra antes. No debe esperar a nada.
    pub fn pedir_y_atender(
        &self,
        metodo: &str,
        datos: Value,
        al_responder: impl FnOnce(Option<Value>) + Send + 'static,
    ) {
        self.compartido.pedir(metodo, datos, Box::new(al_responder));
    }

    /// La petición sale al llamar. Soltar la respuesta sin esperarla la cancela.
    pub fn pedir(
        &self,
        metodo: &str,
        datos: Value,
    ) -> impl Future<Output = Option<Value>> + Send + use<> {
        let (enviar, recibir) = async_channel::bounded(1);
        let al_responder = Box::new(move |respuesta| _ = enviar.try_send(respuesta));
        let id = self.compartido.pedir(metodo, datos, al_responder);
        let consulta = Consulta { id, compartido: self.compartido.clone() };
        async move {
            let respuesta = recibir.recv().await.ok().flatten();
            drop(consulta);
            respuesta
        }
    }

    pub fn pedir_y_esperar(&self, metodo: &str, datos: Value, limite: Duration) -> Option<Value> {
        let (enviar, recibir) = mpsc::channel();
        self.compartido.pedir(metodo, datos, Box::new(move |r| _ = enviar.send(r)));
        recibir.recv_timeout(limite).ok().flatten()
    }

    pub fn terminar(&self) {
        if let Some(cerrar) = bloquear(&self.al_terminar).take() {
            cerrar();
        }
    }
}

impl Drop for Conexion {
    fn drop(&mut self) {
        self.terminar();
    }
}

/// `None` si el servidor cerró su salida entre dos mensajes.
fn leer_mensaje(lectura: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut longitud = None;
    loop {
        let mut linea = String::new();
        if lectura.read_line(&mut linea)? == 0 {
            return Ok(None);
        }
        let linea = linea.trim_end();
        if linea.is_empty() {
            break;
        }
        if let Some((nombre, valor)) = linea.split_once(':')
            && nombre.eq_ignore_ascii_case("content-length")
        {
            longitud = valor.trim().parse().ok();
        }
    }
    let longitud = longitud.filter(|n| *n <= MENSAJE_MAXIMO).ok_or(io::ErrorKind::InvalidData)?;
    let mut cuerpo = vec![0; longitud];
    lectura.read_exact(&mut cuerpo)?;
    Ok(Some(serde_json::from_slice(&cuerpo)?))
}

fn despachar(mensaje: Value, compartido: &Compartido, atender: &Atender) {
    let protocolo = compartido.protocolo;
    match (protocolo.entender)(mensaje) {
        Entrante::Respuesta(id, respuesta) => compartido.responder(id, respuesta),
        Entrante::Suceso { metodo, datos, pregunta } => {
            let resultado = atender(&metodo, datos);
            // Una petición sin contestar podría dejar al servidor esperando.
            if let Some(pregunta) = pregunta {
                _ = compartido.salida.send((protocolo.respuesta)(&pregunta, resultado));
            }
        }
        Entrante::Desconocido => {}
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::python::pruebas::esperar;

    /// Una conexión y los dos extremos del «servidor» que hay detrás.
    fn preparar(
        atender: Atender,
    ) -> (Conexion, JoinHandle<()>, BufReader<io::PipeReader>, io::PipeWriter) {
        let (lectura, servidor_escribe) = io::pipe().unwrap();
        let (servidor_lee, escritura) = io::pipe().unwrap();
        let (conexion, hilo) = Conexion::sobre(&LSP, lectura, escritura, atender, || ()).unwrap();
        (conexion, hilo, BufReader::new(servidor_lee), servidor_escribe)
    }

    fn enviar(destino: &mut impl Write, mensaje: &Value) {
        let cuerpo = mensaje.to_string();
        write!(destino, "Content-Length: {}\r\n\r\n{cuerpo}", cuerpo.len()).unwrap();
    }

    #[test]
    fn relaciona_cada_respuesta_con_su_peticion() {
        let (conexion, _hilo, mut lee, mut escribe) = preparar(Box::new(|_, _| Value::Null));
        let (a, b) = (conexion.pedir("a", json!(1)), conexion.pedir("b", json!("ñ")));
        let pedidas = [(); 2].map(|()| leer_mensaje(&mut lee).unwrap().unwrap());
        for pedida in pedidas.iter().rev() {
            let resultado = &pedida["method"];
            enviar(&mut escribe, &json!({"id": pedida["id"], "result": resultado}));
        }
        assert_eq!((esperar(a), esperar(b)), (Some(json!("a")), Some(json!("b"))));
    }

    #[test]
    fn soltar_una_consulta_la_cancela() {
        let (conexion, _hilo, mut lee, mut escribe) = preparar(Box::new(|_, _| Value::Null));
        let consulta = conexion.pedir("a", Value::Null);
        let id = leer_mensaje(&mut lee).unwrap().unwrap()["id"].take();
        drop(consulta);
        let aviso = leer_mensaje(&mut lee).unwrap().unwrap();
        assert_eq!((&aviso["method"], &aviso["params"]["id"]), (&json!("$/cancelRequest"), &id));
        // Una respuesta tardía no molesta y la siguiente consulta funciona.
        enviar(&mut escribe, &json!({"id": id, "result": 1}));
        let otra = conexion.pedir("b", Value::Null);
        let id = leer_mensaje(&mut lee).unwrap().unwrap()["id"].take();
        enviar(&mut escribe, &json!({"id": id, "result": 2}));
        assert_eq!(esperar(otra), Some(json!(2)));
        // Lo ya contestado no se cancela.
        conexion.notificar("fin", Value::Null);
        assert_eq!(leer_mensaje(&mut lee).unwrap().unwrap()["method"], "fin");
    }

    #[test]
    fn contesta_a_las_peticiones_del_servidor() {
        let (_conexion, _hilo, mut lee, mut escribe) =
            preparar(Box::new(|metodo, datos| json!([metodo, datos])));
        enviar(&mut escribe, &json!({"id": "x", "method": "m", "params": 5}));
        let respuesta = leer_mensaje(&mut lee).unwrap().unwrap();
        assert_eq!((&respuesta["id"], &respuesta["result"]), (&json!("x"), &json!(["m", 5])));
    }

    #[test]
    fn el_depurador_envuelve_los_mensajes_a_su_manera() {
        let leido = |mensaje| (DAP.entender)(mensaje);
        let peticion = (DAP.peticion)(3, "next", json!({"threadId": 1}));
        assert_eq!(peticion["command"], "next");
        let falla = json!({"type": "response", "request_seq": 3, "success": false});
        assert!(matches!(leido(falla), Entrante::Respuesta(3, Some(r)) if r["success"] == false));
        let suceso = json!({"type": "event", "event": "stopped", "body": {"threadId": 1}});
        assert!(matches!(
            leido(suceso),
            Entrante::Suceso { metodo, datos, pregunta: None }
                if metodo == "stopped" && datos["threadId"] == 1
        ));
        let pregunta = json!({"type": "request", "seq": 9, "command": "runInTerminal"});
        let Entrante::Suceso { pregunta: Some(pregunta), .. } = leido(pregunta) else {
            panic!("espera respuesta")
        };
        assert_eq!((DAP.respuesta)(&pregunta, Value::Null)["request_seq"], 9);
        assert!(matches!(leido(json!({"x": 1})), Entrante::Desconocido));
    }

    #[test]
    fn si_el_servidor_se_cierra_nadie_se_queda_esperando() {
        for basura in ["", "Content-Length: 99999999999\r\n\r\n", "nada\r\n\r\n"] {
            let (conexion, hilo, _lee, mut escribe) = preparar(Box::new(|_, _| Value::Null));
            let pendiente = conexion.pedir("a", Value::Null);
            escribe.write_all(basura.as_bytes()).unwrap();
            drop(escribe);
            hilo.join().unwrap();
            assert_eq!(esperar(pendiente), None);
            assert_eq!(esperar(conexion.pedir("b", Value::Null)), None);
        }
    }
}
