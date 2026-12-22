use std::{
    fs::{self, OpenOptions},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
};

use codia_aplicacion::{ArchivosProyecto, CausaDisco, Elemento, FalloDisco};

use crate::{archivos::fallo, windows_api};

/// Comienzo del nombre de los temporales de guardado. El árbol y la vigilancia los omiten.
const TEMPORAL: &str = ".codia-tmp-";

pub fn es_temporal(ruta: &Path) -> bool {
    ruta.file_name().is_some_and(|n| n.to_string_lossy().starts_with(TEMPORAL))
}

/// Archivos del usuario en el disco real.
#[derive(Debug, Clone, Copy, Default)]
pub struct ArchivosEnDisco;

impl ArchivosEnDisco {
    fn guardar(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
        // Si es un enlace, se guarda en el archivo al que apunta y el enlace se conserva.
        let real = match fs::canonicalize(ruta) {
            Ok(real) => real,
            Err(e) if e.kind() == io::ErrorKind::NotFound => std::path::absolute(ruta)?,
            Err(e) => return Err(e),
        };
        let carpeta = real.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let mut temporal = tempfile::Builder::new().prefix(TEMPORAL).tempfile_in(carpeta)?;
        temporal.write_all(contenido)?;
        temporal.as_file().sync_all()?;
        // Windows solo puede reemplazar archivos cerrados.
        let temporal = temporal.into_temp_path();
        if !windows_api::reemplazar(&real, &temporal)? {
            temporal.persist_noclobber(&real).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

impl ArchivosProyecto for ArchivosEnDisco {
    fn listar(&self, carpeta: &Path) -> Result<Vec<Elemento>, FalloDisco> {
        let leer = || -> io::Result<Vec<Elemento>> {
            let mut elementos = vec![];
            for entrada in fs::read_dir(carpeta)? {
                let ruta = entrada?.path();
                if es_temporal(&ruta) || ruta.file_name().is_some_and(|n| n == ".git") {
                    continue;
                }
                // `is_dir` sigue los enlaces: un enlace a una carpeta se abre como carpeta.
                elementos.push(Elemento { es_carpeta: ruta.is_dir(), ruta });
            }
            Ok(elementos)
        };
        let mut elementos = leer().map_err(|e| fallo(carpeta, &e))?;
        elementos.sort_by_cached_key(|e| {
            let nombre = e.ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
            (!e.es_carpeta, nombre.to_lowercase(), nombre)
        });
        Ok(elementos)
    }

    fn leer(&self, ruta: &Path, maximo: u64) -> Result<Vec<u8>, FalloDisco> {
        let mut contenido = vec![];
        fs::File::open(ruta)
            .and_then(|archivo| archivo.take(maximo + 1).read_to_end(&mut contenido))
            .map_err(|e| fallo(ruta, &e))?;
        if contenido.len() as u64 > maximo {
            return Err(FalloDisco {
                ruta: ruta.to_owned(),
                detalle: format!("supera {} MB", maximo / 1024 / 1024),
                causa: CausaDisco::MuyGrande,
            });
        }
        Ok(contenido)
    }

    fn guardar(&self, ruta: &Path, contenido: &[u8]) -> Result<(), FalloDisco> {
        Self::guardar(ruta, contenido).map_err(|e| fallo(ruta, &e))
    }

    fn crear_archivo(&self, ruta: &Path) -> Result<(), FalloDisco> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(ruta)
            .map(|_| ())
            .map_err(|e| fallo(ruta, &e))
    }

    fn crear_carpeta_nueva(&self, ruta: &Path) -> Result<(), FalloDisco> {
        fs::create_dir(ruta).map_err(|e| fallo(ruta, &e))
    }

    fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco> {
        // `rename` sobrescribiría el destino. Cambiar solo mayúsculas sí es válido.
        let mismo = || -> io::Result<bool> {
            let iguales = |a: &Path, b: &Path| a.as_os_str().eq_ignore_ascii_case(b.as_os_str());
            Ok(iguales(origen, destino)
                || (origen.to_string_lossy().to_lowercase()
                    == destino.to_string_lossy().to_lowercase()
                    && fs::canonicalize(origen)? == fs::canonicalize(destino)?))
        };
        let ocupado = fs::symlink_metadata(destino).is_ok();
        if ocupado && !mismo().unwrap_or(false) {
            return Err(fallo(destino, &io::ErrorKind::AlreadyExists.into()));
        }
        fs::rename(origen, destino).map_err(|e| fallo(origen, &e))
    }

    fn enviar_a_papelera(&self, ruta: &Path) -> Result<(), FalloDisco> {
        let ruta_absoluta: PathBuf = std::path::absolute(ruta).map_err(|e| fallo(ruta, &e))?;
        match windows_api::enviar_a_papelera(&ruta_absoluta) {
            Ok(true) => Ok(()),
            Ok(false) => Err(FalloDisco {
                ruta: ruta.to_owned(),
                detalle: String::new(),
                causa: CausaDisco::Rechazada,
            }),
            Err(e) => Err(fallo(ruta, &e)),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use std::{
        os::windows::fs::MetadataExt as _,
        process::Command,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    use super::*;

    const DISCO: ArchivosEnDisco = ArchivosEnDisco;

    fn nombres(carpeta: &Path) -> Vec<String> {
        let listado = DISCO.listar(carpeta).unwrap();
        listado.iter().map(|e| e.ruta.file_name().unwrap().to_string_lossy().into()).collect()
    }

    #[test]
    fn lista_carpetas_primero_y_omite_lo_interno() {
        let raiz = tempfile::tempdir().unwrap();
        for carpeta in ["src", ".git", "Datos"] {
            fs::create_dir(raiz.path().join(carpeta)).unwrap();
        }
        for archivo in ["b.py", "A.py", ".codia-tmp-x"] {
            fs::write(raiz.path().join(archivo), "").unwrap();
        }
        assert_eq!(nombres(raiz.path()), ["Datos", "src", "A.py", "b.py"]);
        assert!(DISCO.listar(&raiz.path().join("no")).is_err());
    }

    #[test]
    fn guarda_en_rutas_dificiles() {
        let raiz = tempfile::tempdir().unwrap();
        // Más de 260 caracteres, con espacios y acentos.
        let mut carpeta = raiz.path().join("Año nuevo ñ");
        while carpeta.as_os_str().len() < 300 {
            carpeta.push("carpeta con espacios y acentos áéíóú");
        }
        fs::create_dir_all(&carpeta).unwrap();
        let ruta = carpeta.join("código 日本.py");
        DISCO.crear_archivo(&ruta).unwrap();
        ArchivosProyecto::guardar(&DISCO, &ruta, b"uno").unwrap();
        ArchivosProyecto::guardar(&DISCO, &ruta, b"dos").unwrap();
        assert_eq!(DISCO.leer(&ruta, 10).unwrap(), b"dos");
        let nueva = carpeta.join("otro.py");
        DISCO.mover(&ruta, &nueva).unwrap();
        assert_eq!(nombres(&carpeta), ["otro.py"], "sin temporales");
        DISCO.enviar_a_papelera(&nueva).unwrap();
        assert!(!nueva.exists());
    }

    #[test]
    fn guardar_conserva_la_fecha_de_creacion() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta = raiz.path().join("a.py");
        fs::write(&ruta, "uno").unwrap();
        let creado = fs::metadata(&ruta).unwrap().created().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        ArchivosProyecto::guardar(&DISCO, &ruta, b"dos").unwrap();
        assert_eq!(fs::metadata(&ruta).unwrap().created().unwrap(), creado);
    }

    #[test]
    fn no_guarda_en_un_archivo_de_solo_lectura() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta = raiz.path().join("a.py");
        fs::write(&ruta, "uno").unwrap();
        let permisos = |solo_lectura| {
            let mut permisos = fs::metadata(&ruta).unwrap().permissions();
            permisos.set_readonly(solo_lectura);
            fs::set_permissions(&ruta, permisos).unwrap();
        };
        permisos(true);
        let error = ArchivosProyecto::guardar(&DISCO, &ruta, b"dos").unwrap_err();
        assert_eq!(error.causa, CausaDisco::SinPermiso, "{error}");
        assert_eq!(fs::read(&ruta).unwrap(), b"uno");
        assert_eq!(nombres(raiz.path()), ["a.py"]);
        permisos(false);
    }

    #[test]
    fn guardar_conserva_permisos_y_atributos() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta = raiz.path().join("a.py");
        fs::write(&ruta, "a").unwrap();
        let ordenar = |programa: &str, argumentos: &[&str]| {
            let salida = Command::new(programa).arg(&ruta).args(argumentos).output().unwrap();
            assert!(salida.status.success());
            salida.stdout
        };
        // Sin herencia y con permiso para todos: distinto de lo que hereda un archivo nuevo.
        ordenar("icacls", &["/inheritance:r", "/grant", "*S-1-1-0:F"]);
        let oculto = Command::new("attrib").arg("+h").arg(&ruta).status().unwrap();
        assert!(oculto.success());
        let permisos = ordenar("icacls", &[]);
        ArchivosProyecto::guardar(&DISCO, &ruta, b"b").unwrap();
        assert_eq!(fs::read(&ruta).unwrap(), b"b");
        assert_eq!(ordenar("icacls", &[]), permisos);
        assert_ne!(fs::metadata(&ruta).unwrap().file_attributes() & 2, 0, "sigue oculto");
    }

    /// Mientras se guarda sin parar, quien lea debe ver siempre una versión completa.
    #[test]
    fn nunca_se_ve_un_archivo_a_medias() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta = raiz.path().join("a.py");
        let versiones = [vec![b'a'; 300_000], vec![b'b'; 200_000]];
        fs::write(&ruta, &versiones[0]).unwrap();
        let fin = Arc::new(AtomicBool::new(false));
        let lector = std::thread::spawn({
            let (ruta, fin, versiones) = (ruta.clone(), fin.clone(), versiones.clone());
            move || {
                let mut lecturas = 0;
                while !fin.load(Ordering::Relaxed) {
                    let leido = fs::read(&ruta).unwrap();
                    assert!(versiones.contains(&leido), "{} bytes", leido.len());
                    lecturas += 1;
                }
                lecturas
            }
        });
        for i in 0..60 {
            ArchivosProyecto::guardar(&DISCO, &ruta, &versiones[i % 2]).unwrap();
        }
        fin.store(true, Ordering::Relaxed);
        assert!(lector.join().unwrap() > 0);
    }

    #[test]
    fn mueve_sin_sobrescribir() {
        let raiz = tempfile::tempdir().unwrap();
        let en = |nombre: &str| raiz.path().join(nombre);
        fs::write(en("a.py"), "a").unwrap();
        fs::write(en("b.py"), "b").unwrap();
        assert_eq!(DISCO.mover(&en("a.py"), &en("b.py")).unwrap_err().causa, CausaDisco::YaExiste);
        assert_eq!(fs::read(en("b.py")).unwrap(), b"b");
        DISCO.mover(&en("a.py"), &en("A.py")).unwrap();
        assert_eq!(nombres(raiz.path()), ["A.py", "b.py"]);
        assert_eq!(DISCO.crear_archivo(&en("b.py")).unwrap_err().causa, CausaDisco::YaExiste);
        assert!(DISCO.crear_carpeta_nueva(&en("b.py")).is_err());
    }

    #[test]
    fn limita_el_tamaño() {
        let raiz = tempfile::tempdir().unwrap();
        let ruta = raiz.path().join("a.txt");
        fs::write(&ruta, "12345").unwrap();
        assert_eq!(DISCO.leer(&ruta, 5).unwrap(), b"12345");
        assert_eq!(DISCO.leer(&ruta, 4).unwrap_err().causa, CausaDisco::MuyGrande);
    }
}
