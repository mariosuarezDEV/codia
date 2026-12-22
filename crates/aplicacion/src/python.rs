//! Lo que Codia necesita de un analizador de Python y de un formateador.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

use codia_dominio::{CambioTexto, Posicion, Tramo};
use thiserror::Error;

/// Respuesta del analizador. Es `None` si no sabe contestar o dejó de funcionar.
/// Descartarla cancela la consulta.
pub type Respuesta<T> = Pin<Box<dyn Future<Output = Option<T>> + Send>>;

#[derive(Debug, Clone, PartialEq)]
pub enum AvisoPython {
    /// Funciona, pero no conoce ningún archivo: hay que abrirlos (otra vez, si se reinició).
    Listo,
    /// Se cerró sin que nadie lo pidiera y se está volviendo a iniciar.
    Reiniciando,
    /// Falló demasiadas veces seguidas.
    Detenido,
    /// No está instalado.
    Ausente,
    Problemas {
        ruta: PathBuf,
        problemas: Vec<Problema>,
    },
}

/// De más a menos grave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gravedad {
    Error,
    Aviso,
    Informacion,
    Pista,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problema {
    pub tramo: Tramo,
    pub gravedad: Gravedad,
    pub mensaje: String,
    /// Regla que lo detectó.
    pub codigo: Option<String>,
    /// Código que sobra.
    pub sin_uso: bool,
    pub obsoleto: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaseSimbolo {
    Funcion,
    Metodo,
    Clase,
    Modulo,
    Variable,
    Constante,
    Propiedad,
    PalabraClave,
    Otra,
}

/// Una forma de completar lo que se está escribiendo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Propuesta {
    pub texto: String,
    pub clase: ClaseSimbolo,
    /// Módulo del que se importará al elegirla.
    pub importa_de: Option<String>,
    pub documentacion: Option<String>,
    /// Sin él, se reemplaza la palabra del cursor.
    pub cambio: Option<CambioTexto>,
    /// Otros cambios que hacen falta, como agregar la importación.
    pub adicionales: Vec<CambioTexto>,
    pub obsoleta: bool,
}

/// Pone delante lo que empieza por lo escrito. El orden del analizador decide entre iguales.
pub fn ordenar_propuestas(propuestas: &mut [Propuesta], escrito: &str) {
    let minusculas = escrito.to_lowercase();
    propuestas.sort_by_cached_key(|p| {
        if p.texto.starts_with(escrito) {
            0
        } else if p.texto.to_lowercase().starts_with(&minusculas) {
            1
        } else {
            2
        }
    });
}

/// Documentación y tipo de un símbolo, en Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Descripcion {
    pub texto: String,
    pub tramo: Option<Tramo>,
}

/// Parámetros de la función que se está llamando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Firma {
    pub texto: String,
    /// Parámetro que toca escribir, en bytes de `texto`.
    pub parametro: Option<Range<usize>>,
    pub documentacion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lugar {
    pub ruta: PathBuf,
    pub tramo: Tramo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CambiosArchivo {
    pub ruta: PathBuf,
    pub cambios: Vec<CambioTexto>,
}

/// Arreglo propuesto para un problema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correccion {
    pub titulo: String,
    /// No arregla nada: agrega un comentario para que el analizador se calle.
    pub silencia: bool,
    pub archivos: Vec<CambiosArchivo>,
}

/// Analizador de un proyecto abierto. Ninguna función espera: se pueden llamar desde la interfaz,
/// salvo `disco_cambiado`. Al soltarlo se cierra.
pub trait SesionPython: Send + Sync {
    fn abrir(&self, ruta: &Path, texto: String);

    /// Cada cambio se refiere al texto que dejó el anterior.
    fn cambiar(&self, ruta: &Path, cambios: Vec<CambioTexto>);

    fn cerrar(&self, ruta: &Path);

    /// Algo cambió en el disco: código, paquetes instalados o el propio entorno.
    fn disco_cambiado(&self, rutas: &[PathBuf]);

    fn completar(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Propuesta>>;

    fn describir(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Descripcion>;

    fn firma(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Firma>;

    fn definiciones(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Lugar>>;

    fn referencias(&self, ruta: &Path, posicion: Posicion) -> Respuesta<Vec<Lugar>>;

    fn renombrar(
        &self,
        ruta: &Path,
        posicion: Posicion,
        nuevo: &str,
    ) -> Respuesta<Vec<CambiosArchivo>>;

    fn correcciones(&self, ruta: &Path, tramo: Tramo) -> Respuesta<Vec<Correccion>>;
}

pub trait AnalizadorPython: Send + Sync {
    /// Empieza a analizar un proyecto y vuelve enseguida. Ejecuta el Python del proyecto, así
    /// que solo se debe usar con proyectos de confianza.
    fn iniciar(
        &self,
        proyecto: &Path,
        avisar: Box<dyn Fn(AvisoPython) + Send + Sync>,
    ) -> Arc<dyn SesionPython>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arreglo {
    Formato,
    Importaciones,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloFormato {
    #[error("el formateador no está instalado")]
    Ausente,
    #[error("el código tiene errores de sintaxis: {0}")]
    Sintaxis(String),
    #[error("{0}")]
    Otro(String),
}

pub trait Formateador: Send + Sync {
    /// Devuelve el texto arreglado con la configuración del proyecto. No toca el disco.
    fn arreglar(
        &self,
        proyecto: &Path,
        ruta: &Path,
        texto: String,
        arreglos: &[Arreglo],
    ) -> Result<String, FalloFormato>;
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_empieza_igual_va_primero() {
        let propuesta = |texto: &str| Propuesta {
            texto: texto.into(),
            clase: ClaseSimbolo::Otra,
            importa_de: None,
            documentacion: None,
            cambio: None,
            adicionales: vec![],
            obsoleta: false,
        };
        let mut lista = ["mi_path", "path", "Path", "PathLike", "xPa"].map(propuesta);
        ordenar_propuestas(&mut lista, "Pa");
        let textos = lista.each_ref().map(|p| p.texto.as_str());
        assert_eq!(textos, ["Path", "PathLike", "path", "mi_path", "xPa"]);
    }
}
