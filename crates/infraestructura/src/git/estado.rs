//! Lee la salida de `git status --porcelain=v2 -z --branch`.

use codia_dominio::{CambioGit, ClaseCambio, EstadoGit};

pub fn leer(texto: &str) -> EstadoGit {
    let mut estado = EstadoGit::default();
    let mut partes = texto.split('\0').filter(|p| !p.is_empty());
    while let Some(parte) = partes.next() {
        let Some((clase, resto)) = parte.split_once(' ') else { continue };
        match clase {
            "#" => cabecera(resto, &mut estado),
            // XY sub mH mI mW hH hI ruta
            "1" => estado.cambios.extend(cambio(resto, 7, None)),
            // Igual, con el parecido antes de la ruta. El nombre anterior llega en otra parte.
            "2" => {
                let anterior = partes.next().map(str::to_owned);
                estado.cambios.extend(cambio(resto, 8, anterior));
            }
            // XY sub m1 m2 m3 mW h1 h2 h3 ruta
            "u" => {
                let conflicto = cambio(resto, 9, None);
                estado.cambios.extend(conflicto.map(|c| CambioGit { conflicto: true, ..c }));
            }
            "?" => estado.cambios.push(CambioGit {
                // Un repositorio dentro de otro aparece como carpeta.
                submodulo: resto.ends_with('/'),
                ruta: resto.to_owned(),
                pendiente: Some(ClaseCambio::SinSeguir),
                ..Default::default()
            }),
            _ => {}
        }
    }
    estado
}

fn cabecera(texto: &str, estado: &mut EstadoGit) {
    let Some((clave, valor)) = texto.split_once(' ') else { return };
    match clave {
        "branch.oid" if valor != "(initial)" => estado.confirmacion = Some(valor.into()),
        "branch.head" if valor != "(detached)" => estado.rama = Some(valor.into()),
        "branch.upstream" => estado.remota = Some(valor.into()),
        "branch.ab" => {
            let mut cuentas = valor.split(' ').map(|n| n[1..].parse().unwrap_or_default());
            estado.delante = cuentas.next().unwrap_or_default();
            estado.detras = cuentas.next().unwrap_or_default();
        }
        _ => {}
    }
}

/// `campos` es cuántos hay antes de la ruta, que puede llevar espacios.
fn cambio(texto: &str, campos: usize, anterior: Option<String>) -> Option<CambioGit> {
    let mut partes = texto.splitn(campos + 1, ' ');
    let mut letras = partes.next()?.chars();
    let (preparado, pendiente) = (clase(letras.next()?), clase(letras.next()?));
    let submodulo = partes.next()?.starts_with('S');
    let ruta = partes.last()?.to_owned();
    Some(CambioGit { ruta, anterior, preparado, pendiente, conflicto: false, submodulo })
}

fn clase(letra: char) -> Option<ClaseCambio> {
    Some(match letra {
        'M' | 'U' => ClaseCambio::Modificado,
        'A' => ClaseCambio::Agregado,
        'D' => ClaseCambio::Eliminado,
        'R' => ClaseCambio::Renombrado,
        'C' => ClaseCambio::Copiado,
        'T' => ClaseCambio::Tipo,
        _ => return None,
    })
}
