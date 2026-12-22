//! Crea proyectos con el uv instalado. Si no hay uv, las pruebas se omiten.

use std::{path::PathBuf, sync::Arc, time::Duration};

use codia_aplicacion::{
    Cancelacion, CrearProyecto, EstadoUv, FalloUv, GestorUv, MotivoFallo, Progreso,
    SolicitudProyecto,
};
use codia_dominio::{NombreProyecto, Plantilla, version_recomendada};
use codia_infraestructura::{AlmacenConfiguracion, CatalogoPlantillas, Disco, Lugares, Uv};

struct Caso {
    raiz: tempfile::TempDir,
    uv: Arc<Uv>,
    ruta_uv: PathBuf,
}

impl Caso {
    fn nuevo() -> Option<Self> {
        let raiz = tempfile::tempdir().unwrap();
        let configuracion = AlmacenConfiguracion::nuevo(raiz.path().join("c.json"));
        let uv = Arc::new(Uv::nuevo(configuracion, Lugares::del_sistema()));
        match uv.detectar() {
            EstadoUv::Disponible { ruta, version } => {
                assert!(version.contains('.'), "{version}");
                Some(Self { raiz, uv, ruta_uv: ruta })
            }
            otro => {
                eprintln!("Prueba omitida: {otro:?}");
                None
            }
        }
    }

    fn solicitud(&self, nombre: &str, plantilla: &str) -> SolicitudProyecto {
        let versiones = self.uv.versiones_python(&self.ruta_uv).unwrap();
        let recomendada = version_recomendada(&versiones).unwrap();
        SolicitudProyecto {
            uv: self.ruta_uv.clone(),
            ubicacion: self.raiz.path().join("proyectos"),
            nombre: NombreProyecto::nuevo(nombre).unwrap(),
            python: versiones[recomendada].clone(),
            plantilla: self.plantilla(plantilla),
        }
    }

    fn plantilla(&self, id: &str) -> Plantilla {
        let (plantillas, _) = CatalogoPlantillas::nuevo(self.raiz.path().into()).cargar();
        plantillas.into_iter().find(|p| p.id == id).unwrap()
    }

    fn crear(&self) -> CrearProyecto {
        CrearProyecto::nuevo(self.uv.clone(), Arc::new(Disco))
    }
}

#[test]
fn cada_tipo_queda_listo_para_usar() {
    let Some(caso) = Caso::nuevo() else { return };
    for (tipo, propio) in [
        ("backend", "main.py"),
        ("script", "main.py"),
        ("paquete", "src/mi_n_c_paquete/__init__.py"),
        ("vacio", ".python-version"),
    ] {
        // Espacios, acentos y símbolos que un intérprete de comandos entendería.
        let solicitud = caso.solicitud(&format!("Mi ñ & 'c'; {tipo}"), tipo);
        let carpeta = caso.crear().ejecutar(&solicitud, &|_| (), &Cancelacion::default()).unwrap();
        for archivo in ["pyproject.toml", "uv.lock", ".python-version", propio] {
            assert!(carpeta.join(archivo).is_file(), "{tipo}: falta {archivo}");
        }
        assert!(carpeta.join(".venv/Scripts/python.exe").is_file(), "{tipo}: sin entorno");

        let repetido = caso.crear().ejecutar(&solicitud, &|_| (), &Cancelacion::default());
        assert_eq!(repetido.unwrap_err().motivo, MotivoFallo::YaHayProyecto);
    }
}

#[test]
fn un_fallo_de_uv_no_deja_restos() {
    let Some(caso) = Caso::nuevo() else { return };
    let mut solicitud = caso.solicitud("roto", "script");
    solicitud.plantilla.dependencias = vec!["paquete-inexistente @ file:///no/existe".into()];
    let fallo = caso.crear().ejecutar(&solicitud, &|_| (), &Cancelacion::default()).unwrap_err();
    assert!(matches!(&fallo.motivo, MotivoFallo::Uv(FalloUv::Error { salida, .. })
        if !salida.is_empty()));
    assert!(!solicitud.carpeta().exists());
}

#[test]
fn cancelar_no_deja_un_proyecto_a_medias() {
    let Some(caso) = Caso::nuevo() else { return };
    let solicitud = caso.solicitud("cancelado", "script");
    let cancelacion = Cancelacion::default();
    let avisar = {
        let cancelacion = cancelacion.clone();
        // Cancela en cuanto uv dice algo, con el proceso todavía en marcha.
        move |progreso| {
            if matches!(progreso, Progreso::Detalle(_)) {
                cancelacion.cancelar();
            }
        }
    };
    let fallo = caso.crear().ejecutar(&solicitud, &avisar, &cancelacion).unwrap_err();
    assert_eq!(fallo.motivo, MotivoFallo::Uv(FalloUv::Cancelado));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!solicitud.carpeta().exists());
}
