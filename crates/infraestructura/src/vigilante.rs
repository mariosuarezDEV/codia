use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};

use codia_aplicacion::{CausaDisco, FalloDisco, Vigilante};
use notify::{EventKind, RecursiveMode, Watcher as _};

use crate::archivos_proyecto::es_temporal;

/// Un cambio suele producir varios avisos seguidos: se espera a que terminen…
const CALMA: Duration = Duration::from_millis(80);
/// …pero no más de esto, para que el árbol no se quede atrás durante una instalación.
const ESPERA_MAXIMA: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, Default)]
pub struct VigilanteDeWindows;

impl Vigilante for VigilanteDeWindows {
    fn vigilar(
        &self,
        carpeta: &Path,
        avisar: Box<dyn Fn(Vec<PathBuf>) + Send>,
    ) -> Result<Box<dyn Send>, FalloDisco> {
        let (enviar, recibir) = mpsc::channel::<Vec<PathBuf>>();
        let raiz = carpeta.to_owned();
        let vigilante = notify::recommended_watcher(move |evento: notify::Result<_>| {
            let rutas = match evento {
                Ok(notify::Event { kind: EventKind::Access(_), .. }) => return,
                // Windows perdió avisos por exceso de cambios: hay que revisarlo todo.
                Ok(evento) if evento.need_rescan() => vec![raiz.clone()],
                Ok(evento) => evento.paths,
                Err(error) => {
                    log::warn!("Vigilancia: {error}");
                    vec![raiz.clone()]
                }
            };
            _ = enviar.send(rutas);
        })
        .and_then(|mut v| v.watch(carpeta, RecursiveMode::Recursive).map(|()| v))
        .map_err(|e| FalloDisco {
            ruta: carpeta.to_owned(),
            detalle: e.to_string(),
            causa: CausaDisco::Otra,
        })?;
        // El hilo termina solo cuando se descarta el vigilante y con él `enviar`.
        std::thread::Builder::new()
            .name("vigilante".into())
            .spawn(move || agrupar(&recibir, &*avisar))
            .map_err(|e| crate::archivos::fallo(carpeta, &e))?;
        Ok(Box::new(vigilante))
    }
}

fn agrupar(recibir: &mpsc::Receiver<Vec<PathBuf>>, avisar: &dyn Fn(Vec<PathBuf>)) {
    while let Ok(primeras) = recibir.recv() {
        let mut rutas: BTreeSet<PathBuf> = primeras.into_iter().collect();
        let limite = Instant::now() + ESPERA_MAXIMA;
        let mut terminado = false;
        while !terminado {
            let espera = CALMA.min(limite.saturating_duration_since(Instant::now()));
            match recibir.recv_timeout(espera) {
                Ok(mas) if Instant::now() < limite => rutas.extend(mas),
                Ok(mas) => {
                    rutas.extend(mas);
                    terminado = true;
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    terminado = true;
                }
            }
        }
        rutas.retain(|ruta| !es_temporal(ruta) && !es_interna_de_git(ruta));
        if !rutas.is_empty() {
            avisar(rutas.into_iter().collect());
        }
    }
}

/// Datos de Git que no dicen nada nuevo de la rama ni de los cambios preparados. Llegan
/// muchísimos en cada operación.
fn es_interna_de_git(ruta: &Path) -> bool {
    let mut partes = ruta.components().skip_while(|parte| parte.as_os_str() != ".git").skip(1);
    let Some(primera) = partes.next().and_then(|p| p.as_os_str().to_str()) else { return false };
    ruta.extension().is_some_and(|e| e == "lock")
        || matches!(primera, "objects" | "logs" | "hooks" | "lfs" | "gc.pid" | "COMMIT_EDITMSG")
        || primera.starts_with("fsmonitor")
}

#[cfg(test)]
mod pruebas {
    use std::fs;

    use super::*;

    #[test]
    fn avisa_en_menos_de_un_segundo_y_agrupa() {
        let raiz = tempfile::tempdir().unwrap();
        fs::create_dir_all(raiz.path().join(".git/objects")).unwrap();
        let (enviar, recibir) = mpsc::channel();
        let avisar = Box::new(move |rutas| _ = enviar.send(rutas));
        let guarda = VigilanteDeWindows.vigilar(raiz.path(), avisar).unwrap();
        fs::write(raiz.path().join(".git/objects/1"), "").unwrap();
        fs::write(raiz.path().join(".git/index.lock"), "").unwrap();
        fs::write(raiz.path().join(".git/HEAD"), "").unwrap();
        let inicio = Instant::now();
        fs::write(raiz.path().join("a.py"), "1").unwrap();
        fs::write(raiz.path().join("b.py"), "2").unwrap();
        let mut vistas = BTreeSet::new();
        let esperadas = ["a.py", "b.py", ".git/HEAD"];
        while !esperadas.iter().all(|n| vistas.contains(&raiz.path().join(n))) {
            let rutas: Vec<PathBuf> = recibir.recv_timeout(Duration::from_secs(1)).unwrap();
            vistas.extend(rutas);
        }
        assert!(inicio.elapsed() < Duration::from_secs(1));
        for interna in [".git/objects/1", ".git/index.lock"] {
            assert!(!vistas.contains(&raiz.path().join(interna)), "{interna}");
        }
        drop(guarda);
        // Al soltarlo, el hilo termina y con él el canal.
        while recibir.recv_timeout(Duration::from_secs(2)).is_ok() {}
        assert_eq!(recibir.recv_timeout(Duration::ZERO), Err(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn falla_si_la_carpeta_no_existe() {
        let raiz = tempfile::tempdir().unwrap();
        let no_existe = raiz.path().join("no");
        assert!(VigilanteDeWindows.vigilar(&no_existe, Box::new(|_| {})).is_err());
    }
}
