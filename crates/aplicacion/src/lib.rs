//! Casos de uso de Codia. Define qué necesita del exterior; `infraestructura` lo resuelve.

mod adoptar_uv;
mod cambiar_python;
mod cancelacion;
mod contratos;
mod crear_proyecto;
mod depurar;
mod django;
mod documentos;
mod edicion_conjunta;
mod entorno;
mod gestion_archivos;
mod git;
mod lanzar;
mod lineas_halladas;
mod probar;
mod proyectos_recientes;
mod python;
mod reintentos;
mod secretos;
#[cfg(test)]
mod simulados;
mod terminal;

pub use adoptar_uv::AdoptarUv;
pub use cambiar_python::{CambiarPython, FalloPython};
pub use cancelacion::Cancelacion;
pub use contratos::*;
pub use crear_proyecto::{
    CrearProyecto, Etapa, FalloCreacion, MotivoFallo, Progreso, SolicitudProyecto,
};
pub use depurar::*;
pub use django::*;
pub use documentos::{
    CambioExterno, Documento, Documentos, FalloAbrir, FalloGuardar, Leido, huella,
};
pub use edicion_conjunta::{Edicion, EnEdicion, FalloEdicion};
pub use entorno::*;
pub use gestion_archivos::{FalloGestion, GestionArchivos};
pub use git::*;
pub use lanzar::*;
pub use lineas_halladas::{linea_en, lineas_halladas};
pub use probar::*;
pub use proyectos_recientes::{ProyectoReciente, ProyectosRecientes};
pub use python::*;
pub use reintentos::Reintentos;
pub use secretos::*;
pub use terminal::*;
