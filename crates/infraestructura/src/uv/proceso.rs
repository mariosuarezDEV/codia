use std::{ffi::OsString, path::Path};

use codia_aplicacion::{Cancelacion, CausaUv, FalloUv};

use crate::proceso::{self, Fallo};

/// Ejecuta uv y devuelve su salida estándar. `avisar` recibe las líneas de progreso.
pub fn ejecutar(
    uv: &Path,
    argumentos: &[OsString],
    carpeta: Option<&Path>,
    avisar: &dyn Fn(&str),
    cancelacion: &Cancelacion,
) -> Result<String, FalloUv> {
    let salida =
        proceso::ejecutar(uv, argumentos, carpeta, None, avisar, cancelacion).map_err(|fallo| {
            match fallo {
                Fallo::Cancelado => FalloUv::Cancelado,
                Fallo::Sistema(error) => interno(&error),
            }
        })?;
    if salida.codigo == Some(0) {
        return Ok(salida.texto);
    }
    let orden = argumentos.first().map(|a| a.to_string_lossy()).unwrap_or_default();
    log::warn!("uv {orden} terminó con {:?}", salida.codigo);
    Err(FalloUv::Error { causa: clasificar(&salida.errores), salida: salida.errores })
}

fn interno(error: &std::io::Error) -> FalloUv {
    let causa = if error.kind() == std::io::ErrorKind::PermissionDenied {
        CausaUv::SinPermisos
    } else {
        CausaUv::Desconocida
    };
    FalloUv::Error { causa, salida: error.to_string() }
}

/// uv no da códigos por causa: se deduce de sus mensajes y de los números de error de Windows.
fn clasificar(mensajes: &str) -> CausaUv {
    let texto = mensajes.to_lowercase();
    let contiene = |señales: &[&str]| señales.iter().any(|s| texto.contains(s));
    if contiene(&["os error 112)", "no space left"]) {
        CausaUv::SinEspacio
    } else if contiene(&["os error 5)", "permission denied", "access is denied"]) {
        CausaUv::SinPermisos
    } else if contiene(&[
        "network connectivity is disabled",
        "dns error",
        "error sending request",
        "tcp connect",
        "failed to download",
        "failed to fetch",
        "timed out",
    ]) {
        CausaUv::SinConexion
    } else {
        CausaUv::Desconocida
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_las_causas_frecuentes() {
        use CausaUv::*;
        for (mensaje, causa) in [
            ("cause: Network connectivity is disabled, but…", SinConexion),
            ("error: Failed to download `https://…`\n cause: dns error", SinConexion),
            ("error: failed to open file: Acceso denegado. (os error 5)", SinPermisos),
            ("Failed to download x\n cause: Espacio insuficiente (os error 112)", SinEspacio),
            ("error: No solution found when resolving dependencies", Desconocida),
        ] {
            assert_eq!(clasificar(mensaje), causa, "{mensaje}");
        }
    }

    #[test]
    fn un_ejecutable_inexistente_es_un_fallo_y_no_un_cierre() {
        let ruta = std::env::temp_dir().join("no-hay-uv-aqui.exe");
        let fallo = ejecutar(&ruta, &[], None, &|_| (), &Cancelacion::default());
        assert!(matches!(fallo, Err(FalloUv::Error { .. })));
    }
}
