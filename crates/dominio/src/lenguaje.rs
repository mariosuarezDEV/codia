use std::path::Path;

/// Lenguaje de un archivo según su nombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lenguaje {
    /// Nombre de la gramática de resaltado.
    pub id: &'static str,
    /// Marca de comentario de línea, si la tiene.
    pub comentario: Option<&'static str>,
}

impl Lenguaje {
    const TEXTO: Self = Self { id: "text", comentario: None };

    pub fn de(ruta: &Path) -> Self {
        let minusculas = |parte: Option<&std::ffi::OsStr>| {
            parte.map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default()
        };
        let nuevo = |id, comentario| Self { id, comentario };
        match minusculas(ruta.file_name()).as_str() {
            "uv.lock" | "poetry.lock" | "pipfile" => return nuevo("toml", Some("#")),
            ".gitignore" | ".dockerignore" | ".env" | "requirements.txt" | "dockerfile"
            | ".python-version" => return nuevo("text", Some("#")),
            nombre if nombre.starts_with(".env.") => return nuevo("text", Some("#")),
            _ => {}
        }
        match minusculas(ruta.extension()).as_str() {
            "py" | "pyi" | "pyw" => nuevo("python", Some("#")),
            "toml" => nuevo("toml", Some("#")),
            "yaml" | "yml" => nuevo("yaml", Some("#")),
            "json" => nuevo("json", None),
            "md" => nuevo("markdown", None),
            "html" | "htm" => nuevo("html", None),
            "css" => nuevo("css", None),
            "js" | "mjs" | "cjs" => nuevo("javascript", Some("//")),
            "sql" => nuevo("sql", Some("--")),
            "sh" => nuevo("bash", Some("#")),
            "cfg" | "ini" => nuevo("text", Some("#")),
            _ => Self::TEXTO,
        }
    }

    pub fn es_python(self) -> bool {
        self.id == "python"
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_por_nombre_y_extension() {
        let id = |ruta: &str| Lenguaje::de(Path::new(ruta)).id;
        assert_eq!(id("C:/p/Main.PY"), "python");
        assert_eq!(id("uv.lock"), "toml");
        assert_eq!(id("sin_extension"), "text");
        assert_eq!(Lenguaje::de(Path::new(".gitignore")).comentario, Some("#"));
        assert!(Lenguaje::de(Path::new("a.pyi")).es_python());
    }
}
