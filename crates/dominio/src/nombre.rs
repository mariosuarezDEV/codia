use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

const LARGO_MAXIMO: usize = 100;
const LARGO_EN_WINDOWS: usize = 255;
const PROHIBIDOS: &str = "<>:\"/\\|?*";
const RESERVADOS: [&str; 4] = ["con", "prn", "aux", "nul"];
const PALABRAS_CLAVE: [&str; 35] = [
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "false", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "none", "nonlocal", "not", "or", "pass", "raise", "return", "true", "try", "while",
    "with", "yield",
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NombreInvalido {
    #[error("el nombre está vacío")]
    Vacio,
    #[error("Windows no admite el carácter {0:?}")]
    CaracterProhibido(char),
    #[error("Windows reserva ese nombre")]
    Reservado,
    #[error("el nombre no puede terminar en punto")]
    TerminaEnPunto,
    #[error("el nombre es demasiado largo")]
    MuyLargo,
    #[error("Python no puede importar un paquete con ese nombre")]
    NoImportable,
}

/// Comprueba el nombre de un archivo o carpeta y le quita los espacios de los extremos.
pub fn validar_nombre(texto: &str) -> Result<&str, NombreInvalido> {
    let nombre = texto.trim();
    if nombre.is_empty() {
        return Err(NombreInvalido::Vacio);
    }
    // Windows mide el nombre en unidades UTF-16.
    if nombre.encode_utf16().count() > LARGO_EN_WINDOWS {
        return Err(NombreInvalido::MuyLargo);
    }
    if let Some(c) = nombre.chars().find(|c| PROHIBIDOS.contains(*c) || c.is_control()) {
        return Err(NombreInvalido::CaracterProhibido(c));
    }
    if nombre.ends_with('.') {
        return Err(NombreInvalido::TerminaEnPunto);
    }
    if es_reservado(nombre) {
        return Err(NombreInvalido::Reservado);
    }
    Ok(nombre)
}

/// Como `validar_nombre`, y además exige que se pueda escribir en un `import`.
pub fn validar_paquete(texto: &str) -> Result<&str, NombreInvalido> {
    let nombre = validar_nombre(texto)?;
    if es_identificador(nombre) { Ok(nombre) } else { Err(NombreInvalido::NoImportable) }
}

/// Si Python admite ese nombre para una variable, una función o un módulo.
pub fn es_identificador(nombre: &str) -> bool {
    let empieza_bien = nombre.starts_with(|c: char| c.is_alphabetic() || c == '_');
    let caracteres_validos = nombre.chars().all(|c| c.is_alphanumeric() || c == '_');
    // Python distingue mayúsculas: `class` es palabra clave y `Class` no.
    let es_clave = match nombre {
        "True" | "False" | "None" => true,
        "true" | "false" | "none" => false,
        _ => PALABRAS_CLAVE.contains(&nombre),
    };
    empieza_bien && caracteres_validos && !es_clave
}

/// Nombre de carpeta válido en Windows y el nombre de paquete compatible que le corresponde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NombreProyecto {
    carpeta: String,
    paquete: String,
}

impl NombreProyecto {
    pub fn nuevo(texto: &str) -> Result<Self, NombreInvalido> {
        let carpeta = validar_nombre(texto)?;
        if carpeta.chars().count() > LARGO_MAXIMO {
            return Err(NombreInvalido::MuyLargo);
        }
        Ok(Self { carpeta: carpeta.to_owned(), paquete: a_paquete(carpeta) })
    }

    pub fn carpeta(&self) -> &str {
        &self.carpeta
    }

    pub fn paquete(&self) -> &str {
        &self.paquete
    }

    /// Evita que el proyecto se llame igual que una de sus dependencias: uv lo rechazaría.
    pub fn distinto_de(mut self, dependencias: &[String]) -> Self {
        let choca = dependencias.iter().any(|d| {
            let nombre: String =
                d.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
            a_paquete(&nombre) == self.paquete
        });
        if choca {
            self.paquete.push_str("-proyecto");
        }
        self
    }
}

