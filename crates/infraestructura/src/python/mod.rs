//! Analiza Python con basedpyright, que se comunica con el protocolo LSP.

mod traduccion;

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use codia_aplicacion::{
    AnalizadorPython, AvisoPython, CambiosArchivo, Correccion, Descripcion, Firma,
    LectorEntorno as _, Lugar, Propuesta, Reintentos, Respuesta, SesionPython,
};
use codia_dominio::{CambioTexto, Posicion, Tramo};
use serde_json::{Value, json};

use self::traduccion::uri;
use crate::{
    EntornoEnDisco, Lugares, Uv,
    conexion::{Conexion, bloquear},
    entorno,
};

const SERVIDOR: &str = "basedpyright-langserver";
/// Con el equipo muy ocupado, Node puede tardar bastante en arrancar.
const LIMITE_INICIO: Duration = Duration::from_secs(60);

pub struct Basedpyright {
    lugares: Lugares,
    uv: Arc<Uv>,
}

impl Basedpyright {
    pub fn nuevo(lugares: Lugares, uv: Arc<Uv>) -> Self {
        Self { lugares, uv }
    }

    fn abrir_sesion(
        &self,
        proyecto: &Path,
        avisar: Box<dyn Fn(AvisoPython) + Send + Sync>,
    ) -> Sesion {
        let (despertar, dormir) = mpsc::channel();
        let interior = Arc::new_cyclic(|este| Interior {
            este: este.clone(),
            proyecto: proyecto.to_owned(),
            uv: self.uv.clone(),
            avisar,
            estado: Mutex::default(),
        });
        let (lugares, copia) = (self.lugares.clone(), interior.clone());
        let hilo = thread::Builder::new()
            .name("analizador".into())
            .spawn(move || copia.supervisar(&lugares, &dormir));
        if let Err(error) = hilo {
            log::error!("Sin hilo para el analizador: {error}");
            (interior.avisar)(AvisoPython::Detenido);
        }
        Sesion { interior, _despertar: despertar }
    }
}

impl AnalizadorPython for Basedpyright {
    fn iniciar(
        &self,
        proyecto: &Path,
        avisar: Box<dyn Fn(AvisoPython) + Send + Sync>,
    ) -> Arc<dyn SesionPython> {
        Arc::new(self.abrir_sesion(proyecto, avisar))
    }
}

struct Sesion {
    interior: Arc<Interior>,
    /// Al soltarlo, el supervisor deja de esperar.
    _despertar: mpsc::Sender<()>,
}

impl Drop for Sesion {
    fn drop(&mut self) {
        let conexion = {
            let mut estado = bloquear(&self.interior.estado);
            estado.cerrada = true;
            estado.lista = false;
            estado.conexion.take()
        };
        if let Some(conexion) = conexion {
            // Cerrar el proceso puede tardar y aquí se llega desde la interfaz.
            thread::spawn(move || conexion.terminar());
        }
    }
}

#[derive(Default)]
struct Estado {
    conexion: Option<Arc<Conexion>>,
    /// Terminó de presentarse: antes no admite nada más.
    lista: bool,
    cerrada: bool,
    abiertos: HashMap<PathBuf, Abierto>,
    interprete: Option<PathBuf>,
    /// Archivos de los que ya se avisó: los demás son nuevos para el servidor.
    conocidos: HashSet<PathBuf>,
}

#[derive(Default)]
struct Abierto {
    version: i32,
    /// Tal como llegaron: el servidor los pide de vuelta para proponer correcciones.
    diagnosticos: Value,
}

struct Interior {
    este: Weak<Self>,
    proyecto: PathBuf,
    uv: Arc<Uv>,
    avisar: Box<dyn Fn(AvisoPython) + Send + Sync>,
    estado: Mutex<Estado>,
}

