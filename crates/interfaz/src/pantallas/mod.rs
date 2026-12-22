mod ajustes;
mod asistente;
mod inicio;
mod proyecto;

use std::path::PathBuf;

pub use ajustes::PantallaAjustes;
pub use asistente::Asistente;
pub use inicio::Inicio;
pub use proyecto::VistaProyecto;

/// Lo que una pantalla le pide a la ventana.
pub enum EventoPantalla {
    Abrir(PathBuf),
    /// Un proyecto recién creado por Codia: es de confianza.
    Creado(PathBuf),
    Inicio,
    Aviso(String),
}
