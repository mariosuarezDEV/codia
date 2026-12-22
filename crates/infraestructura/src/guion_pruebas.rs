//! Habla con el guion de Python que ejecuta las pruebas.

use std::{
    fs::{self, File},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use codia_aplicacion::{FalloDisco, GuionPruebas, PedidoPruebas, Relato};
use codia_dominio::{Fallo, MarcoPruebas, Prueba, Resultado, SucesoPruebas};
use serde::{Deserialize, Serialize};

use crate::{archivos, ayudantes::Ayudantes};

/// Los relatos de una ejecución que se cortó quedan en el disco: se borran pasado un tiempo.
const CADUCIDAD: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Marco {
    Pytest,
    Unittest,
    Django,
}

impl From<MarcoPruebas> for Marco {
    fn from(marco: MarcoPruebas) -> Self {
        match marco {
            MarcoPruebas::Pytest => Self::Pytest,
            MarcoPruebas::Unittest => Self::Unittest,
            MarcoPruebas::Django => Self::Django,
        }
    }
}

impl From<Marco> for MarcoPruebas {
    fn from(marco: Marco) -> Self {
        match marco {
            Marco::Pytest => Self::Pytest,
            Marco::Unittest => Self::Unittest,
            Marco::Django => Self::Django,
        }
    }
}

#[derive(Serialize)]
struct Pedido<'a> {
    accion: &'static str,
    marco: Option<Marco>,
    pruebas: &'a [String],
    depurar: bool,
    relato: &'a Path,
}

#[derive(Deserialize)]
#[serde(tag = "suceso", rename_all = "snake_case")]
enum Suceso {
    Marco { nombre: Marco, disponibles: Vec<Marco> },
    Prueba { id: String, nombre: String, clases: Vec<String>, archivo: PathBuf, linea: Option<u32> },
    Ilegible { archivo: Option<PathBuf>, linea: Option<u32>, mensaje: String },
    Empieza { id: String },
    Acaba(Final),
    Fin,
}

#[derive(Deserialize)]
struct Final {
    id: String,
    estado: Estado,
    segundos: f64,
    #[serde(default)]
    mensaje: Option<String>,
    #[serde(default)]
    archivo: Option<PathBuf>,
    #[serde(default)]
    linea: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Estado {
    Bien,
    Omitida,
    Mal,
    Error,
}

impl From<Suceso> for SucesoPruebas {
    fn from(suceso: Suceso) -> Self {
        match suceso {
            Suceso::Marco { nombre, disponibles } => Self::Marco {
                elegido: nombre.into(),
                disponibles: disponibles.into_iter().map(Into::into).collect(),
            },
            Suceso::Prueba { id, nombre, clases, archivo, linea } => {
                Self::Descubierta(Prueba { id, nombre, clases, archivo, linea })
            }
            Suceso::Ilegible { archivo, linea, mensaje } => {
                let lugar = archivo.map(|a| (a, linea.unwrap_or(1)));
                Self::Ilegible(Fallo { mensaje, lugar })
            }
            Suceso::Empieza { id } => Self::Empieza(id),
            Suceso::Acaba(Final { id, estado, segundos, mensaje, archivo, linea }) => Self::Acaba {
                id,
                resultado: match estado {
                    Estado::Bien => Resultado::Bien,
                    Estado::Omitida => Resultado::Omitida,
                    Estado::Mal => Resultado::Mal,
                    Estado::Error => Resultado::Error,
                },
                segundos,
                fallo: mensaje.map(|mensaje| Fallo { mensaje, lugar: archivo.zip(linea) }),
            },
            Suceso::Fin => Self::Fin,
        }
    }
}

/// Lee los sucesos de un archivo que todavía se está escribiendo.
struct RelatoEnArchivo {
    archivo: File,
    /// Última línea, si todavía no está entera.
    resto: Vec<u8>,
    /// Se borran al terminar de leer.
    rutas: [PathBuf; 2],
}

impl Relato for RelatoEnArchivo {
    fn nuevos(&mut self) -> Vec<SucesoPruebas> {
        if let Err(error) = self.archivo.read_to_end(&mut self.resto) {
            log::warn!("Relato de las pruebas: {error}");
        }
        let Some(fin) = self.resto.iter().rposition(|b| *b == b'\n') else { return vec![] };
        let completas: Vec<u8> = self.resto.drain(..=fin).collect();
        completas
            .split(|b| *b == b'\n')
            .filter(|linea| !linea.is_empty())
            .filter_map(|linea| {
                serde_json::from_slice::<Suceso>(linea)
                    .inspect_err(|e| log::warn!("Suceso de pruebas no válido: {e}"))
                    .ok()
            })
            .map(Into::into)
            .collect()
    }
}

impl Drop for RelatoEnArchivo {
    fn drop(&mut self) {
        for ruta in &self.rutas {
            _ = fs::remove_file(ruta);
        }
    }
}

pub struct GuionEnPython {
    ayudantes: Ayudantes,
    carpeta: PathBuf,
}

impl GuionEnPython {
    pub fn nuevo(herramientas: &Path) -> Self {
        Self { ayudantes: Ayudantes::en(herramientas), carpeta: herramientas.join("pruebas") }
    }

