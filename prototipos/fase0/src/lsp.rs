//! Cliente LSP mínimo: un proceso, un hilo que lee y otro que escribe.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering},
        mpsc,
    },
};

use anyhow::{Context as _, Result, anyhow};
use serde_json::{Value, json};
use smol::channel;

type Pendientes = Arc<Mutex<HashMap<i64, channel::Sender<Result<Value>>>>>;

pub struct ClienteLsp {
    salida: mpsc::Sender<Value>,
    pendientes: Pendientes,
    siguiente_id: AtomicI64,
    proceso: Mutex<Child>,
}

impl ClienteLsp {
    /// Arranca el servidor. Las notificaciones llegan por el canal devuelto.
    pub fn iniciar(
        ejecutable: &Path,
        raiz: &Path,
    ) -> Result<(Arc<Self>, channel::Receiver<Value>)> {
        let mut orden = Command::new(ejecutable);
        orden
            .arg("--stdio")
            .current_dir(raiz)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            orden.creation_flags(CREATE_NO_WINDOW);
        }
        let mut proceso = orden.spawn().context("no se pudo iniciar basedpyright")?;
        let mut entrada = proceso.stdin.take().context("sin stdin")?;
        let lectura = proceso.stdout.take().context("sin stdout")?;

        let (salida, por_enviar) = mpsc::channel::<Value>();
        std::thread::spawn(move || {
            for mensaje in por_enviar {
                let cuerpo = mensaje.to_string();
                let trama = format!("Content-Length: {}\r\n\r\n{cuerpo}", cuerpo.len());
                if entrada
                    .write_all(trama.as_bytes())
                    .and_then(|()| entrada.flush())
                    .is_err()
                {
                    break;
                }
            }
        });

        let pendientes = Pendientes::default();
        let (avisos, recibir_avisos) = channel::unbounded();
        std::thread::spawn({
            let pendientes = pendientes.clone();
            let salida = salida.clone();
            move || {
                let mut lectura = BufReader::new(lectura);
                while let Ok(mensaje) = leer_mensaje(&mut lectura) {
                    despachar(mensaje, &pendientes, &salida, &avisos);
                }
                // Sin servidor nadie contestará: se libera a quien espera.
                pendientes.lock().unwrap().clear();
            }
        });

        let cliente = Self {
            salida,
            pendientes,
            siguiente_id: AtomicI64::new(1),
            proceso: Mutex::new(proceso),
        };
        Ok((Arc::new(cliente), recibir_avisos))
    }

    pub fn notificar(&self, metodo: &str, params: Value) {
        _ = self
            .salida
            .send(json!({"jsonrpc": "2.0", "method": metodo, "params": params}));
    }

    pub fn pedir(
        &self,
        metodo: &str,
        params: Value,
    ) -> impl Future<Output = Result<Value>> + use<> {
        self.pedir_con_id(metodo, params).1
    }

    pub fn pedir_con_id(
        &self,
        metodo: &str,
        params: Value,
    ) -> (i64, impl Future<Output = Result<Value>> + use<>) {
        let id = self.siguiente_id.fetch_add(1, Ordering::Relaxed);
        let (enviar, recibir) = channel::bounded(1);
        self.pendientes.lock().unwrap().insert(id, enviar);
        _ = self
            .salida
            .send(json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": params}));
        let respuesta = async move {
            recibir
                .recv()
                .await
                .map_err(|_| anyhow!("el servidor se cerró"))?
        };
        (id, respuesta)
    }

    /// Descarta una petición que ya no interesa, si sigue sin respuesta.
    pub fn cancelar(&self, id: i64) {
        if self.pendientes.lock().unwrap().contains_key(&id) {
            self.notificar("$/cancelRequest", json!({"id": id}));
        }
    }

    pub fn id_proceso(&self) -> u32 {
        self.proceso.lock().unwrap().id()
    }

    pub fn terminar(&self) {
        _ = self.proceso.lock().unwrap().kill();
    }
}

fn leer_mensaje(lectura: &mut impl BufRead) -> Result<Value> {
    let mut longitud = 0;
    loop {
        let mut linea = String::new();
        if lectura.read_line(&mut linea)? == 0 {
            return Err(anyhow!("fin de la salida"));
        }
        let linea = linea.trim_end();
        if linea.is_empty() {
            break;
        }
        if let Some(valor) = linea.strip_prefix("Content-Length: ") {
            longitud = valor.parse()?;
        }
    }
    let mut cuerpo = vec![0; longitud];
    lectura.read_exact(&mut cuerpo)?;
    Ok(serde_json::from_slice(&cuerpo)?)
}

fn despachar(
    mut mensaje: Value,
    pendientes: &Pendientes,
    salida: &mpsc::Sender<Value>,
    avisos: &channel::Sender<Value>,
) {
    let metodo = mensaje
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_owned);
    match (metodo, mensaje.get("id").cloned()) {
        // Petición del servidor: hay que contestar o se queda esperando.
        (Some(metodo), Some(id)) => {
            let resultado = if metodo == "workspace/configuration" {
                let cuantos = mensaje["params"]["items"].as_array().map_or(0, Vec::len);
                Value::Array(vec![Value::Null; cuantos])
            } else {
                Value::Null
            };
            _ = salida.send(json!({"jsonrpc": "2.0", "id": id, "result": resultado}));
        }
        (Some(_), None) => _ = avisos.send_blocking(mensaje),
        (None, Some(id)) => {
            let espera = id
                .as_i64()
                .and_then(|id| pendientes.lock().unwrap().remove(&id));
            if let Some(espera) = espera {
                let respuesta = match mensaje.get("error") {
                    Some(error) => Err(anyhow!("{error}")),
                    None => Ok(mensaje["result"].take()),
                };
                _ = espera.send_blocking(respuesta);
            }
        }
        (None, None) => {}
    }
}
