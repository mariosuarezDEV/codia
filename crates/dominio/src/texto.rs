//! Codificación y saltos de línea. Guardar un archivo sin editarlo debe dejarlo idéntico.

use std::{sync::Arc, sync::LazyLock};

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use regex::Regex;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codificacion {
    Utf8 {
        bom: bool,
    },
    Utf16 {
        big_endian: bool,
    },
    /// ISO-8859-1 tal como lo entiende Python: cada byte es un carácter.
    Latin1,
    Otra(&'static Encoding),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinDeLinea {
    Lf,
    CrLf,
    Cr,
}

impl FinDeLinea {
    fn texto(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Finales {
    Iguales(FinDeLinea),
    /// Se recuerda el de cada línea para no cambiar las que no se editen.
    Mezclados {
        texto: Arc<str>,
        fines: Arc<[FinDeLinea]>,
        habitual: FinDeLinea,
    },
}

/// Cómo se guarda un texto en disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formato {
    codificacion: Codificacion,
    /// La que dice el propio archivo de Python. Puede ser falsa y no coincidir con la real.
    declarada: Option<Codificacion>,
    finales: Finales,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el contenido no es texto")]
pub struct NoEsTexto;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{codificacion} no puede representar «{caracter}»")]
pub struct NoSePuedeCodificar {
    pub codificacion: String,
    pub caracter: char,
}

impl Default for Formato {
    fn default() -> Self {
        Self {
            codificacion: Codificacion::Utf8 { bom: false },
            declarada: None,
            finales: Finales::Iguales(FinDeLinea::Lf),
        }
    }
}

impl Codificacion {
    pub fn nombre(self) -> String {
        match self {
            Self::Utf8 { bom: false } => "UTF-8".into(),
            Self::Utf8 { bom: true } => "UTF-8 con BOM".into(),
            Self::Utf16 { big_endian: false } => "UTF-16 LE".into(),
            Self::Utf16 { big_endian: true } => "UTF-16 BE".into(),
            Self::Latin1 => "ISO-8859-1".into(),
            Self::Otra(otra) => otra.name().into(),
        }
    }

    fn de_python(nombre: &str) -> Option<Self> {
        let nombre = nombre.to_ascii_lowercase().replace('_', "-");
        match nombre.as_str() {
            "latin-1" | "latin1" | "l1" | "iso-8859-1" | "iso8859-1" | "8859" | "cp819" => {
                Some(Self::Latin1)
            }
            // ASCII es un subconjunto de UTF-8.
            "ascii" | "us-ascii" | "utf-8" | "utf8" | "utf-8-sig" => {
                Some(Self::Utf8 { bom: false })
            }
            _ => Encoding::for_label(nombre.as_bytes()).filter(|e| *e != UTF_8).map(Self::Otra),
        }
    }

    fn decodificar(self, bytes: &[u8]) -> Option<String> {
        match self {
            Self::Utf8 { bom } => {
                let bytes = if bom { bytes.get(3..)? } else { bytes };
                String::from_utf8(bytes.to_vec()).ok()
            }
            Self::Utf16 { big_endian } => {
                let (pares, resto) = bytes.get(2..)?.as_chunks::<2>();
                if !resto.is_empty() {
                    return None;
                }
                let leer = if big_endian { u16::from_be_bytes } else { u16::from_le_bytes };
                char::decode_utf16(pares.iter().map(|p| leer(*p))).collect::<Result<_, _>>().ok()
            }
            Self::Latin1 => Some(bytes.iter().map(|b| char::from(*b)).collect()),
            Self::Otra(otra) => {
                let texto = otra
                    .decode_without_bom_handling_and_without_replacement(bytes)
                    .map(|t| t.into_owned())?;
                // Algunas codificaciones admiten varias formas de escribir lo mismo.
                (self.codificar(&texto).ok()? == bytes).then_some(texto)
            }
        }
    }

    fn codificar(self, texto: &str) -> Result<Vec<u8>, NoSePuedeCodificar> {
        let falla = |caracter| NoSePuedeCodificar { codificacion: self.nombre(), caracter };
        Ok(match self {
            Self::Utf8 { bom: false } => texto.as_bytes().to_vec(),
            Self::Utf8 { bom: true } => [b"\xEF\xBB\xBF", texto.as_bytes()].concat(),
            Self::Utf16 { big_endian } => {
                let escribir = if big_endian { u16::to_be_bytes } else { u16::to_le_bytes };
                std::iter::once(0xFEFF).chain(texto.encode_utf16()).flat_map(escribir).collect()
            }
            Self::Latin1 => texto
                .chars()
                .map(|c| u8::try_from(u32::from(c)).map_err(|_| falla(c)))
                .collect::<Result<_, _>>()?,
            Self::Otra(otra) => {
                let (bytes, _, con_errores) = otra.encode(texto);
                if con_errores {
                    let culpable = texto.chars().find(|c| otra.encode(&c.to_string()).2);
                    return Err(falla(culpable.unwrap_or(char::REPLACEMENT_CHARACTER)));
                }
                bytes.into_owned()
            }
        })
    }
}

impl Formato {
    /// Lee un archivo. El texto resultante siempre separa las líneas con `\n`.
    pub fn leer(bytes: &[u8], es_python: bool) -> Result<(String, Self), NoEsTexto> {
        let inicio = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
        let declarada = es_python.then(|| declarada(&inicio)).flatten();
        let candidatas = if bytes.starts_with(b"\xEF\xBB\xBF") {
            vec![Codificacion::Utf8 { bom: true }]
        } else if bytes.starts_with(b"\xFF\xFE") {
            vec![Codificacion::Utf16 { big_endian: false }]
        } else if bytes.starts_with(b"\xFE\xFF") {
            vec![Codificacion::Utf16 { big_endian: true }]
        } else if bytes.contains(&0) {
            return Err(NoEsTexto);
        } else {
            // Windows-1252 admite cualquier byte: siempre se puede abrir y guardar igual.
            declarada
                .into_iter()
                .chain([Codificacion::Utf8 { bom: false }, Codificacion::Otra(WINDOWS_1252)])
                .collect()
        };
        let (codificacion, crudo) = candidatas
            .into_iter()
            .find_map(|c| c.decodificar(bytes).map(|texto| (c, texto)))
            .ok_or(NoEsTexto)?;
        let (texto, finales) = separar_lineas(crudo);
        Ok((texto, Self { codificacion, declarada, finales }))
    }

    /// Prepara el texto para guardarlo. Devuelve también el formato que tendrá el archivo.
    pub fn escribir(
        &self,
        texto: &str,
        es_python: bool,
    ) -> Result<(Vec<u8>, Self), NoSePuedeCodificar> {
        // Python manda: si se cambia la declaración, el archivo se guarda como dice.
        let nueva = es_python.then(|| declarada(texto)).flatten();
        let codificacion = match self.codificacion {
            con_marca @ (Codificacion::Utf8 { bom: true } | Codificacion::Utf16 { .. }) => {
                con_marca
            }
            actual if nueva == self.declarada => actual,
            actual => nueva.unwrap_or(actual),
        };
        let (crudo, finales) = self.finales.aplicar(texto);
        Ok((codificacion.codificar(&crudo)?, Self { codificacion, declarada: nueva, finales }))
    }

    pub fn codificacion(&self) -> Codificacion {
        self.codificacion
    }

    /// `None` si el archivo mezcla varios.
    pub fn fin_de_linea(&self) -> Option<FinDeLinea> {
        match self.finales {
            Finales::Iguales(fin) => Some(fin),
            Finales::Mezclados { .. } => None,
        }
    }
}

/// Codificación escrita en las dos primeras líneas de un archivo de Python (PEP 263).
fn declarada(texto: &str) -> Option<Codificacion> {
    static DECLARACION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[ \t\f]*#.*?coding[:=][ \t]*([-_.a-zA-Z0-9]+)").expect("expresión fija")
    });
    let mut lineas = texto.split(['\n', '\r']).filter(|l| !l.is_empty());
    let primera = lineas.next()?;
    let buscar = |linea| DECLARACION.captures(linea).map(|c| c[1].to_owned());
    let nombre = buscar(primera).or_else(|| {
        // La segunda línea solo cuenta si la primera está vacía o es un comentario.
        let vacia = primera.trim().is_empty() || primera.trim_start().starts_with('#');
        vacia.then(|| lineas.next().and_then(buscar)).flatten()
    })?;
    Codificacion::de_python(&nombre)
}

fn separar_lineas(crudo: String) -> (String, Finales) {
    if !crudo.contains('\r') {
        return (crudo, Finales::Iguales(FinDeLinea::Lf));
    }
    let mut texto = String::with_capacity(crudo.len());
    let mut fines = vec![];
    let mut resto = crudo.as_str();
    while let Some(i) = resto.find(['\n', '\r']) {
        let fin = if resto[i..].starts_with("\r\n") {
            FinDeLinea::CrLf
        } else if resto[i..].starts_with('\r') {
            FinDeLinea::Cr
        } else {
            FinDeLinea::Lf
        };
        texto.push_str(&resto[..i]);
        texto.push('\n');
        fines.push(fin);
        resto = &resto[i + fin.texto().len()..];
    }
    texto.push_str(resto);
    if fines.iter().all(|f| *f == fines[0]) {
        return (texto, Finales::Iguales(fines[0]));
    }
    let cuantos = |fin| fines.iter().filter(|f| **f == fin).count();
    let habitual = [FinDeLinea::Cr, FinDeLinea::CrLf, FinDeLinea::Lf]
        .into_iter()
        .max_by_key(|fin| cuantos(*fin))
        .unwrap_or(FinDeLinea::Lf);
    let finales =
        Finales::Mezclados { texto: texto.as_str().into(), fines: fines.into(), habitual };
    (texto, finales)
}

impl Finales {
    fn aplicar(&self, nuevo: &str) -> (String, Self) {
        match self {
            Self::Iguales(FinDeLinea::Lf) => (nuevo.to_owned(), self.clone()),
            Self::Iguales(fin) => (nuevo.replace('\n', fin.texto()), self.clone()),
            Self::Mezclados { texto, fines, habitual } => {
                let antes: Vec<_> = texto.split('\n').collect();
                let ahora: Vec<_> = nuevo.split('\n').collect();
                let comun = antes.len().min(ahora.len());
                let inicio = (0..comun).take_while(|i| antes[*i] == ahora[*i]).count();
                let final_ = (1..=comun - inicio)
                    .take_while(|i| antes[antes.len() - i] == ahora[ahora.len() - i])
                    .count();
                let mut crudo = String::with_capacity(nuevo.len() + ahora.len());
                let mut nuevos = Vec::with_capacity(ahora.len());
                for (i, linea) in ahora.iter().enumerate() {
                    crudo.push_str(linea);
                    if i + 1 == ahora.len() {
                        break;
                    }
                    // Lo que no cambió, al principio y al final, conserva su salto de línea.
                    let original = if i < inicio {
                        fines.get(i)
                    } else if ahora.len() - i <= final_ {
                        fines.get(antes.len() - (ahora.len() - i))
                    } else {
                        None
                    };
                    let fin = original.copied().unwrap_or(*habitual);
                    crudo.push_str(fin.texto());
                    nuevos.push(fin);
                }
                let finales = Self::Mezclados {
                    texto: nuevo.into(),
                    fines: nuevos.into(),
                    habitual: *habitual,
                };
                (crudo, finales)
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ida_y_vuelta(bytes: &[u8], es_python: bool) -> (String, String) {
        let (texto, formato) = Formato::leer(bytes, es_python).unwrap();
        let (guardado, despues) = formato.escribir(&texto, es_python).unwrap();
        assert_eq!(guardado, bytes, "{texto:?}");
        assert_eq!(despues.codificacion(), formato.codificacion());
        (texto, formato.codificacion().nombre())
    }

    #[test]
    fn guardar_sin_editar_deja_los_mismos_bytes() {
        for (bytes, texto, codificacion) in [
            (&b""[..], "", "UTF-8"),
            ("año = '€'\n".as_bytes(), "año = '€'\n", "UTF-8"),
            (b"\xEF\xBB\xBFa\r\nb", "a\nb", "UTF-8 con BOM"),
            (b"\xFF\xFEa\0\r\0\n\0", "a\n", "UTF-16 LE"),
            (b"\xFE\xFF\0a\0\n", "a\n", "UTF-16 BE"),
            (b"a\xF1o \x80 \x81\r\n", "año € \u{81}\n", "windows-1252"),
            (b"a\r\nb\nc\rd\n\r\n", "a\nb\nc\nd\n\n", "UTF-8"),
            (b"a\rb\r", "a\nb\n", "UTF-8"),
        ] {
            assert_eq!(ida_y_vuelta(bytes, false), (texto.into(), codificacion.into()));
        }
        // Todos los bytes posibles, salvo el nulo.
        let todos: Vec<u8> = (1..=255).collect();
        ida_y_vuelta(&todos, false);
    }

    #[test]
    fn respeta_la_codificacion_que_declara_python() {
        let latin = b"# -*- coding: latin-1 -*-\nx = '\xF1\x80'\n";
        assert_eq!(ida_y_vuelta(latin, true).1, "ISO-8859-1");
        assert_eq!(ida_y_vuelta(latin, false).1, "windows-1252");
        let segunda = b"#!/usr/bin/env python\n# vim: set fileencoding=cp1251 :\n'\xEF'\n";
        assert_eq!(ida_y_vuelta(segunda, true).1, "windows-1251");
        assert_eq!(ida_y_vuelta(b"import a\n# coding: latin-1\n", true).1, "UTF-8");
        // Una declaración falsa no impide abrir ni conservar el archivo.
        ida_y_vuelta(b"# coding: shift_jis\n'\xFF\xFE'\n", true);
        ida_y_vuelta(b"# coding: no-existe\n", true);
    }

    #[test]
    fn al_cambiar_la_declaracion_cambia_la_codificacion() {
        let (_, formato) = Formato::leer(b"# coding: latin-1\n'\xF1'\n", true).unwrap();
        let fallo = formato.escribir("# coding: latin-1\n'€'\n", true).unwrap_err();
        assert_eq!((fallo.caracter, fallo.codificacion.as_str()), ('€', "ISO-8859-1"));
        let (bytes, formato) = formato.escribir("# coding: utf-8\n'€'\n", true).unwrap();
        assert_eq!(bytes, "# coding: utf-8\n'€'\n".as_bytes());
        assert_eq!(formato.codificacion(), Codificacion::Utf8 { bom: false });
    }

    #[test]
    fn avisa_si_un_caracter_no_cabe() {
        let (_, formato) = Formato::leer(b"a\xF1o", false).unwrap();
        assert_eq!(formato.escribir("日", false).unwrap_err().caracter, '日');
    }

    #[test]
    fn editar_un_archivo_mezclado_no_cambia_las_demas_lineas() {
        let (texto, formato) = Formato::leer(b"a\r\nb\nc\r\nd\n", false).unwrap();
        assert_eq!(formato.fin_de_linea(), None);
        let (bytes, formato) = formato.escribir(&texto.replace("b", "b1\nb2"), false).unwrap();
        assert_eq!(bytes, b"a\r\nb1\nb2\nc\r\nd\n");
        let (bytes, _) = formato.escribir("a\nb1\nc\nd\n", false).unwrap();
        assert_eq!(bytes, b"a\r\nb1\nc\r\nd\n");
        assert_eq!(formato.escribir("", false).unwrap().0, b"");
    }

    #[test]
    fn lo_nuevo_usa_el_salto_del_archivo() {
        let (_, formato) = Formato::leer(b"a\r\n", false).unwrap();
        assert_eq!(formato.escribir("a\nb\n", false).unwrap().0, b"a\r\nb\r\n");
        assert_eq!(formato.fin_de_linea(), Some(FinDeLinea::CrLf));
        assert_eq!(Formato::default().escribir("a\n", true).unwrap().0, b"a\n");
    }

    #[test]
    fn reconoce_lo_que_no_es_texto() {
        assert_eq!(Formato::leer(b"PK\x03\0\0", false), Err(NoEsTexto));
        assert_eq!(Formato::leer(b"\xFF\xFEa", false), Err(NoEsTexto));
    }
}
