use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use codia_dominio::{
    Ejecucion, GrupoDependencias, MarcoPruebas, ParadaEnExcepciones, Patron, Puntos, Recientes,
    VersionPython,
};
use thiserror::Error;

use crate::{Cancelacion, Lanzamiento, ModoEjecucion};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstadoUv {
    Disponible {
        ruta: PathBuf,
        version: String,
    },
    Ausente,
    /// Se encontró, pero no se pudo ejecutar.
    NoFunciona {
        ruta: PathBuf,
        detalle: String,
    },
}

/// Lo que Codia le pide a uv. El adaptador lo traduce a argumentos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrdenUv {
    InstalarPython {
        clave: String,
    },
    Iniciar {
        carpeta: PathBuf,
        paquete: String,
        python: String,
        opciones: Vec<String>,
    },
    FijarPython {
        carpeta: PathBuf,
        python: String,
    },
    Agregar {
        carpeta: PathBuf,
        dependencias: Vec<String>,
        grupo: GrupoDependencias,
    },
    /// `django-admin startproject`, con el Django que ya está instalado en el proyecto.
    IniciarDjango {
        carpeta: PathBuf,
        nombre: String,
    },
    /// Agrega lo que diga un `requirements.txt`.
    AgregarDesde {
        carpeta: PathBuf,
        archivo: PathBuf,
    },
    Quitar {
        carpeta: PathBuf,
        paquete: String,
        grupo: GrupoDependencias,
    },
    /// Calcula las versiones exactas y las anota en `uv.lock`, sin tocar el entorno.
    Bloquear {
        carpeta: PathBuf,
        actualizar: Option<Actualizar>,
    },
    /// Instala lo que falta. No quita lo que el usuario haya instalado aparte.
    Sincronizar {
        carpeta: PathBuf,
    },
    CrearEntorno {
        carpeta: PathBuf,
        python: Option<String>,
    },
    /// Instala un `requirements.txt` en un entorno que no administra uv.
    InstalarRequisitos {
        carpeta: PathBuf,
        entorno: PathBuf,
        archivo: PathBuf,
    },
    /// Instala un paquete en una carpeta suelta, para un Python concreto. No toca su entorno.
    InstalarAparte {
        python: PathBuf,
        carpeta: PathBuf,
        paquete: String,
    },
    /// Instala un programa para el usuario, fuera de cualquier proyecto.
    InstalarHerramienta {
        nombre: String,
    },
}

/// Qué versiones se renuevan dentro de lo que admite el proyecto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actualizar {
    Todo,
    Paquete(String),
}

