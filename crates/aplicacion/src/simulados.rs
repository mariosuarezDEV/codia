//! uv y disco de mentira para probar los casos de uso.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use codia_dominio::{Ejecucion, VersionPython};

use crate::{
    Cancelacion, CausaDisco, CausaUv, EntornoProyecto, EstadoCarpeta, EstadoUv, FalloDisco,
    FalloUv, GestorUv, Lanzamiento, LectorEntorno, ModoEjecucion, OrdenUv, SistemaArchivos,
    VersionNueva,
};

pub fn fallo_simulado() -> FalloUv {
    FalloUv::Error { causa: CausaUv::SinConexion, salida: "dns".into() }
}

type Efecto = Box<dyn Fn(&OrdenUv) + Send + Sync>;

#[derive(Default)]
pub struct UvSimulado {
    ordenes: Mutex<Vec<OrdenUv>>,
    efecto: Option<Efecto>,
    /// Orden que falla y si es porque el usuario cancela.
    falla: Option<(&'static str, bool)>,
    pub cancelacion: Cancelacion,
    instalado: bool,
}

impl UvSimulado {
    pub fn que(efecto: impl Fn(&OrdenUv) + Send + Sync + 'static) -> Self {
        Self { efecto: Some(Box::new(efecto)), ..Default::default() }
    }

    pub fn instalado() -> Self {
        Self { instalado: true, ..Default::default() }
    }

    pub fn con_fallo_en(self, orden: &'static str, cancelar: bool) -> Self {
        Self { falla: Some((orden, cancelar)), ..self }
    }

    pub fn ordenes(&self) -> Vec<OrdenUv> {
        self.ordenes.lock().unwrap().clone()
    }

    pub fn nombre(orden: &OrdenUv) -> String {
        let texto = format!("{orden:?}");
        texto.split([' ', '{']).next().unwrap().to_owned()
    }
}

impl GestorUv for UvSimulado {
    fn detectar(&self) -> EstadoUv {
        if self.instalado {
            return EstadoUv::Disponible { ruta: "uv.exe".into(), version: "1".into() };
        }
        EstadoUv::Ausente
    }

    fn elegir(&self, _: PathBuf) -> EstadoUv {
        EstadoUv::Ausente
    }

    fn versiones_python(&self, _: &Path) -> Result<Vec<VersionPython>, FalloUv> {
        Ok(vec![])
    }

    fn versiones_nuevas(
        &self,
        _: &Path,
        _: &Path,
        _: &Cancelacion,
    ) -> Result<Vec<VersionNueva>, FalloUv> {
        Ok(vec![])
    }

    fn entorno_de_guion(
        &self,
        _: &Path,
        _: &Path,
        _: &Path,
        _: &Cancelacion,
    ) -> Result<Option<PathBuf>, FalloUv> {
        Ok(None)
    }

    fn preparar_ejecucion(
        &self,
        uv: &Path,
        proyecto: &Path,
        _: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Lanzamiento {
        let programa = std::iter::once(ejecucion.objetivo.texto().to_owned());
        Lanzamiento {
            programa: uv.to_owned(),
            argumentos: programa.chain(ejecucion.argumentos.clone()).map(Into::into).collect(),
            carpeta: proyecto.to_owned(),
            variables: ejecucion.variables.clone(),
            rutas: vec![],
            con_descendientes: true,
        }
    }

    fn ejecutar(
        &self,
        _: &Path,
        orden: &OrdenUv,
        avisar: &dyn Fn(&str),
        _: &Cancelacion,
    ) -> Result<(), FalloUv> {
        self.ordenes.lock().unwrap().push(orden.clone());
        avisar("trabajando");
        if let Some(efecto) = &self.efecto {
            efecto(orden);
        }
        match self.falla {
            Some((falla, cancelar)) if falla == Self::nombre(orden) => {
                if cancelar {
                    self.cancelacion.cancelar();
                    return Err(FalloUv::Cancelado);
                }
                Err(fallo_simulado())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
pub struct EntornoSimulado(EntornoProyecto);

impl LectorEntorno for EntornoSimulado {
    fn leer(&self, _: &Path) -> EntornoProyecto {
        self.0.clone()
    }
}

/// Archivos en memoria. Las carpetas existen si contienen algo.
#[derive(Default)]
pub struct DiscoSimulado {
    archivos: Mutex<BTreeMap<PathBuf, String>>,
    inmoviles: Mutex<HashSet<PathBuf>>,
}

impl DiscoSimulado {
    pub fn con(archivos: &[(&str, &str)]) -> Arc<Self> {
        let disco = Self::default();
        *disco.archivos.lock().unwrap() =
            archivos.iter().map(|(ruta, texto)| (ruta.into(), (*texto).to_owned())).collect();
        Arc::new(disco)
    }

    pub fn impedir_mover(&self, ruta: &str) {
        self.inmoviles.lock().unwrap().insert(ruta.into());
    }

    pub fn texto(&self, ruta: &str) -> Option<String> {
        self.archivos.lock().unwrap().get(Path::new(ruta)).cloned()
    }

    pub fn rutas(&self) -> Vec<String> {
        let archivos = self.archivos.lock().unwrap();
        archivos.keys().map(|r| r.to_string_lossy().replace('\\', "/")).collect()
    }
}

impl SistemaArchivos for DiscoSimulado {
    fn estado(&self, carpeta: &Path) -> Result<EstadoCarpeta, FalloDisco> {
        let archivos = self.archivos.lock().unwrap();
        Ok(if archivos.contains_key(carpeta) {
            EstadoCarpeta::NoEsCarpeta
        } else if archivos.keys().any(|r| r.starts_with(carpeta)) {
            EstadoCarpeta::ConArchivos
        } else {
            EstadoCarpeta::NoExiste
        })
    }

    fn crear_carpeta(&self, _: &Path) -> Result<(), FalloDisco> {
        Ok(())
    }

    fn leer(&self, ruta: &Path) -> Result<Option<String>, FalloDisco> {
        Ok(self.archivos.lock().unwrap().get(ruta).cloned())
    }

    fn escribir(&self, ruta: &Path, contenido: &str) -> Result<(), FalloDisco> {
        self.archivos.lock().unwrap().insert(ruta.to_owned(), contenido.to_owned());
        Ok(())
    }

    fn mover(&self, origen: &Path, destino: &Path) -> Result<(), FalloDisco> {
        if self.inmoviles.lock().unwrap().contains(origen) {
            return Err(FalloDisco {
                ruta: origen.to_owned(),
                detalle: "en uso".into(),
                causa: CausaDisco::SinPermiso,
            });
        }
        let mut archivos = self.archivos.lock().unwrap();
        let movidos: Vec<_> = archivos.keys().filter(|r| r.starts_with(origen)).cloned().collect();
        for ruta in movidos {
            let texto = archivos.remove(&ruta).unwrap();
            archivos.insert(destino.join(ruta.strip_prefix(origen).unwrap()), texto);
        }
        Ok(())
    }

    fn borrar_archivo(&self, ruta: &Path) -> Result<(), FalloDisco> {
        self.archivos.lock().unwrap().remove(ruta);
        Ok(())
    }

    fn vaciar(&self, carpeta: &Path, _: bool) -> Result<(), FalloDisco> {
        self.archivos.lock().unwrap().retain(|ruta, _| !ruta.starts_with(carpeta));
        Ok(())
    }
}
