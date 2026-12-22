use std::path::{Path, PathBuf};

use codia_aplicacion::{AlmacenConfianza, FalloDisco};

use crate::archivos;

/// Lista de proyectos de confianza en un archivo JSON.
#[derive(Debug, Clone)]
pub struct ConfianzaEnJson(PathBuf);

impl ConfianzaEnJson {
    pub fn nueva(ruta: PathBuf) -> Self {
        Self(ruta)
    }

    fn cargar(&self) -> Vec<PathBuf> {
        archivos::cargar_json(&self.0)
    }
}

/// Windows no distingue mayúsculas en las rutas.
fn iguales(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

impl AlmacenConfianza for ConfianzaEnJson {
    fn es_de_confianza(&self, proyecto: &Path) -> bool {
        self.cargar().iter().any(|p| iguales(p, proyecto))
    }

    fn cambiar(&self, proyecto: &Path, confiar: bool) -> Result<(), FalloDisco> {
        let mut lista = self.cargar();
        lista.retain(|p| !iguales(p, proyecto));
        if confiar {
            lista.push(proyecto.to_owned());
        }
        archivos::guardar_json(&self.0, &lista)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nadie_es_de_confianza_hasta_que_se_confirma() {
        let raiz = tempfile::tempdir().unwrap();
        let confianza = ConfianzaEnJson::nueva(raiz.path().join("c.json"));
        let proyecto = Path::new("C:/P/Año");
        assert!(!confianza.es_de_confianza(proyecto));
        confianza.cambiar(proyecto, true).unwrap();
        assert!(confianza.es_de_confianza(Path::new("c:/p/AÑO")));
        assert!(!confianza.es_de_confianza(Path::new("C:/P/Año/sub")), "solo ese proyecto");
        confianza.cambiar(proyecto, false).unwrap();
        assert!(!confianza.es_de_confianza(proyecto));
    }
}
