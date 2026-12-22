//! Dependencias declaradas por un proyecto.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrupoDependencias {
    Principal,
    /// Solo para trabajar en el proyecto; no llega a quien lo instala.
    Desarrollo(String),
    /// Opcional para quien instala el proyecto.
    Extra(String),
}

impl GrupoDependencias {
    pub const HABITUAL: &str = "dev";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependencia {
    pub nombre: String,
    /// Tal como está escrita, por ejemplo `httpx[http2]>=0.27`.
    pub requisito: String,
    pub grupo: GrupoDependencias,
    pub instalada: Option<String>,
}

/// Forma única de un nombre: `Mi_Paquete.x` y `mi-paquete-x` son el mismo.
pub fn normalizar_paquete(nombre: &str) -> String {
    let partes = nombre.split(['-', '_', '.']).filter(|p| !p.is_empty());
    partes.collect::<Vec<_>>().join("-").to_lowercase()
}

/// Nombre del paquete de un requisito. `None` si no empieza por uno.
pub fn paquete_de(requisito: &str) -> Option<&str> {
    static NOMBRE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*([A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?)\s*(?:$|[\[<>=!~;@,(\s#])")
            .expect("el patrón es fijo")
    });
    NOMBRE.captures(requisito)?.get(1).map(|m| m.as_str())
}

/// Requisitos de un `requirements.txt`, sin comentarios ni opciones.
pub fn requisitos_de(texto: &str) -> Vec<String> {
    texto
        .lines()
        .map(|linea| match linea.find(" #") {
            Some(i) => linea[..i].trim(),
            None => linea.trim(),
        })
        .filter(|linea| !linea.starts_with(['#', '-']) && paquete_de(linea).is_some())
        .map(str::to_owned)
        .collect()
}

/// Lo que se escribe para agregar una dependencia: un paquete o la dirección de un repositorio.
pub fn es_requisito(texto: &str) -> bool {
    let texto = texto.trim();
    // Empezando por un guion, una herramienta podría tomarlo por una opción.
    !texto.starts_with('-') && (paquete_de(texto).is_some() || texto.contains("://"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_el_paquete_de_un_requisito() {
        for (requisito, paquete) in [
            ("httpx", Some("httpx")),
            ("httpx[http2]>=0.27", Some("httpx")),
            ("Django ~= 5.0 ; python_version > '3.11'", Some("Django")),
            ("mi_paquete.x==1", Some("mi_paquete.x")),
            ("x @ git+https://ejemplo.org/x", Some("x")),
            ("git+https://ejemplo.org/x", None),
            ("-r otro.txt", None),
            ("", None),
        ] {
            assert_eq!(paquete_de(requisito), paquete, "{requisito}");
        }
        assert_eq!(normalizar_paquete("Mi_Paquete..x"), "mi-paquete-x");
    }

    #[test]
    fn lee_un_requirements() {
        let texto = "# base\nidna==3.10  # nota\n\n-r otro.txt\n--index-url https://x\nDjango>=5\n";
        assert_eq!(requisitos_de(texto), ["idna==3.10", "Django>=5"]);
    }

    #[test]
    fn admite_repositorios_pero_no_opciones() {
        for bueno in ["httpx", "git+https://ejemplo.org/x", "x @ file:///C:/x"] {
            assert!(es_requisito(bueno), "{bueno}");
        }
        for malo in ["", "--index-url=https://malo", "-r x", "¿qué?"] {
            assert!(!es_requisito(malo), "{malo}");
        }
    }
}
