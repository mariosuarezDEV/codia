//! Lectura y escritura de los archivos propios de Codia.

use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::Path,
};

use codia_aplicacion::{CausaDisco, FalloDisco};
use serde::{Serialize, de::DeserializeOwned};

pub fn fallo(ruta: &Path, error: &std::io::Error) -> FalloDisco {
    FalloDisco {
        ruta: ruta.to_owned(),
        detalle: error.to_string(),
        causa: match error.kind() {
            ErrorKind::PermissionDenied => CausaDisco::SinPermiso,
            ErrorKind::AlreadyExists => CausaDisco::YaExiste,
            ErrorKind::NotFound => CausaDisco::NoExiste,
            _ => CausaDisco::Otra,
        },
    }
}

/// Escribe en un archivo temporal y lo renombra: queda la versión anterior o la nueva.
pub fn guardar_atomico(ruta: &Path, contenido: &[u8]) -> Result<(), FalloDisco> {
    let guardar = || {
        let carpeta = ruta.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(carpeta)?;
        let mut temporal = tempfile::NamedTempFile::new_in(carpeta)?;
        temporal.write_all(contenido)?;
        temporal.as_file().sync_all()?;
        temporal.persist(ruta).map_err(|e| e.error)?;
        Ok(())
    };
    guardar().map_err(|e| fallo(ruta, &e))
}

pub fn guardar_json(ruta: &Path, valor: &impl Serialize) -> Result<(), FalloDisco> {
    let texto = serde_json::to_vec_pretty(valor).map_err(|e| fallo(ruta, &e.into()))?;
    guardar_atomico(ruta, &texto)
}

/// Si el archivo está dañado, lo aparta con otro nombre y empieza de cero.
pub fn cargar_json<T: DeserializeOwned + Default>(ruta: &Path) -> T {
    let texto = match fs::read(ruta) {
        Ok(texto) => texto,
        Err(error) => {
            if error.kind() != ErrorKind::NotFound {
                log::warn!("No se pudo leer {}: {error}", ruta.display());
            }
            return T::default();
        }
    };
    serde_json::from_slice(&texto).unwrap_or_else(|error| {
        let apartado = ruta.with_extension("json.dañado");
        log::warn!("{} está dañado ({error}); se aparta", ruta.display());
        if let Err(error) = fs::rename(ruta, &apartado) {
            log::warn!("No se pudo apartar: {error}");
        }
        T::default()
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn guarda_reemplaza_y_no_deja_temporales() {
        let carpeta = tempfile::tempdir().unwrap();
        let ruta = carpeta.path().join("sub/datos.json");
        guardar_json(&ruta, &vec![1]).unwrap();
        guardar_json(&ruta, &vec![1, 2]).unwrap();
        assert_eq!(cargar_json::<Vec<i32>>(&ruta), [1, 2]);
        assert_eq!(fs::read_dir(ruta.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn aparta_un_archivo_danado() {
        let carpeta = tempfile::tempdir().unwrap();
        let ruta = carpeta.path().join("datos.json");
        fs::write(&ruta, "{a medias").unwrap();
        assert!(cargar_json::<Vec<i32>>(&ruta).is_empty());
        assert!(!ruta.exists());
        assert_eq!(fs::read_dir(carpeta.path()).unwrap().count(), 1);
    }

    #[test]
    fn informa_si_no_puede_guardar() {
        let carpeta = tempfile::tempdir().unwrap();
        let archivo = carpeta.path().join("archivo");
        fs::write(&archivo, "").unwrap();
        assert!(guardar_atomico(&archivo.join("dentro.json"), b"x").is_err());
    }
}
