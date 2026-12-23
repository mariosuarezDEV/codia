use std::{collections::BTreeMap, path::PathBuf};

use codia_aplicacion::FalloDisco;
use serde::{Deserialize, Serialize};

use crate::archivos;

/// Paquete que se quiere en los proyectos nuevos de un tipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaqueteElegido {
    pub requisito: String,
    #[serde(default)]
    pub desarrollo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Configuracion {
    /// Ruta de `uv.exe` elegida a mano.
    pub uv: Option<PathBuf>,
    /// Última carpeta donde se creó un proyecto.
    pub ubicacion_proyectos: Option<PathBuf>,
    pub fuente: String,
    pub tamaño_fuente: f32,
    pub transparencia: bool,
    /// Da formato y ordena las importaciones de Python al guardar.
    pub formato_al_guardar: bool,
    /// Atajos cambiados por el usuario: acción y combinación de teclas.
    pub atajos: BTreeMap<String, String>,
    /// Última selección de paquetes de cada tipo de proyecto.
    pub paquetes: BTreeMap<String, Vec<PaqueteElegido>>,
}

impl Default for Configuracion {
    fn default() -> Self {
        Self {
            uv: None,
            ubicacion_proyectos: None,
            fuente: "Cascadia Code".into(),
            tamaño_fuente: 14.,
            transparencia: true,
            formato_al_guardar: false,
            atajos: BTreeMap::new(),
            paquetes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AlmacenConfiguracion(PathBuf);

impl AlmacenConfiguracion {
    pub fn nuevo(ruta: PathBuf) -> Self {
        Self(ruta)
    }

    pub fn cargar(&self) -> Configuracion {
        archivos::cargar_json(&self.0)
    }

    pub fn cambiar(&self, cambio: impl FnOnce(&mut Configuracion)) -> Result<(), FalloDisco> {
        let mut configuracion = self.cargar();
        cambio(&mut configuracion);
        archivos::guardar_json(&self.0, &configuracion)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn conserva_lo_que_no_cambia() {
        let carpeta = tempfile::tempdir().unwrap();
        let almacen = AlmacenConfiguracion::nuevo(carpeta.path().join("c.json"));
        assert_eq!(almacen.cargar(), Configuracion::default());
        almacen.cambiar(|c| c.uv = Some("C:/uv.exe".into())).unwrap();
        almacen.cambiar(|c| c.ubicacion_proyectos = Some("C:/p".into())).unwrap();
        assert_eq!(almacen.cargar().uv, Some("C:/uv.exe".into()));
        assert_eq!(almacen.cargar().ubicacion_proyectos, Some("C:/p".into()));
    }
}
