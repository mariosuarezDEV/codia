use std::{ffi::OsString, path::Path};

use codia_aplicacion::{Arreglo, Cancelacion, FalloFormato, Formateador};

use crate::{
    Lugares,
    proceso::{self, Fallo},
};

/// Único lugar que conoce la línea de comandos de ruff.
pub struct Ruff {
    lugares: Lugares,
}

impl Ruff {
    pub fn nuevo(lugares: Lugares) -> Self {
        Self { lugares }
    }
}

impl Formateador for Ruff {
    fn arreglar(
        &self,
        proyecto: &Path,
        ruta: &Path,
        texto: String,
        arreglos: &[Arreglo],
    ) -> Result<String, FalloFormato> {
        let ruff = self.lugares.candidatos("ruff", None).next().ok_or(FalloFormato::Ausente)?;
        arreglos.iter().try_fold(texto, |texto, arreglo| {
            let mut argumentos: Vec<OsString> = match arreglo {
                Arreglo::Formato => vec!["format".into()],
                // Solo ordena: no activa otras reglas ni desactiva las exclusiones del proyecto.
                Arreglo::Importaciones => {
                    ["check", "--select", "I", "--fix"].map(Into::into).into()
                }
            };
            argumentos.extend(["--quiet", "--force-exclude", "--stdin-filename"].map(Into::into));
            argumentos.extend([ruta.into(), "-".into()]);
            ejecutar(&ruff, &argumentos, proyecto, texto)
        })
    }
}

fn ejecutar(
    ruff: &Path,
    argumentos: &[OsString],
    proyecto: &Path,
    texto: String,
) -> Result<String, FalloFormato> {
    let vacio = texto.is_empty();
    let nada = Cancelacion::default();
    let salida = proceso::ejecutar(ruff, argumentos, Some(proyecto), Some(texto), &|_| (), &nada)
        .map_err(|fallo| match fallo {
        Fallo::Cancelado => FalloFormato::Otro(String::new()),
        Fallo::Sistema(error) => FalloFormato::Otro(error.to_string()),
    })?;
    let errores = salida.errores.trim();
    match salida.codigo {
        // Nunca se cambia un texto por nada: sería perder el archivo.
        Some(0) if vacio || !salida.texto.is_empty() => Ok(salida.texto),
        // Al fallar por la configuración empieza así, y también menciona que no pudo analizarla.
        _ if errores.starts_with("ruff failed") => Err(FalloFormato::Otro(errores.into())),
        _ if errores.contains("invalid-syntax") || errores.contains("Failed to parse") => {
            Err(FalloFormato::Sintaxis(errores.lines().next().unwrap_or_default().into()))
        }
        _ => Err(FalloFormato::Otro(errores.into())),
    }
}

#[cfg(test)]
mod pruebas {
    use std::fs;

    use super::*;

    const TODO: [Arreglo; 2] = [Arreglo::Importaciones, Arreglo::Formato];

    /// Usa el ruff instalado. Si falta, devuelve `None` y la prueba se omite.
    fn arreglar(configuracion: &str, texto: &str) -> Option<Result<String, FalloFormato>> {
        let raiz = tempfile::tempdir().unwrap();
        fs::write(raiz.path().join("pyproject.toml"), configuracion).unwrap();
        let ruff = Ruff::nuevo(Lugares::del_sistema());
        let ruta = raiz.path().join("año & 1.py");
        match ruff.arreglar(raiz.path(), &ruta, texto.into(), &TODO) {
            Err(FalloFormato::Ausente) => {
                eprintln!("Prueba omitida: falta ruff");
                None
            }
            resultado => Some(resultado),
        }
    }

    #[test]
    fn da_formato_y_ordena_con_la_configuracion_del_proyecto() {
        let texto = "import sys\nimport os\nx = {  'ñ':1 }\nprint(os,sys)\n";
        let Some(resultado) = arreglar("", texto) else { return };
        assert_eq!(resultado.unwrap(), "import os\nimport sys\n\nx = {\"ñ\": 1}\nprint(os, sys)\n");
        let simples = "[tool.ruff.format]\nquote-style = 'single'";
        assert!(arreglar(simples, texto).unwrap().unwrap().contains("{'ñ': 1}"));
        let excluido = "[tool.ruff]\nextend-exclude = ['*.py']";
        assert_eq!(arreglar(excluido, texto).unwrap().unwrap(), texto);
        assert_eq!(arreglar("", "").unwrap().unwrap(), "");
    }

    #[test]
    fn distingue_un_error_de_sintaxis_de_una_mala_configuracion() {
        let Some(resultado) = arreglar("", "import b\nimport a\ndef (\n") else { return };
        assert!(matches!(resultado, Err(FalloFormato::Sintaxis(_))), "{resultado:?}");
        let resultado = arreglar("[tool.ruff]\nline-length = 'x'", "x=1\n").unwrap();
        assert!(matches!(resultado, Err(FalloFormato::Otro(_))), "{resultado:?}");
    }

    #[test]
    fn avisa_si_no_esta_instalado() {
        let ruff = Ruff::nuevo(Lugares::default());
        let resultado = ruff.arreglar(Path::new("."), Path::new("a.py"), String::new(), &TODO);
        assert_eq!(resultado, Err(FalloFormato::Ausente));
    }
}
