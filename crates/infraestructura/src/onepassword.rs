//! Único lugar que conoce la línea de comandos de 1Password.

use std::path::{Path, PathBuf};

use codia_aplicacion::{
    CampoSecreto, Cancelacion, FalloSecretos, GestorSecretos, Lanzamiento, NombreSecreto,
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    Lugares,
    proceso::{self, Fallo},
};

/// 1Password pide permiso al usuario en su propia ventana cada vez que hace falta.
pub struct OnePassword(Lugares);

#[derive(Deserialize)]
struct BovedaJson {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct ElementoJson {
    id: String,
    title: String,
}

/// La respuesta también trae los valores: no se declaran para que no salgan de aquí.
#[derive(Deserialize)]
struct CamposJson {
    #[serde(default)]
    fields: Vec<CampoJson>,
}

#[derive(Deserialize)]
struct CampoJson {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    reference: Option<String>,
}

impl OnePassword {
    pub fn nuevo(lugares: Lugares) -> Self {
        Self(lugares)
    }

    fn pedir<T: DeserializeOwned>(
        &self,
        argumentos: &[&str],
        cancelacion: &Cancelacion,
    ) -> Result<T, FalloSecretos> {
        let programa = self.programa().ok_or(FalloSecretos::Ausente)?;
        let mut completos = argumentos.to_vec();
        completos.extend(["--format", "json"]);
        let salida = proceso::ejecutar(&programa, &completos, None, None, &|_| (), cancelacion)
            .map_err(|fallo| match fallo {
                Fallo::Cancelado => FalloSecretos::Cancelado,
                Fallo::Sistema(error) => FalloSecretos::Error(error.to_string()),
            })?;
        if salida.codigo != Some(0) {
            return Err(FalloSecretos::Error(motivo(&salida.errores)));
        }
        // El detalle del error podría citar parte de la respuesta, que lleva valores.
        serde_json::from_str(&salida.texto)
            .map_err(|_| FalloSecretos::Error("respuesta inesperada de op".into()))
    }
}

/// `[ERROR] 2026/01/02 03:04:05 lo que pasó` sin la marca ni la fecha.
fn motivo(errores: &str) -> String {
    let linea = errores.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    let Some(resto) = linea.strip_prefix("[ERROR] ") else { return linea.to_owned() };
    resto.splitn(3, ' ').nth(2).unwrap_or(resto).to_owned()
}

impl GestorSecretos for OnePassword {
    fn programa(&self) -> Option<PathBuf> {
        self.0.candidatos("op", None).next()
    }

    fn bovedas(&self, cancelacion: &Cancelacion) -> Result<Vec<NombreSecreto>, FalloSecretos> {
        let bovedas: Vec<BovedaJson> = self.pedir(&["vault", "list"], cancelacion)?;
        Ok(bovedas.into_iter().map(|b| NombreSecreto { id: b.id, nombre: b.name }).collect())
    }

    fn elementos(
        &self,
        boveda: &str,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<NombreSecreto>, FalloSecretos> {
        let elementos: Vec<ElementoJson> =
            self.pedir(&["item", "list", "--vault", boveda], cancelacion)?;
        Ok(elementos.into_iter().map(|e| NombreSecreto { id: e.id, nombre: e.title }).collect())
    }

    fn campos(
        &self,
        boveda: &str,
        elemento: &str,
        cancelacion: &Cancelacion,
    ) -> Result<Vec<CampoSecreto>, FalloSecretos> {
        let CamposJson { fields } =
            self.pedir(&["item", "get", elemento, "--vault", boveda], cancelacion)?;
        let campos = fields.into_iter().filter_map(|campo| {
            let nombre = if campo.label.is_empty() { campo.id } else { campo.label };
            Some(CampoSecreto { nombre, referencia: campo.reference? })
        });
        Ok(campos.collect())
    }

    fn envolver(&self, programa: &Path, lanzamiento: Lanzamiento, archivo: &str) -> Lanzamiento {
        let mut argumentos = vec!["run".into(), "--env-file".into(), archivo.into(), "--".into()];
        argumentos.push(lanzamiento.programa.into());
        argumentos.extend(lanzamiento.argumentos);
        let mut variables = lanzamiento.variables;
        // Para ocultar los secretos que se escriban, op puede quedarse en medio de la salida:
        // sin esto Python la guardaría y se vería con retraso.
        if !variables.iter().any(|(nombre, _)| nombre == "PYTHONUNBUFFERED") {
            variables.push(("PYTHONUNBUFFERED".into(), "1".into()));
        }
        Lanzamiento { programa: programa.to_owned(), argumentos, variables, ..lanzamiento }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_motivo_se_lee_sin_la_fecha() {
        let error = "\n[ERROR] 2026/12/22 10:00:00 \"x\" isn't a vault in this account\n";
        assert_eq!(motivo(error), "\"x\" isn't a vault in this account");
        assert_eq!(motivo("otra cosa"), "otra cosa");
    }

    #[test]
    fn sin_el_programa_lo_dice() {
        let op = OnePassword::nuevo(Lugares::default());
        assert_eq!(op.bovedas(&Cancelacion::default()), Err(FalloSecretos::Ausente));
    }
}
