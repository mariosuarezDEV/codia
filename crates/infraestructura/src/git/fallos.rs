//! Reconoce por qué falló Git a partir de lo que escribe.

use codia_aplicacion::{CausaGit, FalloGit};

use crate::proceso::Salida;

pub fn desconocido(salida: String) -> FalloGit {
    FalloGit::Error { causa: CausaGit::Desconocida, salida }
}

pub fn comprobar(salida: Salida) -> Result<Salida, FalloGit> {
    if salida.codigo == Some(0) {
        return Ok(salida);
    }
    // Los conflictos se cuentan en la salida normal, y los errores en la otra.
    let texto = [salida.errores.trim(), salida.texto.trim()];
    let texto = texto.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    Err(FalloGit::Error { causa: causa(&texto), salida: texto })
}

fn causa(texto: &str) -> CausaGit {
    let casos: [(CausaGit, &[&str]); 9] = [
        (CausaGit::Ajeno, &["dubious ownership"]),
        (CausaGit::Ocupado, &["index.lock': File exists", ".lock': File exists"]),
        (CausaGit::SinIdentidad, &["Please tell me who you are", "unable to auto-detect email"]),
        (CausaGit::Pisaria, &["would be overwritten by", "contains modified or untracked"]),
        (
            CausaGit::Divergente,
            &["Need to specify how to reconcile", "Not possible to fast-forward"],
        ),
        (
            CausaGit::Conflictos,
            &["CONFLICT (", "Merge conflict in", "unmerged files", "unresolved conflict"],
        ),
        (CausaGit::Rechazado, &["[rejected]", "fetch first", "non-fast-forward"]),
        (
            CausaGit::SinAcceso,
            &[
                "Authentication failed",
                "could not read Username",
                "could not read Password",
                "Permission denied",
                "Host key verification failed",
                "Repository not found",
                "error: 403",
                "error: 401",
            ],
        ),
        (
            CausaGit::SinConexion,
            &[
                "Could not resolve host",
                "Failed to connect",
                "Connection timed out",
                "Connection refused",
                "Network is unreachable",
                "Could not resolve hostname",
            ],
        ),
    ];
    let hallada = casos.iter().find(|(_, señas)| señas.iter().any(|s| texto.contains(s)));
    hallada.map_or(CausaGit::Desconocida, |(causa, _)| *causa)
}
