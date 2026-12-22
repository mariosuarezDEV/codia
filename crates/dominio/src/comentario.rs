/// Comenta las líneas o, si todas lo están ya, les quita el comentario. Ignora las vacías.
pub fn alternar_comentario(lineas: &str, marca: &str) -> String {
    let con_texto = || lineas.split('\n').filter(|l| !l.trim().is_empty());
    let sangria = |l: &str| l.len() - l.trim_start().len();
    let quitar =
        con_texto().next().is_some() && con_texto().all(|l| l.trim_start().starts_with(marca));
    // La marca va a la altura de la línea con menos sangría.
    let columna = con_texto().map(sangria).min().unwrap_or(0);
    lineas
        .split('\n')
        .map(|linea| {
            if linea.trim().is_empty() {
                return linea.to_owned();
            }
            if quitar {
                let (antes, resto) = linea.split_at(sangria(linea));
                let resto = &resto[marca.len()..];
                return format!("{antes}{}", resto.strip_prefix(' ').unwrap_or(resto));
            }
            // Con tabulaciones y espacios mezclados, la columna podría caer dentro de un carácter.
            let columna = if linea.is_char_boundary(columna) { columna } else { sangria(linea) };
            let (antes, resto) = linea.split_at(columna);
            format!("{antes}{marca} {resto}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn comenta_y_descomenta() {
        let codigo = "    if a:\n\n        b()\n    c()";
        let comentado = "    # if a:\n\n    #     b()\n    # c()";
        assert_eq!(alternar_comentario(codigo, "#"), comentado);
        assert_eq!(alternar_comentario(comentado, "#"), codigo);
    }

    #[test]
    fn con_lineas_mezcladas_comenta_todas_y_no_pierde_nada() {
        let codigo = "#a\nb";
        let comentado = alternar_comentario(codigo, "#");
        assert_eq!(comentado, "# #a\n# b");
        assert_eq!(alternar_comentario(&comentado, "#"), codigo);
        assert_eq!(alternar_comentario("#a", "#"), "a");
        assert_eq!(alternar_comentario("\n  ", "#"), "\n  ");
        assert_eq!(alternar_comentario("\u{3000}a\n  b", "//"), "\u{3000}// a\n  // b");
    }
}
