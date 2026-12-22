//! Qué se ejecuta de un proyecto y con qué argumentos y variables.

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Objetivo {
    /// Archivo de Python, relativo al proyecto.
    Archivo(String),
    /// Módulo, como en `python -m paquete`.
    Modulo(String),
    /// Programa instalado en el entorno, con sus argumentos.
    Programa(String),
}

impl Objetivo {
    pub fn texto(&self) -> &str {
        let (Self::Archivo(texto) | Self::Modulo(texto) | Self::Programa(texto)) = self;
        texto
    }
}

/// Lo que el usuario guarda para ejecutar otra vez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configuracion {
    pub nombre: String,
    pub objetivo: Objetivo,
    pub argumentos: String,
    /// Una por línea, como en un archivo `.env`.
    pub variables: String,
    /// Archivo con más variables, relativo al proyecto.
    pub archivo_variables: Option<String>,
}

/// Una configuración comprobada, lista para convertirse en un proceso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ejecucion {
    pub objetivo: Objetivo,
    pub argumentos: Vec<String>,
    pub variables: Vec<(String, String)>,
    pub archivo_variables: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfiguracionInvalida {
    #[error("falta el nombre")]
    SinNombre,
    #[error("falta qué ejecutar")]
    SinObjetivo,
    #[error("el módulo no es válido")]
    Modulo,
    #[error("hay comillas sin cerrar")]
    ComillasAbiertas,
    #[error("la línea {0} de las variables no es válida")]
    Variable(usize),
}

impl Configuracion {
    pub fn preparar(&self) -> Result<Ejecucion, ConfiguracionInvalida> {
        use ConfiguracionInvalida::*;
        if self.nombre.trim().is_empty() {
            return Err(SinNombre);
        }
        let texto = self.objetivo.texto().trim();
        if texto.is_empty() {
            return Err(SinObjetivo);
        }
        let mut argumentos = separar_argumentos(&self.argumentos)?;
        let objetivo = match &self.objetivo {
            Objetivo::Archivo(_) => Objetivo::Archivo(texto.into()),
            Objetivo::Modulo(_) if texto.split('.').all(crate::es_identificador) => {
                Objetivo::Modulo(texto.into())
            }
            Objetivo::Modulo(_) => return Err(Modulo),
            Objetivo::Programa(_) => {
                let mut partes = separar_argumentos(texto)?.into_iter();
                let programa = partes.next().filter(|p| !p.is_empty()).ok_or(SinObjetivo)?;
                argumentos = partes.chain(argumentos).collect();
                Objetivo::Programa(programa)
            }
        };
        let archivo_variables = self.archivo_variables.as_deref().map(str::trim);
        Ok(Ejecucion {
            objetivo,
            argumentos,
            variables: leer_variables(&self.variables)?,
            archivo_variables: archivo_variables.filter(|a| !a.is_empty()).map(str::to_owned),
        })
    }
}

/// Separa por espacios. Las comillas simples o dobles juntan lo que lleva espacios. La barra
/// inversa es una letra más, como en las rutas de Windows, salvo delante de una comilla doble.
pub fn separar_argumentos(texto: &str) -> Result<Vec<String>, ConfiguracionInvalida> {
    let mut argumentos = vec![];
    let mut actual: Option<String> = None;
    let mut comilla = None;
    let mut letras = texto.chars().peekable();
    while let Some(letra) = letras.next() {
        match (comilla, letra) {
            (Some(abierta), _) if letra == abierta => comilla = None,
            (None, '"' | '\'') => {
                comilla = Some(letra);
                // Unas comillas vacías son un argumento vacío.
                actual.get_or_insert_default();
            }
            (None, _) if letra.is_whitespace() => argumentos.extend(actual.take()),
            _ => {
                let escapada =
                    letra == '\\' && comilla != Some('\'') && letras.peek() == Some(&'"');
                let letra = if escapada { letras.next().unwrap_or(letra) } else { letra };
                actual.get_or_insert_default().push(letra);
            }
        }
    }
    if comilla.is_some() {
        return Err(ConfiguracionInvalida::ComillasAbiertas);
    }
    argumentos.extend(actual);
    Ok(argumentos)
}