impl Interior {
    /// Mantiene el servidor en marcha hasta que se cierra la sesión.
    fn supervisar(&self, lugares: &Lugares, dormir: &mpsc::Receiver<()>) {
        let Some(programa) = lugares.candidatos(SERVIDOR, None).next() else {
            return (self.avisar)(AvisoPython::Ausente);
        };
        let mut reintentos = Reintentos::default();
        loop {
            match self.conectar(&programa) {
                Some(lectura) => _ = lectura.join(),
                None => log::warn!("El analizador no respondió al iniciarse"),
            }
            let anterior = {
                let mut estado = bloquear(&self.estado);
                if estado.cerrada {
                    return;
                }
                std::mem::take(&mut *estado)
            };
            // Fuera del cerrojo: esperar a que el proceso termine puede tardar.
            drop(anterior);
            let Some(espera) = reintentos.tras_fallo(Instant::now()) else {
                log::error!("El analizador falla siempre: no se reinicia más");
                return (self.avisar)(AvisoPython::Detenido);
            };
            log::warn!("El analizador se cerró; se reinicia en {espera:?}");
            (self.avisar)(AvisoPython::Reiniciando);
            if dormir.recv_timeout(espera) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
    }

    /// Inicia el servidor y se presenta. El hilo devuelto termina cuando se cierra.
    fn conectar(&self, programa: &Path) -> Option<JoinHandle<()>> {
        let interprete = self.buscar_interprete();
        let este = self.este.clone();
        let atender = Box::new(move |metodo: &str, datos: Value| match este.upgrade() {
            Some(este) => este.atender(metodo, datos),
            None => Value::Null,
        });
        let (conexion, lectura) = Conexion::iniciar(programa, atender)
            .inspect_err(|e| log::warn!("No se pudo iniciar {}: {e}", programa.display()))
            .ok()?;
        let conexion = Arc::new(conexion);
        {
            let mut estado = bloquear(&self.estado);
            estado.interprete = interprete;
            if estado.cerrada {
                return None;
            }
            // Ya se puede cerrar, aunque todavía no admita consultas.
            estado.conexion = Some(conexion.clone());
        }
        conexion.pedir_y_esperar("initialize", self.presentacion(), LIMITE_INICIO)?;
        conexion.notificar("initialized", json!({}));
        bloquear(&self.estado).lista = true;
        log::info!("Analizador listo");
        (self.avisar)(AvisoPython::Listo);
        Some(lectura)
    }

    fn presentacion(&self) -> Value {
        let raiz = uri(&self.proyecto);
        let markdown = ["markdown", "plaintext"];
        json!({
            "processId": std::process::id(),
            "locale": "es",
            "rootUri": raiz,
            "workspaceFolders": [{"uri": raiz, "name": "proyecto"}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "workspace": {
                    "configuration": true,
                    "workspaceFolders": true,
                    "didChangeConfiguration": {},
                    "didChangeWatchedFiles": {"dynamicRegistration": true},
                    "workspaceEdit": {"documentChanges": true},
                },
                "textDocument": {
                    "synchronization": {},
                    "completion": {"contextSupport": true, "completionItem": {
                        "documentationFormat": markdown,
                        "labelDetailsSupport": true,
                        "tagSupport": {"valueSet": [1]},
                    }},
                    "hover": {"contentFormat": markdown},
                    "signatureHelp": {"signatureInformation": {
                        "documentationFormat": markdown,
                        "parameterInformation": {"labelOffsetSupport": true},
                        "activeParameterSupport": true,
                    }},
                    "definition": {"linkSupport": true},
                    "references": {},
                    "rename": {},
                    "codeAction": {"codeActionLiteralSupport": {
                        "codeActionKind": {"valueSet": ["quickfix"]},
                    }},
                    "publishDiagnostics": {
                        "versionSupport": true,
                        "tagSupport": {"valueSet": [1, 2]},
                    },
                },
            },
        })
    }

    fn atender(&self, metodo: &str, mut datos: Value) -> Value {
        match metodo {
            "workspace/configuration" => {
                let secciones = datos["items"].as_array().into_iter().flatten();
                secciones.map(|s| self.configuracion(&s["section"])).collect()
            }
            "workspace/applyEdit" => json!({"applied": false}),
            "textDocument/publishDiagnostics" => {
                self.al_diagnosticar(&mut datos);
                Value::Null
            }
            _ => Value::Null,
        }
    }

    /// Lo que diga el proyecto en `pyproject.toml` o `pyrightconfig.json` manda sobre esto.
    fn configuracion(&self, seccion: &Value) -> Value {
        match seccion.as_str() {
            // Sin indicarlo buscaría en el `PATH`, donde suele estar el acceso de la Tienda.
            Some("python") => json!({"pythonPath": bloquear(&self.estado).interprete}),
            Some("basedpyright") => json!({"analysis": {
                // El modo por defecto de basedpyright avisa de estilo, no solo de errores.
                "typeCheckingMode": "standard",
                "autoImportCompletions": true,
                "diagnosticMode": "openFilesOnly",
            }}),
            _ => Value::Null,
        }
    }

    fn al_diagnosticar(&self, datos: &mut Value) {
        let Some(ruta) = datos["uri"].as_str().and_then(traduccion::ruta) else { return };
        let buscada = ruta.to_string_lossy().to_lowercase();
        let diagnosticos = datos["diagnostics"].take();
        let (ruta, problemas) = {
            let mut estado = bloquear(&self.estado);
            let abierto = estado
                .abiertos
                .iter_mut()
                .find(|(r, _)| r.to_string_lossy().to_lowercase() == buscada);
            // Al cerrar un archivo se retiran sus problemas; ya no interesan.
            let Some((ruta, abierto)) = abierto else { return };
            let version = datos["version"].as_i64();
            if version.is_some_and(|v| v != i64::from(abierto.version)) {
                // Son de un texto anterior y vendrán otros.
                return;
            }
            abierto.diagnosticos = diagnosticos.clone();
            (ruta.clone(), traduccion::problemas(diagnosticos))
        };
        (self.avisar)(AvisoPython::Problemas { ruta, problemas });
    }

    /// El entorno del proyecto o, si no tiene, el Python que elegiría uv.
    fn buscar_interprete(&self) -> Option<PathBuf> {
        let del_proyecto = EntornoEnDisco.leer(&self.proyecto).entorno;
        del_proyecto
            .map(|entorno| entorno::python_de(&entorno))
            .filter(|python| python.is_file())
            .or_else(|| self.uv.python_de(&self.proyecto))
    }

    /// `None` si el servidor no está listo o no conoce ese archivo.
    fn conexion_para(&self, ruta: &Path) -> Option<Arc<Conexion>> {
        let estado = bloquear(&self.estado);
        let vale = estado.lista && estado.abiertos.contains_key(ruta);
        vale.then(|| estado.conexion.clone()).flatten()
    }

    fn consultar<T: Send + 'static>(
        &self,
        metodo: &str,
        ruta: &Path,
        mut datos: Value,
        traducir: fn(Value) -> Option<T>,
    ) -> Respuesta<T> {
        let Some(conexion) = self.conexion_para(ruta) else {
            return Box::pin(std::future::ready(None));
        };
        datos["textDocument"] = json!({"uri": uri(ruta)});
        let respuesta = conexion.pedir(metodo, datos);
        Box::pin(async move { traducir(respuesta.await?) })
    }

