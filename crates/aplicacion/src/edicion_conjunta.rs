//! Cambios que afectan a varios archivos a la vez, como renombrar un símbolo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use codia_dominio::{aplicar_cambios, bytes_de};
use thiserror::Error;

use crate::{
    ArchivoHallado, CambiosArchivo, Documentos, FalloAbrir, FalloGuardar, Leido, Lugar, linea_en,
};

/// Texto que se está editando. Para los demás archivos vale lo que hay en el disco.
pub type EnEdicion = HashMap<PathBuf, String>;

/// Un archivo antes y después. Con los dos textos se puede comprobar, aplicar y deshacer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edicion {
    pub ruta: PathBuf,
    pub antes: String,
    pub despues: String,
    pub cambios: usize,
}

impl Edicion {
    pub fn invertida(self) -> Self {
        Self { antes: self.despues, despues: self.antes, ..self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloEdicion {
    #[error(transparent)]
    Abrir(#[from] FalloAbrir),
    /// Los cambios se calcularon sobre otro texto.
    #[error("{0} cambió mientras tanto")]
    Desfasado(PathBuf),
}

impl Documentos {
    fn texto_actual(&self, ruta: &Path, en_edicion: &EnEdicion) -> Result<String, FalloAbrir> {
        match en_edicion.get(ruta) {
            Some(texto) => Ok(texto.clone()),
            None => self.abrir(ruta).map(|d| d.guardado.to_string()),
        }
    }

    /// Calcula cómo queda cada archivo sin tocar ninguno. Falla entero si uno solo no encaja:
    /// a medias dejaría el código roto. Con `anterior`, todo lo que se sustituya debe ser eso.
    pub fn preparar(
        &self,
        archivos: &[CambiosArchivo],
        en_edicion: &EnEdicion,
        anterior: Option<&str>,
    ) -> Result<Vec<Edicion>, FalloEdicion> {
        archivos
            .iter()
            .map(|archivo| {
                let antes = self.texto_actual(&archivo.ruta, en_edicion)?;
                let encaja = anterior.is_none_or(|anterior| {
                    archivo.cambios.iter().all(|c| &antes[bytes_de(&antes, c.tramo)] == anterior)
                });
                let despues = aplicar_cambios(&antes, &archivo.cambios)
                    .filter(|_| encaja)
                    .ok_or_else(|| FalloEdicion::Desfasado(archivo.ruta.clone()))?;
                Ok(Edicion {
                    ruta: archivo.ruta.clone(),
                    antes,
                    despues,
                    cambios: archivo.cambios.len(),
                })
            })
            .collect()
    }

    /// Escribe en el disco una edición, solo si el archivo sigue como estaba al prepararla.
    pub fn escribir(&self, edicion: &Edicion) -> Result<(), FalloGuardar> {
        let documento = self.abrir(&edicion.ruta).map_err(|fallo| match fallo {
            FalloAbrir::Disco(fallo) => FalloGuardar::Disco(fallo),
            FalloAbrir::NoEsTexto => FalloGuardar::Conflicto(Box::default()),
        })?;
        if *documento.guardado != *edicion.antes {
            return Err(FalloGuardar::Conflicto(Box::new(Leido {
                texto: documento.guardado.to_string(),
                formato: documento.formato,
                huella: documento.huella.unwrap_or_default(),
            })));
        }
        self.guardar(&documento, &edicion.despues, false).map(|_| ())
    }

    /// Agrupa lugares por archivo con la línea de cada uno. Omite lo que ya no se puede leer.
    pub fn situar(&self, mut lugares: Vec<Lugar>, en_edicion: &EnEdicion) -> Vec<ArchivoHallado> {
        lugares.sort_by(|a, b| (&a.ruta, a.tramo.inicio).cmp(&(&b.ruta, b.tramo.inicio)));
        lugares.dedup();
        lugares
            .chunk_by(|a, b| a.ruta == b.ruta)
            .filter_map(|grupo| {
                let ruta = grupo[0].ruta.clone();
                let texto = self.texto_actual(&ruta, en_edicion).ok()?;
                let lineas = grupo
                    .iter()
                    .map(|l| {
                        linea_en(&texto, l.tramo.inicio.linea as usize, bytes_de(&texto, l.tramo))
                    })
                    .collect();
                Some(ArchivoHallado { ruta, lineas })
            })
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use std::sync::Arc;

    use codia_dominio::{CambioTexto, Posicion, Tramo};

    use super::*;
    use crate::gestion_archivos::pruebas::EnMemoria;

    fn tramo(linea: u32, inicio: u32, fin: u32) -> Tramo {
        let p = |columna| Posicion { linea, columna };
        Tramo { inicio: p(inicio), fin: p(fin) }
    }

    fn cambios(ruta: &str, tramos: &[Tramo]) -> CambiosArchivo {
        let cambio = |t: &Tramo| CambioTexto { tramo: *t, nuevo: "total".into() };
        CambiosArchivo { ruta: ruta.into(), cambios: tramos.iter().map(cambio).collect() }
    }

    fn preparar() -> (Arc<EnMemoria>, Documentos) {
        let disco = Arc::new(EnMemoria::default());
        disco.poner("a.py", "suma = 1\r\nprint(suma)\r\n");
        disco.poner("b.py", "from a import suma\n");
        (disco.clone(), Documentos::nuevos(disco))
    }

    #[test]
    fn renombra_en_varios_archivos_y_se_deshace() {
        let (disco, documentos) = preparar();
        let pedido = [
            cambios("a.py", &[tramo(0, 0, 4), tramo(1, 6, 10)]),
            cambios("b.py", &[tramo(0, 14, 18)]),
        ];
        // Lo que se está editando manda sobre el disco.
        let editado = EnEdicion::from([("b.py".into(), "from a import suma  # nuevo\n".into())]);
        let ediciones = documentos.preparar(&pedido, &editado, Some("suma")).unwrap();
        assert_eq!(ediciones[1].despues, "from a import total  # nuevo\n");
        assert_eq!((ediciones[0].cambios, disco.texto("b.py").contains("suma")), (2, true));
        documentos.escribir(&ediciones[0]).unwrap();
        assert_eq!(disco.texto("a.py"), "total = 1\r\nprint(total)\r\n");
        documentos.escribir(&ediciones[0].clone().invertida()).unwrap();
        assert_eq!(disco.texto("a.py"), "suma = 1\r\nprint(suma)\r\n");
    }

    #[test]
    fn no_hace_nada_si_algo_no_encaja() {
        let (disco, documentos) = preparar();
        let bien = cambios("a.py", &[tramo(0, 0, 4)]);
        let vacio = EnEdicion::new();
        let otro = [bien.clone(), cambios("b.py", &[tramo(0, 0, 4)])];
        let fallo = documentos.preparar(&otro, &vacio, Some("suma"));
        assert_eq!(fallo, Err(FalloEdicion::Desfasado("b.py".into())));
        let pisados = [cambios("a.py", &[tramo(0, 0, 4), tramo(0, 2, 6)])];
        assert!(documentos.preparar(&pisados, &vacio, None).is_err());
        assert!(documentos.preparar(&[cambios("no.py", &[])], &vacio, None).is_err());

        let edicion = documentos.preparar(&[bien], &vacio, None).unwrap().remove(0);
        disco.poner("a.py", "ajeno\n");
        assert!(matches!(documentos.escribir(&edicion), Err(FalloGuardar::Conflicto(_))));
        disco.poner("a.py", "\0");
        assert!(matches!(documentos.escribir(&edicion), Err(FalloGuardar::Conflicto(_))));
        disco.quitar("a.py");
        assert!(matches!(documentos.escribir(&edicion), Err(FalloGuardar::Disco(_))));
    }

    #[test]
    fn situa_los_lugares_en_sus_lineas() {
        let (_, documentos) = preparar();
        let lugar = |ruta: &str, tramo| Lugar { ruta: ruta.into(), tramo };
        let lugares = vec![
            lugar("b.py", tramo(0, 14, 18)),
            lugar("a.py", tramo(1, 6, 10)),
            lugar("a.py", tramo(0, 0, 4)),
            lugar("a.py", tramo(0, 0, 4)),
            lugar("no.py", tramo(0, 0, 4)),
        ];
        let hallados = documentos.situar(lugares, &EnEdicion::new());
        assert_eq!(hallados.len(), 2);
        let lineas = &hallados[0].lineas;
        assert_eq!((lineas.len(), lineas[1].numero), (2, 1));
        assert_eq!(lineas[1].texto, "print(suma)");
        assert_eq!(&lineas[1].texto[lineas[1].en_texto.clone()], "suma");
    }
}