    fn quitar_antiguos(&self) {
        let antiguo = |ruta: &Path| {
            let modificado = fs::metadata(ruta).and_then(|m| m.modified());
            modificado.is_ok_and(|m| {
                SystemTime::now().duration_since(m).is_ok_and(|edad| edad > CADUCIDAD)
            })
        };
        let contenido = fs::read_dir(&self.carpeta).into_iter().flatten().flatten();
        for ruta in contenido.map(|e| e.path()).filter(|r| antiguo(r)) {
            _ = fs::remove_file(ruta);
        }
    }
}

impl GuionPruebas for GuionEnPython {
    fn preparar(
        &self,
        pedido: &PedidoPruebas,
    ) -> Result<(Vec<String>, Box<dyn Relato>), FalloDisco> {
        let guion = self.ayudantes.pruebas()?;
        self.quitar_antiguos();
        let crear = || {
            fs::create_dir_all(&self.carpeta)?;
            let nuevo = |sufijo| {
                let archivo = tempfile::Builder::new().suffix(sufijo).tempfile_in(&self.carpeta)?;
                archivo.keep().map_err(|e| e.error)
            };
            let (relato, ruta_relato) = nuevo(".relato")?;
            let (mut archivo, ruta_pedido) = nuevo(".pedido")?;
            let datos = Pedido {
                accion: if pedido.descubrir { "descubrir" } else { "ejecutar" },
                marco: pedido.marco.map(Into::into),
                pruebas: &pedido.pruebas,
                depurar: pedido.depurar,
                relato: &ruta_relato,
            };
            archivo.write_all(&serde_json::to_vec(&datos)?)?;
            Ok((relato, [ruta_pedido, ruta_relato]))
        };
        let (archivo, rutas) = crear().map_err(|e| archivos::fallo(&self.carpeta, &e))?;
        let argumentos = [&guion, &rutas[0]].map(|r| r.to_string_lossy().into_owned()).to_vec();
        Ok((argumentos, Box::new(RelatoEnArchivo { archivo, resto: vec![], rutas })))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cuenta_lo_que_se_va_escribiendo() {
        let raiz = tempfile::tempdir().unwrap();
        let guion = GuionEnPython::nuevo(raiz.path());
        let pedido = PedidoPruebas {
            pruebas: vec!["a.py::ñ".into()],
            marco: Some(MarcoPruebas::Django),
            ..Default::default()
        };
        let (argumentos, mut relato) = guion.preparar(&pedido).unwrap();
        let datos: serde_json::Value =
            serde_json::from_slice(&fs::read(&argumentos[1]).unwrap()).unwrap();
        assert_eq!((&datos["accion"], &datos["marco"]), (&"ejecutar".into(), &"django".into()));
        assert_eq!(datos["pruebas"][0], "a.py::ñ");

        let ruta = PathBuf::from(datos["relato"].as_str().unwrap());
        let mut escribe = File::options().append(true).open(&ruta).unwrap();
        assert!(relato.nuevos().is_empty());
        escribe.write_all(b"{\"suceso\":\"empieza\",\"id\":\"a\"}\nbasura\n{\"suceso\":").unwrap();
        assert_eq!(relato.nuevos(), [SucesoPruebas::Empieza("a".into())]);
        assert!(relato.nuevos().is_empty(), "la última línea está a medias");
        escribe
            .write_all(
                b"\"acaba\",\"id\":\"a\",\"estado\":\"mal\",\"segundos\":1.5,\
                  \"mensaje\":\"m\",\"archivo\":\"C:/a.py\",\"linea\":3}\n\
                  {\"suceso\":\"fin\",\"codigo\":1}\n",
            )
            .unwrap();
        let fallo = Fallo { mensaje: "m".into(), lugar: Some(("C:/a.py".into(), 3)) };
        assert_eq!(
            relato.nuevos(),
            [
                SucesoPruebas::Acaba {
                    id: "a".into(),
                    resultado: Resultado::Mal,
                    segundos: 1.5,
                    fallo: Some(fallo),
                },
                SucesoPruebas::Fin,
            ]
        );
        drop((escribe, relato));
        assert_eq!(fs::read_dir(ruta.parent().unwrap()).unwrap().count(), 0, "no deja restos");
    }
}
