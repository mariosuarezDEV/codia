use codia_aplicacion::VersionNueva;
use codia_dominio::VersionPython;
use serde::Deserialize;

#[derive(Deserialize)]
struct Entrada {
    key: String,
    version: String,
    version_parts: Partes,
    path: Option<String>,
    implementation: String,
    #[serde(default = "normal")]
    variant: String,
}

#[derive(Deserialize)]
struct Partes {
    major: u32,
    minor: u32,
    patch: u32,
}

fn normal() -> String {
    "default".into()
}

#[derive(Deserialize)]
struct Atrasado {
    name: String,
    latest_version: String,
}

/// Interpreta `uv pip list --outdated --format json`.
pub fn leer_nuevas(json: &str) -> Result<Vec<VersionNueva>, serde_json::Error> {
    let atrasados: Vec<Atrasado> = serde_json::from_str(json)?;
    let nueva = |a: Atrasado| VersionNueva { paquete: a.name, version: a.latest_version };
    Ok(atrasados.into_iter().map(nueva).collect())
}

/// Interpreta `uv python list --output-format json`. uv repite una versión por cada
/// ruta en la que está instalada; aquí queda una sola vez.
pub fn leer(json: &str) -> Result<Vec<VersionPython>, serde_json::Error> {
    let entradas: Vec<Entrada> = serde_json::from_str(json)?;
    let mut versiones: Vec<VersionPython> = vec![];
    for entrada in entradas {
        let instalada = entrada.path.is_some();
        if let Some(repetida) = versiones.iter_mut().find(|v| v.clave == entrada.key) {
            repetida.instalada |= instalada;
            continue;
        }
        let Partes { major, minor, patch } = entrada.version_parts;
        versiones.push(VersionPython {
            clave: entrada.key,
            version: entrada.version,
            numeros: (major, minor, patch),
            implementacion: entrada.implementation,
            variante: entrada.variant,
            instalada,
        });
    }
    Ok(versiones)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Muestra real de uv 0.14.0.
    const MUESTRA: &str = include_str!("../../tests/muestras/python-list.json");

    #[test]
    fn lee_la_salida_real_sin_repetir() {
        let versiones = leer(MUESTRA).unwrap();
        let mut claves: Vec<_> = versiones.iter().map(|v| &v.clave).collect();
        claves.dedup();
        assert_eq!(claves.len(), versiones.len());
        let instaladas: Vec<_> = versiones.iter().filter(|v| v.instalada).collect();
        assert_eq!(instaladas.len(), 1);
        assert_eq!(instaladas[0].numeros, (3, 15, 3));
        assert!(versiones.iter().any(|v| v.variante == "freethreaded"));
        assert!(versiones.iter().any(|v| v.implementacion == "pypy"));
    }

    #[test]
    fn un_formato_desconocido_es_un_error() {
        assert!(leer("{}").is_err());
        assert!(leer("no es json").is_err());
    }

    #[test]
    fn lee_los_paquetes_atrasados() {
        let json = r#"[{"name":"idna","version":"3.10","latest_version":"3.22","latest_filetype":"wheel"}]"#;
        let esperada = VersionNueva { paquete: "idna".into(), version: "3.22".into() };
        assert_eq!(leer_nuevas(json).unwrap(), [esperada]);
        assert!(leer_nuevas("[]").unwrap().is_empty());
    }
}
