//! Único lugar que conoce la línea de comandos y la salida de uv.

mod proceso;
mod versiones;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use codia_aplicacion::{
    Actualizar, Cancelacion, CausaUv, EstadoUv, FalloUv, GestorUv, Lanzamiento, ModoEjecucion,
    OrdenUv, VersionNueva,
};
use codia_dominio::{Ejecucion, GrupoDependencias, Objetivo, VersionPython};

use crate::{AlmacenConfiguracion, Lugares};

pub struct Uv {
    configuracion: AlmacenConfiguracion,
    lugares: Lugares,
}

impl Uv {
    pub fn nuevo(configuracion: AlmacenConfiguracion, lugares: Lugares) -> Self {
        Self { configuracion, lugares }
    }

    /// Python que uv usaría en una carpeta que todavía no tiene entorno.
    pub(crate) fn python_de(&self, carpeta: &Path) -> Option<PathBuf> {
        let EstadoUv::Disponible { ruta, .. } = self.detectar() else { return None };
        let buscar = |argumentos: &[&str]| {
            let argumentos: Vec<_> = argumentos.iter().map(OsString::from).collect();
            proceso::ejecutar(&ruta, &argumentos, Some(carpeta), &|_| (), &Cancelacion::default())
        };
        // La versión que pide el proyecto puede no estar instalada: sirve cualquier otra.
        let salida = buscar(&["python", "find", "--no-python-downloads"])
            .or_else(|_| buscar(&["python", "find", "--no-project", "--no-python-downloads"]))
            .ok()?;
        Some(PathBuf::from(salida.trim())).filter(|p| p.is_file())
    }
}

impl GestorUv for Uv {
    fn detectar(&self) -> EstadoUv {
        let mut estado = EstadoUv::Ausente;
        for ruta in self.lugares.candidatos("uv", self.configuracion.cargar().uv) {
            let probado = probar(ruta);
            if matches!(probado, EstadoUv::Disponible { .. }) {
                return probado;
            }
            if estado == EstadoUv::Ausente {
                estado = probado;
            }
        }
        estado
    }

    fn elegir(&self, ruta: PathBuf) -> EstadoUv {
        let estado = probar(ruta.clone());
        if matches!(estado, EstadoUv::Disponible { .. })
            && let Err(fallo) = self.configuracion.cambiar(|c| c.uv = Some(ruta))
        {
            log::warn!("No se pudo recordar la ruta de uv: {fallo}");
        }
        estado
    }

    fn versiones_python(&self, uv: &Path) -> Result<Vec<VersionPython>, FalloUv> {
        let argumentos = ["python", "list", "--output-format", "json"].map(OsString::from);
        let salida = proceso::ejecutar(uv, &argumentos, None, &|_| (), &Cancelacion::default())?;
        versiones::leer(&salida).map_err(|e| inesperado(&e))
    }

