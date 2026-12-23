//! Cómo se le señala código a Claude Code.

use std::ops::{Range, RangeInclusive};

/// Líneas que toca una selección, desde 1. `None` si no hay nada seleccionado.
pub fn lineas_de(texto: &str, seleccion: Range<usize>) -> Option<RangeInclusive<usize>> {
    let elegido = texto.get(seleccion.clone()).filter(|t| !t.is_empty())?;
    let primera = texto[..seleccion.start].matches('\n').count() + 1;
    // Al elegir líneas enteras, el cursor acaba al comienzo de la siguiente, que no cuenta.
    let elegido = elegido.strip_suffix('\n').unwrap_or(elegido);
    Some(primera..=primera + elegido.matches('\n').count())
}

/// Referencia que Claude Code entiende, como `@core/urls.py#L3-8`.
pub fn referencia_para_claude(ruta: &str, lineas: Option<RangeInclusive<usize>>) -> String {
    let mut lugar = ruta.replace('\\', "/");
    if let Some(lineas) = lineas {
        lugar.push_str(&format!("#L{}", lineas.start()));
        if lineas.end() > lineas.start() {
            lugar.push_str(&format!("-{}", lineas.end()));
        }
    }
    // Sin comillas, la referencia terminaría en el primer espacio.
    if lugar.contains(char::is_whitespace) { format!("@\"{lugar}\"") } else { format!("@{lugar}") }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cuenta_las_lineas_elegidas() {
        let texto = "uno\ndos\ntrés\n";
        assert_eq!(lineas_de(texto, 4..4), None);
        assert_eq!(lineas_de(texto, 5..6), Some(2..=2));
        assert_eq!(lineas_de(texto, 0..8), Some(1..=2), "dos líneas enteras");
        assert_eq!(lineas_de(texto, 1..9), Some(1..=3));
        assert_eq!(lineas_de(texto, 0..99), None);
    }

    #[test]
    fn escribe_la_referencia() {
        assert_eq!(referencia_para_claude(r"core\urls.py", None), "@core/urls.py");
        assert_eq!(referencia_para_claude("a.py", Some(3..=3)), "@a.py#L3");
        assert_eq!(referencia_para_claude("a.py", Some(3..=8)), "@a.py#L3-8");
        assert_eq!(referencia_para_claude("mi app/a.py", Some(1..=2)), "@\"mi app/a.py#L1-2\"");
    }
}