/// Lee `NOMBRE=valor`, una por línea. Se ignoran las líneas vacías y las que empiezan por `#`.
pub fn leer_variables(texto: &str) -> Result<Vec<(String, String)>, ConfiguracionInvalida> {
    let lineas = texto.lines().enumerate().map(|(i, linea)| (i + 1, linea.trim()));
    lineas
        .filter(|(_, linea)| !linea.is_empty() && !linea.starts_with('#'))
        .map(|(n, linea)| {
            let invalida = ConfiguracionInvalida::Variable(n);
            let (nombre, valor) = linea.split_once('=').ok_or(invalida.clone())?;
            let (nombre, valor) = (nombre.trim(), valor.trim());
            if nombre.is_empty() || nombre.contains(char::is_whitespace) || valor.contains('\0') {
                return Err(invalida);
            }
            let sin_comillas = ['"', '\'']
                .iter()
                .find_map(|c| valor.strip_prefix(*c)?.strip_suffix(*c))
                .unwrap_or(valor);
            Ok((nombre.to_owned(), sin_comillas.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::{ConfiguracionInvalida::*, *};

    #[test]
    fn separa_los_argumentos() {
        for (texto, esperado) in [
            ("", vec![]),
            ("  a   b ", vec!["a", "b"]),
            (r#"--nombre "Ana Ruiz" 'x "y"'"#, vec!["--nombre", "Ana Ruiz", r#"x "y""#]),
            (r"C:\datos\x.csv", vec![r"C:\datos\x.csv"]),
            (r#""C:\mis datos\\""#, vec![]),
            (r#"--json "{\"a\": 1}""#, vec!["--json", r#"{"a": 1}"#]),
            (r#"--vacio """#, vec!["--vacio", ""]),
            ("a & b; c | d", vec!["a", "&", "b;", "c", "|", "d"]),
        ] {
            // La última comilla escapada deja la cadena abierta.
            if texto.starts_with(r#""C:"#) {
                assert_eq!(separar_argumentos(texto), Err(ComillasAbiertas));
            } else {
                assert_eq!(separar_argumentos(texto).unwrap(), esperado, "{texto}");
            }
        }
        assert_eq!(separar_argumentos("a 'b"), Err(ComillasAbiertas));
    }

    #[test]
    fn lee_las_variables() {
        let texto = "# comentario\n\nA=1\n B = \"dos palabras\" \nURL=x?a=b\nVACIA=\n";
        let esperado = [("A", "1"), ("B", "dos palabras"), ("URL", "x?a=b"), ("VACIA", "")]
            .map(|(n, v)| (n.to_owned(), v.to_owned()));
        assert_eq!(leer_variables(texto).unwrap(), esperado);
        assert_eq!(leer_variables("A=1\nsin igual"), Err(Variable(2)));
        assert_eq!(leer_variables("=1"), Err(Variable(1)));
        assert_eq!(leer_variables("A B=1"), Err(Variable(1)));
    }

    fn configuracion(objetivo: Objetivo) -> Configuracion {
        Configuracion {
            nombre: "web".into(),
            objetivo,
            argumentos: "--port 80".into(),
            variables: "A=1".into(),
            archivo_variables: Some(" .env ".into()),
        }
    }

    #[test]
    fn prepara_cada_clase_de_objetivo() {
        let programa = configuracion(Objetivo::Programa("uvicorn app:app".into()));
        let lista = programa.preparar().unwrap();
        assert_eq!(lista.objetivo, Objetivo::Programa("uvicorn".into()));
        assert_eq!(lista.argumentos, ["app:app", "--port", "80"]);
        assert_eq!(lista.archivo_variables.as_deref(), Some(".env"));

        let archivo = Configuracion {
            archivo_variables: Some(" ".into()),
            ..configuracion(Objetivo::Archivo(" mi app.py ".into()))
        };
        let lista = archivo.preparar().unwrap();
        assert_eq!(lista.objetivo.texto(), "mi app.py");
        assert_eq!(lista.archivo_variables, None);
        assert!(configuracion(Objetivo::Modulo("a.b".into())).preparar().is_ok());
    }

    #[test]
    fn explica_lo_que_falta() {
        let sin_nombre =
            Configuracion { nombre: " ".into(), ..configuracion(Objetivo::Archivo("a.py".into())) };
        assert_eq!(sin_nombre.preparar(), Err(SinNombre));
        assert_eq!(configuracion(Objetivo::Archivo(" ".into())).preparar(), Err(SinObjetivo));
        assert_eq!(configuracion(Objetivo::Programa("''".into())).preparar(), Err(SinObjetivo));
        assert_eq!(configuracion(Objetivo::Modulo("a-b".into())).preparar(), Err(Modulo));
    }
}
