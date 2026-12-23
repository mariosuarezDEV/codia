use std::path::{Component, Path};

use thiserror::Error;

use crate::{es_identificador, normalizar_paquete, paquete_de};

/// Opciones de `uv init` que una plantilla puede usar. Codia controla las demás.
const OPCIONES_PERMITIDAS: [&str; 7] =
    ["--app", "--lib", "--package", "--no-package", "--bare", "--no-readme", "--no-description"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoInicial {
    pub ruta: String,
    pub contenido: String,
}

/// Paquete que se ofrece al crear un proyecto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DependenciaInicial {
    pub requisito: String,
    /// Para qué sirve, en pocas palabras.
    pub nota: String,
    /// Solo hace falta para trabajar en el proyecto.
    pub desarrollo: bool,
    pub marcada: bool,
}

impl DependenciaInicial {
    pub fn marcada(requisito: impl Into<String>) -> Self {
        Self { requisito: requisito.into(), marcada: true, ..Self::default() }
    }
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
    pub dependencias: Vec<DependenciaInicial>,
    /// Nombre de la carpeta de ajustes que crea `django-admin startproject`.
    pub django: Option<String>,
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
    #[error("el nombre {0:?} no vale para el proyecto de Django")]
    Django(String),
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
        let requisitos = self.dependencias.iter().map(|d| &d.requisito);
        if let Some(mala) =
            requisitos.clone().find(|d| !d.starts_with(|c: char| c.is_ascii_alphanumeric()))
        {
            return Err(PlantillaInvalida::Dependencia(mala.clone()));
        }
        if let Some(nombre) = self.django.as_ref().filter(|n| !es_identificador(n)) {
            return Err(PlantillaInvalida::Django(nombre.clone()));
        }
        if let Some(archivo) = self.archivos.iter().find(|a| !queda_dentro(&a.ruta)) {
            return Err(PlantillaInvalida::Ruta(archivo.ruta.clone()));
        }
        Ok(self)
    }

    /// Sin Django no se puede crear un proyecto de Django.
    pub fn es_imprescindible(&self, dependencia: &DependenciaInicial) -> bool {
        self.django.is_some()
            && paquete_de(&dependencia.requisito)
                .is_some_and(|nombre| normalizar_paquete(nombre) == "django")
    }

    /// Requisitos que se van a instalar en un grupo.
    pub fn elegidas(&self, desarrollo: bool) -> Vec<String> {
        self.dependencias
            .iter()
            .filter(|d| d.desarrollo == desarrollo && (d.marcada || self.es_imprescindible(d)))
            .map(|d| d.requisito.clone())
            .collect()
    }

    /// Marca exactamente lo que se eligió la última vez y agrega lo que no era de la plantilla.
    pub fn recordar(&mut self, elegidas: &[(String, bool)]) {
        for dependencia in &mut self.dependencias {
            dependencia.marcada = elegidas.iter().any(|(r, _)| *r == dependencia.requisito);
        }
        for (requisito, desarrollo) in elegidas {
            if !self.dependencias.iter().any(|d| d.requisito == *requisito) {
                let nueva = DependenciaInicial::marcada(requisito);
                self.dependencias.push(DependenciaInicial { desarrollo: *desarrollo, ..nueva });
            }
        }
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
            dependencias: vec![DependenciaInicial::marcada("django>=5")],
            django: None,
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

        let dependencias = vec![DependenciaInicial::marcada("--index=x")];
        let dependencia = Plantilla { dependencias, ..plantilla() };
        assert!(matches!(dependencia.validar(), Err(PlantillaInvalida::Dependencia(_))));

        let django = Plantilla { django: Some("mi-web".into()), ..plantilla() };
        assert!(matches!(django.validar(), Err(PlantillaInvalida::Django(_))));

        for ruta in ["../fuera.py", "C:\\x.py", "/raiz.py", "a/../../b.py", "main.py:oculto", ""] {
            let archivos = vec![ArchivoInicial { ruta: ruta.into(), contenido: String::new() }];
            let mala = Plantilla { archivos, ..plantilla() };
            assert!(matches!(mala.validar(), Err(PlantillaInvalida::Ruta(_))), "{ruta:?}");
        }
    }

    #[test]
    fn recuerda_lo_elegido_y_nunca_quita_django() {
        let paquete = |r: &str, marcada, desarrollo| DependenciaInicial {
            requisito: r.into(),
            marcada,
            desarrollo,
            ..DependenciaInicial::default()
        };
        let mut plantilla = Plantilla {
            django: Some("core".into()),
            dependencias: vec![
                paquete("Django", true, false),
                paquete("celery[redis]", true, false),
                paquete("silk", false, true),
            ],
            ..plantilla()
        };
        assert_eq!(plantilla.elegidas(false), ["Django", "celery[redis]"]);
        assert!(plantilla.elegidas(true).is_empty());
        plantilla.recordar(&[("silk".into(), true), ("httpx".into(), false)]);
        assert_eq!(plantilla.elegidas(false), ["Django", "httpx"]);
        assert_eq!(plantilla.elegidas(true), ["silk"]);
    }
}
