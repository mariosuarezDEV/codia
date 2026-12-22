//! Tarjeta gráfica que Windows da a Codia cuando el equipo tiene dos.
//!
//! Es la misma preferencia que muestra Windows en Configuración > Pantalla > Gráficos, y se
//! aplica la próxima vez que se abre el programa.

use std::{io, path::Path};

use windows_registry::{CURRENT_USER, Key};

const PREFERENCIAS: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const CAMPO: &str = "GpuPreference=";
const DEDICADA: &str = "2";
const INTEGRADA: &str = "1";

/// Cambia solo la tarjeta: Windows guarda otras opciones del programa en el mismo texto.
fn con_tarjeta(actual: &str, dedicada: bool) -> String {
    let otras = actual.split(';').filter(|o| !o.is_empty() && !o.starts_with(CAMPO));
    let tarjeta = format!("{CAMPO}{}", if dedicada { DEDICADA } else { INTEGRADA });
    otras.map(|otra| format!("{otra};")).collect::<String>() + &tarjeta + ";"
}

fn es_dedicada(actual: &str) -> bool {
    actual.split(';').any(|opcion| opcion.strip_prefix(CAMPO) == Some(DEDICADA))
}

fn leer(clave: &Key, programa: &Path) -> String {
    clave.get_string(programa.to_string_lossy()).unwrap_or_default()
}

/// `true` si el usuario prefirió la tarjeta dedicada para este programa.
pub fn usa_tarjeta_dedicada() -> bool {
    let Ok(programa) = std::env::current_exe() else { return false };
    CURRENT_USER.open(PREFERENCIAS).is_ok_and(|clave| es_dedicada(&leer(&clave, &programa)))
}

pub fn preferir_tarjeta_dedicada(dedicada: bool) -> io::Result<()> {
    let programa = std::env::current_exe()?;
    let clave = CURRENT_USER.create(PREFERENCIAS)?;
    let nueva = con_tarjeta(&leer(&clave, &programa), dedicada);
    Ok(clave.set_string(programa.to_string_lossy(), &nueva)?)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn conserva_las_demas_opciones_de_windows() {
        assert_eq!(con_tarjeta("", false), "GpuPreference=1;");
        let con_otras = "SwapEffectUpgradeEnable=1;GpuPreference=1;";
        let dedicada = con_tarjeta(con_otras, true);
        assert_eq!(dedicada, "SwapEffectUpgradeEnable=1;GpuPreference=2;");
        assert!(es_dedicada(&dedicada) && !es_dedicada(con_otras) && !es_dedicada(""));
    }
}
