use std::path::{Component, Path};

use thiserror::Error;

/// Opciones de `uv init` que una plantilla puede usar. Codia controla las demás.
const OPCIONES_PERMITIDAS: [&str; 7] =
    ["--app", "--lib", "--package", "--no-package", "--bare", "--no-readme", "--no-description"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoInicial {
    pub ruta: String,
    pub contenido: String,
}

/// Un tipo de proyecto, descrito solo con datos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plantilla {
    pub id: String,
    pub nombre: String,
    pub descripcion: String,
    pub orden: u32,
    /// Nombre de un icono de Lucide, por ejemplo `server`.
    pub icono: String,
    pub opciones_uv: Vec<String>,
    /// `uv init --bare` no guarda la versión de Python: hay que fijarla aparte.
    pub fijar_python: bool,
    pub dependencias: Vec<String>,
    pub archivos: Vec<ArchivoInicial>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlantillaInvalida {
    #[error("falta el identificador o el nombre")]
    SinNombre,
    #[error("el icono {0:?} no es válido")]
    Icono(String),
    #[error("la opción de uv {0:?} no está permitida")]
    Opcion(String),
    #[error("la dependencia {0:?} no es válida")]
    Dependencia(String),
    #[error("la ruta {0:?} debe quedar dentro del proyecto")]
    Ruta(String),
}

impl Plantilla {
    pub fn validar(self) -> Result<Self, PlantillaInvalida> {
        if self.id.trim().is_empty() || self.nombre.trim().is_empty() {
            return Err(PlantillaInvalida::SinNombre);
        }
        let letra_de_icono = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if self.icono.is_empty() || !self.icono.chars().all(letra_de_icono) {
            return Err(PlantillaInvalida::Icono(self.icono));
        }
        if let Some(opcion) =
            self.opciones_uv.iter().find(|o| !OPCIONES_PERMITIDAS.contains(&o.as_str()))
        {
            return Err(PlantillaInvalida::Opcion(opcion.clone()));
        }
        // Una dependencia que empiece por guion se interpretaría como opción de uv.
        if let Some(mala) =
            self.dependencias.iter().find(|d| !d.starts_with(|c: char| c.is_ascii_alphanumeric()))
        {
            return Err(PlantillaInvalida::Dependencia(mala.clone()));
        }
        if let Some(archivo) = self.archivos.iter().find(|a| !queda_dentro(&a.ruta)) {
            return Err(PlantillaInvalida::Ruta(archivo.ruta.clone()));
        }
        Ok(self)
    }
}

fn queda_dentro(ruta: &str) -> bool {
    !ruta.is_empty()
        && !ruta.contains(':')
        && Path::new(ruta).components().all(|c| matches!(c, Component::Normal(_)))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn plantilla() -> Plantilla {
        Plantilla {
            id: "backend".into(),
            nombre: "Backend".into(),
            descripcion: String::new(),
            orden: 1,
            icono: "server".into(),
            opciones_uv: vec!["--app".into(), "--no-package".into()],
            fijar_python: false,
            dependencias: vec!["django>=5".into()],
            archivos: vec![ArchivoInicial { ruta: "app/main.py".into(), contenido: String::new() }],
        }
    }

    #[test]
    fn acepta_una_plantilla_normal() {
        assert_eq!(plantilla().validar(), Ok(plantilla()));
    }

    #[test]
    fn rechaza_datos_peligrosos_o_incompletos() {
        let sin_nombre = Plantilla { nombre: " ".into(), ..plantilla() };
        assert_eq!(sin_nombre.validar(), Err(PlantillaInvalida::SinNombre));

        let icono = Plantilla { icono: "../otro".into(), ..plantilla() };
        assert!(matches!(icono.validar(), Err(PlantillaInvalida::Icono(_))));

        let opcion = Plantilla { opciones_uv: vec!["--directory".into()], ..plantilla() };
        assert!(matches!(opcion.validar(), Err(PlantillaInvalida::Opcion(_))));

        let dependencia = Plantilla { dependencias: vec!["--index=x".into()], ..plantilla() };
        assert!(matches!(dependencia.validar(), Err(PlantillaInvalida::Dependencia(_))));

        for ruta in ["../fuera.py", "C:\\x.py", "/raiz.py", "a/../../b.py", "main.py:oculto", ""] {
            let archivos = vec![ArchivoInicial { ruta: ruta.into(), contenido: String::new() }];
            let mala = Plantilla { archivos, ..plantilla() };
            assert!(matches!(mala.validar(), Err(PlantillaInvalida::Ruta(_))), "{ruta:?}");
        }
    }
}
