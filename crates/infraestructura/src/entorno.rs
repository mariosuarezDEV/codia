//! Averigua qué Python y qué dependencias usa un proyecto leyendo sus archivos.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use codia_aplicacion::{Administrador, EntornoProyecto, LectorEntorno};
use codia_dominio::{
    Dependencia, GrupoDependencias, normalizar_paquete, paquete_de, requisitos_de,
};
use toml::{Table, Value};

/// Nombres habituales de un entorno, por orden de preferencia.
const ENTORNOS: [&str; 3] = [".venv", "venv", "env"];
const MARCA: &str = "pyvenv.cfg";

/// El entorno virtual de una carpeta, si tiene alguno.
pub fn buscar_entorno(carpeta: &Path) -> Option<PathBuf> {
    let es_entorno = |ruta: &PathBuf| ruta.join(MARCA).is_file() && python_de(ruta).is_file();
    ENTORNOS.iter().map(|n| carpeta.join(n)).find(es_entorno).or_else(|| {
        // Con otro nombre solo vale si no hay duda de cuál es. Uno apartado no cuenta.
        let carpetas = fs::read_dir(carpeta).ok()?.filter_map(|e| Some(e.ok()?.path()));
        let apartado = |ruta: &PathBuf| {
            ruta.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b".venv."))
        };
        let mut otros = carpetas.filter(|r| !apartado(r)).filter(es_entorno);
        otros.next().filter(|_| otros.next().is_none())
    })
}

pub fn python_de(entorno: &Path) -> PathBuf {
    entorno.join("Scripts").join("python.exe")
}

/// Carpeta desde la que uv administra el proyecto: la suya o la del espacio de trabajo.
fn raiz_de_uv(proyecto: &Path) -> Option<&Path> {
    proyecto.ancestors().find(|c| c.join("uv.lock").is_file() && c.join("pyproject.toml").is_file())
}

/// Lee un `pyproject.toml` real sin ejecutar nada.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntornoEnDisco;

impl LectorEntorno for EntornoEnDisco {
    fn leer(&self, proyecto: &Path) -> EntornoProyecto {
        let texto = |ruta: PathBuf| fs::read_to_string(ruta).ok();
        let pyproject = texto(proyecto.join("pyproject.toml"));
        let requisitos = texto(proyecto.join("requirements.txt"));
        let leido = pyproject.as_deref().map(str::parse::<Table>);
        let (tabla, ilegible) = match leido {
            Some(Ok(tabla)) => (tabla, None),
            Some(Err(error)) => (Table::new(), Some(error.to_string())),
            None => (Table::new(), None),
        };
        let de_uv = tabla.get("tool").and_then(|t| t.get("uv")).is_some();
        let con_proyecto = tabla.contains_key("project");
        let raiz = raiz_de_uv(proyecto).filter(|r| *r == proyecto || con_proyecto);
        let administrador = if raiz.is_some() || (de_uv && con_proyecto) {
            Administrador::Uv
        } else if pyproject.is_some() && !con_proyecto {
            Administrador::Otro
        } else {
            Administrador::Ninguno
        };
        let raiz = raiz.unwrap_or(proyecto);
        // uv solo usa `.venv`; un entorno con otro nombre es de otra herramienta.
        let entorno = if administrador == Administrador::Uv {
            Some(raiz.join(".venv")).filter(|e| e.join(MARCA).is_file())
        } else {
            buscar_entorno(proyecto)
        };
        let instalados = entorno.as_deref().map(instalados).unwrap_or_default();
        let mut dependencias = declaradas(&tabla);
        if !con_proyecto && let Some(requisitos) = &requisitos {
            let requisitos = requisitos_de(requisitos).into_iter();
            dependencias.extend(requisitos.map(|r| (GrupoDependencias::Principal, r)));
        }
        let dato = |clave: &str| tabla.get("project")?.get(clave)?.as_str().map(str::to_owned);
        EntornoProyecto {
            administrador,
            tiene_pyproject: pyproject.is_some(),
            tiene_requirements: requisitos.is_some(),
            version: entorno.as_deref().and_then(version_de),
            fijada: texto(raiz.join(".python-version"))
                .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
                .filter(|version| !version.is_empty()),
            admite: dato("requires-python"),
            dependencias: dependencias
                .into_iter()
                .filter_map(|(grupo, requisito)| {
                    let nombre = paquete_de(&requisito)?.to_owned();
                    let instalada = instalados.get(&normalizar_paquete(&nombre)).cloned();
                    Some(Dependencia { nombre, requisito, grupo, instalada })
                })
                .collect(),
            raiz: raiz.to_owned(),
            entorno,
            ilegible,
        }
    }
}

