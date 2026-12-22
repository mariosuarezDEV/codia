use std::path::PathBuf;

/// Dónde guarda Codia sus datos.
#[derive(Debug, Clone)]
pub struct Rutas {
    /// Configuración, recientes y plantillas propias.
    pub datos: PathBuf,
    pub registros: PathBuf,
    /// Pestañas abiertas y cambios sin guardar de cada proyecto.
    pub sesiones: PathBuf,
    /// Guiones de Python propios y el depurador. Se pueden borrar: se vuelven a crear.
    pub herramientas: PathBuf,
}

impl Rutas {
    /// `None` si Windows no informa las carpetas del usuario.
    pub fn del_usuario() -> Option<Self> {
        let carpeta = |variable| {
            std::env::var_os(variable).map(PathBuf::from).filter(|ruta| ruta.is_absolute())
        };
        Some(Self {
            datos: carpeta("APPDATA")?.join("Codia"),
            registros: carpeta("LOCALAPPDATA")?.join("Codia").join("registros"),
            sesiones: carpeta("LOCALAPPDATA")?.join("Codia").join("sesiones"),
            herramientas: carpeta("LOCALAPPDATA")?.join("Codia").join("herramientas"),
        })
    }

    pub fn configuracion(&self) -> PathBuf {
        self.datos.join("configuracion.json")
    }

    pub fn recientes(&self) -> PathBuf {
        self.datos.join("recientes.json")
    }

    pub fn confianza(&self) -> PathBuf {
        self.datos.join("confianza.json")
    }

    pub fn plantillas(&self) -> PathBuf {
        self.datos.join("plantillas")
    }
}
