//! Control de versiones con el Git del equipo.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{CambioGit, ClaseCambio, EstadoGit, OperacionGit, RamaGit};
use thiserror::Error;

use crate::{ArchivosProyecto, Cancelacion, FalloDisco};

/// Con qué Git y sobre qué repositorio se trabaja.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repositorio {
    pub git: PathBuf,
    pub raiz: PathBuf,
    /// Donde Git guarda sus datos: normalmente `.git`.
    pub interna: PathBuf,
}

impl Repositorio {
    /// Ruta en el disco de una que dio Git.
    pub fn en_disco(&self, relativa: &str) -> PathBuf {
        // Con los separadores de Windows se puede comparar con las demás rutas.
        self.raiz.join(relativa.replace('/', "\\"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "solo hay uno a la vez")]
pub enum HalladoGit {
    /// Git no está instalado.
    SinGit,
    SinRepositorio,
    Hallado(Repositorio, EstadoGit),
}

/// Cómo unir lo propio con lo del servidor cuando ambos avanzaron.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Union {
    Fusion,
    CambioDeBase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrdenGit {
    Preparar(Vec<String>),
    PrepararTodo,
    NoPreparar(Vec<String>),
    /// Vuelve a dejar los archivos como están preparados o confirmados.
    Restaurar(Vec<String>),
    Confirmar {
        mensaje: String,
        /// Cambia la última confirmación en vez de crear otra.
        enmendar: bool,
    },
    CambiarRama(String),
    /// Crea aquí una rama que sigue a otra del servidor.
    SeguirRama(String),
    CrearRama(String),
    /// Consulta el servidor sin cambiar los archivos.
    Consultar,
    /// Sin una unión elegida, manda la configuración del usuario.
    Recibir(Option<Union>),
    Enviar,
    Publicar {
        remoto: String,
    },
    AgregarRemoto(String),
    Identificar {
        nombre: String,
        correo: String,
    },
    Abandonar(OperacionGit),
    Continuar(OperacionGit),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausaGit {
    SinConexion,
    SinAcceso,
    /// El servidor tiene confirmaciones que faltan aquí.
    Rechazado,
    /// Hay que elegir cómo unir los cambios.
    Divergente,
    /// La orden borraría cambios sin confirmar.
    Pisaria,
    Conflictos,
    SinIdentidad,
    /// El repositorio pertenece a otro usuario de Windows.
    Ajeno,
    Ocupado,
    Desconocida,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloGit {
    #[error("operación cancelada")]
    Cancelado,
    #[error("no hay ningún servidor configurado")]
    SinRemoto,
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    #[error("git falló ({causa:?}): {salida}")]
    Error { causa: CausaGit, salida: String },
}

pub trait ControlVersiones: Send + Sync {
    /// Busca el repositorio al que pertenece una carpeta y lee su estado.
    fn leer(&self, carpeta: &Path) -> Result<HalladoGit, FalloGit>;

    fn iniciar(&self, carpeta: &Path) -> Result<(), FalloGit>;

    /// Las más recientes primero.
    fn ramas(&self, repositorio: &Repositorio) -> Result<Vec<RamaGit>, FalloGit>;

    /// Diferencias de un archivo en el formato de Git: lo preparado o lo pendiente.
    fn diferencias(
        &self,
        repositorio: &Repositorio,
        cambio: &CambioGit,
        preparado: bool,
    ) -> Result<String, FalloGit>;

    fn ultimo_mensaje(&self, repositorio: &Repositorio) -> Result<String, FalloGit>;

    /// Si Git sabe a nombre de quién confirmar.
    fn hay_identidad(&self, repositorio: &Repositorio) -> bool;

    /// Ejecuta la orden y espera. `avisar` recibe cada línea que escribe Git.
    fn ejecutar(
        &self,
        repositorio: &Repositorio,
        orden: &OrdenGit,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloGit>;
}

/// Operaciones que combinan varias órdenes.
pub struct Versiones {
    pub git: Arc<dyn ControlVersiones>,
    archivos: Arc<dyn ArchivosProyecto>,
}

impl Versiones {
    pub fn nuevas(git: Arc<dyn ControlVersiones>, archivos: Arc<dyn ArchivosProyecto>) -> Self {
        Self { git, archivos }
    }

    /// Quita los cambios sin preparar. Lo que había queda en la Papelera por si hace falta.
    pub fn descartar(
        &self,
        repositorio: &Repositorio,
        cambios: &[CambioGit],
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloGit> {
        // Un submódulo es una carpeta con su propio historial: no se toca.
        let cambios = cambios.iter().filter(|c| !c.conflicto && !c.submodulo);
        let mut restaurar = vec![];
        for cambio in cambios {
            match cambio.pendiente {
                None => continue,
                Some(ClaseCambio::Eliminado) => {}
                Some(_) => self.archivos.enviar_a_papelera(&repositorio.en_disco(&cambio.ruta))?,
            }
            if cambio.pendiente != Some(ClaseCambio::SinSeguir) {
                restaurar.push(cambio.ruta.clone());
            }
        }
        if restaurar.is_empty() {
            return Ok(());
        }
        let orden = OrdenGit::Restaurar(restaurar);
        self.git.ejecutar(repositorio, &orden, &|_| (), cancelacion)
    }

    /// Confirma lo preparado. Si no hay nada preparado, confirma todos los cambios.
    pub fn confirmar(
        &self,
        repositorio: &Repositorio,
        estado: &EstadoGit,
        mensaje: String,
        enmendar: bool,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloGit> {
        // Enmendar sin nada preparado sirve para corregir solo el mensaje.
        if estado.preparados().next().is_none() && !enmendar && estado.operacion.is_none() {
            self.git.ejecutar(repositorio, &OrdenGit::PrepararTodo, avisar, cancelacion)?;
        }
        let orden = OrdenGit::Confirmar { mensaje, enmendar };
        self.git.ejecutar(repositorio, &orden, avisar, cancelacion)
    }

    /// Envía la rama al servidor. La primera vez también la crea allí.
    pub fn enviar(
        &self,
        repositorio: &Repositorio,
        estado: &EstadoGit,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloGit> {
        let orden = if estado.remota.is_some() {
            OrdenGit::Enviar
        } else {
            let remoto = estado.remoto_habitual().ok_or(FalloGit::SinRemoto)?.to_owned();
            OrdenGit::Publicar { remoto }
        };
        self.git.ejecutar(repositorio, &orden, avisar, cancelacion)
    }
}

#[cfg(test)]
mod pruebas {
    use std::sync::Mutex;

    use super::*;
    use crate::gestion_archivos::pruebas::EnMemoria;

    #[derive(Default)]
    struct GitFalso(Mutex<Vec<OrdenGit>>);

    impl ControlVersiones for GitFalso {
        fn leer(&self, _: &Path) -> Result<HalladoGit, FalloGit> {
            Ok(HalladoGit::SinGit)
        }

        fn iniciar(&self, _: &Path) -> Result<(), FalloGit> {
            Ok(())
        }

        fn ramas(&self, _: &Repositorio) -> Result<Vec<RamaGit>, FalloGit> {
            Ok(vec![])
        }

        fn diferencias(&self, _: &Repositorio, _: &CambioGit, _: bool) -> Result<String, FalloGit> {
            Ok(String::new())
        }

        fn ultimo_mensaje(&self, _: &Repositorio) -> Result<String, FalloGit> {
            Ok(String::new())
        }

        fn hay_identidad(&self, _: &Repositorio) -> bool {
            true
        }

        fn ejecutar(
            &self,
            _: &Repositorio,
            orden: &OrdenGit,
            _: &dyn Fn(&str),
            _: &Cancelacion,
        ) -> Result<(), FalloGit> {
            self.0.lock().unwrap().push(orden.clone());
            Ok(())
        }
    }

    fn caso() -> (Arc<GitFalso>, Arc<EnMemoria>, Versiones, Repositorio) {
        let (git, archivos) = (Arc::new(GitFalso::default()), Arc::new(EnMemoria::default()));
        let versiones = Versiones::nuevas(git.clone(), archivos.clone());
        let repositorio =
            Repositorio { git: "git".into(), raiz: r"C:\r".into(), interna: r"C:\r\.git".into() };
        (git, archivos, versiones, repositorio)
    }

    fn cambio(ruta: &str, pendiente: ClaseCambio) -> CambioGit {
        CambioGit { ruta: ruta.into(), pendiente: Some(pendiente), ..Default::default() }
    }

    #[test]
    fn descartar_pasa_por_la_papelera() {
        let (git, archivos, versiones, repositorio) = caso();
        archivos.poner(r"C:\r\a\m.py", "1");
        archivos.poner(r"C:\r\n.py", "1");
        archivos.poner(r"C:\r\sub", "1");
        let cambios = [
            cambio("a/m.py", ClaseCambio::Modificado),
            cambio("n.py", ClaseCambio::SinSeguir),
            cambio("borrado.py", ClaseCambio::Eliminado),
            CambioGit { submodulo: true, ..cambio("sub", ClaseCambio::Modificado) },
        ];
        let nunca = Cancelacion::default();
        versiones.descartar(&repositorio, &cambios, &nunca).unwrap();
        let hechas = git.0.lock().unwrap().clone();
        assert_eq!(hechas, [OrdenGit::Restaurar(vec!["a/m.py".into(), "borrado.py".into()])]);
        assert_eq!(archivos.texto(r"C:\r\sub"), "1", "los submódulos no se tocan");

        // Si un archivo no se puede guardar en la Papelera, no se pierde nada más.
        let falta = [cambio("no.py", ClaseCambio::Modificado)];
        assert!(versiones.descartar(&repositorio, &falta, &nunca).is_err());
        assert_eq!(git.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn confirma_lo_preparado_o_todo() {
        let (git, _, versiones, repositorio) = caso();
        let nunca = Cancelacion::default();
        let confirmar = |estado: &EstadoGit, enmendar| {
            versiones
                .confirmar(&repositorio, estado, "m".into(), enmendar, &|_| (), &nunca)
                .unwrap();
            std::mem::take(&mut *git.0.lock().unwrap())
        };
        let mut estado =
            EstadoGit { cambios: vec![cambio("a", ClaseCambio::Modificado)], ..Default::default() };
        let confirmacion = |enmendar| OrdenGit::Confirmar { mensaje: "m".into(), enmendar };
        assert_eq!(confirmar(&estado, false), [OrdenGit::PrepararTodo, confirmacion(false)]);
        assert_eq!(confirmar(&estado, true), [confirmacion(true)], "solo cambia el mensaje");
        estado.cambios[0].preparado = Some(ClaseCambio::Modificado);
        assert_eq!(confirmar(&estado, false), [confirmacion(false)]);
    }

    #[test]
    fn la_primera_vez_publica_la_rama() {
        let (git, _, versiones, repositorio) = caso();
        let nunca = Cancelacion::default();
        let enviar = |estado: &EstadoGit| versiones.enviar(&repositorio, estado, &|_| (), &nunca);
        let mut estado = EstadoGit::default();
        assert_eq!(enviar(&estado), Err(FalloGit::SinRemoto));
        estado.remotos = vec!["origin".into()];
        enviar(&estado).unwrap();
        estado.remota = Some("origin/main".into());
        enviar(&estado).unwrap();
        let publicar = OrdenGit::Publicar { remoto: "origin".into() };
        assert_eq!(*git.0.lock().unwrap(), [publicar, OrdenGit::Enviar]);
    }
}