/// Todos los requisitos de `pyproject.toml` con su grupo.
fn declaradas(tabla: &Table) -> Vec<(GrupoDependencias, String)> {
    fn textos(valor: Option<&Value>) -> impl Iterator<Item = String> {
        // Un grupo puede incluir a otro con una tabla: esos ya salen en el suyo.
        let lista = valor.and_then(Value::as_array).into_iter().flatten();
        lista.filter_map(|v| v.as_str().map(str::to_owned))
    }
    type Crear = fn(String) -> GrupoDependencias;
    let proyecto = tabla.get("project");
    let antiguas = tabla.get("tool").and_then(|t| t.get("uv")?.get("dev-dependencies"));
    let grupos: [(_, Crear); 2] = [
        (tabla.get("dependency-groups"), GrupoDependencias::Desarrollo),
        (proyecto.and_then(|p| p.get("optional-dependencies")), GrupoDependencias::Extra),
    ];
    let principales = textos(proyecto.and_then(|p| p.get("dependencies")))
        .map(|r| (GrupoDependencias::Principal, r));
    let habitual = GrupoDependencias::Desarrollo(GrupoDependencias::HABITUAL.into());
    let de_desarrollo = textos(antiguas).map(|r| (habitual.clone(), r));
    let mut todas: Vec<_> = principales.chain(de_desarrollo).collect();
    for (grupo, crear) in grupos {
        for (nombre, valor) in grupo.and_then(Value::as_table).into_iter().flatten() {
            todas.extend(textos(Some(valor)).map(|r| (crear(nombre.clone()), r)));
        }
    }
    todas
}

fn version_de(entorno: &Path) -> Option<String> {
    let texto = fs::read_to_string(entorno.join(MARCA)).ok()?;
    let datos: HashMap<_, _> = texto
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(c, v)| (c.trim(), v.trim()))
        .collect();
    // uv y virtualenv escriben `version_info`; `python -m venv`, `version`.
    datos.get("version_info").or_else(|| datos.get("version")).map(|v| (*v).to_owned())
}

