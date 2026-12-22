//! Conversión entre los bytes del editor y las columnas UTF-16 de los analizadores.

use std::ops::Range;

use codia_dominio::{CambioTexto, Posicion, Tramo};
use gpui_kit::component::input::{InputEdit, Rope, RopeExt as _};
use lsp_types::TextEdit;

pub fn posicion(texto: &Rope, byte: usize) -> Posicion {
    let punto = texto.offset_to_point(byte.min(texto.len()));
    let columna = texto.slice_line(punto.row).byte_to_utf16_idx(punto.column);
    Posicion { linea: punto.row as u32, columna: columna as u32 }
}

pub fn tramo(texto: &Rope, rango: Range<usize>) -> Tramo {
    Tramo { inicio: posicion(texto, rango.start), fin: posicion(texto, rango.end) }
}

/// Las posiciones que no existen se acercan a la última.
fn byte(texto: &Rope, posicion: Posicion) -> usize {
    let fila = posicion.linea as usize;
    if fila >= texto.lines_len() {
        return texto.len();
    }
    let linea = texto.slice_line(fila);
    let columna = (posicion.columna as usize).min(linea.len_utf16());
    texto.line_start_offset(fila) + linea.utf16_to_byte_idx(columna)
}

pub fn bytes(texto: &Rope, tramo: Tramo) -> Range<usize> {
    let inicio = byte(texto, tramo.inicio);
    inicio..byte(texto, tramo.fin).max(inicio)
}

/// Rango como lo cuenta el editor: columnas en caracteres.
pub fn en_editor(texto: &Rope, rango: Range<usize>) -> lsp_types::Range {
    lsp_types::Range::new(
        texto.offset_to_position(rango.start),
        texto.offset_to_position(rango.end),
    )
}

pub fn edicion(texto: &Rope, cambio: CambioTexto) -> TextEdit {
    TextEdit::new(en_editor(texto, bytes(texto, cambio.tramo)), cambio.nuevo)
}

/// Cambio que lleva de `antes` a `despues`.
pub fn cambio(antes: &Rope, edicion: &InputEdit, despues: &Rope) -> CambioTexto {
    CambioTexto {
        tramo: tramo(antes, edicion.start_byte..edicion.old_end_byte),
        nuevo: despues.slice(edicion.start_byte..edicion.new_end_byte).to_string(),
    }
}

/// Palabra que termina en `byte`.
pub fn palabra_antes(texto: &Rope, byte: usize) -> Range<usize> {
    let largo: usize = texto
        .chars_at(byte)
        .reversed()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum();
    byte - largo..byte
}

/// Palabra que toca `byte`, aunque sea por el borde.
pub fn palabra_en(texto: &Rope, byte: usize) -> Range<usize> {
    let largo: usize = texto
        .chars_at(byte)
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum();
    palabra_antes(texto, byte).start..byte + largo
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn convierte_en_los_dos_sentidos() {
        let texto = Rope::from("ñ😀x = 1\notra\n");
        for i in [0, 2, 6, 7, 12, 14, 17] {
            let p = posicion(&texto, i);
            assert_eq!(bytes(&texto, Tramo { inicio: p, fin: p }), i..i);
        }
        assert_eq!(posicion(&texto, 6), Posicion { linea: 0, columna: 3 });
        assert_eq!(en_editor(&texto, 6..7).start.character, 2, "el editor cuenta caracteres");
        let lejos = Posicion { linea: 50, columna: 9 };
        assert_eq!(bytes(&texto, Tramo { inicio: lejos, fin: lejos }), 17..17);
        assert_eq!(palabra_antes(&Rope::from("a.ñu_1("), 7), 2..7);
    }
}
