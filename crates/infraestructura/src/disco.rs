use std::{
    fs, io,
    path::{Path, PathBuf},
};

use codia_aplicacion::{
    EstadoCarpeta, FalloDisco, LectorProyectos, ResumenProyecto, SistemaArchivos,
};

use crate::archivos::fallo;

/// El sistema de archivos real.
#[derive(Debug, Clone, Copy, Default)]
pub struct Disco;

impl SistemaArchivos for Disco {
    fn estado(&self, carpeta: &Path) -> Result<EstadoCarpeta, FalloDisco> {
        match fs::metadata(carpeta) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(EstadoCarpeta::NoExiste),
            Err(e) => return Err(fallo(carpeta, &e)),
            Ok(datos) if !datos.is_dir() => return Ok(EstadoCarpeta::NoEsCarpeta),
            Ok(_) => {}
        }
        if carpeta.join("pyproject.toml").exists() {
            return Ok(EstadoCarpeta::ConProyecto);
        }
        let mut contenido = fs::read_dir(carpeta).map_err(|e| fallo(carpeta, &e))?;
        Ok(match contenido.next() {
            Some(_) => EstadoCarpeta::ConArchivos,
            None => EstadoCarpeta::Vacia,
        })
    }

    fn crear_carpeta(&self, carpeta: &Path) -> Result<(), FalloDisco> {
        fs::create_dir_all(carpeta).map_err(|e| fallo(carpeta, &e))
    }

    fn leer(&self, ruta: &Path) -> Result<Option<String>, FalloDisco> {
        match fs::read_to_string(ruta) {
            Ok(texto) => Ok(Some(texto)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(fallo(ruta, &e)),
        }
    }

    fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco> {
        if destino.exists() {
            return Err(fallo(destino, &io::ErrorKind::AlreadyExists.into()));
        }
        fs::rename(origen, destino).map_err(|e| fallo(origen, &e))
    }

    fn borrar_archivo(&self, ruta: &Path) -> Result<(), FalloDisco> {
        match fs::remove_file(ruta) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(fallo(ruta, &e)),
            _ => Ok(()),
        }
    }

    fn escribir(&self, ruta: &Path, contenido: &str) -> Result<(), FalloDisco> {
        crate::archivos::guardar_atomico(ruta, contenido.as_bytes())
    }

    fn vaciar(&self, carpeta: &Path, borrar_carpeta: bool) -> Result<(), FalloDisco> {
        let vaciar = || -> io::Result<()> {
            if borrar_carpeta {
                return fs::remove_dir_all(carpeta);
            }
            let contenido: Vec<PathBuf> =
                fs::read_dir(carpeta)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>()?;
            for ruta in contenido {
                // `symlink_metadata` no sigue enlaces: nunca se borra fuera de la carpeta.
                if fs::symlink_metadata(&ruta)?.is_dir() {
                    fs::remove_dir_all(ruta)?;
                } else {
                    fs::remove_file(ruta)?;
                }
            }
            Ok(())
        };
        vaciar().map_err(|e| fallo(carpeta, &e))
    }
}

impl LectorProyectos for Disco {
    fn resumir(&self, carpeta: &Path) -> ResumenProyecto {
        ResumenProyecto {
            tiene_pyproject: carpeta.join("pyproject.toml").is_file(),
            tiene_entorno: carpeta.join(".venv").join("pyvenv.cfg").is_file(),
            python: fs::read_to_string(carpeta.join(".python-version"))
                .ok()
                .and_then(|texto| texto.lines().next().map(|l| l.trim().to_owned()))
                .filter(|version| !version.is_empty()),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn distingue_los_estados_de_una_carpeta() {
        let raiz = tempfile::tempdir().unwrap();
        let carpeta = raiz.path().join("p");
        let estado = || Disco.estado(&carpeta).unwrap();
        assert_eq!(estado(), EstadoCarpeta::NoExiste);
        Disco.crear_carpeta(&carpeta).unwrap();
        assert_eq!(estado(), EstadoCarpeta::Vacia);
        Disco.escribir(&carpeta.join("src/a.py"), "x = 1\n").unwrap();
        assert_eq!(estado(), EstadoCarpeta::ConArchivos);
        Disco.escribir(&carpeta.join("pyproject.toml"), "").unwrap();
        assert_eq!(estado(), EstadoCarpeta::ConProyecto);
        assert_eq!(
            Disco.estado(&carpeta.join("pyproject.toml")).unwrap(),
            EstadoCarpeta::NoEsCarpeta
        );
    }

    #[test]
    fn resume_un_proyecto_sin_ejecutar_nada() {
        let raiz = tempfile::tempdir().unwrap();
        assert_eq!(Disco.resumir(raiz.path()), ResumenProyecto::default());
        for (ruta, texto) in
            [("pyproject.toml", ""), (".venv/pyvenv.cfg", ""), (".python-version", "3.15\n")]
        {
            Disco.escribir(&raiz.path().join(ruta), texto).unwrap();
        }
        let resumen = Disco.resumir(raiz.path());
        assert!(resumen.tiene_pyproject && resumen.tiene_entorno);
        assert_eq!(resumen.python.as_deref(), Some("3.15"));
    }

    #[test]
    fn mueve_sin_pisar_y_borra_sin_quejarse() {
        let raiz = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| raiz.path().join(n));
        Disco.escribir(&a.join("x"), "1").unwrap();
        Disco.escribir(&b.join("x"), "2").unwrap();
        assert!(Disco.mover(&a, &b).is_err());
        Disco.mover(&a, &c).unwrap();
        assert_eq!(Disco.leer(&c.join("x")).unwrap().as_deref(), Some("1"));
        assert_eq!(Disco.leer(&a.join("x")).unwrap(), None);
        Disco.borrar_archivo(&c.join("x")).unwrap();
        Disco.borrar_archivo(&c.join("x")).unwrap();
        // Con algo abierto dentro, Windows no deja mover la carpeta.
        let _abierto = fs::File::open(b.join("x")).unwrap();
        let fallo = Disco.mover(&b, &a).unwrap_err();
        assert_eq!(fallo.causa, codia_aplicacion::CausaDisco::SinPermiso);
    }

    #[test]
    fn vacia_conservando_o_no_la_carpeta() {
        let raiz = tempfile::tempdir().unwrap();
        let carpeta = raiz.path().join("p");
        Disco.escribir(&carpeta.join("src/a.py"), "").unwrap();
        Disco.escribir(&carpeta.join("b.py"), "").unwrap();
        Disco.vaciar(&carpeta, false).unwrap();
        assert_eq!(Disco.estado(&carpeta).unwrap(), EstadoCarpeta::Vacia);
        Disco.vaciar(&carpeta, true).unwrap();
        assert_eq!(Disco.estado(&carpeta).unwrap(), EstadoCarpeta::NoExiste);
        assert!(Disco.vaciar(&carpeta, true).is_err());
    }
}
