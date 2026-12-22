//! Una sesión de depuración: una conexión DAP por cada proceso del programa.

use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use codia_aplicacion::{
    Ambito, Avance, AvisarDepuracion, AvisoDepuracion, Hilo, Marco, MotivoParada,
    OpcionesDepuracion, Parada, Proceso, Respuesta, SesionDepuracion, Variable,
};
use codia_dominio::{ParadaEnExcepciones, Punto};
use serde_json::{Value, json};

use crate::conexion::{Conexion, DAP, bloquear};

/// Windows insiste dos segundos en un puerto cerrado: es mejor volver a empezar.
const INTENTO: Duration = Duration::from_millis(200);
/// El primer inicio de un proyecto puede instalar sus dependencias.
const PACIENCIA: Duration = Duration::from_secs(300);
/// Con más llamadas la pila no se lee; suele ser una recursión infinita.
const MARCOS: u32 = 200;

/// Lo que debugpy agrega al nombre de una función cuando enseña la traza de una excepción.
const MARCA_ACTUAL: &str = " (Current frame)";

struct Conectado {
    conexion: Arc<Conexion>,
    /// Ya recibió los puntos y se le pueden mandar cambios.
    listo: bool,
}

struct Estado {
    procesos: BTreeMap<Proceso, Conectado>,
    siguiente: Proceso,
    opciones: OpcionesDepuracion,
    /// La interfaz la soltó: no hay que seguir conectando.
    cerrada: bool,
}

struct Interior {
    puerto: u16,
    propios: PathBuf,
    avisar: AvisarDepuracion,
    estado: Mutex<Estado>,
}

pub struct Sesion(Arc<Interior>);

impl Sesion {
    pub fn nueva(
        puerto: u16,
        opciones: OpcionesDepuracion,
        ayudantes: &Path,
        avisar: AvisarDepuracion,
    ) -> Self {
        let datos = json!({
            "justMyCode": !opciones.bibliotecas,
            "subProcess": true,
            // Los guiones de Codia no son del usuario: no hay que pararse en ellos.
            "rules": [{"path": format!("{}\\**", ayudantes.display()), "include": false}],
            // Lo que solo interesa a quien programa Python por dentro.
            "variablePresentation": {
                "special": "hide", "function": "hide", "class": "inline", "protected": "inline",
            },
            "django": true,
            "jinja": true,
        });
        let interior = Arc::new(Interior {
            puerto,
            propios: ayudantes.to_owned(),
            avisar,
            estado: Mutex::new(Estado {
                procesos: BTreeMap::new(),
                siguiente: 0,
                opciones,
                cerrada: false,
            }),
        });
        unir(&interior, datos);
        Self(interior)
    }

    fn conexion(&self, proceso: Proceso) -> Option<Arc<Conexion>> {
        let estado = bloquear(&self.0.estado);
        estado.procesos.get(&proceso).filter(|p| p.listo).map(|p| p.conexion.clone())
    }

    fn pedir<T: 'static>(
        &self,
        proceso: Proceso,
        orden: &str,
        datos: Value,
        entender: impl FnOnce(Value) -> Option<T> + Send + 'static,
    ) -> Respuesta<T> {
        let respuesta = self.conexion(proceso).map(|c| c.pedir(orden, datos));
        Box::pin(async move { entender(respuesta?.await?) })
    }
}

/// Se conecta a un proceso del programa sin hacer esperar a nadie.
fn unir(interior: &Arc<Interior>, datos: Value) {
    let interior = interior.clone();
    let hilo = thread::Builder::new().name("depurador".into());
    let abierto = hilo.spawn({
        let interior = interior.clone();
        move || {
            if conectar(&interior, &datos).is_none()
                && bloquear(&interior.estado).procesos.is_empty()
            {
                (interior.avisar)(AvisoDepuracion::SinConexion);
            }
        }
    });
    if let Err(error) = abierto {
        log::error!("Depurador: {error}");
        (interior.avisar)(AvisoDepuracion::SinConexion);
    }
}

/// Insiste hasta que el programa escucha. `None` si ya no hace falta.
fn llamar(interior: &Interior) -> Option<TcpStream> {
    let destino = SocketAddr::from((Ipv4Addr::LOCALHOST, interior.puerto));
    let inicio = Instant::now();
    while inicio.elapsed() < PACIENCIA && !bloquear(&interior.estado).cerrada {
        // Cada paso son varios mensajes cortos: juntarlos lo haría lento.
        let canal = TcpStream::connect_timeout(&destino, INTENTO)
            .and_then(|canal| canal.set_nodelay(true).map(|()| canal));
        if let Ok(canal) = canal {
            return Some(canal);
        }
        thread::sleep(INTENTO / 4);
    }
    None
}

