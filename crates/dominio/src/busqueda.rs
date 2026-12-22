use std::ops::Range;

use regex::{Regex, RegexBuilder};
use thiserror::Error;

/// Lo que escribe el usuario en la búsqueda.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Consulta {
    pub texto: String,
    pub mayusculas: bool,
    pub palabra: bool,
    pub regex: bool,
}

/// Consulta lista para usarse.
#[derive(Debug, Clone)]
pub struct Patron {
    regex: Regex,
    literal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("La expresión regular no es válida")]
pub struct PatronInvalido;

impl Consulta {
    /// `None` si no hay nada que buscar.
    pub fn compilar(&self) -> Result<Option<Patron>, PatronInvalido> {
        if self.texto.is_empty() {
            return Ok(None);
        }
        let mut patron = if self.regex { self.texto.clone() } else { regex::escape(&self.texto) };
        if self.palabra {
            patron = format!(r"\b(?:{patron})\b");
        }
        let regex = RegexBuilder::new(&patron)
            .case_insensitive(!self.mayusculas)
            .multi_line(true)
            .build()
            .map_err(|_| PatronInvalido)?;
        Ok(Some(Patron { regex, literal: !self.regex }))
    }
}

impl Patron {
    /// Coincidencias en orden. Se omiten las vacías: no hay nada que señalar en ellas.
    pub fn buscar<'t>(&'t self, texto: &'t str) -> impl Iterator<Item = Range<usize>> + 't {
        self.regex.find_iter(texto).map(|m| m.range()).filter(|r| !r.is_empty())
    }

    /// Texto que sustituye a una coincidencia. Con expresiones regulares admite `$1`.
    pub fn sustituto(&self, texto: &str, rango: &Range<usize>, nuevo: &str) -> String {
        if self.literal {
            return nuevo.to_owned();
        }
        let mut resultado = String::new();
        // Se busca en el texto completo para que `^`, `$` y `\b` vean lo que hay alrededor.
        match self.regex.captures_at(texto, rango.start) {
            Some(grupos) if grupos.get(0).is_some_and(|m| m.range() == *rango) => {
                grupos.expand(nuevo, &mut resultado);
                resultado
            }
            _ => nuevo.to_owned(),
        }
    }

    /// Reemplaza todo. `None` si no hay coincidencias.
    pub fn reemplazar_todo(&self, texto: &str, nuevo: &str) -> Option<(String, usize)> {
        let mut resultado = String::with_capacity(texto.len());
        let (mut copiado, mut cuantos) = (0, 0);
        for rango in self.buscar(texto) {
            resultado.push_str(&texto[copiado..rango.start]);
            resultado.push_str(&self.sustituto(texto, &rango, nuevo));
            copiado = rango.end;
            cuantos += 1;
        }
        resultado.push_str(&texto[copiado..]);
        (cuantos > 0).then_some((resultado, cuantos))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn consulta(texto: &str) -> Consulta {
        Consulta { texto: texto.into(), ..Default::default() }
    }

    fn halladas(consulta: Consulta, texto: &str) -> Vec<&str> {
        let patron = consulta.compilar().unwrap().unwrap();
        patron.buscar(texto).map(|r| &texto[r]).collect()
    }

    #[test]
    fn busca_texto_tal_como_se_escribe() {
        assert_eq!(halladas(consulta("a.b"), "a.b axb A.B"), ["a.b", "A.B"]);
        let exacta = Consulta { mayusculas: true, ..consulta("Año") };
        assert_eq!(halladas(exacta, "año Año AÑO"), ["Año"]);
        assert_eq!(halladas(consulta("AÑO"), "año"), ["año"]);
        let palabra = Consulta { palabra: true, ..consulta("id") };
        assert_eq!(halladas(palabra, "id idea _id (id)"), ["id", "id"]);
        assert!(consulta("").compilar().unwrap().is_none());
    }

    #[test]
    fn busca_con_expresiones_regulares() {
        let regex = |t| Consulta { regex: true, ..consulta(t) };
        assert_eq!(halladas(regex(r"^def \w+"), "def a\n def b\ndef c"), ["def a", "def c"]);
        assert!(halladas(regex("x*"), "abc").is_empty(), "sin coincidencias vacías");
        assert_eq!(regex("(").compilar().unwrap_err(), PatronInvalido);
    }

    #[test]
    fn reemplaza_con_grupos_o_literalmente() {
        let regex = Consulta { regex: true, ..consulta(r"(\w+)=(\w+)") };
        let patron = regex.compilar().unwrap().unwrap();
        assert_eq!(patron.reemplazar_todo("a=1, b=2", "$2:$1"), Some(("1:a, 2:b".into(), 2)));
        assert_eq!(patron.reemplazar_todo("nada", "x"), None);
        let patron = consulta("a").compilar().unwrap().unwrap();
        assert_eq!(patron.reemplazar_todo("aba", "$1"), Some(("$1b$1".into(), 2)));
    }

    #[test]
    fn el_contexto_cuenta_al_reemplazar() {
        let regex = Consulta { regex: true, ..consulta(r"\b(x)$") };
        let patron = regex.compilar().unwrap().unwrap();
        assert_eq!(patron.reemplazar_todo("ax x\nx", "<$1>"), Some(("ax <x>\n<x>".into(), 2)));
    }
}
