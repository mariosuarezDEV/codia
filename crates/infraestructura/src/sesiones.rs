use std::{
    fs, io,
    path::{Path, PathBuf},
};

use codia_aplicacion::{
    AlmacenConfiguraciones, AlmacenDepuracion, AlmacenSesiones, ArchivoSesion, Configuraciones,
    DatosDepuracion, FalloDisco, PanelSesion, Respaldo, Sesion, huella,
};
use codia_dominio::{Configuracion, Objetivo, ParadaEnExcepciones, Punto, Puntos};
use serde::{Deserialize, Serialize};

use crate::{archivos, guion_pruebas::Marco};

/// Una carpeta por proyecto, con su sesión y una copia de cada archivo sin guardar.
#[derive(Debug, Clone)]
pub struct SesionesEnJson(PathBuf);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SesionGuardada {
    /// Solo para que una persona sepa de qué proyecto es la carpeta.
    proyecto: PathBuf,
    paneles: Vec<PanelGuardado>,
    panel_activo: usize,
    carpetas_abiertas: Vec<PathBuf>,
    lateral_oculto: bool,
    ancho_lateral: Option<f32>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct PanelGuardado {
    archivos: Vec<(PathBuf, usize, f32)>,
    activo: usize,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct RespaldoGuardado {
    ruta: PathBuf,
    huella: u64,
    texto: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct ConfiguracionesGuardadas {
    proyecto: PathBuf,
    lista: Vec<ConfiguracionGuardada>,
    elegida: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct ConfiguracionGuardada {
    nombre: String,
    clase: Clase,
    objetivo: String,
    #[serde(default)]
    argumentos: String,
    #[serde(default)]
    variables: String,
    #[serde(default)]
    archivo_variables: Option<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Clase {
    Archivo,
    Modulo,
    Programa,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct DepuracionGuardada {
    proyecto: PathBuf,
    puntos: Vec<PuntoGuardado>,
    excepciones: Excepciones,
    bibliotecas: bool,
    inspecciones: Vec<String>,
    marco: Option<Marco>,
}

#[derive(Serialize, Deserialize)]
struct PuntoGuardado {
    ruta: PathBuf,
    linea: u32,
    activo: bool,
    #[serde(default)]
    condicion: Option<String>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Excepciones {
    Nunca,
    #[default]
    NoControladas,
    Todas,
}

/// Nombre estable para una ruta: Windows no distingue mayúsculas.
fn clave(ruta: &Path) -> String {
    format!("{:016x}", huella(ruta.to_string_lossy().to_lowercase().as_bytes()))
}

impl SesionesEnJson {
    pub fn nuevas(carpeta: PathBuf) -> Self {
        Self(carpeta)
    }

    fn carpeta(&self, proyecto: &Path) -> PathBuf {
        self.0.join(clave(proyecto))
    }

    fn sesion(&self, proyecto: &Path) -> PathBuf {
        self.carpeta(proyecto).join("sesion.json")
    }

    fn ejecucion(&self, proyecto: &Path) -> PathBuf {
        self.carpeta(proyecto).join("ejecucion.json")
    }

    fn depuracion(&self, proyecto: &Path) -> PathBuf {
        self.carpeta(proyecto).join("depuracion.json")
    }

    fn respaldo(&self, proyecto: &Path, ruta: &Path) -> PathBuf {
        self.carpeta(proyecto).join(format!("respaldo-{}.json", clave(ruta)))
    }
}

/// Fuera del proyecto: pueden llevar claves y no deben acabar en un repositorio.
impl AlmacenConfiguraciones for SesionesEnJson {
    fn configuraciones(&self, proyecto: &Path) -> Configuraciones {
        let guardadas: ConfiguracionesGuardadas = archivos::cargar_json(&self.ejecucion(proyecto));
        let lista: Vec<_> = guardadas
            .lista
            .into_iter()
            .map(|c| Configuracion {
                nombre: c.nombre,
                objetivo: match c.clase {
                    Clase::Archivo => Objetivo::Archivo(c.objetivo),
                    Clase::Modulo => Objetivo::Modulo(c.objetivo),
                    Clase::Programa => Objetivo::Programa(c.objetivo),
                },
                argumentos: c.argumentos,
                variables: c.variables,
                archivo_variables: c.archivo_variables,
            })
            .collect();
        Configuraciones { elegida: guardadas.elegida.filter(|i| *i < lista.len()), lista }
    }

    fn guardar_configuraciones(
        &self,
        proyecto: &Path,
        valores: &Configuraciones,
    ) -> Result<(), FalloDisco> {
        let lista = valores.lista.iter().map(|c| ConfiguracionGuardada {
            nombre: c.nombre.clone(),
            clase: match c.objetivo {
                Objetivo::Archivo(_) => Clase::Archivo,
                Objetivo::Modulo(_) => Clase::Modulo,
                Objetivo::Programa(_) => Clase::Programa,
            },
            objetivo: c.objetivo.texto().to_owned(),
            argumentos: c.argumentos.clone(),
            variables: c.variables.clone(),
            archivo_variables: c.archivo_variables.clone(),
        });
        let guardadas = ConfiguracionesGuardadas {
            proyecto: proyecto.to_owned(),
            lista: lista.collect(),
            elegida: valores.elegida,
        };
        archivos::guardar_json(&self.ejecucion(proyecto), &guardadas)
    }
}

impl AlmacenDepuracion for SesionesEnJson {
    fn cargar_depuracion(&self, proyecto: &Path) -> DatosDepuracion {
        let guardada: DepuracionGuardada = archivos::cargar_json(&self.depuracion(proyecto));
        let mut puntos = Puntos::default();
        // Las líneas empiezan en 1.
        for p in guardada.puntos.into_iter().filter(|p| p.linea > 0) {
            let PuntoGuardado { ruta, linea, activo, condicion } = p;
            puntos.poner(&ruta, Punto { linea, activo, condicion });
        }
        DatosDepuracion {
            puntos,
            excepciones: match guardada.excepciones {
                Excepciones::Nunca => ParadaEnExcepciones::Nunca,
                Excepciones::NoControladas => ParadaEnExcepciones::NoControladas,
                Excepciones::Todas => ParadaEnExcepciones::Todas,
            },
            bibliotecas: guardada.bibliotecas,
            inspecciones: guardada.inspecciones,
            marco: guardada.marco.map(Into::into),
        }
    }

    fn guardar_depuracion(
        &self,
        proyecto: &Path,
        datos: &DatosDepuracion,
    ) -> Result<(), FalloDisco> {
        let puntos = datos.puntos.iter().map(|(ruta, p)| PuntoGuardado {
            ruta: ruta.to_owned(),
            linea: p.linea,
            activo: p.activo,
            condicion: p.condicion.clone(),
        });
        let guardada = DepuracionGuardada {
            proyecto: proyecto.to_owned(),
            puntos: puntos.collect(),
            excepciones: match datos.excepciones {
                ParadaEnExcepciones::Nunca => Excepciones::Nunca,
                ParadaEnExcepciones::NoControladas => Excepciones::NoControladas,
                ParadaEnExcepciones::Todas => Excepciones::Todas,
            },
            bibliotecas: datos.bibliotecas,
            inspecciones: datos.inspecciones.clone(),
            marco: datos.marco.map(Into::into),
        };
        archivos::guardar_json(&self.depuracion(proyecto), &guardada)
    }
}

impl AlmacenSesiones for SesionesEnJson {
    fn cargar(&self, proyecto: &Path) -> Sesion {
        let guardada: SesionGuardada = archivos::cargar_json(&self.sesion(proyecto));
        let panel = |p: PanelGuardado| PanelSesion {
            archivos: p
                .archivos
                .into_iter()
                .map(|(ruta, cursor, desplazamiento)| ArchivoSesion {
                    ruta,
                    cursor,
                    desplazamiento,
                })
                .collect(),
            activo: p.activo,
        };
        Sesion {
            paneles: guardada.paneles.into_iter().map(panel).collect(),
            panel_activo: guardada.panel_activo,
            carpetas_abiertas: guardada.carpetas_abiertas,
            lateral_oculto: guardada.lateral_oculto,
            ancho_lateral: guardada.ancho_lateral,
        }
    }

    fn guardar(&self, proyecto: &Path, sesion: &Sesion) -> Result<(), FalloDisco> {
        let panel = |p: &PanelSesion| PanelGuardado {
            archivos: p
                .archivos
                .iter()
                .map(|a| (a.ruta.clone(), a.cursor, a.desplazamiento))
                .collect(),
            activo: p.activo,
        };
        let guardada = SesionGuardada {
            proyecto: proyecto.to_owned(),
            paneles: sesion.paneles.iter().map(panel).collect(),
            panel_activo: sesion.panel_activo,
            carpetas_abiertas: sesion.carpetas_abiertas.clone(),
            lateral_oculto: sesion.lateral_oculto,
            ancho_lateral: sesion.ancho_lateral,
        };
        archivos::guardar_json(&self.sesion(proyecto), &guardada)
    }

    fn respaldos(&self, proyecto: &Path) -> Vec<Respaldo> {
        let Ok(contenido) = fs::read_dir(self.carpeta(proyecto)) else { return vec![] };
        contenido
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|r| {
                let nombre = r.file_name().unwrap_or_default().to_string_lossy();
                nombre.starts_with("respaldo-") && nombre.ends_with(".json")
            })
            .map(|ruta| archivos::cargar_json::<RespaldoGuardado>(&ruta))
            // Uno dañado queda vacío: ya se apartó y se anotó en el registro.
            .filter(|r| !r.ruta.as_os_str().is_empty())
            .map(|r| Respaldo { ruta: r.ruta, texto: r.texto, huella: r.huella })
            .collect()
    }

    fn respaldar(&self, proyecto: &Path, respaldo: &Respaldo) -> Result<(), FalloDisco> {
        let guardado = RespaldoGuardado {
            ruta: respaldo.ruta.clone(),
            huella: respaldo.huella,
            texto: respaldo.texto.clone(),
        };
        archivos::guardar_json(&self.respaldo(proyecto, &respaldo.ruta), &guardado)
    }

    fn olvidar(&self, proyecto: &Path, ruta: &Path) -> Result<(), FalloDisco> {
        let respaldo = self.respaldo(proyecto, ruta);
        match fs::remove_file(&respaldo) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(archivos::fallo(&respaldo, &e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use codia_dominio::MarcoPruebas;

    use super::*;

    #[test]
    fn recuerda_la_sesion_de_cada_proyecto() {
        let raiz = tempfile::tempdir().unwrap();
        let sesiones = SesionesEnJson::nuevas(raiz.path().into());
        let sesion = Sesion {
            paneles: vec![PanelSesion {
                archivos: vec![ArchivoSesion {
                    ruta: "C:/p/a.py".into(),
                    cursor: 7,
                    desplazamiento: -20.5,
                }],
                activo: 0,
            }],
            panel_activo: 0,
            carpetas_abiertas: vec!["C:/p/src".into()],
            lateral_oculto: true,
            ancho_lateral: Some(300.),
        };
        sesiones.guardar(Path::new("C:/p"), &sesion).unwrap();
        assert_eq!(sesiones.cargar(Path::new("c:/P")), sesion);
        assert_eq!(sesiones.cargar(Path::new("C:/otro")), Sesion::default());
    }

    #[test]
    fn recuerda_las_configuraciones_de_ejecucion() {
        let raiz = tempfile::tempdir().unwrap();
        let sesiones = SesionesEnJson::nuevas(raiz.path().into());
        let proyecto = Path::new("C:/p");
        assert_eq!(sesiones.configuraciones(proyecto), Configuraciones::default());
        let con = |objetivo| Configuracion {
            nombre: "n".into(),
            objetivo,
            argumentos: "--x".into(),
            variables: "A=1".into(),
            archivo_variables: Some(".env".into()),
        };
        let mut valores = Configuraciones {
            lista: vec![
                con(Objetivo::Archivo("a.py".into())),
                con(Objetivo::Modulo("a.b".into())),
                con(Objetivo::Programa("uvicorn app:app".into())),
            ],
            elegida: Some(2),
        };
        sesiones.guardar_configuraciones(proyecto, &valores).unwrap();
        assert_eq!(sesiones.configuraciones(proyecto), valores);
        // Un número que ya no corresponde a ninguna no debe romper nada.
        valores.lista.pop();
        sesiones.guardar_configuraciones(proyecto, &valores).unwrap();
        assert_eq!(sesiones.configuraciones(proyecto).elegida, None);
    }

    #[test]
    fn recuerda_lo_que_hace_falta_para_depurar() {
        let raiz = tempfile::tempdir().unwrap();
        let sesiones = SesionesEnJson::nuevas(raiz.path().into());
        let proyecto = Path::new("C:/p");
        assert_eq!(sesiones.cargar_depuracion(proyecto), DatosDepuracion::default());
        let mut puntos = Puntos::default();
        let ruta = Path::new("C:/p/a.py");
        puntos.alternar(ruta, 9);
        puntos.poner(ruta, Punto { linea: 3, activo: false, condicion: Some("n > 1".into()) });
        let datos = DatosDepuracion {
            puntos,
            excepciones: ParadaEnExcepciones::Todas,
            bibliotecas: true,
            inspecciones: vec!["len(x)".into()],
            marco: Some(MarcoPruebas::Unittest),
        };
        sesiones.guardar_depuracion(proyecto, &datos).unwrap();
        assert_eq!(sesiones.cargar_depuracion(proyecto), datos);
    }

    #[test]
    fn respalda_y_olvida() {
        let raiz = tempfile::tempdir().unwrap();
        let sesiones = SesionesEnJson::nuevas(raiz.path().into());
        let (proyecto, ruta) = (Path::new("C:/p"), PathBuf::from("C:/p/a.py"));
        assert!(sesiones.respaldos(proyecto).is_empty());
        let mut respaldo = Respaldo { ruta: ruta.clone(), texto: "ñ\n".into(), huella: u64::MAX };
        sesiones.respaldar(proyecto, &respaldo).unwrap();
        respaldo.texto.push('x');
        sesiones.respaldar(proyecto, &respaldo).unwrap();
        assert_eq!(sesiones.respaldos(proyecto), [respaldo]);
        sesiones.olvidar(proyecto, &ruta).unwrap();
        sesiones.olvidar(proyecto, &ruta).unwrap();
        assert!(sesiones.respaldos(proyecto).is_empty());
    }
}
