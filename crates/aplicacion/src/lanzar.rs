//! Prepara programas para ejecutarlos con el Python de un proyecto.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{Ejecucion, Objetivo};
use thiserror::Error;

use crate::{Cancelacion, EstadoUv, GestorUv, Lanzamiento, LectorEntorno, ModoEjecucion};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloPrograma {
    #[error("operación cancelada")]
    Cancelado,
    /// Lo que escribió antes de fallar.
    #[error("{0}")]
    Error(String),
}

/// Ejecuta programas sin terminal, para leer lo que responden.
pub trait Ejecutor: Send + Sync {
    /// Espera a que termine y devuelve su salida. Al cancelar cierra también sus descendientes.
    fn ejecutar(
        &self,
        lanzamiento: &Lanzamiento,
        cancelacion: &Cancelacion,
    ) -> Result<String, FalloPrograma>;
}

/// `python` con sus argumentos, en el entorno del proyecto.
pub fn ejecucion_de_python(argumentos: Vec<String>) -> Ejecucion {
    Ejecucion {
        objetivo: Objetivo::Programa("python".into()),
        argumentos,
        variables: vec![],
        archivo_variables: None,
    }
}

pub struct Lanzador {
    uv: Arc<dyn GestorUv>,
    entorno: Arc<dyn LectorEntorno>,
}

impl Lanzador {
    pub fn nuevo(uv: Arc<dyn GestorUv>, entorno: Arc<dyn LectorEntorno>) -> Self {
        Self { uv, entorno }
    }

    /// `None` si no hay uv.
    pub fn uv(&self) -> Option<PathBuf> {
        match self.uv.detectar() {
            EstadoUv::Disponible { ruta, .. } => Some(ruta),
            _ => None,
        }
    }

    /// `None` si no hay uv.
    pub fn preparar(&self, proyecto: &Path, ejecucion: &Ejecucion) -> Option<Lanzamiento> {
        let modo = self.entorno.leer(proyecto).modo();
        Some(self.con_modo(&self.uv()?, proyecto, &modo, ejecucion))
    }

    pub(crate) fn modo(&self, proyecto: &Path) -> ModoEjecucion {
        self.entorno.leer(proyecto).modo()
    }

    pub(crate) fn con_modo(
        &self,
        uv: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Lanzamiento {
        self.uv.preparar_ejecucion(uv, proyecto, modo, ejecucion)
    }
}