fn conectar(interior: &Arc<Interior>, datos: &Value) -> Option<()> {
    let canal = llamar(interior)?;
    let preparar = || {
        let (lectura, cierre) = (canal.try_clone()?, canal.try_clone()?);
        let mut estado = bloquear(&interior.estado);
        let proceso = estado.siguiente;
        let atender = {
            let interior = Arc::downgrade(interior);
            Box::new(move |suceso: &str, datos: Value| {
                if let Some(interior) = interior.upgrade() {
                    interior.al_ocurrir(proceso, suceso, datos);
                }
                Value::Null
            })
        };
        let cerrar = move || _ = cierre.shutdown(Shutdown::Both);
        let (conexion, lector) = Conexion::sobre(&DAP, lectura, canal, atender, cerrar)?;
        let conexion = Arc::new(conexion);
        estado.siguiente += 1;
        // Antes de presentarse: lo que conteste ya tiene que encontrarla aquí.
        estado.procesos.insert(proceso, Conectado { conexion: conexion.clone(), listo: false });
        Ok::<_, std::io::Error>((proceso, conexion, lector))
    };
    let (proceso, conexion, lector) =
        preparar().inspect_err(|e| log::error!("Depurador: {e}")).ok()?;
    let presentacion = json!({
        "clientID": "codia",
        "adapterID": "debugpy",
        "pathFormat": "path",
        "linesStartAt1": true,
        "columnsStartAt1": true,
        "supportsVariableType": true,
    });
    conexion.pedir_y_atender("initialize", presentacion, |_| ());
    conexion.pedir_y_atender("attach", datos.clone(), |respuesta| {
        if let Some(respuesta) = respuesta
            && respuesta["success"] == false
        {
            log::warn!("debugpy: {}", respuesta["message"]);
        }
    });
    drop(conexion);
    _ = lector.join();
    interior.acabar(proceso);
    Some(())
}

impl Interior {
    /// Corre en el hilo que lee: no puede esperar respuestas.
    fn al_ocurrir(self: &Arc<Self>, proceso: Proceso, suceso: &str, datos: Value) {
        match suceso {
            "initialized" => self.configurar(proceso),
            "stopped" => {
                let motivo = match datos["reason"].as_str().unwrap_or_default() {
                    "step" => MotivoParada::Paso,
                    "pause" => MotivoParada::Pausa,
                    "exception" => MotivoParada::Excepcion,
                    _ => MotivoParada::Punto,
                };
                let hilo = datos["threadId"].as_i64().unwrap_or_default();
                let detalle = (motivo == MotivoParada::Excepcion).then(|| excepcion(&datos));
                (self.avisar)(AvisoDepuracion::Parado(Parada { proceso, hilo, motivo, detalle }));
            }
            "continued" => (self.avisar)(AvisoDepuracion::Sigue(proceso)),
            // Un servidor que se recarga abre otro proceso: se depura igual que el primero.
            "debugpyAttach" => {
                let mut datos = datos;
                if let Some(datos) = datos.as_object_mut() {
                    // Son para el editor, no para debugpy.
                    datos.retain(|clave, _| !matches!(clave.as_str(), "request" | "type" | "name"));
                }
                unir(self, datos);
            }
            "terminated" => self.acabar(proceso),
            _ => {}
        }
    }

    /// Manda los puntos y deja que el programa empiece.
    fn configurar(self: &Arc<Self>, proceso: Proceso) {
        let mut estado = bloquear(&self.estado);
        let opciones = estado.opciones.clone();
        let Some(conectado) = estado.procesos.get_mut(&proceso) else { return };
        // Con el estado bloqueado, un cambio que llegue ahora se mandará después.
        conectado.listo = true;
        let conexion = &conectado.conexion;
        for (ruta, puntos) in opciones.puntos.archivos() {
            self.mandar_puntos(conexion, ruta, puntos);
        }
        mandar_excepciones(conexion, opciones.excepciones, opciones.es_prueba);
        conexion.pedir_y_atender("configurationDone", json!({}), |_| ());
        drop(estado);
        (self.avisar)(AvisoDepuracion::EnMarcha);
    }

