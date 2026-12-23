//! Archivos `.env` y su uso desde el código. Nada de aquí devuelve el valor de una variable.

use std::ops::Range;

use crate::python_sencillo::{Parte, partes};

/// Cómo empieza una referencia a un secreto guardado en 1Password.
const REFERENCIA: &str = "op://";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContenidoVariable {
    Vacia,
    Valor,
    /// Dice dónde está el secreto, no cuál es.
    Referencia,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableEntorno {
    pub nombre: String,
    /// Empieza en 0.
    pub linea: u32,
    pub contenido: ContenidoVariable,
}

/// `.env`, `.env.local`… pero no las muestras que se comparten, como `.env.example`.
pub fn es_archivo_de_variables(nombre: &str) -> bool {
    let nombre = nombre.to_lowercase();
    nombre == ".env" || (nombre.starts_with(".env.") && !es_muestra_de_variables(&nombre))
}

pub fn es_muestra_de_variables(nombre: &str) -> bool {
    let finales = ["example", "sample", "template", "dist", "ejemplo"];
    nombre.to_lowercase().strip_prefix(".env.").is_some_and(|resto| finales.contains(&resto))
}

pub fn es_referencia(valor: &str) -> bool {
    valor.trim().trim_start_matches(['"', '\'']).starts_with(REFERENCIA)
}

/// Si se puede usar como nombre de una variable de entorno.
pub fn es_nombre_de_variable(texto: &str) -> bool {
    texto.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && texto.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
}

/// Nombre y valor de una línea `NOMBRE=valor`, también con `export` delante.
fn asignacion(linea: &str) -> Option<(&str, &str)> {
    let linea = linea.trim_start();
    let linea = linea.strip_prefix("export ").unwrap_or(linea);
    let (nombre, valor) = linea.split_once('=')?;
    let nombre = nombre.trim();
    es_nombre_de_variable(nombre).then_some((nombre, valor.trim()))
}

/// Variables de un archivo `.env`, sin sus valores.
pub fn variables_de(texto: &str) -> Vec<VariableEntorno> {
    con_su_final(texto).into_iter().map(|(variable, _)| variable).collect()
}

/// Cada variable con la línea en la que acaba su valor.
fn con_su_final(texto: &str) -> Vec<(VariableEntorno, usize)> {
    let mut variables: Vec<(VariableEntorno, usize)> = vec![];
    // Un valor entre comillas puede ocupar varias líneas, como una clave privada.
    let mut abierta: Option<char> = None;
    for (n, linea) in texto.lines().enumerate() {
        if let Some(comilla) = abierta {
            if let Some((_, fin)) = variables.last_mut() {
                *fin = n;
            }
            if linea.contains(comilla) {
                abierta = None;
            }
            continue;
        }
        let Some((nombre, valor)) = asignacion(linea) else { continue };
        if let Some(comilla) = valor.chars().next().filter(|c| matches!(c, '"' | '\''))
            && !valor[1..].contains(comilla)
        {
            abierta = Some(comilla);
        }
        let contenido = if es_referencia(valor) {
            ContenidoVariable::Referencia
        } else if valor.trim_matches(['"', '\'']).is_empty() && abierta.is_none() {
            ContenidoVariable::Vacia
        } else {
            ContenidoVariable::Valor
        };
        let variable = VariableEntorno { nombre: nombre.into(), linea: n as u32, contenido };
        variables.push((variable, n));
    }
    variables
}

/// Lo que hay que agregar a la muestra que se comparte: los nombres que le faltan y nada más.
/// `None` si ya están todos.
pub fn completar_muestra(muestra: &str, variables: &[VariableEntorno]) -> Option<String> {
    let mut vistas: Vec<String> = variables_de(muestra).into_iter().map(|v| v.nombre).collect();
    let mut completa = muestra.to_owned();
    if !completa.is_empty() && !completa.ends_with('\n') {
        completa.push('\n');
    }
    let antes = completa.len();
    for variable in variables {
        if !vistas.contains(&variable.nombre) {
            completa.push_str(&format!("{}=\n", variable.nombre));
            vistas.push(variable.nombre.clone());
        }
    }
    (completa.len() > antes).then_some(completa)
}

/// Agrega nombres de archivo a un `.gitignore`, sin repetir los que ya tenga.
pub fn ignorar_en_git(actual: &str, nombres: &[String]) -> String {
    let mut nuevo = actual.to_owned();
    if !nuevo.is_empty() && !nuevo.ends_with('\n') {
        nuevo.push('\n');
    }
    for nombre in nombres {
        if !nuevo.lines().any(|l| l.trim() == nombre) {
            nuevo.push_str(nombre);
            nuevo.push('\n');
        }
    }
    nuevo
}

/// Crea la variable al final del `.env` o, si ya está, cambia su valor por la referencia.
pub fn con_referencia(texto: &str, nombre: &str, referencia: &str) -> String {
    let mut lineas: Vec<String> = texto.lines().map(str::to_owned).collect();
    let valor = format!("\"{referencia}\"");
    // Si está repetida, la que cuenta es la última.
    match con_su_final(texto).into_iter().rfind(|(v, _)| v.nombre == nombre) {
        Some((variable, fin)) => {
            let inicio = variable.linea as usize;
            // Conserva lo que tuviera delante, como `export`.
            let antes = lineas[inicio].split('=').next().unwrap_or(nombre).to_owned();
            lineas.splice(inicio..=fin, [format!("{antes}={valor}")]);
        }
        None => lineas.push(format!("{nombre}={valor}")),
    }
    lineas.join("\n") + "\n"
}

/// Nombre para la variable de un secreto: `Base de datos` y `contraseña` dan
/// `BASE_DE_DATOS_CONTRASENA`.
pub fn nombre_sugerido(elemento: &str, campo: &str) -> String {
    let mut nombre = String::new();
    for c in format!("{elemento} {campo}").to_lowercase().chars() {
        match sin_tilde(c) {
            c if c.is_ascii_alphanumeric() => nombre.push(c.to_ascii_uppercase()),
            _ if !nombre.is_empty() && !nombre.ends_with('_') => nombre.push('_'),
            _ => {}
        }
    }
    let nombre = nombre.trim_end_matches('_');
    // Un nombre no puede empezar por un número.
    if nombre.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{nombre}")
    } else {
        nombre.to_owned()
    }
}

