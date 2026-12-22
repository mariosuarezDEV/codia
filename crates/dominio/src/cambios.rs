//! Posiciones y cambios de texto como los expresan las herramientas de análisis.

use std::ops::Range;

/// Línea y columna, desde 0. La columna cuenta unidades UTF-16, como el protocolo LSP.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Posicion {
    pub linea: u32,
    pub columna: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tramo {
    pub inicio: Posicion,
    pub fin: Posicion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CambioTexto {
    pub tramo: Tramo,
    pub nuevo: String,
}

/// Byte que corresponde a una posición. Las posiciones que no existen se acercan a la última.
pub fn byte_de(texto: &str, posicion: Posicion) -> usize {
    let inicio = match posicion.linea {
        0 => 0,
        n => match texto.match_indices('\n').nth(n as usize - 1) {
            Some((i, _)) => i + 1,
            None => return texto.len(),
        },
    };
    let linea = texto[inicio..].split('\n').next().unwrap_or_default();
    let mut columna = 0;
    for (i, caracter) in linea.char_indices() {
        if columna >= posicion.columna {
            return inicio + i;
        }
        columna += caracter.len_utf16() as u32;
    }
    inicio + linea.len()
}

pub fn bytes_de(texto: &str, tramo: Tramo) -> Range<usize> {
    let inicio = byte_de(texto, tramo.inicio);
    inicio..byte_de(texto, tramo.fin).max(inicio)
}

/// Aplica cambios que se refieren todos al texto original. `None` si se pisan entre sí.
pub fn aplicar_cambios(texto: &str, cambios: &[CambioTexto]) -> Option<String> {
    let mut cambios: Vec<_> =
        cambios.iter().map(|c| (bytes_de(texto, c.tramo), c.nuevo.as_str())).collect();
    // Orden estable: varias inserciones en el mismo sitio quedan como llegaron.
    cambios.sort_by_key(|(rango, _)| (rango.start, rango.end));
    let mut resultado = String::with_capacity(texto.len());
    let mut copiado = 0;
    for (rango, nuevo) in cambios {
        resultado.push_str(texto.get(copiado..rango.start)?);
        resultado.push_str(nuevo);
        copiado = rango.end;
    }
    resultado.push_str(&texto[copiado..]);
    Some(resultado)
}

/// Dónde queda un trozo cuando otro (`cambiado`) pasa a ocupar `largo` bytes. `None` si se borró.
pub fn desplazar(
    rango: Range<usize>,
    cambiado: Range<usize>,
    largo: usize,
) -> Option<Range<usize>> {
    if rango.end <= cambiado.start {
        return Some(rango);
    }
    let mover = |i: usize| i - cambiado.end + cambiado.start + largo;
    if rango.start >= cambiado.end {
        return Some(mover(rango.start)..mover(rango.end));
    }
    if cambiado.start <= rango.start && rango.end <= cambiado.end {
        return None;
    }
    Some(rango.start.min(cambiado.start)..mover(rango.end.max(cambiado.end)))
}

/// Posición equivalente a `byte` después de dar formato o de ordenar las importaciones.
///
/// Un formateador solo cambia espacios, comillas, comas y paréntesis: contar lo demás hasta el
/// final del archivo da el mismo sitio, aunque arriba se hayan movido las importaciones.
pub fn tras_formatear(antes: &str, despues: &str, byte: usize) -> usize {
    let cuenta = |c: &char| !c.is_whitespace() && !matches!(c, '"' | '\'' | ',' | '(' | ')' | '\\');
    let faltan = antes[byte..].chars().filter(cuenta).count();
    let Some(n) = faltan.checked_sub(1) else {
        // Detrás no hay nada con qué orientarse: se conserva la distancia al final, sin contar el
        // salto de línea que el formateador pudo agregar.
        let final_de = |texto: &str| texto.trim_end().len();
        let i = match final_de(antes).checked_sub(byte) {
            Some(distancia) => final_de(despues).saturating_sub(distancia),
            None => despues.len().saturating_sub(antes.len() - byte),
        };
        return despues.floor_char_boundary(i);
    };
    let pegado = antes[byte..].starts_with(|c| cuenta(&c));
    let siguiente = despues.char_indices().rev().filter(|(_, c)| cuenta(c)).nth(n);
    let Some((i, _)) = siguiente else { return 0 };
    if pegado {
        return i;
    }
    // Entre dos palabras se queda junto a la anterior, que es donde se estaba escribiendo.
    despues[..i].char_indices().rev().find(|(_, c)| cuenta(c)).map_or(i, |(j, c)| j + c.len_utf8())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cambio(inicio: (u32, u32), fin: (u32, u32), nuevo: &str) -> CambioTexto {
        let posicion = |(linea, columna)| Posicion { linea, columna };
        CambioTexto {
            tramo: Tramo { inicio: posicion(inicio), fin: posicion(fin) },
            nuevo: nuevo.into(),
        }
    }

    #[test]
    fn cuenta_las_columnas_en_utf16() {
        let texto = "ñ😀x\nsegunda";
        let byte = |linea, columna| byte_de(texto, Posicion { linea, columna });
        assert_eq!(byte(0, 1), 2);
        assert_eq!(byte(0, 3), 6, "😀 ocupa dos unidades");
        assert_eq!(byte(0, 99), 7, "no pasa a la línea siguiente");
        assert_eq!(byte(1, 0), 8);
        assert_eq!(byte(9, 0), texto.len());
    }

    #[test]
    fn aplica_los_cambios_sobre_el_original() {
        let texto = "a = uno\nb = uno\n";
        let cambios = [
            cambio((1, 4), (1, 7), "dos"),
            cambio((0, 4), (0, 7), "dos"),
            cambio((0, 0), (0, 0), "import x\n"),
            cambio((0, 0), (0, 0), "\n"),
        ];
        assert_eq!(aplicar_cambios(texto, &cambios).unwrap(), "import x\n\na = dos\nb = dos\n");
        assert_eq!(aplicar_cambios(texto, &[]).unwrap(), texto);
    }

    #[test]
    fn un_trozo_sigue_a_su_texto() {
        assert_eq!(desplazar(4..8, 0..0, 3), Some(7..11), "se escribe antes");
        assert_eq!(desplazar(4..8, 8..8, 3), Some(4..8), "se escribe después");
        assert_eq!(desplazar(4..8, 5..6, 3), Some(4..10), "se escribe dentro");
        assert_eq!(desplazar(4..8, 6..12, 0), Some(4..6), "se borra el final");
        assert_eq!(desplazar(4..8, 2..6, 1), Some(2..5), "se borra el principio");
        assert_eq!(desplazar(4..8, 3..9, 0), None);
    }

    #[test]
    fn el_cursor_sigue_en_su_sitio_tras_formatear() {
        let antes = "import sys\nimport os\nx = {  'ñ':1 }\nprint( os,sys )\n";
        let despues = "import os\nimport sys\n\nx = {\"ñ\": 1}\nprint(os, sys)\n";
        let equivale = |marca: &str, otra: &str| {
            let (a, b) = (antes.find(marca).unwrap(), despues.find(otra).unwrap());
            assert_eq!(tras_formatear(antes, despues, a), b, "{marca}");
        };
        equivale("x =", "x =");
        equivale("1 }", "1}");
        equivale("sys )", "sys)");
        equivale(" }", "}");
        assert_eq!(tras_formatear(antes, despues, antes.len()), despues.len());
        assert_eq!(tras_formatear("f( )", "f()\n", 4), 3, "no baja de línea");
        assert_eq!(tras_formatear("a b", "", 0), 0);
        assert_eq!(tras_formatear("a  ", "ñ", 2), 0);
    }

    #[test]
    fn rechaza_cambios_que_se_pisan() {
        let cambios = [cambio((0, 0), (0, 3), "x"), cambio((0, 2), (0, 4), "y")];
        assert_eq!(aplicar_cambios("abcdef", &cambios), None);
    }
}