    fn mandar_puntos(self: &Arc<Self>, conexion: &Conexion, ruta: &Path, puntos: &[Punto]) {
        let activos: Vec<_> = puntos.iter().filter(|p| p.activo).collect();
        let lineas: Vec<_> = activos.iter().map(|p| p.linea).collect();
        let datos = json!({
            "source": {"path": ruta},
            "breakpoints": activos
                .iter()
                .map(|p| match &p.condicion {
                    Some(condicion) => json!({"line": p.linea, "condition": condicion}),
                    None => json!({"line": p.linea}),
                })
                .collect::<Vec<_>>(),
        });
        let (interior, ruta) = (Arc::downgrade(self), ruta.to_owned());
        conexion.pedir_y_atender("setBreakpoints", datos, move |respuesta| {
            let Some((interior, respuesta)) = interior.upgrade().zip(respuesta) else { return };
            let vistos = respuesta["body"]["breakpoints"].as_array().cloned().unwrap_or_default();
            let vale = |punto: &Value| punto["verified"].as_bool().unwrap_or_default();
            let confirmados = lineas.into_iter().zip(vistos.iter().map(vale)).collect();
            (interior.avisar)(AvisoDepuracion::Puntos { ruta, confirmados });
        });
    }

    fn acabar(&self, proceso: Proceso) {
        let mut estado = bloquear(&self.estado);
        // El aviso y el cierre de la conexión llegan los dos.
        let Some(conectado) = estado.procesos.remove(&proceso) else { return };
        let quedan = !estado.procesos.is_empty();
        drop(estado);
        conectado.conexion.terminar();
        (self.avisar)(if quedan {
            AvisoDepuracion::ProcesoTerminado(proceso)
        } else {
            AvisoDepuracion::Terminado
        });
    }
}

fn mandar_excepciones(conexion: &Conexion, cuando: ParadaEnExcepciones, es_prueba: bool) {
    let filtros: &[&str] = match cuando {
        ParadaEnExcepciones::Nunca => &[],
        ParadaEnExcepciones::NoControladas if es_prueba => &["uncaught", "userUnhandled"],
        ParadaEnExcepciones::NoControladas => &["uncaught"],
        ParadaEnExcepciones::Todas => &["uncaught", "raised"],
    };
    conexion.pedir_y_atender("setExceptionBreakpoints", json!({"filters": filtros}), |_| ());
}

/// Tipo y mensaje de la excepción que detuvo al programa.
fn excepcion(datos: &Value) -> String {
    let texto = |clave: &str| datos[clave].as_str().unwrap_or_default().trim().to_owned();
    // debugpy agrega una explicación entre paréntesis detrás del tipo.
    let tipo = texto("text").split_whitespace().next().unwrap_or_default().to_owned();
    match texto("description") {
        mensaje if mensaje.is_empty() => tipo,
        mensaje => format!("{tipo}: {mensaje}"),
    }
}

fn variable(datos: &Value, nombre: &str, valor: &str) -> Variable {
    let texto = |clave: &str| datos[clave].as_str().unwrap_or_default().to_owned();
    Variable {
        nombre: texto(nombre),
        valor: texto(valor),
        tipo: Some(texto("type")).filter(|t| !t.is_empty()),
        referencia: datos["variablesReference"].as_i64().unwrap_or_default(),
    }
}

/// Un valor calculado o la explicación de por qué no se pudo.
fn calculado(respuesta: &Value, valor: &str, nombre: String) -> Option<Result<Variable, String>> {
    if respuesta["success"] == true {
        let hallada = variable(&respuesta["body"], "", valor);
        return Some(Ok(Variable { nombre, ..hallada }));
    }
    // Es una traza completa: el error está en la última línea.
    let mensaje = respuesta["message"].as_str()?.trim();
    Some(Err(mensaje.lines().last().unwrap_or_default().trim().to_owned()))
}

fn lista<T>(
    respuesta: &Value,
    clave: &str,
    leer: impl FnMut(&Value) -> Option<T>,
) -> Option<Vec<T>> {
    Some(respuesta["body"][clave].as_array()?.iter().filter_map(leer).collect())
}

impl SesionDepuracion for Sesion {
    fn poner_puntos(&self, ruta: &Path, puntos: &[Punto]) {
        let mut estado = bloquear(&self.0.estado);
        let todos = &mut estado.opciones.puntos;
        for linea in todos.de(ruta).iter().map(|p| p.linea).collect::<Vec<_>>() {
            todos.quitar(ruta, linea);
        }
        for punto in puntos {
            todos.poner(ruta, punto.clone());
        }
        for conectado in estado.procesos.values().filter(|p| p.listo) {
            self.0.mandar_puntos(&conectado.conexion, ruta, puntos);
        }
    }

    fn parar_en_excepciones(&self, cuando: ParadaEnExcepciones) {
        let mut estado = bloquear(&self.0.estado);
        estado.opciones.excepciones = cuando;
        for conectado in estado.procesos.values().filter(|p| p.listo) {
            mandar_excepciones(&conectado.conexion, cuando, estado.opciones.es_prueba);
        }
    }

