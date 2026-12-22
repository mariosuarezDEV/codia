use std::path::{Path, PathBuf};

use codia_aplicacion::{ArchivoHallado, Buscador, Cancelacion, lineas_halladas};
use codia_dominio::{Formato, Lenguaje, Patron};
use ignore::WalkBuilder;

use crate::archivos_proyecto::es_temporal;

/// Un archivo mayor casi nunca es código y haría lenta la búsqueda.
const TAMAÑO_MAXIMO: u64 = 5 * 1024 * 1024;
const OMITIDAS: [&str; 4] = [".git", ".venv", "__pycache__", "node_modules"];

#[derive(Debug, Clone, Copy, Default)]
pub struct BuscadorEnDisco;

fn recorrer(raiz: &Path, cancelacion: &Cancelacion, mut hallar: impl FnMut(PathBuf) -> bool) {
    let recorrido = WalkBuilder::new(raiz)
        // Los archivos como `.env` o `.gitignore` también son del proyecto.
        .hidden(false)
        // `.gitignore` cuenta aunque el proyecto no use git, y el de fuera no.
        .require_git(false)
        .parents(false)
        .git_global(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|e| !OMITIDAS.iter().any(|o| e.file_name() == *o))
        .build();
    for entrada in recorrido {
        if cancelacion.cancelada() {
            return;
        }
        match entrada {
            Ok(entrada) if entrada.file_type().is_some_and(|t| t.is_file()) => {
                let ruta = entrada.into_path();
                if !es_temporal(&ruta) && !hallar(ruta) {
                    return;
                }
            }
            Ok(_) => {}
            Err(error) => log::warn!("Búsqueda: {error}"),
        }
    }
}

impl Buscador for BuscadorEnDisco {
    fn archivos(&self, raiz: &Path, cancelacion: &Cancelacion) -> Vec<PathBuf> {
        let mut archivos = vec![];
        recorrer(raiz, cancelacion, |ruta| {
            archivos.push(ruta);
            true
        });
        archivos
    }

    fn buscar(
        &self,
        raiz: &Path,
        patron: &Patron,
        cancelacion: &Cancelacion,
        hallar: &dyn Fn(ArchivoHallado) -> bool,
    ) {
        recorrer(raiz, cancelacion, |ruta| {
            if ruta.metadata().is_ok_and(|m| m.len() > TAMAÑO_MAXIMO) {
                return true;
            }
            let Ok(bytes) = std::fs::read(&ruta) else { return true };
            let es_python = Lenguaje::de(&ruta).es_python();
            let Ok((texto, _)) = Formato::leer(&bytes, es_python) else { return true };
            let lineas = lineas_halladas(&texto, patron);
            lineas.is_empty() || hallar(ArchivoHallado { ruta, lineas })
        });
    }
}

#[cfg(test)]
mod pruebas {
    use std::{fs, sync::Mutex};

    use codia_dominio::Consulta;

    use super::*;

    fn patron(texto: &str) -> Patron {
        Consulta { texto: texto.into(), ..Default::default() }.compilar().unwrap().unwrap()
    }

    #[test]
    fn omite_el_entorno_y_lo_ignorado() {
        let raiz = tempfile::tempdir().unwrap();
        for (ruta, texto) in [
            (".gitignore", "salida/\n*.log\n"),
            ("main.py", "clave = 1\n"),
            (".env", "clave=2\n"),
            ("src/a.py", "\n  clave\r\nCLAVE clave\n"),
            ("salida/b.py", "clave"),
            ("c.log", "clave"),
            (".venv/lib/d.py", "clave"),
            (".git/config", "clave"),
            ("e.bin", "clave\0"),
        ] {
            let ruta = raiz.path().join(ruta);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(ruta, texto).unwrap();
        }
        let relativas = |rutas: Vec<PathBuf>| -> Vec<String> {
            let quitar = |r: &PathBuf| r.strip_prefix(raiz.path()).unwrap().to_owned();
            rutas.iter().map(|r| quitar(r).to_string_lossy().replace('\\', "/")).collect()
        };
        let cancelacion = Cancelacion::default();
        let archivos = relativas(BuscadorEnDisco.archivos(raiz.path(), &cancelacion));
        assert_eq!(archivos, [".env", ".gitignore", "e.bin", "main.py", "src/a.py"]);

        let hallados = Mutex::new(vec![]);
        let hallar = |h| {
            hallados.lock().unwrap().push(h);
            true
        };
        BuscadorEnDisco.buscar(raiz.path(), &patron("clave"), &cancelacion, &hallar);
        let hallados = hallados.into_inner().unwrap();
        assert_eq!(
            relativas(hallados.iter().map(|h| h.ruta.clone()).collect()),
            [".env", "main.py", "src/a.py"]
        );
        let lineas = &hallados[2].lineas;
        assert_eq!(lineas.iter().map(|l| l.numero).collect::<Vec<_>>(), [1, 2, 2]);
        assert_eq!((lineas[0].texto.as_str(), lineas[0].en_texto.clone()), ("clave", 0..5));
        assert_eq!(lineas[2].en_texto, 6..11);

        cancelacion.cancelar();
        assert!(BuscadorEnDisco.archivos(raiz.path(), &cancelacion).is_empty());
    }
}
