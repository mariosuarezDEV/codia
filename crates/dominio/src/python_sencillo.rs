//! Lectura superficial de código Python: distingue cadenas, comentarios y código. Basta para
//! encontrar llamadas y listas sin analizar el programa ni ejecutar nada.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parte {
    /// `contenido` va sin comillas. `con_formato` es una cadena `f"…"`.
    Cadena {
        entera: Range<usize>,
        contenido: Range<usize>,
        con_formato: bool,
    },
    Comentario(Range<usize>),
}

/// Cadenas y comentarios, en orden. Una cadena sin cerrar termina con su línea.
pub fn partes(texto: &str) -> Vec<Parte> {
    let bytes = texto.as_bytes();
    let mut partes = vec![];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                let fin = texto[i..].find('\n').map_or(texto.len(), |n| i + n);
                partes.push(Parte::Comentario(i..fin));
                i = fin;
            }
            comilla @ (b'"' | b'\'') => {
                let prefijo = prefijo(texto, i);
                let triple = bytes[i..].starts_with(&[comilla; 3]);
                let largo = if triple { 3 } else { 1 };
                let inicio = i + largo;
                let (fin, cerrada) = cierre(bytes, inicio, comilla, triple);
                let despues = if cerrada { fin + largo } else { fin };
                partes.push(Parte::Cadena {
                    entera: i - prefijo.len()..despues,
                    contenido: inicio..fin,
                    con_formato: prefijo.to_lowercase().contains('f'),
                });
                i = despues;
            }
            _ => i += 1,
        }
    }
    partes
}

fn prefijo(texto: &str, comilla: usize) -> &str {
    let letra = |c: char| c.is_alphanumeric() || c == '_';
    let inicio = texto[..comilla]
        .char_indices()
        .rev()
        .take_while(|(_, c)| letra(*c))
        .last()
        .map_or(comilla, |(i, _)| i);
    let palabra = &texto[inicio..comilla];
    let es_prefijo = matches!(palabra.len(), 1 | 2)
        && palabra.chars().all(|c| matches!(c.to_ascii_lowercase(), 'r' | 'b' | 'f' | 'u' | 't'));
    if es_prefijo { palabra } else { "" }
}

fn cierre(bytes: &[u8], inicio: usize, comilla: u8, triple: bool) -> (usize, bool) {
    let mut i = inicio;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'\n' if !triple => return (i, false),
            c if c == comilla && (!triple || bytes[i..].starts_with(&[comilla; 3])) => {
                return (i, true);
            }
            _ => {}
        }
        i += 1;
    }
    (bytes.len(), false)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn separa_cadenas_y_comentarios() {
        let texto =
            "a = f'x' # no \"es\"\nb = \"\"\"uno\n'dos'\"\"\"\nc = \"sin cerrar\nd = 'ñ\\''";
        let vistas: Vec<_> = partes(texto)
            .into_iter()
            .map(|parte| match parte {
                Parte::Cadena { contenido, con_formato, .. } => {
                    (texto[contenido].to_owned(), con_formato)
                }
                Parte::Comentario(rango) => (texto[rango].to_owned(), false),
            })
            .collect();
        let esperadas = [
            ("x", true),
            ("# no \"es\"", false),
            ("uno\n'dos'", false),
            ("sin cerrar", false),
            ("ñ\\'", false),
        ];
        assert_eq!(vistas, esperadas.map(|(t, f)| (t.to_owned(), f)));
    }
}
