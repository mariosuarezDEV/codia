//! Ejecuta programas externos sin ventana y sin dejar procesos sueltos.

use std::{
    ffi::OsStr,
    io::{self, BufRead as _, BufReader, Read, Write as _},
    os::windows::process::CommandExt as _,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use codia_aplicacion::Cancelacion;

pub use grupo::Grupo;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const REVISION: Duration = Duration::from_millis(50);

pub struct Salida {
    /// `None` si Windows lo cerró sin código.
    pub codigo: Option<i32>,
    pub texto: String,
    pub errores: String,
}

#[derive(Debug)]
pub enum Fallo {
    Cancelado,
    Sistema(io::Error),
}

impl From<io::Error> for Fallo {
    fn from(error: io::Error) -> Self {
        Self::Sistema(error)
    }
}

/// Prepara un programa con la entrada y la salida conectadas a Codia.
pub fn preparar(programa: &Path) -> Command {
    let mut orden = Command::new(programa);
    orden
        // La carpeta actual podría ser la de un proyecto y cambiar cómo se comporta.
        .current_dir(programa.parent().unwrap_or(Path::new(".")))
        // Un entorno activado en la terminal que abrió Codia no debe afectar a los proyectos.
        .env_remove("VIRTUAL_ENV")
        .env_remove("UV_PROJECT_ENVIRONMENT")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    orden.creation_flags(CREATE_NO_WINDOW);
    orden
}

/// Prepara, ejecuta y espera. `avisar` recibe cada línea que el programa escribe en su salida de errores.
pub fn ejecutar(
    programa: &Path,
    argumentos: &[impl AsRef<OsStr>],
    carpeta: Option<&Path>,
    entrada: Option<String>,
    avisar: &dyn Fn(&str),
    cancelacion: &Cancelacion,
) -> Result<Salida, Fallo> {
    let mut orden = preparar(programa);
    orden.args(argumentos);
    if let Some(carpeta) = carpeta {
        orden.current_dir(carpeta);
    }
    esperar(orden, entrada, avisar, cancelacion)
}

/// Inicia un programa ya preparado y espera a que termine.
pub fn esperar(
    mut orden: Command,
    entrada: Option<String>,
    avisar: &dyn Fn(&str),
    cancelacion: &Cancelacion,
) -> Result<Salida, Fallo> {
    let mut proceso = orden.spawn()?;
    let grupo = Grupo::con(&proceso);

    // Sin nada que enviar, se cierra para que el programa no espere.
    if let (Some(mut destino), Some(entrada)) = (proceso.stdin.take(), entrada) {
        thread::spawn(move || _ = destino.write_all(entrada.as_bytes()));
    }
    let texto = proceso.stdout.take().map(|s| thread::spawn(move || leer_todo(s)));
    let (enviar, lineas) = mpsc::channel();
    if let Some(errores) = proceso.stderr.take() {
        thread::spawn(move || {
            let mut errores = BufReader::new(errores);
            let mut linea = vec![];
            while errores.read_until(b'\n', &mut linea).is_ok_and(|n| n > 0) {
                let texto = String::from_utf8_lossy(&linea).trim_end().to_owned();
                linea.clear();
                if enviar.send(texto).is_err() {
                    break;
                }
            }
        });
    }

    let mut errores = String::new();
    loop {
        if cancelacion.cancelada() {
            // Cierra también los procesos que haya iniciado.
            drop(grupo);
            _ = proceso.kill();
            _ = proceso.wait();
            return Err(Fallo::Cancelado);
        }
        match lineas.recv_timeout(REVISION) {
            Ok(linea) => {
                if !linea.is_empty() {
                    avisar(&linea);
                    errores.push_str(&linea);
                    errores.push('\n');
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let codigo = proceso.wait()?.code();
    let texto = texto.and_then(|hilo| hilo.join().ok()).unwrap_or_default();
    Ok(Salida { codigo, texto, errores })
}

fn leer_todo(mut origen: impl Read) -> String {
    let mut bytes = vec![];
    _ = origen.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

mod grupo {
    use std::{os::windows::io::AsRawHandle as _, process::Child};

    use win32job::{ExtendedLimitInfo, Job};

    /// Al soltarlo, Windows cierra el proceso y todos sus descendientes.
    pub struct Grupo(Job);

    impl Grupo {
        /// Vacío, para crear procesos dentro de él.
        pub fn nuevo() -> Option<Self> {
            let mut limites = ExtendedLimitInfo::new();
            limites.limit_kill_on_job_close();
            Job::create_with_limit_info(&limites)
                .inspect_err(|e| log::warn!("Sin grupo de procesos: {e}"))
                .map(Self)
                .ok()
        }

        pub fn con(proceso: &Child) -> Option<Self> {
            let grupo = Self::nuevo()?;
            grupo
                .0
                .assign_process(proceso.as_raw_handle() as isize)
                .inspect_err(|e| log::warn!("Proceso sin grupo: {e}"))
                .ok()?;
            Some(grupo)
        }

        /// Identificador para las funciones de Windows. Vale mientras viva el grupo.
        pub fn identificador(&self) -> isize {
            self.0.handle()
        }
    }
}