    /// Cambios del disco que le interesan al servidor, con su clase: 1 creado, 2 cambiado, 3 borrado.
    fn cambios_de_disco(&self, rutas: &[PathBuf]) -> Vec<Value> {
        let mut estado = bloquear(&self.estado);
        let mut biblioteca = None;
        let mut cambios = vec![];
        for ruta in rutas {
            // El vigilante perdió la cuenta: pudo cambiar cualquier cosa, también el entorno.
            if *ruta == self.proyecto {
                biblioteca.get_or_insert_with(|| ruta.join(".venv/Lib/site-packages/codia.py"));
            }
            // Instalar un paquete son miles de avisos: uno basta para que lo revise todo.
            if ruta.components().any(|c| c.as_os_str() == "site-packages") {
                if es_codigo(ruta) {
                    biblioteca.get_or_insert_with(|| ruta.clone());
                }
                continue;
            }
            let existe = ruta.exists();
            if !es_codigo(ruta) && !(ruta.is_dir() || !existe && ruta.extension().is_none()) {
                continue;
            }
            let clase = match (existe, estado.conocidos.contains(ruta)) {
                (false, _) => {
                    estado.conocidos.remove(ruta);
                    3
                }
                (true, true) => 2,
                (true, false) => {
                    estado.conocidos.insert(ruta.clone());
                    1
                }
            };
            cambios.push(json!({"uri": uri(ruta), "type": clase}));
        }
        cambios.extend(biblioteca.map(|r| json!({"uri": uri(&r), "type": 1})));
        cambios
    }
}

fn es_codigo(ruta: &Path) -> bool {
    let nombre = ruta.file_name().unwrap_or_default();
    ruta.extension().is_some_and(|e| e == "py" || e == "pyi" || e == "pth")
        || nombre == "pyproject.toml"
        || nombre == "pyrightconfig.json"
}

fn en(posicion: Posicion) -> Value {
    json!({"position": traduccion::posicion(posicion)})
}