/// Versión de cada paquete instalado, según las carpetas `nombre-versión.dist-info`.
fn instalados(entorno: &Path) -> HashMap<String, String> {
    let Ok(paquetes) = fs::read_dir(entorno.join("Lib").join("site-packages")) else {
        return HashMap::new();
    };
    paquetes
        .filter_map(|e| {
            let carpeta = e.ok()?.file_name().into_string().ok()?;
            let (nombre, version) = carpeta.strip_suffix(".dist-info")?.rsplit_once('-')?;
            Some((normalizar_paquete(nombre), version.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn proyecto(archivos: &[(&str, &str)]) -> tempfile::TempDir {
        let raiz = tempfile::tempdir().unwrap();
        for (ruta, texto) in archivos {
            let ruta = raiz.path().join(ruta);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(ruta, texto).unwrap();
        }
        raiz
    }

    fn resumen(entorno: &EntornoProyecto) -> Vec<(&str, &GrupoDependencias, Option<&str>)> {
        let lista = entorno.dependencias.iter();
        lista.map(|d| (d.nombre.as_str(), &d.grupo, d.instalada.as_deref())).collect()
    }

    #[test]
    fn lee_un_proyecto_de_uv() {
        let raiz = proyecto(&[
            (
                "pyproject.toml",
                r#"
                [project]
                name = "x"
                requires-python = ">=3.12"
                dependencies = ["Mi_Paquete[a]>=1", "idna"]
                [project.optional-dependencies]
                web = ["h11"]
                [dependency-groups]
                dev = ["ruff", { include-group = "test" }]
                test = ["pytest>=8"]
                "#,
            ),
            ("uv.lock", ""),
            (".python-version", "3.13\n"),
            (".venv/pyvenv.cfg", "home = C:\\x\nversion_info = 3.13.2\n"),
            (".venv/Lib/site-packages/mi_paquete-1.4.dist-info/METADATA", ""),
        ]);
        let entorno = EntornoEnDisco.leer(raiz.path());
        assert_eq!(entorno.administrador, Administrador::Uv);
        assert_eq!(entorno.version.as_deref(), Some("3.13.2"));
        assert_eq!(entorno.fijada.as_deref(), Some("3.13"));
        assert_eq!(entorno.admite.as_deref(), Some(">=3.12"));
        use GrupoDependencias::*;
        assert_eq!(
            resumen(&entorno),
            [
                ("Mi_Paquete", &Principal, Some("1.4")),
                ("idna", &Principal, None),
                ("ruff", &Desarrollo("dev".into()), None),
                ("pytest", &Desarrollo("test".into()), None),
                ("h11", &Extra("web".into()), None),
            ]
        );
    }

    #[test]
    fn lee_un_proyecto_con_requirements_y_otro_entorno() {
        let raiz = proyecto(&[
            ("requirements.txt", "idna==3.10 # x\n"),
            ("venv/pyvenv.cfg", "version = 3.12.1\n"),
            ("venv/Scripts/python.exe", ""),
            ("venv/Lib/site-packages/idna-3.10.dist-info/METADATA", ""),
        ]);
        let entorno = EntornoEnDisco.leer(raiz.path());
        assert_eq!(entorno.administrador, Administrador::Ninguno);
        assert_eq!(entorno.entorno, Some(raiz.path().join("venv")));
        assert_eq!(entorno.version.as_deref(), Some("3.12.1"));
        assert_eq!(resumen(&entorno), [("idna", &GrupoDependencias::Principal, Some("3.10"))]);
    }

    #[test]
    fn distingue_quien_administra_el_proyecto() {
        for (texto, esperado) in [
            ("[project]\nname='x'", Administrador::Ninguno),
            ("[project]\nname='x'\n[tool.uv]", Administrador::Uv),
            ("[tool.poetry]\nname='x'", Administrador::Otro),
            ("esto no es toml", Administrador::Otro),
        ] {
            let raiz = proyecto(&[("pyproject.toml", texto)]);
            let entorno = EntornoEnDisco.leer(raiz.path());
            assert_eq!(entorno.administrador, esperado, "{texto}");
            assert_eq!(entorno.ilegible.is_some(), texto.starts_with("esto"));
        }
        assert_eq!(EntornoEnDisco.leer(Path::new("C:/no/existe")).entorno, None);
    }

    #[test]
    fn un_miembro_usa_el_entorno_de_su_espacio_de_trabajo() {
        let raiz = proyecto(&[
            ("pyproject.toml", "[tool.uv.workspace]\nmembers=['a']"),
            ("uv.lock", ""),
            (".venv/pyvenv.cfg", ""),
            ("a/pyproject.toml", "[project]\nname='a'"),
            ("suelto/a.py", ""),
        ]);
        let miembro = EntornoEnDisco.leer(&raiz.path().join("a"));
        assert!(miembro.usa_uv());
        assert_eq!(miembro.raiz, raiz.path());
        assert_eq!(miembro.entorno, Some(raiz.path().join(".venv")));
        assert!(!EntornoEnDisco.leer(&raiz.path().join("suelto")).usa_uv());
    }

    #[test]
    fn acepta_un_entorno_con_otro_nombre_si_es_el_unico() {
        let raiz = proyecto(&[("py312/pyvenv.cfg", ""), ("py312/Scripts/python.exe", "")]);
        assert_eq!(buscar_entorno(raiz.path()), Some(raiz.path().join("py312")));
        for ruta in ["py313/pyvenv.cfg", "py313/Scripts/python.exe"] {
            let ruta = raiz.path().join(ruta);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(ruta, "").unwrap();
        }
        assert_eq!(buscar_entorno(raiz.path()), None, "no se sabe cuál usar");
    }
}
