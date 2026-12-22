use std::{
    hash::{DefaultHasher, Hasher as _},
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::{Formato, Lenguaje, NoSePuedeCodificar, Patron};
use thiserror::Error;

use crate::{ArchivosProyecto, CausaDisco, FalloDisco};

/// Un archivo más grande dejaría el editor sin responder.
const TAMAÑO_MAXIMO: u64 = 20 * 1024 * 1024;

/// Identifica un contenido para saber si el archivo cambió en disco.
pub fn huella(bytes: &[u8]) -> u64 {
    let mut suma = DefaultHasher::new();
    suma.write(bytes);
    suma.finish()
}

/// Estado de un archivo abierto respecto al disco. El texto en edición lo tiene el editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Documento {
    pub ruta: PathBuf,
    pub formato: Formato,
    /// Último texto leído o guardado.
    pub guardado: Arc<str>,
    /// Huella del archivo en disco. `None` si se borró.
    pub huella: Option<u64>,
}

/// Contenido actual del disco.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leido {
    pub texto: String,
    pub formato: Formato,
    pub huella: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CambioExterno {
    Ninguno,
    /// No había cambios propios: basta con mostrar lo nuevo.
    Recargar(Leido),
    /// Hay cambios en ambos lados: decide el usuario.
    Conflicto(Leido),
    Borrado,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloAbrir {
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    #[error("el archivo no es de texto")]
    NoEsTexto,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloGuardar {
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    #[error(transparent)]
    Codificacion(#[from] NoSePuedeCodificar),
    #[error("otro programa cambió el archivo")]
    Conflicto(Box<Leido>),
}

impl Documento {
    pub fn lenguaje(&self) -> Lenguaje {
        Lenguaje::de(&self.ruta)
    }

    /// Da por bueno lo que hay en disco. Los cambios propios, si los hay, siguen sin guardar.
    pub fn aceptar(&mut self, leido: &Leido) {
        self.formato = leido.formato.clone();
        self.guardado = leido.texto.as_str().into();
        self.huella = Some(leido.huella);
    }
}

/// Abre y guarda archivos sin perder nunca los cambios de otro programa ni los del usuario.
pub struct Documentos {
    archivos: Arc<dyn ArchivosProyecto>,
}

impl Documentos {
    pub fn nuevos(archivos: Arc<dyn ArchivosProyecto>) -> Self {
        Self { archivos }
    }

    pub fn abrir(&self, ruta: &Path) -> Result<Documento, FalloAbrir> {
        let leido = self.leer(ruta)?;
        Ok(Documento {
            ruta: ruta.to_owned(),
            formato: leido.formato,
            guardado: leido.texto.into(),
            huella: Some(leido.huella),
        })
    }

    fn leer(&self, ruta: &Path) -> Result<Leido, FalloAbrir> {
        let bytes = self.archivos.leer(ruta, TAMAÑO_MAXIMO)?;
        let (texto, formato) = Formato::leer(&bytes, Lenguaje::de(ruta).es_python())
            .map_err(|_| FalloAbrir::NoEsTexto)?;
        Ok(Leido { texto, formato, huella: huella(&bytes) })
    }

    /// Guarda `texto`. Si el archivo cambió desde que se leyó no lo toca, salvo con `forzar`.
    pub fn guardar(
        &self,
        documento: &Documento,
        texto: &str,
        forzar: bool,
    ) -> Result<Documento, FalloGuardar> {
        if !forzar && let CambioExterno::Conflicto(leido) = self.comparar(documento, None)? {
            return Err(FalloGuardar::Conflicto(leido.into()));
        }
        let es_python = documento.lenguaje().es_python();
        let (bytes, formato) = documento.formato.escribir(texto, es_python)?;
        self.archivos.guardar(&documento.ruta, &bytes)?;
        Ok(Documento {
            ruta: documento.ruta.clone(),
            formato,
            guardado: texto.into(),
            huella: Some(huella(&bytes)),
        })
    }

    /// Compara con el disco. `editado` es el texto del editor; `None` equivale a tener cambios.
    pub fn comparar(
        &self,
        documento: &Documento,
        editado: Option<&str>,
    ) -> Result<CambioExterno, FalloDisco> {
        let leido = match self.leer(&documento.ruta) {
            Ok(leido) => leido,
            Err(FalloAbrir::Disco(f)) if f.causa == CausaDisco::NoExiste => {
                return Ok(CambioExterno::Borrado);
            }
            Err(FalloAbrir::Disco(fallo)) => return Err(fallo),
            Err(FalloAbrir::NoEsTexto) => {
                return Err(FalloDisco {
                    ruta: documento.ruta.clone(),
                    detalle: FalloAbrir::NoEsTexto.to_string(),
                    causa: CausaDisco::Otra,
                });
            }
        };
        Ok(if Some(leido.huella) == documento.huella {
            CambioExterno::Ninguno
        } else if editado.is_some_and(|t| t == &*documento.guardado || t == leido.texto) {
            CambioExterno::Recargar(leido)
        } else {
            CambioExterno::Conflicto(leido)
        })
    }

    /// Reemplaza en un archivo que no está abierto. Devuelve cuántos cambios hizo.
    pub fn reemplazar(
        &self,
        ruta: &Path,
        patron: &Patron,
        nuevo: &str,
    ) -> Result<usize, FalloGuardar> {
        let documento = match self.abrir(ruta) {
            Ok(documento) => documento,
            Err(FalloAbrir::Disco(fallo)) => return Err(fallo.into()),
            // La búsqueda no muestra archivos binarios.
            Err(FalloAbrir::NoEsTexto) => return Ok(0),
        };
        let Some((texto, cuantos)) = patron.reemplazar_todo(&documento.guardado, nuevo) else {
            return Ok(0);
        };
        self.guardar(&documento, &texto, false)?;
        Ok(cuantos)
    }
}

#[cfg(test)]
mod pruebas {
    use codia_dominio::Consulta;

    use super::*;
    use crate::gestion_archivos::pruebas::EnMemoria;

    fn preparar(contenido: &str) -> (Arc<EnMemoria>, Documentos, Documento) {
        let disco = Arc::new(EnMemoria::default());
        disco.poner("a.py", contenido);
        let documentos = Documentos::nuevos(disco.clone());
        let documento = documentos.abrir(Path::new("a.py")).unwrap();
        (disco, documentos, documento)
    }

    #[test]
    fn guarda_y_recuerda_lo_guardado() {
        let (disco, documentos, documento) = preparar("a\r\n");
        assert_eq!(&*documento.guardado, "a\n");
        let documento = documentos.guardar(&documento, "b\n", false).unwrap();
        assert_eq!(disco.texto("a.py"), "b\r\n");
        assert_eq!(documentos.comparar(&documento, None), Ok(CambioExterno::Ninguno));
    }

    #[test]
    fn nunca_pisa_los_cambios_de_otro_programa() {
        let (disco, documentos, documento) = preparar("a\n");
        disco.poner("a.py", "ajeno\n");
        let Err(FalloGuardar::Conflicto(leido)) = documentos.guardar(&documento, "mío\n", false)
        else {
            panic!("debía avisar");
        };
        assert_eq!((leido.texto.as_str(), disco.texto("a.py")), ("ajeno\n", "ajeno\n".into()));
        documentos.guardar(&documento, "mío\n", true).unwrap();
        assert_eq!(disco.texto("a.py"), "mío\n");
    }

    #[test]
    fn distingue_los_cambios_externos() {
        let (disco, documentos, mut documento) = preparar("a\n");
        disco.poner("a.py", "b\n");
        let comparar = |d: &Documento, t| documentos.comparar(d, Some(t)).unwrap();
        assert!(matches!(comparar(&documento, "a\n"), CambioExterno::Recargar(_)));
        assert!(matches!(comparar(&documento, "b\n"), CambioExterno::Recargar(_)), "mismo texto");
        let CambioExterno::Conflicto(leido) = comparar(&documento, "c\n") else {
            panic!("debía haber conflicto");
        };
        documento.aceptar(&leido);
        assert_eq!(comparar(&documento, "c\n"), CambioExterno::Ninguno);
        disco.quitar("a.py");
        assert_eq!(comparar(&documento, "b\n"), CambioExterno::Borrado);
        documentos.guardar(&documento, "b\n", false).unwrap();
        assert_eq!(disco.texto("a.py"), "b\n", "se puede volver a crear");
    }

    #[test]
    fn no_abre_ni_guarda_lo_que_no_puede() {
        let (disco, documentos, documento) = preparar("# coding: latin-1\n");
        let fallo = documentos.guardar(&documento, "# coding: latin-1\n'€'\n", false);
        assert!(matches!(fallo, Err(FalloGuardar::Codificacion(_))));
        assert_eq!(disco.texto("a.py"), "# coding: latin-1\n");
        disco.poner("b.bin", "\0\0");
        assert_eq!(documentos.abrir(Path::new("b.bin")), Err(FalloAbrir::NoEsTexto));
        assert!(matches!(documentos.abrir(Path::new("no")), Err(FalloAbrir::Disco(_))));
        disco.poner("a.py", "\0");
        assert!(documentos.comparar(&documento, None).is_err());
    }

    #[test]
    fn reemplaza_en_archivos_cerrados() {
        let (disco, documentos, _) = preparar("x = 1\r\nx = 2\r\n");
        let consulta = Consulta { texto: "x".into(), ..Default::default() };
        let patron = consulta.compilar().unwrap().unwrap();
        let reemplazar = |ruta| documentos.reemplazar(Path::new(ruta), &patron, "y");
        assert_eq!(reemplazar("a.py"), Ok(2));
        assert_eq!(disco.texto("a.py"), "y = 1\r\ny = 2\r\n");
        assert_eq!(reemplazar("a.py"), Ok(0));
        assert!(reemplazar("no").is_err());
        disco.poner("b.bin", "x\0");
        assert_eq!(reemplazar("b.bin"), Ok(0));
    }
}
