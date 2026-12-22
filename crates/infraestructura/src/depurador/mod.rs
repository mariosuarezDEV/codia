//! Depura con debugpy, que habla el protocolo DAP.

mod sesion;

use std::{
    fs, io,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_aplicacion::{
    AvisarDepuracion, Depuradores, FalloDisco, OpcionesDepuracion, SesionDepuracion,
};

use crate::{archivos::fallo, ayudantes::Ayudantes};

/// debugpy vive en una carpeta de Codia para cada Python. El proyecto no cambia.
pub struct Debugpy {
    ayudantes: Ayudantes,
    carpeta: PathBuf,
}

impl Debugpy {
    pub fn nuevo(herramientas: &Path) -> Self {
        Self { ayudantes: Ayudantes::en(herramientas), carpeta: herramientas.join("depurador") }
    }

    fn nueva(&self, etiqueta: &str) -> PathBuf {
        self.carpeta.join(format!("{etiqueta}.nueva"))
    }
}

fn vaciar(carpeta: &Path) -> Result<(), FalloDisco> {
    match fs::remove_dir_all(carpeta) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(fallo(carpeta, &e)),
        _ => Ok(()),
    }
}

impl Depuradores for Debugpy {
    fn ayudante(&self) -> Result<PathBuf, FalloDisco> {
        self.ayudantes.programa()
    }

    fn instalado(&self, etiqueta: &str) -> Option<PathBuf> {
        let ruta = self.carpeta.join(etiqueta).join("debugpy");
        ruta.join("__main__.py").is_file().then_some(ruta)
    }

    fn preparar_carpeta(&self, etiqueta: &str) -> Result<PathBuf, FalloDisco> {
        let nueva = self.nueva(etiqueta);
        vaciar(&nueva)?;
        fs::create_dir_all(&nueva).map_err(|e| fallo(&nueva, &e))?;
        Ok(nueva)
    }

    fn confirmar(&self, etiqueta: &str) -> Result<(), FalloDisco> {
        let destino = self.carpeta.join(etiqueta);
        vaciar(&destino)?;
        fs::rename(self.nueva(etiqueta), &destino).map_err(|e| fallo(&destino, &e))
    }

    fn puerto_libre(&self) -> io::Result<u16> {
        Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
    }

    fn conectar(
        &self,
        puerto: u16,
        opciones: OpcionesDepuracion,
        avisar: AvisarDepuracion,
    ) -> Arc<dyn SesionDepuracion> {
        Arc::new(sesion::Sesion::nueva(puerto, opciones, self.ayudantes.carpeta(), avisar))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_instalacion_a_medias_no_cuenta() {
        let raiz = tempfile::tempdir().unwrap();
        let debugpy = Debugpy::nuevo(raiz.path());
        let nueva = debugpy.preparar_carpeta("cp-64").unwrap();
        fs::create_dir(nueva.join("debugpy")).unwrap();
        fs::write(nueva.join("debugpy/__main__.py"), "").unwrap();
        assert_eq!(debugpy.instalado("cp-64"), None);
        debugpy.confirmar("cp-64").unwrap();
        assert!(debugpy.instalado("cp-64").is_some());
        // Volver a instalarlo reemplaza el que había.
        debugpy.preparar_carpeta("cp-64").unwrap();
        debugpy.confirmar("cp-64").unwrap();
        assert_eq!(debugpy.instalado("cp-64"), None);
        assert_ne!(debugpy.puerto_libre().unwrap(), 0);
    }
}
