//! Guiones de Python que Codia lleva dentro y deja en el disco para poder ejecutarlos.

use std::{
    fs,
    path::{Path, PathBuf},
};

use codia_aplicacion::{FalloDisco, huella};

use crate::archivos;

const PRUEBAS: &str = include_str!("../ayudantes/codia_pruebas.py");
const PROGRAMA: &str = include_str!("../ayudantes/codia_programa.py");

#[derive(Debug, Clone)]
pub struct Ayudantes(PathBuf);

impl Ayudantes {
    pub fn en(herramientas: &Path) -> Self {
        Self(herramientas.join("ayudantes"))
    }

    pub fn carpeta(&self) -> &Path {
        &self.0
    }

    pub fn pruebas(&self) -> Result<PathBuf, FalloDisco> {
        self.dejar("codia_pruebas", PRUEBAS)
    }

    pub fn programa(&self) -> Result<PathBuf, FalloDisco> {
        self.dejar("codia_programa", PROGRAMA)
    }

    /// El nombre lleva la huella: dos versiones de Codia no se pisan y un cambio se nota.
    fn dejar(&self, nombre: &str, texto: &str) -> Result<PathBuf, FalloDisco> {
        let ruta = self.0.join(format!("{nombre}_{:016x}.py", huella(texto.as_bytes())));
        if !fs::read(&ruta).is_ok_and(|actual| actual == texto.as_bytes()) {
            archivos::guardar_atomico(&ruta, texto.as_bytes())?;
        }
        Ok(ruta)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_reponen_si_alguien_los_cambia() {
        let raiz = tempfile::tempdir().unwrap();
        let ayudantes = Ayudantes::en(raiz.path());
        let ruta = ayudantes.pruebas().unwrap();
        fs::write(&ruta, "otra cosa").unwrap();
        assert_eq!(ayudantes.pruebas().unwrap(), ruta);
        assert_eq!(fs::read_to_string(&ruta).unwrap(), PRUEBAS);
        assert_ne!(ayudantes.programa().unwrap(), ruta);
    }
}