    fn hilos(&self, proceso: Proceso) -> Respuesta<Vec<Hilo>> {
        self.pedir(proceso, "threads", json!({}), |r| {
            lista(&r, "threads", |h| {
                Some(Hilo { id: h["id"].as_i64()?, nombre: h["name"].as_str()?.to_owned() })
            })
        })
    }

    fn pila(&self, proceso: Proceso, hilo: i64) -> Respuesta<Vec<Marco>> {
        let ayudantes = self.0.propios.clone();
        self.pedir(proceso, "stackTrace", json!({"threadId": hilo, "levels": MARCOS}), move |r| {
            let mut marcos = lista(&r, "stackFrames", |m| {
                Some(Marco {
                    id: m["id"].as_i64()?,
                    nombre: m["name"].as_str()?.trim_end_matches(MARCA_ACTUAL).to_owned(),
                    ruta: m["source"]["path"].as_str().map(PathBuf::from),
                    linea: m["line"].as_u64().and_then(|l| l.try_into().ok()).unwrap_or(1),
                })
            })?;
            marcos.retain(|m| !m.ruta.as_ref().is_some_and(|r| r.starts_with(&ayudantes)));
            Some(marcos)
        })
    }

    fn ambitos(&self, proceso: Proceso, marco: i64) -> Respuesta<Vec<Ambito>> {
        self.pedir(proceso, "scopes", json!({"frameId": marco}), |r| {
            lista(&r, "scopes", |a| {
                Some(Ambito {
                    locales: a["presentationHint"] == "locals",
                    referencia: a["variablesReference"].as_i64()?,
                })
            })
        })
    }

    fn variables(&self, proceso: Proceso, referencia: i64) -> Respuesta<Vec<Variable>> {
        self.pedir(proceso, "variables", json!({"variablesReference": referencia}), |r| {
            lista(&r, "variables", |v| Some(variable(v, "name", "value")))
        })
    }

    fn evaluar(
        &self,
        proceso: Proceso,
        marco: i64,
        expresion: &str,
    ) -> Respuesta<Result<Variable, String>> {
        let datos = json!({"expression": expresion, "frameId": marco, "context": "watch"});
        let nombre = expresion.to_owned();
        self.pedir(proceso, "evaluate", datos, move |r| calculado(&r, "result", nombre))
    }

    fn cambiar(
        &self,
        proceso: Proceso,
        contenedor: i64,
        nombre: &str,
        valor: &str,
    ) -> Respuesta<Result<Variable, String>> {
        let datos = json!({"variablesReference": contenedor, "name": nombre, "value": valor});
        let nombre = nombre.to_owned();
        self.pedir(proceso, "setVariable", datos, move |r| calculado(&r, "value", nombre))
    }

    fn avanzar(&self, proceso: Proceso, hilo: i64, como: Avance) {
        let orden = match como {
            Avance::Continuar => "continue",
            Avance::Siguiente => "next",
            Avance::Entrar => "stepIn",
            Avance::Salir => "stepOut",
        };
        if let Some(conexion) = self.conexion(proceso) {
            conexion.pedir_y_atender(orden, json!({"threadId": hilo}), |_| ());
        }
    }

    fn pausar(&self) {
        let estado = bloquear(&self.0.estado);
        for conectado in estado.procesos.values().filter(|p| p.listo) {
            // debugpy para todos los hilos aunque se nombre uno.
            conectado.conexion.pedir_y_atender("pause", json!({"threadId": "*"}), |_| ());
        }
    }
}

impl Drop for Sesion {
    fn drop(&mut self) {
        let mut estado = bloquear(&self.0.estado);
        estado.cerrada = true;
        let conexiones: Vec<_> =
            std::mem::take(&mut estado.procesos).into_values().map(|p| p.conexion).collect();
        drop(estado);
        for conexion in conexiones {
            conexion.terminar();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn resume_las_excepciones_y_los_errores() {
        let datos = json!({"text": "ValueError   (note: …)", "description": "negativo"});
        assert_eq!(excepcion(&datos), "ValueError: negativo");
        assert_eq!(excepcion(&json!({"text": "KeyError"})), "KeyError");
        let falla = json!({"success": false, "message": "Traceback…\nNameError: no existe\n"});
        assert_eq!(
            calculado(&falla, "result", "x".into()),
            Some(Err("NameError: no existe".into()))
        );
        let bien = json!({"success": true, "body": {"result": "3", "type": "int"}});
        let tres = calculado(&bien, "result", "x".into()).unwrap().unwrap();
        assert_eq!((tres.nombre.as_str(), tres.valor.as_str(), tres.referencia), ("x", "3", 0));
    }
}
