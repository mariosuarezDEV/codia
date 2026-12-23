use std::{path::PathBuf, sync::Arc};

use codia_aplicacion::{
    AdoptarUv, AlmacenConfianza, AlmacenConfiguraciones, AlmacenDepuracion, AlmacenSesiones,
    AnalizadorPython, ArchivosProyecto, Buscador, CambiarPython, CrearProyecto, Depuradores,
    Depurar, Documentos, Ejecutor, Formateador, GestionArchivos, GestorSecretos, GestorUv,
    Lanzador, LectorEntorno, Probar, ProyectosRecientes, Terminales, Versiones, Vigilante,
};
use codia_infraestructura::{
    AlmacenConfiguracion, ArchivosEnDisco, Basedpyright, BuscadorEnDisco, CatalogoPlantillas,
    ConfianzaEnJson, Debugpy, Disco, EjecutorOculto, EntornoEnDisco, Git, GuionEnPython, Lugares,
    OnePassword, RecientesEnJson, Ruff, Rutas, SesionesEnJson, TerminalesDeWindows, Uv,
    VigilanteDeWindows,
};

pub const DOCUMENTACION_UV: &str = "https://docs.astral.sh/uv/getting-started/installation/";

/// Une los casos de uso con sus adaptadores. Es el único lugar que elige implementaciones.
#[derive(Clone)]
pub struct Servicios {
    pub uv: Arc<dyn GestorUv>,
    pub crear: Arc<CrearProyecto>,
    pub recientes: Arc<ProyectosRecientes>,
    pub plantillas: Arc<CatalogoPlantillas>,
    pub archivos: Arc<dyn ArchivosProyecto>,
    pub documentos: Arc<Documentos>,
    pub gestion: Arc<GestionArchivos>,
    pub buscador: Arc<dyn Buscador>,
    pub vigilante: Arc<dyn Vigilante>,
    pub sesiones: Arc<dyn AlmacenSesiones>,
    pub confianza: Arc<dyn AlmacenConfianza>,
    pub python: Arc<dyn AnalizadorPython>,
    pub formateador: Arc<dyn Formateador>,
    pub entorno: Arc<dyn LectorEntorno>,
    pub adoptar: Arc<AdoptarUv>,
    pub cambiar_python: Arc<CambiarPython>,
    pub lanzador: Arc<Lanzador>,
    pub ejecutor: Arc<dyn Ejecutor>,
    pub secretos: Arc<dyn GestorSecretos>,
    pub probar: Arc<Probar>,
    pub depurar: Arc<Depurar>,
    pub depuradores: Arc<dyn Depuradores>,
    pub depuracion: Arc<dyn AlmacenDepuracion>,
    pub versiones: Arc<Versiones>,
    pub configuraciones: Arc<dyn AlmacenConfiguraciones>,
    pub terminales: Arc<dyn Terminales>,
    pub configuracion: AlmacenConfiguracion,
    pub rutas: Rutas,
}

impl Servicios {
    pub fn nuevos(rutas: Rutas) -> Self {
        let configuracion = AlmacenConfiguracion::nuevo(rutas.configuracion());
        let disco = Arc::new(Disco);
        let uv = Arc::new(Uv::nuevo(configuracion.clone(), Lugares::del_sistema()));
        let almacen = Arc::new(RecientesEnJson::nuevo(rutas.recientes()));
        let entorno = Arc::new(EntornoEnDisco);
        let secretos = Arc::new(OnePassword::nuevo(Lugares::del_sistema()));
        let lanzador = Lanzador::nuevo(uv.clone(), entorno.clone())
            .con_secretos(secretos.clone(), disco.clone());
        let lanzador = Arc::new(lanzador);
        let ejecutor = Arc::new(EjecutorOculto);
        let guion = Arc::new(GuionEnPython::nuevo(&rutas.herramientas));
        let depuradores = Arc::new(Debugpy::nuevo(&rutas.herramientas));
        let archivos: Arc<dyn ArchivosProyecto> = Arc::new(ArchivosEnDisco);
        let sesiones = Arc::new(SesionesEnJson::nuevas(rutas.sesiones.clone()));
        Self {
            entorno,
            probar: Arc::new(Probar::nuevo(lanzador.clone(), ejecutor.clone(), guion)),
            depurar: Arc::new(Depurar::nuevo(
                lanzador.clone(),
                uv.clone(),
                ejecutor.clone(),
                depuradores.clone(),
            )),
            lanzador,
            ejecutor,
            secretos,
            depuradores,
            depuracion: sesiones.clone(),
            adoptar: Arc::new(AdoptarUv::nuevo(uv.clone(), disco.clone())),
            cambiar_python: Arc::new(CambiarPython::nuevo(uv.clone(), disco.clone())),
            terminales: Arc::new(TerminalesDeWindows::nuevas(Lugares::del_sistema())),
            documentos: Arc::new(Documentos::nuevos(archivos.clone())),
            versiones: Arc::new(Versiones::nuevas(
                Arc::new(Git::nuevo(Lugares::del_sistema())),
                archivos.clone(),
            )),
            gestion: Arc::new(GestionArchivos::nueva(archivos.clone())),
            archivos,
            buscador: Arc::new(BuscadorEnDisco),
            vigilante: Arc::new(VigilanteDeWindows),
            configuraciones: sesiones.clone(),
            sesiones,
            confianza: Arc::new(ConfianzaEnJson::nueva(rutas.confianza())),
            crear: Arc::new(CrearProyecto::nuevo(uv.clone(), disco.clone())),
            recientes: Arc::new(ProyectosRecientes::nuevo(almacen, disco.clone())),
            plantillas: Arc::new(CatalogoPlantillas::nuevo(rutas.plantillas())),
            python: Arc::new(Basedpyright::nuevo(Lugares::del_sistema(), uv.clone())),
            formateador: Arc::new(Ruff::nuevo(Lugares::del_sistema())),
            uv,
            configuracion,
            rutas,
        }
    }

    /// Dónde proponer los proyectos nuevos: el último lugar usado o `Proyectos` del usuario.
    pub fn ubicacion_inicial(&self) -> PathBuf {
        self.configuracion.cargar().ubicacion_proyectos.unwrap_or_else(|| {
            let usuario = std::env::var_os("USERPROFILE").unwrap_or_default();
            PathBuf::from(usuario).join("Proyectos")
        })
    }
}
