use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::VersionPython;
use thiserror::Error;

use crate::{
    Cancelacion, CausaDisco, EstadoCarpeta, FalloDisco, FalloUv, GestorUv, OrdenUv, SistemaArchivos,
};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloPython {
    #[error(transparent)]
    Uv(#[from] FalloUv),
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    /// Algún programa usa el entorno y no se puede reemplazar.
    #[error("el entorno está en uso")]
    EnUso,
    /// Falló y tampoco se pudo dejar todo como estaba. Aquí quedó el entorno anterior.
    #[error("{motivo}; el entorno anterior está en {anterior}")]
    SinRestaurar { motivo: Box<FalloPython>, anterior: PathBuf },
}

/// Entorno que ya no sirve y no se terminó de borrar.
const SOBRANTE: &str = ".venv.sobrante";

/// Cambia la versión de Python de un proyecto de uv y vuelve a crear su entorno.
///
/// El entorno anterior se aparta en vez de borrarse: si algo falla o se cancela, vuelve intacto.
pub struct CambiarPython {
    uv: Arc<dyn GestorUv>,
    archivos: Arc<dyn SistemaArchivos>,
}

impl CambiarPython {
    pub fn nuevo(uv: Arc<dyn GestorUv>, archivos: Arc<dyn SistemaArchivos>) -> Self {
        Self { uv, archivos }
    }

    pub fn ejecutar(
        &self,
        uv: &Path,
        raiz: &Path,
        python: &VersionPython,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloPython> {
        let hacer = |orden| -> Result<(), FalloUv> {
            if cancelacion.cancelada() {
                return Err(FalloUv::Cancelado);
            }
            self.uv.ejecutar(uv, &orden, avisar, cancelacion)
        };
        let carpeta = raiz.to_owned();
        let (entorno, apartado) = (raiz.join(".venv"), raiz.join(".venv.anterior"));
        self.borrar_carpeta(&raiz.join(SOBRANTE))?;
        self.recoger_restos(&entorno, &apartado)?;
        if !python.instalada {
            hacer(OrdenUv::InstalarPython { clave: python.clave.clone() })?;
        }
        let archivo_version = raiz.join(".python-version");
        let version = self.archivos.leer(&archivo_version)?;
        let devolver_version = || match &version {
            Some(texto) => self.archivos.escribir(&archivo_version, texto),
            None => self.archivos.borrar_archivo(&archivo_version),
        };

        // Primero se comprueba que las dependencias admiten esa versión, sin tocar el entorno.
        let pedida = python.peticion();
        let comprobado =
            hacer(OrdenUv::FijarPython { carpeta: carpeta.clone(), python: pedida.clone() })
                .and_then(|()| {
                    hacer(OrdenUv::Bloquear { carpeta: carpeta.clone(), actualizar: None })
                });
        if let Err(fallo) = comprobado {
            devolver_version()?;
            return Err(fallo.into());
        }

        let habia = self.archivos.estado(&entorno)? != EstadoCarpeta::NoExiste;
        if habia && let Err(fallo) = self.archivos.mover(&entorno, &apartado) {
            devolver_version()?;
            return Err(match fallo.causa {
                CausaDisco::SinPermiso => FalloPython::EnUso,
                _ => fallo.into(),
            });
        }
        let creado =
            hacer(OrdenUv::CrearEntorno { carpeta: carpeta.clone(), python: Some(pedida) })
                .and_then(|()| hacer(OrdenUv::Sincronizar { carpeta }));
        if let Err(fallo) = creado {
            let restaurar = || -> Result<(), FalloDisco> {
                devolver_version()?;
                self.borrar_carpeta(&entorno)?;
                if habia { self.archivos.mover(&apartado, &entorno) } else { Ok(()) }
            };
            return Err(match restaurar() {
                Ok(()) => fallo.into(),
                Err(_) => FalloPython::SinRestaurar {
                    motivo: Box::new(fallo.into()),
                    anterior: if habia { apartado } else { entorno },
                },
            });
        }
        // El entorno nuevo ya funciona. Con otro nombre, un borrado a medias nunca se podrá
        // confundir con un entorno que haya que devolver; se termina la próxima vez.
        let sobrante = raiz.join(SOBRANTE);
        if self.archivos.mover(&apartado, &sobrante).is_ok() {
            _ = self.borrar_carpeta(&sobrante);
        }
        Ok(())
    }

    /// Un cierre inesperado pudo dejar el entorno apartado.
    fn recoger_restos(&self, entorno: &Path, apartado: &Path) -> Result<(), FalloDisco> {
        if self.archivos.estado(apartado)? == EstadoCarpeta::NoExiste {
            return Ok(());
        }
        // Puede haber uno nuevo a medio crear, así que vale el anterior, que estaba completo.
        self.borrar_carpeta(entorno)?;
        self.archivos.mover(apartado, entorno)
    }

    fn borrar_carpeta(&self, carpeta: &Path) -> Result<(), FalloDisco> {
        if self.archivos.estado(carpeta)? == EstadoCarpeta::NoExiste {
            return Ok(());
        }
        self.archivos.vaciar(carpeta, true)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::simulados::{DiscoSimulado, UvSimulado};

    const RAIZ: &str = "C:/p";

    fn python(instalada: bool) -> VersionPython {
        VersionPython {
            clave: "cpython-3.14.1".into(),
            version: "3.14.1".into(),
            numeros: (3, 14, 1),
            implementacion: "cpython".into(),
            variante: "default".into(),
            instalada,
        }
    }

    fn proyecto() -> Arc<DiscoSimulado> {
        DiscoSimulado::con(&[
            ("C:/p/.python-version", "3.15\n"),
            ("C:/p/.venv/pyvenv.cfg", "viejo"),
        ])
    }

    /// Imita lo que uv deja en el disco.
    fn uv_que_escribe(disco: &Arc<DiscoSimulado>) -> UvSimulado {
        let disco = disco.clone();
        UvSimulado::que(move |orden| match orden {
            OrdenUv::FijarPython { python, .. } => {
                disco.escribir(Path::new("C:/p/.python-version"), python).unwrap();
            }
            OrdenUv::CrearEntorno { .. } => {
                disco.escribir(Path::new("C:/p/.venv/pyvenv.cfg"), "nuevo").unwrap();
            }
            _ => {}
        })
    }

    fn cambiar(
        uv: &Arc<UvSimulado>,
        disco: &Arc<DiscoSimulado>,
        instalada: bool,
    ) -> Result<(), FalloPython> {
        CambiarPython::nuevo(uv.clone(), disco.clone()).ejecutar(
            Path::new("uv.exe"),
            Path::new(RAIZ),
            &python(instalada),
            &|_| (),
            &uv.cancelacion,
        )
    }

    #[test]
    fn cambia_la_version_y_estrena_el_entorno() {
        let disco = proyecto();
        let uv = Arc::new(uv_que_escribe(&disco));
        cambiar(&uv, &disco, false).unwrap();
        assert_eq!(disco.texto("C:/p/.python-version").as_deref(), Some("3.14"));
        assert_eq!(disco.texto("C:/p/.venv/pyvenv.cfg").as_deref(), Some("nuevo"));
        assert_eq!(disco.texto("C:/p/.venv.anterior/pyvenv.cfg"), None);
        let nombres: Vec<_> = uv.ordenes().iter().map(UvSimulado::nombre).collect();
        let esperadas =
            ["InstalarPython", "FijarPython", "Bloquear", "CrearEntorno", "Sincronizar"];
        assert_eq!(nombres, esperadas);
    }

    #[test]
    fn si_algo_falla_todo_queda_como_estaba() {
        for paso in ["FijarPython", "Bloquear", "CrearEntorno", "Sincronizar"] {
            for cancelar in [false, true] {
                let disco = proyecto();
                let uv = Arc::new(uv_que_escribe(&disco).con_fallo_en(paso, cancelar));
                let fallo = cambiar(&uv, &disco, true).unwrap_err();
                assert!(matches!(fallo, FalloPython::Uv(_)), "{paso}: {fallo:?}");
                assert_eq!(disco.texto("C:/p/.python-version").as_deref(), Some("3.15\n"));
                assert_eq!(
                    disco.texto("C:/p/.venv/pyvenv.cfg").as_deref(),
                    Some("viejo"),
                    "{paso}"
                );
                assert_eq!(disco.texto("C:/p/.venv.anterior/pyvenv.cfg"), None, "{paso}");
            }
        }
    }

    #[test]
    fn sin_version_ni_entorno_previos_no_deja_restos() {
        let disco = DiscoSimulado::con(&[("C:/p/pyproject.toml", "")]);
        let uv = Arc::new(uv_que_escribe(&disco).con_fallo_en("Sincronizar", false));
        cambiar(&uv, &disco, true).unwrap_err();
        assert_eq!(disco.rutas(), ["C:/p/pyproject.toml"]);
    }

    #[test]
    fn un_entorno_en_uso_no_se_toca() {
        let disco = proyecto();
        disco.impedir_mover("C:/p/.venv");
        let uv = Arc::new(uv_que_escribe(&disco));
        assert_eq!(cambiar(&uv, &disco, true), Err(FalloPython::EnUso));
        assert_eq!(disco.texto("C:/p/.python-version").as_deref(), Some("3.15\n"));
        assert_eq!(disco.texto("C:/p/.venv/pyvenv.cfg").as_deref(), Some("viejo"));
    }

    #[test]
    fn dice_donde_quedo_el_anterior_si_no_puede_devolverlo() {
        let disco = proyecto();
        disco.impedir_mover("C:/p/.venv.anterior");
        let uv = Arc::new(uv_que_escribe(&disco).con_fallo_en("Sincronizar", false));
        let fallo = cambiar(&uv, &disco, true).unwrap_err();
        assert!(matches!(&fallo, FalloPython::SinRestaurar { anterior, .. }
            if anterior == Path::new("C:/p/.venv.anterior")));
        assert!(disco.texto("C:/p/.venv.anterior/pyvenv.cfg").is_some(), "no se perdió");
    }

    #[test]
    fn recupera_el_entorno_de_un_cierre_inesperado() {
        let disco = DiscoSimulado::con(&[
            ("C:/p/.venv.anterior/pyvenv.cfg", "viejo"),
            ("C:/p/.venv/a", "a medias"),
        ]);
        let uv = Arc::new(uv_que_escribe(&disco).con_fallo_en("FijarPython", false));
        cambiar(&uv, &disco, true).unwrap_err();
        assert_eq!(disco.rutas(), ["C:/p/.venv/pyvenv.cfg"]);
    }
}