fn sin_tilde(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        otra => otra,
    }
}

/// Lugar del código donde se pide una variable de entorno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsoVariable {
    pub nombre: String,
    /// El nombre, sin las comillas.
    pub rango: Range<usize>,
    /// El código dice qué usar si no existe.
    pub con_alternativa: bool,
}

/// Si lo que se escriba a continuación, entre comillas, es el nombre de una variable.
/// `config(` es de python-decouple; otras bibliotecas usan ese nombre para otra cosa.
pub fn pide_variable(antes: &str, con_config: bool) -> bool {
    let antes = antes.trim_end();
    let termina = |final_: &str| {
        antes.strip_suffix(final_).is_some_and(|resto| {
            !resto.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.'))
        })
    };
    if ["getenv(", "environ[", "environ.get("]
        .iter()
        .any(|f| termina(f) || termina(&format!("os.{f}")))
    {
        return true;
    }
    if con_config && termina("config(") {
        return true;
    }
    // `env("X")`, `env.str("X")`, `env.bool("X")`…
    let Some(llamada) = antes.strip_suffix('(') else { return false };
    let inicio = llamada
        .rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
        .map_or(0, |i| i + llamada[i..].chars().next().map_or(1, char::len_utf8));
    let nombre = &llamada[inicio..];
    let metodo = nombre.strip_prefix("env.");
    // `def env(` no pide nada, pero ahí tampoco van comillas.
    nombre == "env" || metodo.is_some_and(|m| m != "read_env" && !m.contains('.'))
}

fn usa_decouple(texto: &str) -> bool {
    texto.contains("decouple")
}

fn cadenas_de_variables(texto: &str) -> impl Iterator<Item = (Range<usize>, usize)> {
    let con_config = usa_decouple(texto);
    partes(texto).into_iter().filter_map(move |parte| match parte {
        Parte::Cadena { entera, contenido, con_formato: false } => {
            // Mirar solo un poco hacia atrás: el nombre de la función está al lado.
            let desde = texto.floor_char_boundary(entera.start.saturating_sub(80));
            pide_variable(&texto[desde..entera.start], con_config)
                .then_some((contenido, entera.end))
        }
        _ => None,
    })
}

/// Todas las variables que pide un archivo de Python.
pub fn usos_de_variables(texto: &str) -> Vec<UsoVariable> {
    // Casi ningún archivo las usa: así no se recorren los demás.
    if !["env", "config("].iter().any(|marca| texto.contains(marca)) {
        return vec![];
    }
    cadenas_de_variables(texto)
        .filter(|(rango, _)| es_nombre_de_variable(&texto[rango.clone()]))
        .map(|(rango, fin)| UsoVariable {
            nombre: texto[rango.clone()].to_owned(),
            con_alternativa: texto[fin..].trim_start().starts_with(','),
            rango,
        })
        .collect()
}

