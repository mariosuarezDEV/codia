//! Qué Python y qué dependencias usa un proyecto, y quién las administra.

use std::path::{Path, PathBuf};

use codia_dominio::{Configuracion, Dependencia};

use crate::FalloDisco;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Administrador {
    /// Tiene `uv.lock` o ajustes de uv: Codia puede usar uv en él.
    Uv,
    /// Se puede pasar a uv si el usuario quiere.
    #[default]
    Ninguno,
    /// Su `pyproject.toml` es de otra herramienta y uv no lo entendería.
    Otro,
}

/// Se obtiene leyendo archivos: no ejecuta nada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntornoProyecto {
    pub administrador: Administrador,
    /// Carpeta con el `uv.lock` y el entorno. En un espacio de trabajo está más arriba.
    pub raiz: PathBuf,
    pub tiene_pyproject: bool,
    pub tiene_requirements: bool,
    /// Carpeta del entorno virtual.
    pub entorno: Option<PathBuf>,
    /// Versión del Python de ese entorno.
    pub version: Option<String>,
    /// Contenido de `.python-version`.
    pub fijada: Option<String>,
    /// Versiones que admite, como `>=3.12`.
    pub admite: Option<String>,
    pub dependencias: Vec<Dependencia>,
    /// Por qué no se pudo entender `pyproject.toml`.
    pub ilegible: Option<String>,
}

impl EntornoProyecto {
    pub fn usa_uv(&self) -> bool {
        self.administrador == Administrador::Uv
    }

    pub fn modo(&self) -> ModoEjecucion {
        if self.usa_uv() {
            ModoEjecucion::Proyecto
        } else {
            ModoEjecucion::Suelto { entorno: self.entorno.clone() }
        }
    }
}

/// Cómo se ejecuta el código de un proyecto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModoEjecucion {
    /// uv prepara el entorno del proyecto antes de ejecutar.
    Proyecto,
    /// Se usa el entorno que ya hay, tal como está. No crea ni cambia nada.
    Suelto { entorno: Option<PathBuf> },
}

pub trait LectorEntorno: Send + Sync {
    fn leer(&self, proyecto: &Path) -> EntornoProyecto;
}

/// Configuraciones de ejecución de un proyecto y cuál está elegida.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Configuraciones {
    pub lista: Vec<Configuracion>,
    /// `None` es el archivo abierto.
    pub elegida: Option<usize>,
}

impl Configuraciones {
    pub fn actual(&self) -> Option<&Configuracion> {
        self.lista.get(self.elegida?)
    }
}

pub trait AlmacenConfiguraciones: Send + Sync {
    fn configuraciones(&self, proyecto: &Path) -> Configuraciones;

    fn guardar_configuraciones(
        &self,
        proyecto: &Path,
        valores: &Configuraciones,
    ) -> Result<(), FalloDisco>;
}