/// Paquete instalado que tiene una versión más reciente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionNueva {
    pub paquete: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausaUv {
    SinConexion,
    SinPermisos,
    SinEspacio,
    Desconocida,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloUv {
    #[error("operación cancelada")]
    Cancelado,
    #[error("uv falló ({causa:?}): {salida}")]
    Error { causa: CausaUv, salida: String },
}

pub trait GestorUv: Send + Sync {
    fn detectar(&self) -> EstadoUv;

    /// Prueba el ejecutable elegido por el usuario y lo recuerda solo si es uv y funciona.
    fn elegir(&self, ruta: PathBuf) -> EstadoUv;

    fn versiones_python(&self, uv: &Path) -> Result<Vec<VersionPython>, FalloUv>;

    /// Pregunta en internet qué paquetes de un entorno se pueden actualizar.
    fn versiones_nuevas(
        &self,
        uv: &Path,
        entorno: &Path,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<VersionNueva>, FalloUv>;

    /// Prepara el entorno de un guion que lleva sus dependencias escritas dentro y devuelve su
    /// Python. `None` si no las lleva.
    fn entorno_de_guion(
        &self,
        uv: &Path,
        proyecto: &Path,
        guion: &Path,
        cancelacion: &Cancelacion,
    ) -> Result<Option<PathBuf>, FalloUv>;

    /// Convierte una configuración en el programa que hay que abrir.
    fn preparar_ejecucion(
        &self,
        uv: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Lanzamiento;

    /// Ejecuta la orden y espera. `avisar` recibe cada línea que escribe uv.
    fn ejecutar(
        &self,
        uv: &Path,
        orden: &OrdenUv,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloUv>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoCarpeta {
    NoExiste,
    Vacia,
    ConProyecto,
    ConArchivos,
    NoEsCarpeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausaDisco {
    SinPermiso,
    YaExiste,
    NoExiste,
    MuyGrande,
    /// El usuario rechazó la operación en un diálogo de Windows.
    Rechazada,
    Otra,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{ruta}: {detalle}")]
pub struct FalloDisco {
    pub ruta: PathBuf,
    pub detalle: String,
    pub causa: CausaDisco,
}

pub trait SistemaArchivos: Send + Sync {
    fn estado(&self, carpeta: &Path) -> Result<EstadoCarpeta, FalloDisco>;

    fn crear_carpeta(&self, carpeta: &Path) -> Result<(), FalloDisco>;

    /// `None` si no existe.
    fn leer(&self, ruta: &Path) -> Result<Option<String>, FalloDisco>;

    /// Falla si el destino existe o si algún programa usa lo que se mueve.
    fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco>;

    /// No es un fallo que no exista.
    fn borrar_archivo(&self, ruta: &Path) -> Result<(), FalloDisco>;

    /// Escribe un archivo y crea las carpetas intermedias.
    fn escribir(&self, ruta: &Path, contenido: &str) -> Result<(), FalloDisco>;

    /// Borra lo que hay dentro de la carpeta y, si se pide, también la carpeta.
    fn vaciar(&self, carpeta: &Path, borrar_carpeta: bool) -> Result<(), FalloDisco>;
}

/// Datos de un proyecto que se pueden leer sin ejecutar nada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumenProyecto {
    pub tiene_pyproject: bool,
    pub tiene_entorno: bool,
    /// Contenido de `.python-version`.
    pub python: Option<String>,
}

pub trait LectorProyectos: Send + Sync {
    fn resumir(&self, carpeta: &Path) -> ResumenProyecto;
}

pub trait AlmacenRecientes: Send + Sync {
    fn cargar(&self) -> Recientes;

    fn guardar(&self, recientes: &Recientes) -> Result<(), FalloDisco>;
}

/// Un archivo o carpeta del árbol del proyecto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elemento {
    pub ruta: PathBuf,
    pub es_carpeta: bool,
}

/// Operaciones sobre los archivos del usuario. Ninguna sobrescribe algo sin que se pida.
pub trait ArchivosProyecto: Send + Sync {
    /// Contenido de una carpeta: primero las carpetas y después los archivos, por nombre.
    fn listar(&self, carpeta: &Path) -> Result<Vec<Elemento>, FalloDisco>;

    /// Falla si pesa más de `maximo` bytes.
    fn leer(&self, ruta: &Path, maximo: u64) -> Result<Vec<u8>, FalloDisco>;

    /// Reemplaza el contenido de forma atómica y conserva los permisos del archivo.
    fn guardar(&self, ruta: &Path, contenido: &[u8]) -> Result<(), FalloDisco>;

    /// Crea un archivo vacío. Falla si ya existe algo con ese nombre.
    fn crear_archivo(&self, ruta: &Path) -> Result<(), FalloDisco>;

    /// Falla si ya existe algo con ese nombre.
    fn crear_carpeta_nueva(&self, ruta: &Path) -> Result<(), FalloDisco>;

    /// Falla si el destino existe.
    fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco>;

    fn enviar_a_papelera(&self, ruta: &Path) -> Result<(), FalloDisco>;
}

/// Avisa de los cambios hechos en una carpeta por cualquier programa.
pub trait Vigilante: Send + Sync {
    /// Vigila hasta que se descarta el valor devuelto. `avisar` recibe rutas ya agrupadas.
    fn vigilar(
        &self,
        carpeta: &Path,
        avisar: Box<dyn Fn(Vec<PathBuf>) + Send>,
    ) -> Result<Box<dyn Send>, FalloDisco>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineaHallada {
    /// Empieza en 0.
    pub numero: usize,
    /// Fragmento de la línea para mostrar.
    pub texto: String,
    /// Coincidencia dentro de `texto`.
    pub en_texto: Range<usize>,
    /// Coincidencia dentro del archivo, con las líneas separadas por `\n`.
    pub en_archivo: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoHallado {
    pub ruta: PathBuf,
    pub lineas: Vec<LineaHallada>,
}

/// Recorre el proyecto sin entrar en `.venv` ni en lo que indique `.gitignore`.
pub trait Buscador: Send + Sync {
    fn archivos(&self, raiz: &Path, cancelacion: &Cancelacion) -> Vec<PathBuf>;

    /// Entrega cada archivo con coincidencias a `hallar`, que devuelve `false` para parar.
    fn buscar(
        &self,
        raiz: &Path,
        patron: &Patron,
        cancelacion: &Cancelacion,
        hallar: &dyn Fn(ArchivoHallado) -> bool,
    );
}

/// Lo que se restaura al reabrir un proyecto.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sesion {
    pub paneles: Vec<PanelSesion>,
    pub panel_activo: usize,
    pub carpetas_abiertas: Vec<PathBuf>,
    pub lateral_oculto: bool,
    pub ancho_lateral: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelSesion {
    pub archivos: Vec<ArchivoSesion>,
    pub activo: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArchivoSesion {
    pub ruta: PathBuf,
    pub cursor: usize,
    pub desplazamiento: f32,
}

/// Copia de unos cambios sin guardar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Respaldo {
    pub ruta: PathBuf,
    pub texto: String,
    /// Huella del archivo sobre el que se hicieron los cambios.
    pub huella: u64,
}

pub trait AlmacenSesiones: Send + Sync {
    fn cargar(&self, proyecto: &Path) -> Sesion;

    fn guardar(&self, proyecto: &Path, sesion: &Sesion) -> Result<(), FalloDisco>;

    fn respaldos(&self, proyecto: &Path) -> Vec<Respaldo>;

    fn respaldar(&self, proyecto: &Path, respaldo: &Respaldo) -> Result<(), FalloDisco>;

    fn olvidar(&self, proyecto: &Path, ruta: &Path) -> Result<(), FalloDisco>;
}

/// Lo que se recuerda de un proyecto para probarlo y depurarlo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DatosDepuracion {
    pub puntos: Puntos,
    pub excepciones: ParadaEnExcepciones,
    /// Entra también en el código de las bibliotecas.
    pub bibliotecas: bool,
    /// Expresiones que se calculan en cada parada.
    pub inspecciones: Vec<String>,
    /// Con qué se ejecutan las pruebas, si el usuario lo eligió.
    pub marco: Option<MarcoPruebas>,
}

pub trait AlmacenDepuracion: Send + Sync {
    fn cargar_depuracion(&self, proyecto: &Path) -> DatosDepuracion;

    fn guardar_depuracion(
        &self,
        proyecto: &Path,
        datos: &DatosDepuracion,
    ) -> Result<(), FalloDisco>;
}

/// Proyectos cuyo código el usuario permitió ejecutar.
pub trait AlmacenConfianza: Send + Sync {
    fn es_de_confianza(&self, proyecto: &Path) -> bool;

    fn cambiar(&self, proyecto: &Path, confiar: bool) -> Result<(), FalloDisco>;
}
