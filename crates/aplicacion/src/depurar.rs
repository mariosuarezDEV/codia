//! Depurar un programa del proyecto.

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{
    Ejecucion, NoEsPython, Objetivo, ParadaEnExcepciones, Punto, Puntos, argumentos_de_python,
};
use thiserror::Error;

use crate::{
    Cancelacion, Ejecutor, FalloDisco, FalloLanzar, FalloPrograma, FalloUv, GestorUv, Lanzador,
    Lanzamiento, ModoEjecucion, OrdenUv, Respuesta, ejecucion_de_python,
};

const PAQUETE: &str = "debugpy";
/// Dice qué Python es. La etiqueta distingue los que no pueden compartir el depurador.
const PRESENTARSE: &str = "import sys, sysconfig, struct
libre = 't' if sysconfig.get_config_var('Py_GIL_DISABLED') else ''
print(f\"{sys.implementation.cache_tag}{libre}-{struct.calcsize('P') * 8}\")
print(sys.executable)";

/// El Python con el que se va a depurar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonDepurable {
    pub etiqueta: String,
    pub ruta: PathBuf,
}

/// Un proceso que se depura. Un servidor que se recarga solo tiene varios.
pub type Proceso = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoParada {
    Punto,
    Paso,
    Pausa,
    Excepcion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parada {
    pub proceso: Proceso,
    pub hilo: i64,
    pub motivo: MotivoParada,
    /// Qué excepción fue.
    pub detalle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvisoDepuracion {
    /// El programa ya está en marcha.
    EnMarcha,
    /// En qué líneas quedaron los puntos de un archivo. `false` si ahí no se puede parar.
    Puntos {
        ruta: PathBuf,
        confirmados: Vec<(u32, bool)>,
    },
    Parado(Parada),
    Sigue(Proceso),
    /// Un proceso terminó, pero quedan otros.
    ProcesoTerminado(Proceso),
    Terminado,
    /// El programa se cerró, o nunca llegó a escuchar.
    SinConexion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hilo {
    pub id: i64,
    pub nombre: String,
}

/// Una llamada de la pila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marco {
    pub id: i64,
    pub nombre: String,
    pub ruta: Option<PathBuf>,
    /// Empieza en 1.
    pub linea: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub nombre: String,
    pub valor: String,
    pub tipo: Option<String>,
    /// Con qué pedir lo que contiene. 0 si no contiene nada.
    pub referencia: i64,
}

/// Un grupo de variables que se ven desde una llamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ambito {
    pub locales: bool,
    pub referencia: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avance {
    Continuar,
    /// Ejecuta la línea sin entrar en lo que llama.
    Siguiente,
    Entrar,
    Salir,
}

/// Un programa que se está depurando. Ninguna función espera. Al soltarlo se desconecta.
pub trait SesionDepuracion: Send + Sync {
    /// Cambia los puntos de un archivo en todos los procesos.
    fn poner_puntos(&self, ruta: &Path, puntos: &[Punto]);

    fn parar_en_excepciones(&self, cuando: ParadaEnExcepciones);

    fn hilos(&self, proceso: Proceso) -> Respuesta<Vec<Hilo>>;

    fn pila(&self, proceso: Proceso, hilo: i64) -> Respuesta<Vec<Marco>>;

    fn ambitos(&self, proceso: Proceso, marco: i64) -> Respuesta<Vec<Ambito>>;

    fn variables(&self, proceso: Proceso, referencia: i64) -> Respuesta<Vec<Variable>>;

    /// Calcula una expresión, o explica por qué no se puede.
    fn evaluar(
        &self,
        proceso: Proceso,
        marco: i64,
        expresion: &str,
    ) -> Respuesta<Result<Variable, String>>;

    fn cambiar(
        &self,
        proceso: Proceso,
        contenedor: i64,
        nombre: &str,
        valor: &str,
    ) -> Respuesta<Result<Variable, String>>;

    fn avanzar(&self, proceso: Proceso, hilo: i64, como: Avance);

    /// Para todos los procesos donde estén.
    fn pausar(&self);
}

/// Cómo empieza una sesión.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpcionesDepuracion {
    pub puntos: Puntos,
    pub excepciones: ParadaEnExcepciones,
    /// Entra también en el código de las bibliotecas.
    pub bibliotecas: bool,
    /// pytest y unittest capturan los fallos: hay que pararse antes de que lo hagan.
    pub es_prueba: bool,
}

pub type AvisarDepuracion = Arc<dyn Fn(AvisoDepuracion) + Send + Sync>;

pub trait Depuradores: Send + Sync {
    /// Guion que abre programas instalados sin salir de Python.
    fn ayudante(&self) -> Result<PathBuf, FalloDisco>;

    /// Dónde está el depurador para un Python, si se instaló.
    fn instalado(&self, etiqueta: &str) -> Option<PathBuf>;

    /// Carpeta vacía donde instalarlo. No se usa hasta que se confirma.
    fn preparar_carpeta(&self, etiqueta: &str) -> Result<PathBuf, FalloDisco>;

    fn confirmar(&self, etiqueta: &str) -> Result<(), FalloDisco>;

    fn puerto_libre(&self) -> io::Result<u16>;

    /// Se conecta en cuanto el programa escuche. Vuelve enseguida.
    fn conectar(
        &self,
        puerto: u16,
        opciones: OpcionesDepuracion,
        avisar: AvisarDepuracion,
    ) -> Arc<dyn SesionDepuracion>;
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloDepurar {
    #[error("uv no está instalado")]
    SinUv,
    #[error("1Password no está instalado")]
    SinOnePassword,
    #[error("no es un programa de Python")]
    NoEsPython,
    /// Todavía no se instaló para este Python.
    #[error("falta el depurador")]
    Falta(PythonDepurable),
    #[error("operación cancelada")]
    Cancelado,
    #[error(transparent)]
    Uv(FalloUv),
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    /// Python no arrancó, o no quedan puertos.
    #[error("{0}")]
    Otro(String),
}

impl From<NoEsPython> for FalloDepurar {
    fn from(NoEsPython: NoEsPython) -> Self {
        Self::NoEsPython
    }
}

impl From<FalloUv> for FalloDepurar {
    fn from(fallo: FalloUv) -> Self {
        match fallo {
            FalloUv::Cancelado => Self::Cancelado,
            otro => Self::Uv(otro),
        }
    }
}

impl From<FalloLanzar> for FalloDepurar {
    fn from(fallo: FalloLanzar) -> Self {
        match fallo {
            FalloLanzar::SinUv => Self::SinUv,
            FalloLanzar::SinOnePassword => Self::SinOnePassword,
        }
    }
}

impl From<FalloPrograma> for FalloDepurar {
    fn from(fallo: FalloPrograma) -> Self {
        match fallo {
            FalloPrograma::Cancelado => Self::Cancelado,
            FalloPrograma::Error(salida) => Self::Otro(salida),
        }
    }
}

pub struct Depurar {
    lanzador: Arc<Lanzador>,
    uv: Arc<dyn GestorUv>,
    ejecutor: Arc<dyn Ejecutor>,
    depuradores: Arc<dyn Depuradores>,
}

impl Depurar {
    pub fn nuevo(
        lanzador: Arc<Lanzador>,
        uv: Arc<dyn GestorUv>,
        ejecutor: Arc<dyn Ejecutor>,
        depuradores: Arc<dyn Depuradores>,
    ) -> Self {
        Self { lanzador, uv, ejecutor, depuradores }
    }

    /// Prepara un programa para que espere al depurador en el puerto devuelto.
    pub fn preparar(
        &self,
        proyecto: &Path,
        ejecucion: &Ejecucion,
        cancelacion: &Cancelacion,
    ) -> Result<(Lanzamiento, u16), FalloDepurar> {
        let ayudante = self.depuradores.ayudante()?;
        let (opciones, programa) = argumentos_de_python(ejecucion, &ayudante.to_string_lossy())?;
        let uv = self.lanzador.uv().ok_or(FalloDepurar::SinUv)?;
        let modo = self.modo(&uv, proyecto, ejecucion, cancelacion)?;
        let python = self.presentar(&uv, proyecto, &modo, cancelacion)?;
        let depurador =
            self.depuradores.instalado(&python.etiqueta).ok_or(FalloDepurar::Falta(python))?;
        let puerto =
            self.depuradores.puerto_libre().map_err(|e| FalloDepurar::Otro(e.to_string()))?;
        let mut argumentos = opciones;
        // Los módulos congelados no se pueden depurar. Quien no los tiene ignora la opción.
        argumentos.extend(["-X".into(), "frozen_modules=off".into()]);
        argumentos.push(depurador.to_string_lossy().into_owned());
        argumentos.extend(["--listen".into(), format!("127.0.0.1:{puerto}")]);
        argumentos.push("--wait-for-client".into());
        argumentos.extend(programa);
        let mut variables = ejecucion.variables.clone();
        // Evita un aviso sobre los módulos congelados en cada proceso.
        variables.push(("PYDEVD_DISABLE_FILE_VALIDATION".into(), "1".into()));
        let archivo_variables = ejecucion.archivo_variables.clone();
        let depurada =
            Ejecucion { variables, archivo_variables, ..ejecucion_de_python(argumentos) };
        Ok((self.lanzador.definitivo(&uv, proyecto, &modo, &depurada)?, puerto))
    }

    /// Un guion con sus dependencias escritas dentro tiene su propio entorno.
    fn modo(
        &self,
        uv: &Path,
        proyecto: &Path,
        ejecucion: &Ejecucion,
        cancelacion: &Cancelacion,
    ) -> Result<ModoEjecucion, FalloDepurar> {
        if let Objetivo::Archivo(ruta) = &ejecucion.objetivo
            && let Some(entorno) =
                self.uv.entorno_de_guion(uv, proyecto, &proyecto.join(ruta), cancelacion)?
        {
            return Ok(ModoEjecucion::Suelto { entorno: Some(entorno) });
        }
        Ok(self.lanzador.modo(proyecto))
    }

    fn presentar(
        &self,
        uv: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        cancelacion: &Cancelacion,
    ) -> Result<PythonDepurable, FalloDepurar> {
        let consulta = ejecucion_de_python(vec!["-c".into(), PRESENTARSE.into()]);
        let lanzamiento = self.lanzador.con_modo(uv, proyecto, modo, &consulta);
        let salida = self.ejecutor.ejecutar(&lanzamiento, cancelacion)?;
        // Un entorno puede escribir algo al iniciarse: la respuesta son las últimas líneas.
        let mut lineas = salida.lines().rev().map(str::trim).filter(|l| !l.is_empty());
        match (lineas.next(), lineas.next()) {
            (Some(ruta), Some(etiqueta)) if es_etiqueta(etiqueta) => {
                Ok(PythonDepurable { etiqueta: etiqueta.into(), ruta: ruta.into() })
            }
            _ => Err(FalloDepurar::Otro(salida)),
        }
    }

    /// Instala el depurador fuera del proyecto, que no cambia.
    pub fn instalar(
        &self,
        python: &PythonDepurable,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloDepurar> {
        let uv = self.lanzador.uv().ok_or(FalloDepurar::SinUv)?;
        let carpeta = self.depuradores.preparar_carpeta(&python.etiqueta)?;
        let orden = OrdenUv::InstalarAparte {
            python: python.ruta.clone(),
            carpeta,
            paquete: PAQUETE.into(),
        };
        self.uv.ejecutar(&uv, &orden, avisar, cancelacion)?;
        Ok(self.depuradores.confirmar(&python.etiqueta)?)
    }
}

/// Va a ser el nombre de una carpeta.
fn es_etiqueta(texto: &str) -> bool {
    !texto.is_empty() && texto.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod pruebas {
    use std::sync::Mutex;

    use super::*;
    use crate::simulados::{EntornoSimulado, UvSimulado};

    struct Responde(&'static str);

    impl Ejecutor for Responde {
        fn ejecutar(&self, _: &Lanzamiento, _: &Cancelacion) -> Result<String, FalloPrograma> {
            Ok(self.0.into())
        }
    }

    #[derive(Default)]
    struct Guardados(Mutex<Vec<String>>);

    impl Depuradores for Guardados {
        fn ayudante(&self) -> Result<PathBuf, FalloDisco> {
            Ok("ayuda.py".into())
        }

        fn instalado(&self, etiqueta: &str) -> Option<PathBuf> {
            let hay = self.0.lock().unwrap().iter().any(|e| e == etiqueta);
            hay.then(|| "dbg".into())
        }

        fn preparar_carpeta(&self, etiqueta: &str) -> Result<PathBuf, FalloDisco> {
            Ok(format!("{etiqueta}.nueva").into())
        }

        fn confirmar(&self, etiqueta: &str) -> Result<(), FalloDisco> {
            self.0.lock().unwrap().push(etiqueta.into());
            Ok(())
        }

        fn puerto_libre(&self) -> io::Result<u16> {
            Ok(5678)
        }

        fn conectar(
            &self,
            _: u16,
            _: OpcionesDepuracion,
            _: AvisarDepuracion,
        ) -> Arc<dyn SesionDepuracion> {
            unreachable!("este caso de uso no se conecta")
        }
    }

    fn depurar(uv: UvSimulado, salida: &'static str) -> Depurar {
        let uv = Arc::new(uv);
        let lanzador = Lanzador::nuevo(uv.clone(), Arc::new(EntornoSimulado::default()));
        Depurar::nuevo(
            Arc::new(lanzador),
            uv,
            Arc::new(Responde(salida)),
            Arc::new(Guardados::default()),
        )
    }

    fn ejecucion(objetivo: Objetivo) -> Ejecucion {
        Ejecucion {
            objetivo,
            argumentos: vec!["1".into()],
            variables: vec![("A".into(), "b".into())],
            archivo_variables: Some(".env".into()),
        }
    }

    const SALIDA: &str = "aviso del entorno\ncpython-315-64\nC:/py/python.exe\n";

    #[test]
    fn se_instala_una_vez_y_luego_prepara_el_programa() {
        let depurar = depurar(UvSimulado::instalado(), SALIDA);
        let (proyecto, nunca) = (Path::new("C:/p"), Cancelacion::default());
        let programa = ejecucion(Objetivo::Archivo("a.py".into()));
        let Err(FalloDepurar::Falta(python)) = depurar.preparar(proyecto, &programa, &nunca) else {
            panic!("todavía no está instalado")
        };
        assert_eq!(python.etiqueta, "cpython-315-64");
        depurar.instalar(&python, &|_| (), &nunca).unwrap();
        let (lanzamiento, puerto) = depurar.preparar(proyecto, &programa, &nunca).unwrap();
        assert_eq!(puerto, 5678);
        let argumentos: Vec<_> =
            lanzamiento.argumentos.iter().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            argumentos.join(" "),
            "python -X frozen_modules=off dbg --listen 127.0.0.1:5678 --wait-for-client a.py 1"
        );
        assert_eq!(lanzamiento.variables[0], ("A".into(), "b".into()));
    }

    #[test]
    fn explica_por_que_no_se_puede() {
        let (proyecto, nunca) = (Path::new("C:/p"), Cancelacion::default());
        let con = |uv, salida, objetivo| {
            depurar(uv, salida).preparar(proyecto, &ejecucion(objetivo), &nunca).unwrap_err()
        };
        let python = || Objetivo::Archivo("a.py".into());
        assert_eq!(con(UvSimulado::default(), SALIDA, python()), FalloDepurar::SinUv);
        let otro = Objetivo::Archivo("a.ps1".into());
        assert_eq!(con(UvSimulado::instalado(), SALIDA, otro), FalloDepurar::NoEsPython);
        // La etiqueta será una carpeta: no vale cualquier cosa.
        for raro in ["", "../x\nC:/py", "solo una"] {
            assert!(matches!(con(UvSimulado::instalado(), raro, python()), FalloDepurar::Otro(_)));
        }
    }
}
