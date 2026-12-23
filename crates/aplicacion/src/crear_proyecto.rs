use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{GrupoDependencias, NombreProyecto, Plantilla, VersionPython};
use thiserror::Error;

use crate::{Cancelacion, EstadoCarpeta, FalloDisco, FalloUv, GestorUv, OrdenUv, SistemaArchivos};

const EJEMPLO_DE_UV: &str = "main.py";

#[derive(Debug, Clone)]
pub struct SolicitudProyecto {
    pub uv: PathBuf,
    pub ubicacion: PathBuf,
    pub nombre: NombreProyecto,
    pub python: VersionPython,
    pub plantilla: Plantilla,
}

impl SolicitudProyecto {
    pub fn carpeta(&self) -> PathBuf {
        self.ubicacion.join(self.nombre.carpeta())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    DescargarPython,
    CrearEstructura,
    InstalarDependencias,
    PrepararEntorno,
    CrearDjango,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progreso {
    Etapa(Etapa),
    /// Una línea de la salida original de uv.
    Detalle(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MotivoFallo {
    #[error("ya hay un proyecto en la carpeta")]
    YaHayProyecto,
    #[error("la carpeta tiene archivos")]
    CarpetaConArchivos,
    #[error("la ruta no es una carpeta")]
    NoEsCarpeta,
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    #[error(transparent)]
    Uv(#[from] FalloUv),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{motivo}")]
pub struct FalloCreacion {
    pub motivo: MotivoFallo,
    /// Etapa en la que ocurrió, si el trabajo había empezado.
    pub etapa: Option<Etapa>,
    /// Carpeta que no se pudo limpiar y conviene revisar a mano.
    pub restos: Option<PathBuf>,
}

/// Crea un proyecto completo o no deja nada.
pub struct CrearProyecto {
    uv: Arc<dyn GestorUv>,
    archivos: Arc<dyn SistemaArchivos>,
}

impl CrearProyecto {
    pub fn nuevo(uv: Arc<dyn GestorUv>, archivos: Arc<dyn SistemaArchivos>) -> Self {
        Self { uv, archivos }
    }

    /// Comprueba el destino sin modificar nada.
    pub fn comprobar_destino(&self, carpeta: &Path) -> Result<(), MotivoFallo> {
        match self.archivos.estado(carpeta)? {
            EstadoCarpeta::NoExiste | EstadoCarpeta::Vacia => Ok(()),
            EstadoCarpeta::ConProyecto => Err(MotivoFallo::YaHayProyecto),
            EstadoCarpeta::ConArchivos => Err(MotivoFallo::CarpetaConArchivos),
            EstadoCarpeta::NoEsCarpeta => Err(MotivoFallo::NoEsCarpeta),
        }
    }

    pub fn ejecutar(
        &self,
        solicitud: &SolicitudProyecto,
        avisar: &dyn Fn(Progreso),
        cancelacion: &Cancelacion,
    ) -> Result<PathBuf, FalloCreacion> {
        let carpeta = solicitud.carpeta();
        self.comprobar_destino(&carpeta).map_err(|motivo| FalloCreacion {
            motivo,
            etapa: None,
            restos: None,
        })?;

        let etapa = std::cell::Cell::new(Etapa::CrearEstructura);
        let entrar = |nueva: Etapa| {
            etapa.set(nueva);
            avisar(Progreso::Etapa(nueva));
        };
        let uv = |orden: OrdenUv| -> Result<(), FalloUv> {
            if cancelacion.cancelada() {
                return Err(FalloUv::Cancelado);
            }
            let detallar = |linea: &str| avisar(Progreso::Detalle(linea.to_owned()));
            self.uv.ejecutar(&solicitud.uv, &orden, &detallar, cancelacion)
        };

        // Python queda instalado en uv aunque lo demás falle: sirve para otros proyectos.
        if !solicitud.python.instalada {
            entrar(Etapa::DescargarPython);
            uv(OrdenUv::InstalarPython { clave: solicitud.python.clave.clone() }).map_err(
                |fallo| FalloCreacion {
                    motivo: fallo.into(),
                    etapa: Some(Etapa::DescargarPython),
                    restos: None,
                },
            )?;
        }

        let fallo = |motivo| FalloCreacion { motivo, etapa: Some(etapa.get()), restos: None };
        entrar(Etapa::CrearEstructura);
        // Se vuelve a mirar: durante la descarga pudo aparecer algo en la carpeta.
        self.comprobar_destino(&carpeta).map_err(fallo)?;
        let existia =
            self.archivos.estado(&carpeta).map_err(|f| fallo(f.into()))? == EstadoCarpeta::Vacia;
        if !existia {
            self.archivos.crear_carpeta(&carpeta).map_err(|f| fallo(f.into()))?;
        }

        self.construir(solicitud, &carpeta, &entrar, &uv).map_err(|motivo| {
            // La carpeta estaba vacía o no existía: todo lo que hay lo creó esta operación.
            let limpieza = self.archivos.vaciar(&carpeta, !existia);
            FalloCreacion {
                motivo,
                etapa: Some(etapa.get()),
                restos: limpieza.is_err().then(|| carpeta.clone()),
            }
        })?;
        Ok(carpeta)
    }

    fn construir(
        &self,
        solicitud: &SolicitudProyecto,
        carpeta: &Path,
        entrar: &dyn Fn(Etapa),
        uv: &dyn Fn(OrdenUv) -> Result<(), FalloUv>,
    ) -> Result<(), MotivoFallo> {
        let plantilla = &solicitud.plantilla;
        let python = solicitud.python.peticion();
        let nombre = solicitud
            .nombre
            .clone()
            .distinto_de(&[plantilla.elegidas(false), plantilla.elegidas(true)].concat());
        uv(OrdenUv::Iniciar {
            carpeta: carpeta.to_owned(),
            paquete: nombre.paquete().to_owned(),
            python: python.clone(),
            opciones: plantilla.opciones_uv.clone(),
        })?;
        if plantilla.fijar_python {
            uv(OrdenUv::FijarPython { carpeta: carpeta.to_owned(), python })?;
        }
        let ejemplo = carpeta.join(EJEMPLO_DE_UV);
        if plantilla.django.is_some() && self.archivos.leer(&ejemplo)?.is_some() {
            // Lo deja `uv init` y no es de Django.
            self.archivos.borrar_archivo(&ejemplo)?;
        }
        for archivo in &plantilla.archivos {
            self.archivos.escribir(&carpeta.join(&archivo.ruta), &archivo.contenido)?;
        }
        let desarrollo = GrupoDependencias::Desarrollo(GrupoDependencias::HABITUAL.into());
        let grupos = [
            (plantilla.elegidas(false), GrupoDependencias::Principal),
            (plantilla.elegidas(true), desarrollo),
        ];
        for (dependencias, grupo) in grupos.into_iter().filter(|(d, _)| !d.is_empty()) {
            entrar(Etapa::InstalarDependencias);
            uv(OrdenUv::Agregar { carpeta: carpeta.to_owned(), dependencias, grupo })?;
        }
        // `uv init` no crea el entorno: lo hace `uv sync`.
        entrar(Etapa::PrepararEntorno);
        uv(OrdenUv::Sincronizar { carpeta: carpeta.to_owned() })?;
        if let Some(nombre) = &plantilla.django {
            entrar(Etapa::CrearDjango);
            uv(OrdenUv::IniciarDjango { carpeta: carpeta.to_owned(), nombre: nombre.clone() })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use std::{
        cell::RefCell,
        sync::{
            Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };

    use codia_dominio::{ArchivoInicial, DependenciaInicial};

    use super::*;
    use crate::{
        CausaDisco,
        simulados::{UvSimulado, fallo_simulado},
    };

    struct DiscoFalso {
        estado: EstadoCarpeta,
        borrado: Mutex<Option<bool>>,
        no_puede_borrar: AtomicBool,
        escritos: Mutex<Vec<PathBuf>>,
    }

    impl DiscoFalso {
        fn con(estado: EstadoCarpeta) -> Arc<Self> {
            Arc::new(Self {
                estado,
                borrado: Mutex::default(),
                no_puede_borrar: AtomicBool::default(),
                escritos: Mutex::default(),
            })
        }
    }

    impl SistemaArchivos for DiscoFalso {
        fn estado(&self, _: &Path) -> Result<EstadoCarpeta, FalloDisco> {
            Ok(self.estado)
        }

        fn crear_carpeta(&self, _: &Path) -> Result<(), FalloDisco> {
            Ok(())
        }

        fn leer(&self, _: &Path) -> Result<Option<String>, FalloDisco> {
            Ok(None)
        }

        fn mover(&self, _: &Path, _: &Path) -> Result<(), FalloDisco> {
            Ok(())
        }

        fn borrar_archivo(&self, _: &Path) -> Result<(), FalloDisco> {
            Ok(())
        }

        fn escribir(&self, ruta: &Path, _: &str) -> Result<(), FalloDisco> {
            self.escritos.lock().unwrap().push(ruta.to_owned());
            Ok(())
        }

        fn vaciar(&self, carpeta: &Path, borrar_carpeta: bool) -> Result<(), FalloDisco> {
            *self.borrado.lock().unwrap() = Some(borrar_carpeta);
            if self.no_puede_borrar.load(Ordering::Relaxed) {
                let detalle = "en uso".into();
                return Err(FalloDisco {
                    ruta: carpeta.to_owned(),
                    detalle,
                    causa: CausaDisco::SinPermiso,
                });
            }
            Ok(())
        }
    }

    fn solicitud(instalada: bool) -> SolicitudProyecto {
        SolicitudProyecto {
            uv: "C:/uv.exe".into(),
            ubicacion: "C:/p".into(),
            nombre: NombreProyecto::nuevo("Mi ñandú").unwrap(),
            python: VersionPython {
                clave: "cpython-3.15.3-windows-x86_64-none".into(),
                version: "3.15.3".into(),
                numeros: (3, 15, 3),
                implementacion: "cpython".into(),
                variante: "default".into(),
                instalada,
            },
            plantilla: Plantilla {
                id: "x".into(),
                nombre: "X".into(),
                descripcion: String::new(),
                orden: 0,
                icono: "box".into(),
                opciones_uv: vec!["--bare".into()],
                fijar_python: true,
                dependencias: vec![DependenciaInicial::marcada("httpx")],
                django: None,
                archivos: vec![ArchivoInicial { ruta: "a.py".into(), contenido: String::new() }],
            },
        }
    }

    #[test]
    fn sigue_todos_los_pasos_en_orden() {
        let (uv, disco) =
            (Arc::new(UvSimulado::default()), DiscoFalso::con(EstadoCarpeta::NoExiste));
        let etapas = RefCell::new(vec![]);
        let avisar = |p| {
            if let Progreso::Etapa(e) = p {
                etapas.borrow_mut().push(e);
            }
        };
        let carpeta = CrearProyecto::nuevo(uv.clone(), disco.clone())
            .ejecutar(&solicitud(false), &avisar, &Cancelacion::default())
            .unwrap();

        assert_eq!(carpeta, PathBuf::from("C:/p").join("Mi ñandú"));
        let ordenes = uv.ordenes();
        assert!(matches!(ordenes[0], OrdenUv::InstalarPython { .. }));
        assert!(matches!(&ordenes[1], OrdenUv::Iniciar { paquete, python, .. }
            if paquete == "mi-nandu" && python == "3.15"));
        assert!(matches!(ordenes[2], OrdenUv::FijarPython { .. }));
        assert!(matches!(ordenes[3], OrdenUv::Agregar { .. }));
        assert!(matches!(ordenes[4], OrdenUv::Sincronizar { .. }));
        assert_eq!(ordenes.len(), 5);
        use Etapa::*;
        let esperadas = [DescargarPython, CrearEstructura, InstalarDependencias, PrepararEntorno];
        assert_eq!(*etapas.borrow(), esperadas);
        assert_eq!(disco.escritos.lock().unwrap().len(), 1);
        assert_eq!(*disco.borrado.lock().unwrap(), None);
    }

    #[test]
    fn un_proyecto_de_django_se_crea_con_lo_instalado() {
        let (uv, disco) = (Arc::new(UvSimulado::default()), DiscoFalso::con(EstadoCarpeta::Vacia));
        let mut pedido = solicitud(true);
        pedido.plantilla.django = Some("core".into());
        let paquete = |r: &str| DependenciaInicial::marcada(r);
        pedido.plantilla.dependencias = vec![
            DependenciaInicial { marcada: false, ..paquete("django") },
            DependenciaInicial { desarrollo: true, ..paquete("django-debug-toolbar") },
            DependenciaInicial { marcada: false, ..paquete("flower") },
        ];
        CrearProyecto::nuevo(uv.clone(), disco)
            .ejecutar(&pedido, &|_| (), &Cancelacion::default())
            .unwrap();
        let ordenes = uv.ordenes();
        assert!(matches!(&ordenes[2], OrdenUv::Agregar { dependencias, grupo, .. }
            if *dependencias == ["django"] && *grupo == GrupoDependencias::Principal));
        assert!(matches!(&ordenes[3], OrdenUv::Agregar { dependencias, grupo, .. }
            if *dependencias == ["django-debug-toolbar"]
                && *grupo == GrupoDependencias::Desarrollo("dev".into())));
        assert!(matches!(ordenes[4], OrdenUv::Sincronizar { .. }));
        assert!(matches!(&ordenes[5], OrdenUv::IniciarDjango { nombre, .. } if nombre == "core"));
        assert_eq!(ordenes.len(), 6);
    }

    #[test]
    fn no_toca_una_carpeta_ocupada() {
        for (estado, esperado) in [
            (EstadoCarpeta::ConProyecto, MotivoFallo::YaHayProyecto),
            (EstadoCarpeta::ConArchivos, MotivoFallo::CarpetaConArchivos),
            (EstadoCarpeta::NoEsCarpeta, MotivoFallo::NoEsCarpeta),
        ] {
            let (uv, disco) = (Arc::new(UvSimulado::default()), DiscoFalso::con(estado));
            let fallo = CrearProyecto::nuevo(uv.clone(), disco.clone())
                .ejecutar(&solicitud(true), &|_| (), &Cancelacion::default())
                .unwrap_err();
            assert_eq!(fallo.motivo, esperado);
            assert!(uv.ordenes().is_empty());
            assert_eq!(*disco.borrado.lock().unwrap(), None);
        }
    }

    #[test]
    fn si_falla_limpia_lo_que_creo() {
        for (estado, borra_carpeta) in
            [(EstadoCarpeta::NoExiste, true), (EstadoCarpeta::Vacia, false)]
        {
            let uv = UvSimulado::default().con_fallo_en("Sincronizar", false);
            let disco = DiscoFalso::con(estado);
            let fallo = CrearProyecto::nuevo(Arc::new(uv), disco.clone())
                .ejecutar(&solicitud(true), &|_| (), &Cancelacion::default())
                .unwrap_err();
            assert_eq!(fallo.motivo, MotivoFallo::Uv(fallo_simulado()));
            assert_eq!(fallo.etapa, Some(Etapa::PrepararEntorno));
            assert_eq!(fallo.restos, None);
            assert_eq!(*disco.borrado.lock().unwrap(), Some(borra_carpeta));
        }
    }

    #[test]
    fn si_no_puede_limpiar_lo_dice() {
        let uv = UvSimulado::default().con_fallo_en("Iniciar", false);
        let disco = DiscoFalso::con(EstadoCarpeta::NoExiste);
        disco.no_puede_borrar.store(true, Ordering::Relaxed);
        let fallo = CrearProyecto::nuevo(Arc::new(uv), disco)
            .ejecutar(&solicitud(true), &|_| (), &Cancelacion::default())
            .unwrap_err();
        assert_eq!(fallo.restos, Some(solicitud(true).carpeta()));
    }

    #[test]
    fn cancelar_detiene_los_pasos_siguientes() {
        let uv = Arc::new(UvSimulado::default().con_fallo_en("Iniciar", true));
        let disco = DiscoFalso::con(EstadoCarpeta::NoExiste);
        let fallo = CrearProyecto::nuevo(uv.clone(), disco.clone())
            .ejecutar(&solicitud(true), &|_| (), &Cancelacion::default())
            .unwrap_err();
        assert_eq!(fallo.motivo, MotivoFallo::Uv(FalloUv::Cancelado));
        assert_eq!(uv.ordenes().len(), 1);
        assert_eq!(*disco.borrado.lock().unwrap(), Some(true));
    }

    #[test]
    fn si_falla_la_descarga_no_crea_ni_borra_la_carpeta() {
        let uv = UvSimulado::default().con_fallo_en("InstalarPython", false);
        let disco = DiscoFalso::con(EstadoCarpeta::NoExiste);
        let fallo = CrearProyecto::nuevo(Arc::new(uv), disco.clone())
            .ejecutar(&solicitud(false), &|_| (), &Cancelacion::default())
            .unwrap_err();
        assert_eq!(fallo.etapa, Some(Etapa::DescargarPython));
        assert_eq!(*disco.borrado.lock().unwrap(), None);
    }
}
