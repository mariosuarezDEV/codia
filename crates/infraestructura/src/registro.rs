use std::path::PathBuf;

use flexi_logger::{Cleanup, Criterion, Duplicate, FileSpec, Logger, LoggerHandle, Naming};

/// Mantiene abierto el registro mientras vive.
pub struct Registro(#[allow(dead_code)] LoggerHandle);

/// Registros locales: hasta 5 archivos de 1 MB. No incluyen el contenido de los proyectos.
pub fn iniciar_registro(carpeta: PathBuf) -> Result<Registro, String> {
    let manejador = Logger::try_with_str("warn, codia=info")
        .and_then(|registro| {
            registro
                .log_to_file(FileSpec::default().directory(carpeta).basename("codia"))
                .append()
                .rotate(Criterion::Size(1_000_000), Naming::Numbers, Cleanup::KeepLogFiles(4))
                .format_for_files(flexi_logger::detailed_format)
                .duplicate_to_stderr(if cfg!(debug_assertions) {
                    Duplicate::Info
                } else {
                    Duplicate::None
                })
                .start()
        })
        .map_err(|e| e.to_string())?;
    std::panic::set_hook(Box::new(|panico| log::error!("Fallo interno: {panico}")));
    Ok(Registro(manejador))
}