/// Windows reserva estos nombres incluso con extensión: `con.txt` tampoco es válido.
fn es_reservado(carpeta: &str) -> bool {
    let base = carpeta.split('.').next().unwrap_or_default().trim_end().to_lowercase();
    let con_numero = ["com", "lpt"].iter().any(|prefijo| {
        base.strip_prefix(prefijo).is_some_and(|resto| matches!(resto.as_bytes(), [b'1'..=b'9']))
    });
    con_numero || RESERVADOS.contains(&base.as_str())
}

fn a_paquete(carpeta: &str) -> String {
    let mut paquete = String::new();
    for c in carpeta.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
        if c.is_ascii_alphanumeric() {
            paquete.push(c.to_ascii_lowercase());
        } else if !paquete.is_empty() && !paquete.ends_with('-') {
            paquete.push('-');
        }
    }
    let paquete = paquete.trim_end_matches('-');
    // Un módulo no puede empezar por un número ni llamarse como una palabra clave.
    if paquete.is_empty() {
        "proyecto".into()
    } else if paquete.starts_with(|c: char| c.is_ascii_digit()) || PALABRAS_CLAVE.contains(&paquete)
    {
        format!("proyecto-{paquete}")
    } else {
        paquete.into()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn paquete(texto: &str) -> String {
        NombreProyecto::nuevo(texto).unwrap().paquete().to_owned()
    }

    #[test]
    fn conserva_la_carpeta_y_adapta_el_paquete() {
        let nombre = NombreProyecto::nuevo("  Mi proyecto ñ ").unwrap();
        assert_eq!(nombre.carpeta(), "Mi proyecto ñ");
        assert_eq!(nombre.paquete(), "mi-proyecto-n");
    }

    #[test]
    fn siempre_propone_un_paquete_importable() {
        assert_eq!(paquete("API_Ventas (2026)"), "api-ventas-2026");
        assert_eq!(paquete("123"), "proyecto-123");
        assert_eq!(paquete("Class"), "proyecto-class");
        assert_eq!(paquete("日本"), "proyecto");
        assert_eq!(paquete("a & b; 'c'"), "a-b-c");
    }

    #[test]
    fn rechaza_lo_que_windows_no_admite() {
        use NombreInvalido::*;
        for (texto, esperado) in [
            ("   ", Vacio),
            ("a/b", CaracterProhibido('/')),
            ("a:b", CaracterProhibido(':')),
            ("a\tb", CaracterProhibido('\t')),
            ("..", TerminaEnPunto),
            ("fin.", TerminaEnPunto),
            ("CON", Reservado),
            ("nul.txt", Reservado),
            ("Com1", Reservado),
        ] {
            assert_eq!(NombreProyecto::nuevo(texto), Err(esperado), "{texto:?}");
        }
        assert_eq!(NombreProyecto::nuevo(&"a".repeat(101)), Err(MuyLargo));
        assert!(NombreProyecto::nuevo("contabilidad").is_ok());
        assert!(NombreProyecto::nuevo("com10").is_ok());
    }

    #[test]
    fn no_se_llama_como_una_dependencia() {
        let deps = ["Django>=5".to_owned(), "celery[redis]".to_owned()];
        let nombre = |t| NombreProyecto::nuevo(t).unwrap().distinto_de(&deps).paquete().to_owned();
        assert_eq!(nombre("django"), "django-proyecto");
        assert_eq!(nombre("Celery"), "celery-proyecto");
        assert_eq!(nombre("tienda"), "tienda");
    }

    #[test]
    fn un_paquete_se_debe_poder_importar() {
        for bueno in ["ventas", "_interno", "año_2026", "Class", "true"] {
            assert_eq!(validar_paquete(bueno), Ok(bueno));
        }
        for malo in ["mi-paquete", "2026", "class", "None", "con espacio", "a.b"] {
            assert_eq!(validar_paquete(malo), Err(NombreInvalido::NoImportable), "{malo}");
        }
        assert_eq!(validar_paquete("aux"), Err(NombreInvalido::Reservado));
    }
}
