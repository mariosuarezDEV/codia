/// Puntúa qué tan bien coincide `consulta` con `ruta`; más es mejor. `None` si no coincide.
///
/// Las letras deben aparecer en orden, aunque no seguidas. Cuenta más lo que empieza una
/// palabra, lo que va seguido y lo que está en el nombre del archivo.
pub fn similitud(consulta: &str, ruta: &str) -> Option<i32> {
    let buscadas: Vec<char> =
        consulta.chars().filter(|c| !c.is_whitespace()).map(normalizar).collect();
    let letras: Vec<char> = ruta.chars().collect();
    let nombre = letras.iter().rposition(|c| separa_carpetas(*c)).map_or(0, |i| i + 1);
    // Si todo cabe en el nombre, ese es el mejor sitio donde buscar.
    let largo = letras.len() as i32;
    puntuar(&buscadas, &letras, nombre)
        .map(|p| p + 50)
        .or_else(|| puntuar(&buscadas, &letras, 0))
        .map(|p| p * 10 - largo)
}

fn puntuar(buscadas: &[char], letras: &[char], desde: usize) -> Option<i32> {
    let (mut puntos, mut i, mut anterior) = (0, desde, None);
    for buscada in buscadas {
        let hallada = (i..letras.len()).find(|j| normalizar(letras[*j]) == *buscada)?;
        let previa = hallada.checked_sub(1).map(|j| letras[j]);
        let empieza_palabra = previa.is_none_or(|p| {
            !p.is_alphanumeric() || (p.is_lowercase() && letras[hallada].is_uppercase())
        });
        puntos += 1
            + if empieza_palabra { 6 } else { 0 }
            + if anterior.is_some_and(|a| a + 1 == hallada) { 8 } else { 0 };
        anterior = Some(hallada);
        i = hallada + 1;
    }
    Some(puntos)
}

fn separa_carpetas(c: char) -> bool {
    c == '/' || c == '\\'
}

fn normalizar(c: char) -> char {
    if c == '\\' { '/' } else { c.to_lowercase().next().unwrap_or(c) }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn mejor<'a>(consulta: &str, rutas: &[&'a str]) -> &'a str {
        rutas.iter().max_by_key(|r| similitud(consulta, r)).unwrap()
    }

    #[test]
    fn prefiere_el_nombre_y_lo_seguido() {
        assert_eq!(mejor("main", &["main/otro.py", "src/main.py", "m_a_i_n.py"]), "src/main.py");
        assert_eq!(mejor("vp", &["avispa.py", "vista_proyecto.py"]), "vista_proyecto.py");
        assert_eq!(mejor("init", &["a/b/__init__.py", "a/__init__.py"]), "a/__init__.py");
        assert_eq!(mejor("src/mod", &["modelos.py", "src\\modelos.py"]), "src\\modelos.py");
    }

    #[test]
    fn exige_todas_las_letras_en_orden() {
        assert_eq!(similitud("zx", "main.py"), None);
        assert_eq!(similitud("niam", "main.py"), None);
        assert!(similitud("", "main.py").is_some());
        assert!(similitud("AÑO", "año.py").is_some());
    }
}
