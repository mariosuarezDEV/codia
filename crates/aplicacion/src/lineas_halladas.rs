use std::ops::Range;

use codia_dominio::Patron;

use crate::LineaHallada;

/// Lo que se muestra de una línea larga.
const ANCHO: usize = 160;

/// Coincidencias de un texto con la línea en la que están.
pub fn lineas_halladas(texto: &str, patron: &Patron) -> Vec<LineaHallada> {
    let (mut numero, mut contado) = (0, 0);
    patron
        .buscar(texto)
        .map(|rango| {
            numero += texto[contado..rango.start].matches('\n').count();
            contado = rango.start;
            linea_en(texto, numero, rango)
        })
        .collect()
}

/// Línea `numero`, que es donde empieza `rango`, preparada para mostrarla.
pub fn linea_en(texto: &str, numero: usize, rango: Range<usize>) -> LineaHallada {
    let inicio = texto[..rango.start].rfind('\n').map_or(0, |i| i + 1);
    let fin = texto[rango.start..].find('\n').map_or(texto.len(), |i| rango.start + i);
    let sangria = texto[inicio..rango.start].len() - texto[inicio..rango.start].trim_start().len();
    // En una línea larga se muestra lo que rodea a la coincidencia.
    let cerca = texto.floor_char_boundary(rango.start.saturating_sub(ANCHO / 3));
    let desde = if rango.start - inicio - sangria > ANCHO / 2 {
        cerca.max(inicio)
    } else {
        inicio + sangria
    };
    let hasta = texto.floor_char_boundary((desde + ANCHO).min(fin)).max(desde);
    LineaHallada {
        numero,
        texto: texto[desde..hasta].to_owned(),
        en_texto: rango.start.min(hasta) - desde..rango.end.min(hasta) - desde,
        en_archivo: rango,
    }
}

#[cfg(test)]
mod pruebas {
    use codia_dominio::Consulta;

    use super::*;

    fn patron(texto: &str) -> Patron {
        Consulta { texto: texto.into(), ..Default::default() }.compilar().unwrap().unwrap()
    }

    #[test]
    fn recorta_las_lineas_largas_alrededor_de_lo_hallado() {
        let texto = format!("{}clave{}", "ñ ".repeat(500), " ñ".repeat(500));
        let linea = &lineas_halladas(&texto, &patron("clave"))[0];
        assert_eq!(&linea.texto[linea.en_texto.clone()], "clave");
        assert!(linea.texto.len() <= ANCHO);
        let texto = "x".repeat(1000);
        let linea = &lineas_halladas(&texto, &patron(&texto))[0];
        assert_eq!(linea.en_texto, 0..ANCHO, "una coincidencia más larga que lo que se muestra");
    }
}
