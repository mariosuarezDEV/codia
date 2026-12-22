use gpui_kit::component::highlighter::{LanguageConfig, LanguageRegistry};

/// La gramática de Python que trae gpui-kit es anterior a t-strings y a otras novedades.
pub fn registrar() {
    // La consulta oficial no marca `type` como palabra clave (PEP 695).
    let resaltado = concat!(include_str!("../recursos/python-extra.scm"), "\n",);
    LanguageRegistry::singleton().register(
        "python",
        &LanguageConfig::new(
            "python",
            tree_sitter_python::LANGUAGE.into(),
            vec![],
            &format!("{}\n{resaltado}", tree_sitter_python::HIGHLIGHTS_QUERY),
            "",
            "",
        ),
    );
}

#[cfg(test)]
mod pruebas {
    use gpui_kit::component::highlighter::LanguageRegistry;

    /// `match`, f-strings anidadas, genéricos, `type`, t-strings, `except` sin paréntesis…
    const MUESTRA: &str = include_str!("../recursos/muestra.py");

    #[test]
    fn entiende_el_python_mas_reciente() {
        super::registrar();
        let mut analizador = tree_sitter::Parser::new();
        analizador.set_language(&tree_sitter_python::LANGUAGE.into()).unwrap();
        let arbol = analizador.parse(MUESTRA, None).unwrap();
        let mut errores = vec![];
        let mut pendientes = vec![arbol.root_node()];
        while let Some(nodo) = pendientes.pop() {
            if nodo.is_error() || nodo.is_missing() {
                errores.push(format!("línea {}: {nodo}", nodo.start_position().row + 1));
            }
            pendientes.extend((0..nodo.child_count()).filter_map(|i| nodo.child(i)));
        }
        assert!(errores.is_empty(), "{errores:#?}");
        let config = LanguageRegistry::singleton().language("python").unwrap();
        tree_sitter::Query::new(&config.language.unwrap(), &config.highlights).unwrap();
    }
}
