use std::{path::Path, sync::Arc};

use codia_dominio::NombreProyecto;

use crate::{
    Cancelacion, EntornoProyecto, EstadoCarpeta, FalloDisco, FalloUv, GestorUv, MotivoFallo,
    OrdenUv, SistemaArchivos,
};

const REQUISITOS: &str = "requirements.txt";

/// Pasa un proyecto a uv, o lo deja como estaba si no se puede.
pub struct AdoptarUv {
    uv: Arc<dyn GestorUv>,
    archivos: Arc<dyn SistemaArchivos>,
}

impl AdoptarUv {
    pub fn nuevo(uv: Arc<dyn GestorUv>, archivos: Arc<dyn SistemaArchivos>) -> Self {
        Self { uv, archivos }
    }

    /// Archivos y carpetas que uv creará, porque todavía no existen.
    pub fn faltan(&self, carpeta: &Path) -> Result<Vec<&'static str>, FalloDisco> {
        let mut faltan = vec![];
        for nombre in ["pyproject.toml", "uv.lock", ".venv"] {
            if self.archivos.estado(&carpeta.join(nombre))? == EstadoCarpeta::NoExiste {
                faltan.push(nombre);
            }
        }
        Ok(faltan)
    }

    pub fn ejecutar(
        &self,
        uv: &Path,
        proyecto: &Path,
        entorno: &EntornoProyecto,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), MotivoFallo> {
        let hacer = |orden| -> Result<(), FalloUv> {
            if cancelacion.cancelada() {
                return Err(FalloUv::Cancelado);
            }
            self.uv.ejecutar(uv, &orden, avisar, cancelacion)
        };
        let nuevos = self.faltan(proyecto)?;
        let carpeta = proyecto.to_owned();
        let construir = || -> Result<(), FalloUv> {
            if !entorno.tiene_pyproject {
                hacer(OrdenUv::Iniciar {
                    carpeta: carpeta.clone(),
                    paquete: nombre_de(proyecto),
                    python: python_de(entorno),
                    opciones: vec!["--bare".into()],
                })?;
                if entorno.tiene_requirements {
                    let archivo = REQUISITOS.into();
                    hacer(OrdenUv::AgregarDesde { carpeta: carpeta.clone(), archivo })?;
                }
            }
            hacer(OrdenUv::Bloquear { carpeta: carpeta.clone(), actualizar: None })?;
            hacer(OrdenUv::Sincronizar { carpeta })
        };
        construir().map_err(|fallo| {
            for nombre in nuevos {
                let ruta = proyecto.join(nombre);
                let borrado = match self.archivos.estado(&ruta) {
                    Ok(EstadoCarpeta::NoExiste) => Ok(()),
                    Ok(EstadoCarpeta::NoEsCarpeta) => self.archivos.borrar_archivo(&ruta),
                    _ => self.archivos.vaciar(&ruta, true),
                };
                if let Err(resto) = borrado {
                    return resto.into();
                }
            }
            fallo.into()
        })
    }
}

fn nombre_de(proyecto: &Path) -> String {
    let carpeta = proyecto.file_name().unwrap_or_default().to_string_lossy();
    NombreProyecto::nuevo(&carpeta)
        .map_or_else(|_| "proyecto".to_owned(), |nombre| nombre.paquete().to_owned())
}

/// El mismo Python que ya usa el proyecto, para que su entorno siga valiendo.
fn python_de(entorno: &EntornoProyecto) -> String {
    let del_entorno = entorno.version.as_ref().map(|version| {
        let menor: Vec<_> = version.split('.').take(2).collect();
        menor.join(".")
    });
    del_entorno.or_else(|| entorno.fijada.clone()).unwrap_or_else(|| "3".into())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::simulados::{DiscoSimulado, UvSimulado};

    fn adoptar(
        uv: &Arc<UvSimulado>,
        disco: &Arc<DiscoSimulado>,
        entorno: &EntornoProyecto,
    ) -> Result<(), MotivoFallo> {
        AdoptarUv::nuevo(uv.clone(), disco.clone()).ejecutar(
            Path::new("uv.exe"),
            Path::new("C:/Mi tienda"),
            entorno,
            &|_| (),
            &uv.cancelacion,
        )
    }

    #[test]
    fn importa_los_requisitos_con_el_mismo_python() {
        let disco = DiscoSimulado::con(&[("C:/Mi tienda/requirements.txt", "idna")]);
        let uv = Arc::new(UvSimulado::default());
        let entorno = EntornoProyecto {
            tiene_requirements: true,
            version: Some("3.12.7".into()),
            fijada: Some("3.11".into()),
            ..Default::default()
        };
        adoptar(&uv, &disco, &entorno).unwrap();
        let ordenes = uv.ordenes();
        assert!(matches!(&ordenes[0], OrdenUv::Iniciar { paquete, python, .. }
            if paquete == "mi-tienda" && python == "3.12"));
        assert!(matches!(&ordenes[1], OrdenUv::AgregarDesde { archivo, .. }
            if archivo == "requirements.txt"));
        assert_eq!(ordenes.len(), 4);
    }

    #[test]
    fn con_pyproject_solo_prepara_el_entorno() {
        let disco = DiscoSimulado::con(&[("C:/Mi tienda/pyproject.toml", "")]);
        let uv = Arc::new(UvSimulado::default());
        let entorno = EntornoProyecto { tiene_pyproject: true, ..Default::default() };
        adoptar(&uv, &disco, &entorno).unwrap();
        let nombres: Vec<_> = uv.ordenes().iter().map(UvSimulado::nombre).collect();
        assert_eq!(nombres, ["Bloquear", "Sincronizar"]);
    }

    #[test]
    fn si_falla_borra_solo_lo_que_creo() {
        let disco = DiscoSimulado::con(&[
            ("C:/Mi tienda/requirements.txt", "no-existe"),
            ("C:/Mi tienda/.venv/pyvenv.cfg", "mío"),
        ]);
        let copia = disco.clone();
        let uv = UvSimulado::que(move |orden| {
            if let OrdenUv::Iniciar { carpeta, .. } = orden {
                copia.escribir(&carpeta.join("pyproject.toml"), "nuevo").unwrap();
            }
        });
        let uv = Arc::new(uv.con_fallo_en("AgregarDesde", false));
        let entorno = EntornoProyecto { tiene_requirements: true, ..Default::default() };
        assert!(matches!(adoptar(&uv, &disco, &entorno), Err(MotivoFallo::Uv(_))));
        assert_eq!(
            disco.rutas(),
            ["C:/Mi tienda/.venv/pyvenv.cfg", "C:/Mi tienda/requirements.txt"]
        );
    }
}
