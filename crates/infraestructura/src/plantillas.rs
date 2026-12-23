use std::{fs, path::PathBuf};

use codia_dominio::{ArchivoInicial, DependenciaInicial, Plantilla};
use serde::Deserialize;

const INCLUIDAS: [&str; 4] = [
    include_str!("../plantillas/backend.toml"),
    include_str!("../plantillas/paquete.toml"),
    include_str!("../plantillas/script.toml"),
    include_str!("../plantillas/vacio.toml"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlantillaToml {
    id: String,
    nombre: String,
    #[serde(default)]
    descripcion: String,
    #[serde(default = "al_final")]
    orden: u32,
    #[serde(default = "caja")]
    icono: String,
    #[serde(default)]
    opciones_uv: Vec<String>,
    #[serde(default)]
    fijar_python: bool,
    /// Forma corta de `paquetes`, para los que solo tienen nombre.
    #[serde(default)]
    dependencias: Vec<String>,
    /// Los que se pueden marcar o quitar al crear el proyecto.
    #[serde(default)]
    paquetes: Vec<PaqueteToml>,
    django: Option<String>,
    #[serde(default)]
    archivos: Vec<ArchivoToml>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchivoToml {
    ruta: String,
    #[serde(default)]
    contenido: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PaqueteToml {
    requisito: String,
    #[serde(default)]
    nota: String,
    #[serde(default)]
    desarrollo: bool,
    #[serde(default = "si")]
    marcado: bool,
}

impl From<PaqueteToml> for DependenciaInicial {
    fn from(p: PaqueteToml) -> Self {
        Self { requisito: p.requisito, nota: p.nota, desarrollo: p.desarrollo, marcada: p.marcado }
    }
}

fn si() -> bool {
    true
}

fn caja() -> String {
    "box".into()
}

fn al_final() -> u32 {
    100
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantillaRechazada {
    pub ruta: PathBuf,
    pub detalle: String,
}

/// Plantillas incluidas y las que el usuario agregue como `.toml` en su carpeta.
/// Una propia con el mismo `id` reemplaza a la incluida.
pub struct CatalogoPlantillas(PathBuf);

impl CatalogoPlantillas {
    pub fn nuevo(carpeta: PathBuf) -> Self {
        Self(carpeta)
    }

    pub fn cargar(&self) -> (Vec<Plantilla>, Vec<PlantillaRechazada>) {
        let mut plantillas: Vec<Plantilla> = INCLUIDAS
            .iter()
            .filter_map(|texto| {
                leer(texto).inspect_err(|e| log::error!("Plantilla incluida: {e}")).ok()
            })
            .collect();
        let mut rechazadas = vec![];
        let mut propias: Vec<PathBuf> = fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .filter_map(|entrada| Some(entrada.ok()?.path()))
            .filter(|ruta| ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")))
            .collect();
        propias.sort();
        for ruta in propias {
            match fs::read_to_string(&ruta).map_err(|e| e.to_string()).and_then(|t| leer(&t)) {
                Ok(propia) => {
                    plantillas.retain(|p| p.id != propia.id);
                    plantillas.push(propia);
                }
                Err(detalle) => {
                    log::warn!("Plantilla rechazada {}: {detalle}", ruta.display());
                    rechazadas.push(PlantillaRechazada { ruta, detalle });
                }
            }
        }
        plantillas.sort_by(|a, b| (a.orden, &a.nombre).cmp(&(b.orden, &b.nombre)));
        (plantillas, rechazadas)
    }
}

fn leer(texto: &str) -> Result<Plantilla, String> {
    let datos: PlantillaToml = toml::from_str(texto).map_err(|e| e.to_string())?;
    Plantilla {
        id: datos.id,
        nombre: datos.nombre,
        descripcion: datos.descripcion,
        orden: datos.orden,
        icono: datos.icono,
        opciones_uv: datos.opciones_uv,
        fijar_python: datos.fijar_python,
        dependencias: datos
            .dependencias
            .into_iter()
            .map(DependenciaInicial::marcada)
            .chain(datos.paquetes.into_iter().map(Into::into))
            .collect(),
        django: datos.django,
        archivos: datos
            .archivos
            .into_iter()
            .map(|a| ArchivoInicial { ruta: a.ruta, contenido: a.contenido })
            .collect(),
    }
    .validar()
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ids(plantillas: &[Plantilla]) -> Vec<&str> {
        plantillas.iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn todas_las_incluidas_son_validas() {
        let (plantillas, rechazadas) = CatalogoPlantillas::nuevo("no-existe".into()).cargar();
        assert_eq!(ids(&plantillas), ["backend", "paquete", "script", "vacio"]);
        assert!(rechazadas.is_empty());
        let backend = &plantillas[0];
        assert_eq!(backend.django.as_deref(), Some("core"));
        assert_eq!(
            backend.elegidas(false),
            [
                "django",
                "djangorestframework",
                "djangorestframework-simplejwt",
                "psycopg[binary]",
                "celery[redis]",
                "django-redis",
                "python-dotenv",
                "drf-spectacular"
            ]
        );
        assert_eq!(backend.elegidas(true), ["django-debug-toolbar"]);
        assert_eq!(backend.dependencias.iter().filter(|d| !d.marcada).count(), 6);
    }

    #[test]
    fn se_agrega_un_tipo_solo_con_un_archivo() {
        let carpeta = tempfile::tempdir().unwrap();
        let guardar = |nombre: &str, texto: &str| {
            fs::write(carpeta.path().join(nombre), texto).unwrap();
        };
        guardar(
            "datos.toml",
            "id = 'datos'\nnombre = 'Ciencia de datos'\ndependencias = ['pandas']\n\
             [[archivos]]\nruta = 'datos/leer.py'\ncontenido = 'import pandas'\n",
        );
        guardar("mio.toml", "id = 'backend'\nnombre = 'Mi backend'\norden = 1\n");
        guardar("mala.toml", "id = 'x'\nnombre = 'X'\nopciones_uv = ['--directory']\n");
        guardar("rota.toml", "id = ");
        guardar("notas.txt", "no es una plantilla");

        let (plantillas, rechazadas) =
            CatalogoPlantillas::nuevo(carpeta.path().to_owned()).cargar();
        assert_eq!(ids(&plantillas), ["backend", "paquete", "script", "vacio", "datos"]);
        assert_eq!(plantillas[0].nombre, "Mi backend");
        assert_eq!(plantillas[4].elegidas(false), ["pandas"]);
        assert_eq!(rechazadas.len(), 2);
    }
}
