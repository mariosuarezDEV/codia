use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{NombreInvalido, validar_nombre, validar_paquete};
use thiserror::Error;

use crate::{ArchivosProyecto, FalloDisco};

/// Crea, renombra, mueve y elimina dentro de un proyecto.
pub struct GestionArchivos {
    archivos: Arc<dyn ArchivosProyecto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloGestion {
    #[error(transparent)]
    Nombre(#[from] NombreInvalido),
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    #[error("una carpeta no se puede mover dentro de sí misma")]
    DentroDeSiMisma,
}

impl GestionArchivos {
    pub fn nueva(archivos: Arc<dyn ArchivosProyecto>) -> Self {
        Self { archivos }
    }

    pub fn crear_archivo(&self, carpeta: &Path, nombre: &str) -> Result<PathBuf, FalloGestion> {
        let ruta = carpeta.join(validar_nombre(nombre)?);
        self.archivos.crear_archivo(&ruta)?;
        Ok(ruta)
    }

    pub fn crear_carpeta(&self, carpeta: &Path, nombre: &str) -> Result<PathBuf, FalloGestion> {
        let ruta = carpeta.join(validar_nombre(nombre)?);
        self.archivos.crear_carpeta_nueva(&ruta)?;
        Ok(ruta)
    }

    /// Crea una carpeta importable con su `__init__.py`. Devuelve la ruta de la carpeta.
    pub fn crear_paquete(&self, carpeta: &Path, nombre: &str) -> Result<PathBuf, FalloGestion> {
        let ruta = carpeta.join(validar_paquete(nombre)?);
        self.archivos.crear_carpeta_nueva(&ruta)?;
        self.archivos.crear_archivo(&ruta.join("__init__.py"))?;
        Ok(ruta)
    }

    pub fn renombrar(&self, ruta: &Path, nombre: &str) -> Result<PathBuf, FalloGestion> {
        self.trasladar(ruta, ruta.with_file_name(validar_nombre(nombre)?))
    }

    pub fn mover(&self, ruta: &Path, carpeta: &Path) -> Result<PathBuf, FalloGestion> {
        if carpeta.starts_with(ruta) {
            return Err(FalloGestion::DentroDeSiMisma);
        }
        self.trasladar(ruta, carpeta.join(ruta.file_name().unwrap_or_default()))
    }

    fn trasladar(&self, ruta: &Path, destino: PathBuf) -> Result<PathBuf, FalloGestion> {
        if destino != ruta {
            self.archivos.mover(ruta, &destino)?;
        }
        Ok(destino)
    }

    pub fn eliminar(&self, ruta: &Path) -> Result<(), FalloDisco> {
        self.archivos.enviar_a_papelera(ruta)
    }
}

#[cfg(test)]
pub mod pruebas {
    use std::{collections::BTreeMap, sync::Mutex};

    use super::*;
    use crate::{CausaDisco, Elemento};

    /// Archivos en memoria. Las carpetas tienen contenido `None`.
    #[derive(Default)]
    pub struct EnMemoria(Mutex<BTreeMap<PathBuf, Option<Vec<u8>>>>);

    impl EnMemoria {
        pub fn poner(&self, ruta: &str, texto: &str) {
            self.0.lock().unwrap().insert(ruta.into(), Some(texto.into()));
        }

        pub fn quitar(&self, ruta: &str) {
            self.0.lock().unwrap().remove(Path::new(ruta));
        }

        pub fn texto(&self, ruta: &str) -> String {
            let archivos = self.0.lock().unwrap();
            String::from_utf8(archivos[Path::new(ruta)].clone().unwrap()).unwrap()
        }

        fn existe(&self, ruta: &str) -> bool {
            self.0.lock().unwrap().contains_key(Path::new(ruta))
        }

        fn nuevo(&self, ruta: &Path, valor: Option<Vec<u8>>) -> Result<(), FalloDisco> {
            let mut archivos = self.0.lock().unwrap();
            if archivos.contains_key(ruta) {
                return Err(fallo(ruta, CausaDisco::YaExiste));
            }
            archivos.insert(ruta.into(), valor);
            Ok(())
        }
    }

    fn fallo(ruta: &Path, causa: CausaDisco) -> FalloDisco {
        FalloDisco { ruta: ruta.into(), detalle: String::new(), causa }
    }

    impl ArchivosProyecto for EnMemoria {
        fn listar(&self, _: &Path) -> Result<Vec<Elemento>, FalloDisco> {
            Ok(vec![])
        }

        fn leer(&self, ruta: &Path, _: u64) -> Result<Vec<u8>, FalloDisco> {
            let archivos = self.0.lock().unwrap();
            archivos.get(ruta).cloned().flatten().ok_or(fallo(ruta, CausaDisco::NoExiste))
        }

        fn guardar(&self, ruta: &Path, contenido: &[u8]) -> Result<(), FalloDisco> {
            self.0.lock().unwrap().insert(ruta.into(), Some(contenido.into()));
            Ok(())
        }

        fn crear_archivo(&self, ruta: &Path) -> Result<(), FalloDisco> {
            self.nuevo(ruta, Some(vec![]))
        }

        fn crear_carpeta_nueva(&self, ruta: &Path) -> Result<(), FalloDisco> {
            self.nuevo(ruta, None)
        }

        fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco> {
            let valor = self.0.lock().unwrap().get(origen).cloned();
            self.nuevo(destino, valor.ok_or(fallo(origen, CausaDisco::NoExiste))?)?;
            self.0.lock().unwrap().remove(origen);
            Ok(())
        }

        fn enviar_a_papelera(&self, ruta: &Path) -> Result<(), FalloDisco> {
            let quitado = self.0.lock().unwrap().remove(ruta);
            quitado.map(|_| ()).ok_or(fallo(ruta, CausaDisco::NoExiste))
        }
    }

    fn preparar() -> (Arc<EnMemoria>, GestionArchivos) {
        let disco = Arc::new(EnMemoria::default());
        (disco.clone(), GestionArchivos::nueva(disco))
    }

    #[test]
    fn crea_archivos_carpetas_y_paquetes() {
        let (disco, gestion) = preparar();
        let raiz = Path::new("p");
        assert_eq!(gestion.crear_archivo(raiz, " a.py "), Ok("p/a.py".into()));
        assert_eq!(gestion.crear_carpeta(raiz, "mis datos"), Ok("p/mis datos".into()));
        assert_eq!(gestion.crear_paquete(raiz, "ventas"), Ok("p/ventas".into()));
        assert!(disco.existe("p/ventas/__init__.py"));
        assert_eq!(
            gestion.crear_paquete(raiz, "mis-ventas"),
            Err(NombreInvalido::NoImportable.into())
        );
        assert!(!disco.existe("p/mis-ventas"));
        assert!(matches!(gestion.crear_archivo(raiz, "a.py"), Err(FalloGestion::Disco(_))));
        assert!(matches!(gestion.crear_archivo(raiz, "a/b"), Err(FalloGestion::Nombre(_))));
    }

    #[test]
    fn renombra_mueve_y_elimina_sin_sobrescribir() {
        let (disco, gestion) = preparar();
        disco.poner("p/a.py", "a");
        disco.poner("p/b.py", "b");
        let a = Path::new("p/a.py");
        assert!(gestion.renombrar(a, "b.py").is_err());
        assert_eq!(gestion.renombrar(a, "a.py"), Ok("p/a.py".into()), "mismo nombre");
        assert_eq!(gestion.renombrar(a, "c.py"), Ok("p/c.py".into()));
        assert_eq!(gestion.mover(Path::new("p/c.py"), Path::new("p/sub")), Ok("p/sub/c.py".into()));
        assert_eq!((disco.texto("p/b.py"), disco.texto("p/sub/c.py")), ("b".into(), "a".into()));
        for destino in ["p/sub", "p/sub/otra"] {
            let mover = gestion.mover(Path::new("p/sub"), Path::new(destino));
            assert_eq!(mover, Err(FalloGestion::DentroDeSiMisma));
        }
        gestion.eliminar(Path::new("p/b.py")).unwrap();
        assert!(!disco.existe("p/b.py"));
        assert!(gestion.eliminar(Path::new("p/b.py")).is_err());
    }
}