impl SesionPython for Sesion {
    fn abrir(&self, ruta: &Path, texto: String) {
        let mut estado = bloquear(&self.interior.estado);
        if !estado.lista {
            return;
        }
        let Some(conexion) = estado.conexion.clone() else { return };
        if estado.abiertos.insert(ruta.to_owned(), Abierto::default()).is_some() {
            // El servidor no admite abrir dos veces lo mismo.
            conexion
                .notificar("textDocument/didClose", json!({"textDocument": {"uri": uri(ruta)}}));
        }
        estado.conocidos.insert(ruta.to_owned());
        conexion.notificar(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": uri(ruta), "languageId": "python", "version": 0, "text": texto,
            }}),
        );
    }

    fn cambiar(&self, ruta: &Path, cambios: Vec<CambioTexto>) {
        let mut estado = bloquear(&self.interior.estado);
        let Some(conexion) = estado.conexion.clone() else { return };
        let Some(abierto) = estado.abiertos.get_mut(ruta) else { return };
        abierto.version += 1;
        let cambios: Vec<Value> = cambios
            .into_iter()
            .map(|c| json!({"range": traduccion::tramo(c.tramo), "text": c.nuevo}))
            .collect();
        conexion.notificar(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri(ruta), "version": abierto.version},
                "contentChanges": cambios,
            }),
        );
    }

    fn cerrar(&self, ruta: &Path) {
        let mut estado = bloquear(&self.interior.estado);
        if estado.abiertos.remove(ruta).is_some()
            && let Some(conexion) = &estado.conexion
        {
            conexion
                .notificar("textDocument/didClose", json!({"textDocument": {"uri": uri(ruta)}}));
        }
    }

    fn disco_cambiado(&self, rutas: &[PathBuf]) {
        let interior = &self.interior;
        let conexion = {
            let estado = bloquear(&interior.estado);
            if !estado.lista {
                return;
            }
            estado.conexion.clone()
        };
        let Some(conexion) = conexion else { return };
        // El entorno se creó, se borró o cambió de versión de Python.
        let entorno = |r: &PathBuf| {
            let nombre = r.file_name().unwrap_or(OsStr::new(""));
            nombre == "pyvenv.cfg" || nombre == ".venv"
        };
        if rutas.iter().any(entorno) {
            let interprete = interior.buscar_interprete();
            bloquear(&interior.estado).interprete = interprete;
            conexion.notificar("workspace/didChangeConfiguration", json!({"settings": null}));
        }
        let cambios = interior.cambios_de_disco(rutas);
        if !cambios.is_empty() {
            conexion.notificar("workspace/didChangeWatchedFiles", json!({"changes": cambios}));
        }
    }

    fn completar(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Propuesta>> {
        let metodo = "textDocument/completion";
        self.interior.consultar(metodo, ruta, en(posicion), traduccion::propuestas)
    }

    fn describir(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Descripcion> {
        let metodo = "textDocument/hover";
        self.interior.consultar(metodo, ruta, en(posicion), traduccion::descripcion)
    }

    fn firma(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Firma> {
        let metodo = "textDocument/signatureHelp";
        self.interior.consultar(metodo, ruta, en(posicion), traduccion::firma)
    }

    fn definiciones(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Lugar>> {
        let metodo = "textDocument/definition";
        self.interior.consultar(metodo, ruta, en(posicion), traduccion::lugares)
    }

    fn referencias(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Lugar>> {
        let mut datos = en(posicion);
        datos["context"] = json!({"includeDeclaration": true});
        self.interior.consultar("textDocument/references", ruta, datos, traduccion::lugares)
    }

    fn renombrar(
        &self,
        ruta: &Path,
        posicion: Posicion,
        nuevo: &str,
    ) -> Respuesta<Vec<CambiosArchivo>> {
        let mut datos = en(posicion);
        datos["newName"] = nuevo.into();
        self.interior.consultar("textDocument/rename", ruta, datos, traduccion::cambios)
    }

    fn correcciones(&self, ruta: &Path, tramo: Tramo) -> Respuesta<Vec<Correccion>> {
        let diagnosticos = bloquear(&self.interior.estado)
            .abiertos
            .get(ruta)
            .map(|a| traduccion::que_tocan(&a.diagnosticos, tramo))
            .unwrap_or_default();
        if diagnosticos.is_empty() {
            return Box::pin(std::future::ready(Some(vec![])));
        }
        let datos = json!({
            "range": traduccion::tramo(tramo),
            "context": {"diagnostics": diagnosticos, "only": ["quickfix"]},
        });
        let metodo = "textDocument/codeAction";
        self.interior.consultar(metodo, ruta, datos, traduccion::correcciones)
    }
}

#[cfg(test)]
pub(crate) mod pruebas;
