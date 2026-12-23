//! Prepara programas para ejecutarlos con el Python de un proyecto.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{ContenidoVariable, Ejecucion, Objetivo, es_referencia, variables_de};
use thiserror::Error;

use crate::{
    Cancelacion, EstadoUv, GestorSecretos, GestorUv, Lanzamiento, LectorEntorno, ModoEjecucion,
    SistemaArchivos,
};

/// Donde la mayoría de los proyectos guarda sus variables.
const ARCHIVO_HABITUAL: &str = ".env";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloPrograma {
    #[error("operación cancelada")]
    Cancelado,
    /// Lo que escribió antes de fallar.
    #[error("{0}")]
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FalloLanzar {
    #[error("uv no está instalado")]
    SinUv,
    /// El proyecto guarda referencias a 1Password y no hay con qué leerlas.
    #[error("1Password no está instalado")]
    SinOnePassword,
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
    secretos: Option<Secretos>,
}

struct Secretos {
    gestor: Arc<dyn GestorSecretos>,
    archivos: Arc<dyn SistemaArchivos>,
}

impl Lanzador {
    pub fn nuevo(uv: Arc<dyn GestorUv>, entorno: Arc<dyn LectorEntorno>) -> Self {
        Self { uv, entorno, secretos: None }
    }

    /// Permite que los `.env` digan dónde están los secretos en lugar de guardarlos.
    pub fn con_secretos(
        self,
        gestor: Arc<dyn GestorSecretos>,
        archivos: Arc<dyn SistemaArchivos>,
    ) -> Self {
        Self { secretos: Some(Secretos { gestor, archivos }), ..self }
    }

    /// `None` si no hay uv.
    pub fn uv(&self) -> Option<PathBuf> {
        match self.uv.detectar() {
            EstadoUv::Disponible { ruta, .. } => Some(ruta),
            _ => None,
        }
    }

    pub fn preparar(
        &self,
        proyecto: &Path,
        ejecucion: &Ejecucion,
    ) -> Result<Lanzamiento, FalloLanzar> {
        let uv = self.uv().ok_or(FalloLanzar::SinUv)?;
        self.definitivo(&uv, proyecto, &self.modo(proyecto), ejecucion)
    }

    /// Prepara el programa del usuario, que recibe los secretos que pida su proyecto. Las
    /// consultas que Codia hace por su cuenta usan `con_modo` y no los piden.
    pub(crate) fn definitivo(
        &self,
        uv: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Result<Lanzamiento, FalloLanzar> {
        let archivo = ejecucion.archivo_variables.as_deref().unwrap_or(ARCHIVO_HABITUAL);
        let Some(Secretos { gestor, .. }) =
            self.secretos.as_ref().filter(|s| s.hay_en(&proyecto.join(archivo), ejecucion))
        else {
            return Ok(self.con_modo(uv, proyecto, modo, ejecucion));
        };
        let programa = gestor.programa().ok_or(FalloLanzar::SinOnePassword)?;
        // El archivo lo lee 1Password: uv pasaría las referencias sin resolver.
        let sin_archivo = Ejecucion { archivo_variables: None, ..ejecucion.clone() };
        let lanzamiento = self.con_modo(uv, proyecto, modo, &sin_archivo);
        Ok(gestor.envolver(&programa, lanzamiento, archivo))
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

impl Secretos {
    fn hay_en(&self, archivo: &Path, ejecucion: &Ejecucion) -> bool {
        // Si no se puede leer, el programa dirá lo mismo que diría sin Codia.
        let texto = self.archivos.leer(archivo).ok().flatten();
        texto.is_some_and(|texto| {
            let variables = variables_de(&texto);
            variables.iter().any(|v| v.contenido == ContenidoVariable::Referencia)
                || ejecucion.variables.iter().any(|(_, valor)| es_referencia(valor))
        })
    }
}
