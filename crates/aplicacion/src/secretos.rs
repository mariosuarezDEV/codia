//! Secretos guardados en un administrador de contraseñas. Codia solo maneja sus nombres.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::{Cancelacion, Lanzamiento};

/// Una bóveda o un elemento, con el identificador que hay que usar para pedirlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NombreSecreto {
    pub id: String,
    pub nombre: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampoSecreto {
    pub nombre: String,
    /// `op://bóveda/elemento/campo`: dice dónde está, no cuál es.
    pub referencia: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloSecretos {
    #[error("1Password no está instalado")]
    Ausente,
    #[error("operación cancelada")]
    Cancelado,
    /// Lo que respondió el programa al no poder hacer lo pedido.
    #[error("{0}")]
    Error(String),
}

pub trait GestorSecretos: Send + Sync {
    fn programa(&self) -> Option<PathBuf>;

    fn bovedas(&self, cancelacion: &Cancelacion) -> Result<Vec<NombreSecreto>, FalloSecretos>;

    fn elementos(
        &self,
        boveda: &str,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<NombreSecreto>, FalloSecretos>;

    fn campos(
        &self,
        boveda: &str,
        elemento: &str,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<CampoSecreto>, FalloSecretos>;

    /// Hace que el programa reciba los secretos al iniciarse, sin que Codia los vea.
    fn envolver(&self, programa: &Path, lanzamiento: Lanzamiento, archivo: &str) -> Lanzamiento;
}