/// Rango del nombre que se está escribiendo en `byte`, aunque falte cerrar las comillas.
pub fn variable_en(texto: &str, byte: usize) -> Option<Range<usize>> {
    cadenas_de_variables(texto).map(|(rango, _)| rango).find(|r| r.start <= byte && byte <= r.end)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const ENV: &str = "# clave=no\nDEBUG=1\nexport CLAVE = \"op://Bóveda/api/clave\"\nVACIA=\n\
        PRIVADA=\"-----BEGIN\nFALSA=1\nEND\"\nmal nombre=1\nURL='http://x'\n";

    #[test]
    fn lee_los_nombres_sin_los_valores() {
        use ContenidoVariable::*;
        let vistas: Vec<_> =
            variables_de(ENV).into_iter().map(|v| (v.nombre, v.linea, v.contenido)).collect();
        let esperadas = [
            ("DEBUG", 1, Valor),
            ("CLAVE", 2, Referencia),
            ("VACIA", 3, Vacia),
            ("PRIVADA", 4, Valor),
            ("URL", 8, Valor),
        ];
        assert_eq!(vistas, esperadas.map(|(n, l, c)| (n.to_owned(), l, c)));
    }

    #[test]
    fn la_muestra_solo_lleva_nombres() {
        let nueva = completar_muestra("", &variables_de(ENV)).unwrap();
        assert_eq!(nueva, "DEBUG=\nCLAVE=\nVACIA=\nPRIVADA=\nURL=\n");
        assert_eq!(completar_muestra(&nueva, &variables_de(ENV)), None);
        let parcial = completar_muestra("# mía\nDEBUG=0", &variables_de("DEBUG=1\nX=secreto"));
        assert_eq!(parcial.as_deref(), Some("# mía\nDEBUG=0\nX=\n"));
    }

    #[test]
    fn distingue_los_archivos_de_verdad_de_las_muestras() {
        for (nombre, real) in [
            (".env", true),
            (".env.local", true),
            (".env.example", false),
            (".envrc", false),
            ("env", false),
        ] {
            assert_eq!(es_archivo_de_variables(nombre), real, "{nombre}");
        }
    }

    #[test]
    fn git_ignora_cada_archivo_una_vez() {
        let nombres = [".env".to_owned(), ".env.local".to_owned()];
        let nuevo = ignorar_en_git(".venv", &nombres);
        assert_eq!(nuevo, ".venv\n.env\n.env.local\n");
        assert_eq!(ignorar_en_git(&nuevo, &nombres), nuevo);
    }

    #[test]
    fn pone_la_referencia_como_valor() {
        let poner = |texto, nombre| con_referencia(texto, nombre, "op://a/b/c");
        assert_eq!(poner("", "A"), "A=\"op://a/b/c\"\n");
        assert_eq!(poner("# x\nB=1", "A"), "# x\nB=1\nA=\"op://a/b/c\"\n");
        assert_eq!(poner("export A = 1\nB=2\n", "A"), "export A =\"op://a/b/c\"\nB=2\n");
        // Un valor de varias líneas se cambia entero, y dentro de él no hay variables.
        assert_eq!(poner("A=\"uno\nB=dos\n\"\nC=3\n", "A"), "A=\"op://a/b/c\"\nC=3\n");
        assert_eq!(poner("A=1\nA=2\n", "A"), "A=1\nA=\"op://a/b/c\"\n");
    }

    #[test]
    fn sugiere_un_nombre_valido() {
        assert_eq!(nombre_sugerido("Base de datos", "contraseña"), "BASE_DE_DATOS_CONTRASENA");
        assert_eq!(nombre_sugerido("  Api (dev) ", "clave-1"), "API_DEV_CLAVE_1");
        assert_eq!(nombre_sugerido("1Password", "x"), "_1PASSWORD_X");
        assert!(es_nombre_de_variable(&nombre_sugerido("2º café", "año")));
    }

    #[test]
    fn encuentra_donde_se_piden() {
        let codigo = "import os\nA = os.getenv(\"A\")\nB = os.environ['B']\nC = os.environ.get(\n    \
            \"C\", 'x')\nD = env.bool(\"D\", default=True)\nE = env('E')\n\
            F = config('F')\n# os.getenv('NO')\nG = f(\"os.getenv('NO')\")\nmyenv('NO')\n\
            os.environ.setdefault('NO', '1')\nH = os.getenv(f'{x}')\n";
        let vistas = |codigo: &str| {
            let usos = usos_de_variables(codigo).into_iter();
            usos.map(|u| (u.nombre, u.con_alternativa)).collect::<Vec<_>>()
        };
        let esperadas = [("A", false), ("B", false), ("C", true), ("D", true), ("E", false)];
        assert_eq!(vistas(codigo), esperadas.map(|(n, a)| (n.to_owned(), a)));
        let con_decouple = format!("from decouple import config\n{codigo}");
        assert!(vistas(&con_decouple).contains(&("F".into(), false)));
    }

    #[test]
    fn sabe_que_nombre_se_esta_escribiendo() {
        let codigo = "x = os.getenv(\"DB_\ny = 'DB_'";
        assert_eq!(variable_en(codigo, 18), Some(15..18));
        assert_eq!(variable_en(codigo, 15), Some(15..18));
        assert_eq!(variable_en(codigo, 5), None);
        assert_eq!(variable_en(codigo, codigo.len() - 1), None);
        assert!(pide_variable("A = env(", false) && !pide_variable("config(", false));
    }
}