    fn versiones_nuevas(
        &self,
        uv: &Path,
        entorno: &Path,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<VersionNueva>, FalloUv> {
        let mut argumentos = ["pip", "list", "--outdated", "--format", "json", "--python"]
            .map(OsString::from)
            .to_vec();
        argumentos.push(entorno.into());
        let salida = proceso::ejecutar(uv, &argumentos, None, &|_| (), cancelacion)?;
        versiones::leer_nuevas(&salida).map_err(|e| inesperado(&e))
    }

    fn entorno_de_guion(
        &self,
        uv: &Path,
        proyecto: &Path,
        guion: &Path,
        cancelacion: &Cancelacion,
    ) -> Result<Option<PathBuf>, FalloUv> {
        let con_metadatos = std::fs::read_to_string(guion)
            .is_ok_and(|texto| texto.lines().any(|l| l.trim_end() == "# /// script"));
        if !con_metadatos {
            return Ok(None);
        }
        let ejecutar = |orden: &[&str]| {
            let mut argumentos: Vec<_> = orden.iter().map(OsString::from).collect();
            argumentos.push(guion.into());
            proceso::ejecutar(uv, &argumentos, Some(proyecto), &|_| (), cancelacion)
        };
        ejecutar(&["sync", "--script"])?;
        let python = ejecutar(&["python", "find", "--script"])?;
        Ok(Some(PathBuf::from(python.trim())))
    }

    fn preparar_ejecucion(
        &self,
        uv: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Lanzamiento {
        Lanzamiento {
            programa: uv.to_owned(),
            argumentos: argumentos_de_ejecucion(modo, ejecucion),
            carpeta: proyecto.to_owned(),
            variables: ejecucion.variables.clone(),
            rutas: vec![],
            con_descendientes: true,
        }
    }

    fn ejecutar(
        &self,
        uv: &Path,
        orden: &OrdenUv,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloUv> {
        let (argumentos, carpeta) = traducir(orden);
        proceso::ejecutar(uv, &argumentos, carpeta.as_deref(), avisar, cancelacion).map(drop)
    }
}

fn inesperado(error: &serde_json::Error) -> FalloUv {
    FalloUv::Error {
        causa: CausaUv::Desconocida,
        salida: format!("uv respondió con un formato inesperado: {error}"),
    }
}

fn argumentos_de_ejecucion(modo: &ModoEjecucion, ejecucion: &Ejecucion) -> Vec<OsString> {
    let mut argumentos: Vec<OsString> = vec!["run".into()];
    if let ModoEjecucion::Suelto { entorno } = modo {
        // Ni instala dependencias ni crea archivos.
        argumentos.push("--no-project".into());
        if let Some(entorno) = entorno {
            argumentos.extend(["--python".into(), entorno.into()]);
        }
    }
    if let Some(archivo) = &ejecucion.archivo_variables {
        argumentos.extend(["--env-file".into(), archivo.into()]);
    }
    if matches!(ejecucion.objetivo, Objetivo::Modulo(_)) {
        argumentos.push("--module".into());
    }
    // Lo que sigue ya no son opciones de uv.
    argumentos.push("--".into());
    argumentos.push(ejecucion.objetivo.texto().into());
    argumentos.extend(ejecucion.argumentos.iter().map(OsString::from));
    argumentos
}

/// Opción de `uv add` y `uv remove` para un grupo.
fn opcion_de(grupo: &GrupoDependencias) -> Option<String> {
    match grupo {
        GrupoDependencias::Principal => None,
        GrupoDependencias::Desarrollo(nombre) => Some(format!("--group={nombre}")),
        GrupoDependencias::Extra(nombre) => Some(format!("--optional={nombre}")),
    }
}

fn probar(ruta: PathBuf) -> EstadoUv {
    match proceso::ejecutar(&ruta, &["--version".into()], None, &|_| (), &Cancelacion::default()) {
        // Responde `uv 0.14.0 (…)`; cualquier otra cosa no es uv.
        Ok(salida) => match salida.trim().strip_prefix("uv ").map(str::split_whitespace) {
            Some(mut partes) => {
                EstadoUv::Disponible { ruta, version: partes.next().unwrap_or_default().to_owned() }
            }
            None => EstadoUv::NoFunciona { ruta, detalle: salida },
        },
        Err(fallo) => EstadoUv::NoFunciona { ruta, detalle: fallo.to_string() },
    }
}

/// Cada argumento va por separado: nunca se construye una línea de comandos con texto.
fn traducir(orden: &OrdenUv) -> (Vec<OsString>, Option<PathBuf>) {
    let mut argumentos: Vec<OsString> = vec![];
    let mut agregar = |partes: &[&str]| argumentos.extend(partes.iter().map(OsString::from));
    let carpeta = match orden {
        OrdenUv::InstalarPython { clave } => {
            agregar(&["python", "install", "--", clave]);
            None
        }
        OrdenUv::Iniciar { carpeta, paquete, python, opciones } => {
            agregar(&["init", "--no-workspace", "--name", paquete, "--python", python]);
            agregar(&opciones.iter().map(String::as_str).collect::<Vec<_>>());
            Some(carpeta)
        }
        OrdenUv::FijarPython { carpeta, python } => {
            agregar(&["python", "pin", "--", python]);
            Some(carpeta)
        }
        OrdenUv::Agregar { carpeta, dependencias, grupo } => {
            agregar(&["add"]);
            agregar(&opcion_de(grupo).iter().map(String::as_str).collect::<Vec<_>>());
            agregar(&["--"]);
            agregar(&dependencias.iter().map(String::as_str).collect::<Vec<_>>());
            Some(carpeta)
        }
        OrdenUv::IniciarDjango { carpeta, nombre } => {
            agregar(&["run", "--", "django-admin", "startproject", nombre, "."]);
            Some(carpeta)
        }
        OrdenUv::Sincronizar { carpeta } => {
            agregar(&["sync", "--inexact"]);
            Some(carpeta)
        }
        OrdenUv::AgregarDesde { carpeta, archivo } => {
            agregar(&["add", "--requirements"]);
            argumentos.push(archivo.into());
            Some(carpeta)
        }
        OrdenUv::Quitar { carpeta, paquete, grupo } => {
            agregar(&["remove"]);
            agregar(&opcion_de(grupo).iter().map(String::as_str).collect::<Vec<_>>());
            agregar(&["--", paquete]);
            Some(carpeta)
        }
        OrdenUv::Bloquear { carpeta, actualizar } => {
            agregar(&["lock"]);
            match actualizar {
                None => {}
                Some(Actualizar::Todo) => agregar(&["--upgrade"]),
                Some(Actualizar::Paquete(nombre)) => {
                    agregar(&[&format!("--upgrade-package={nombre}")]);
                }
            }
            Some(carpeta)
        }
        OrdenUv::CrearEntorno { carpeta, python } => {
            agregar(&["venv"]);
            if let Some(python) = python {
                agregar(&["--python", python]);
            }
            Some(carpeta)
        }
        OrdenUv::InstalarRequisitos { carpeta, entorno, archivo } => {
            agregar(&["pip", "install", "--python"]);
            argumentos.extend([entorno.into(), "--requirements".into(), archivo.into()]);
            Some(carpeta)
        }
        OrdenUv::InstalarAparte { python, carpeta, paquete } => {
            agregar(&["pip", "install", "--python"]);
            argumentos.extend([python.into(), "--target".into(), carpeta.into()]);
            argumentos.extend(["--".into(), paquete.into()]);
            None
        }
        OrdenUv::InstalarHerramienta { nombre } => {
            agregar(&["tool", "install", "--", nombre]);
            None
        }
    };
    (argumentos, carpeta.cloned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn descarta_un_ejecutable_que_no_es_uv() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta_configuracion = raiz.path().join("c.json");
        let configuracion = AlmacenConfiguracion::nuevo(ruta_configuracion.clone());
        let falso = raiz.path().join("uv.exe");
        std::fs::write(&falso, "no es un programa").unwrap();
        let uv = Uv::nuevo(configuracion, Lugares::en(vec![raiz.path().to_owned()], vec![]));
        assert!(matches!(uv.detectar(), EstadoUv::NoFunciona { ruta, .. } if ruta == falso));
        assert!(matches!(uv.elegir(falso), EstadoUv::NoFunciona { .. }));
        assert!(!ruta_configuracion.exists(), "una elección fallida no se guarda");
    }

    #[test]
    fn los_datos_van_en_argumentos_separados() {
        let carpeta = PathBuf::from("C:/a & b; 'c'");
        let (argumentos, donde) = traducir(&OrdenUv::Iniciar {
            carpeta: carpeta.clone(),
            paquete: "a-b-c".into(),
            python: "3.15".into(),
            opciones: vec!["--lib".into()],
        });
        let esperados = ["init", "--no-workspace", "--name", "a-b-c", "--python", "3.15", "--lib"];
        assert_eq!(argumentos, esperados.map(OsString::from));
        assert_eq!(donde, Some(carpeta));

        let (argumentos, _) = traducir(&OrdenUv::Agregar {
            carpeta: "C:/p".into(),
            dependencias: vec!["django>=5".into(), "celery".into()],
            grupo: GrupoDependencias::Principal,
        });
        assert_eq!(argumentos, ["add", "--", "django>=5", "celery"].map(OsString::from));
    }

    #[test]
    fn cada_orden_usa_la_forma_de_uv() {
        let carpeta = PathBuf::from("C:/p");
        let dev = GrupoDependencias::Desarrollo("dev".into());
        let web = GrupoDependencias::Extra("web".into());
        let actualizar = |que| OrdenUv::Bloquear { carpeta: carpeta.clone(), actualizar: que };
        for (orden, esperada) in [
            (
                OrdenUv::Agregar {
                    carpeta: carpeta.clone(),
                    dependencias: vec!["ruff".into()],
                    grupo: dev.clone(),
                },
                "add --group=dev -- ruff",
            ),
            (
                OrdenUv::Quitar { carpeta: carpeta.clone(), paquete: "h11".into(), grupo: web },
                "remove --optional=web -- h11",
            ),
            (actualizar(None), "lock"),
            (actualizar(Some(Actualizar::Todo)), "lock --upgrade"),
            (actualizar(Some(Actualizar::Paquete("h11".into()))), "lock --upgrade-package=h11"),
            (
                OrdenUv::InstalarRequisitos {
                    carpeta: carpeta.clone(),
                    entorno: "venv".into(),
                    archivo: "requirements.txt".into(),
                },
                "pip install --python venv --requirements requirements.txt",
            ),
            (
                OrdenUv::CrearEntorno { carpeta: carpeta.clone(), python: Some("3.14".into()) },
                "venv --python 3.14",
            ),
        ] {
            let (argumentos, donde) = traducir(&orden);
            assert_eq!(argumentos.join(std::ffi::OsStr::new(" ")), esperada);
            assert_eq!(donde.as_ref(), Some(&carpeta));
        }
    }

    #[test]
    fn ejecuta_sin_confundir_opciones_con_argumentos() {
        let suelto =
            |entorno: Option<&str>| ModoEjecucion::Suelto { entorno: entorno.map(Into::into) };
        let ejecucion = |objetivo, archivo: Option<&str>| Ejecucion {
            objetivo,
            argumentos: vec!["--help".into(), "a b".into()],
            variables: vec![],
            archivo_variables: archivo.map(str::to_owned),
        };
        for (modo, objetivo, archivo, esperados) in [
            (
                ModoEjecucion::Proyecto,
                Objetivo::Archivo("a.py".into()),
                None,
                &["run", "--", "a.py", "--help", "a b"][..],
            ),
            (
                suelto(Some("venv")),
                Objetivo::Modulo("m".into()),
                Some(".env"),
                &[
                    "run",
                    "--no-project",
                    "--python",
                    "venv",
                    "--env-file",
                    ".env",
                    "--module",
                    "--",
                    "m",
                    "--help",
                    "a b",
                ],
            ),
            (
                suelto(None),
                Objetivo::Programa("uvicorn".into()),
                None,
                &["run", "--no-project", "--", "uvicorn", "--help", "a b"],
            ),
        ] {
            assert_eq!(argumentos_de_ejecucion(&modo, &ejecucion(objetivo, archivo)), esperados);
        }
    }
}
