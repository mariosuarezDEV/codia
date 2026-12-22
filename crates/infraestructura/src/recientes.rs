use std::path::PathBuf;

use codia_aplicacion::{AlmacenRecientes, FalloDisco};
use codia_dominio::{Reciente, Recientes};
use serde::{Deserialize, Serialize};

use crate::archivos;

#[derive(Serialize, Deserialize)]
struct Registro {
    ruta: PathBuf,
    abierto_en: u64,
    #[serde(default)]
    fijado: bool,
}

pub struct RecientesEnJson(PathBuf);

impl RecientesEnJson {
    pub fn nuevo(ruta: PathBuf) -> Self {
        Self(ruta)
    }
}

impl AlmacenRecientes for RecientesEnJson {
    fn cargar(&self) -> Recientes {
        let registros: Vec<Registro> = archivos::cargar_json(&self.0);
        Recientes::nuevos(registros.into_iter().map(|r| Reciente {
            ruta: r.ruta,
            abierto_en: r.abierto_en,
            fijado: r.fijado,
        }))
    }

    fn guardar(&self, recientes: &Recientes) -> Result<(), FalloDisco> {
        let registros: Vec<_> = recientes
            .lista()
            .iter()
            .map(|r| Registro { ruta: r.ruta.clone(), abierto_en: r.abierto_en, fijado: r.fijado })
            .collect();
        archivos::guardar_json(&self.0, &registros)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_conservan_al_reiniciar() {
        let carpeta = tempfile::tempdir().unwrap();
        let ruta = carpeta.path().join("recientes.json");
        let mut recientes = Recientes::default();
        recientes.registrar("C:/Mi proyecto ñ".into(), 5);
        recientes.alternar_fijado("C:/Mi proyecto ñ".as_ref());
        RecientesEnJson::nuevo(ruta.clone()).guardar(&recientes).unwrap();
        assert_eq!(RecientesEnJson::nuevo(ruta).cargar(), recientes);
    }
}
