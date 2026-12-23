//! Terminales: el emulador de Alacritty interpreta lo que muestra cada programa.

mod consola;
mod pantalla;

use std::{
    ffi::OsString,
    io::{self, Read as _, Write as _},
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::Config,
    vte::ansi::{CursorShape, CursorStyle, Processor, Rgb as Color, Timeout},
};
use codia_aplicacion::{
    AvisarTerminal, AvisoTerminal, Celda, ClaseSeleccion, ContenidoTerminal, Desplazamiento,
    Interprete, Lanzamiento, LineaLogica, TamañoTerminal, Terminal, Terminales,
};
use codia_dominio::{PaletaTerminal, Rgb};

use self::consola::Consola;
use crate::Lugares;

/// Filas que se conservan. Se reservan a medida que hacen falta.
const HISTORIAL: usize = 5_000;
const LECTURA: usize = 64 * 1024;

pub struct TerminalesDeWindows {
    lugares: Lugares,
}

impl TerminalesDeWindows {
    pub fn nuevas(lugares: Lugares) -> Self {
        Self { lugares }
    }
}

impl Terminales for TerminalesDeWindows {
    fn interpretes(&self) -> Vec<Interprete> {
        let carpeta = |variable| std::env::var_os(variable).map(PathBuf::from);
        let programas = carpeta("ProgramFiles");
        let sistema = carpeta("SystemRoot").map(|s| s.join("System32"));
        let en = |base: &Option<PathBuf>, resto: &str| base.as_ref().map(|b| b.join(resto));
        let instalado = en(&programas, r"PowerShell\7\pwsh.exe");
        let nuevo = self.lugares.candidatos("pwsh", instalado).next();
        let candidatos: [(_, _, &[&str]); 4] = [
            ("PowerShell", nuevo, &["-NoLogo"]),
            (
                "Windows PowerShell",
                en(&sistema, r"WindowsPowerShell\v1.0\powershell.exe"),
                &["-NoLogo"],
            ),
            ("Git Bash", en(&programas, r"Git\bin\bash.exe"), &["--login", "-i"]),
            ("CMD", en(&sistema, "cmd.exe"), &[]),
        ];
        candidatos
            .into_iter()
            .filter_map(|(nombre, ruta, argumentos)| {
                let ruta = ruta.filter(|r| r.is_file())?;
                let argumentos = argumentos.iter().map(OsString::from).collect();
                Some(Interprete { nombre, ruta, argumentos })
            })
            .collect()
    }

    fn claude(&self) -> Option<PathBuf> {
        self.lugares.candidatos("claude", None).next()
    }

    fn abrir(
        &self,
        lanzamiento: &Lanzamiento,
        tamaño: TamañoTerminal,
        paleta: PaletaTerminal,
        avisar: AvisarTerminal,
    ) -> io::Result<Arc<dyn Terminal>> {
        let (consola, mut salida, mut entrada) = consola::abrir(lanzamiento, tamaño)?;
        let consola = Arc::new(consola);
        let (enviar, recibir) = mpsc::channel::<Vec<u8>>();
        let compartido = Arc::new(Compartido {
            tamaño: Mutex::new(tamaño),
            avisado: AtomicBool::new(false),
            avisar,
            paleta,
        });
        let oyente = Oyente { compartido: compartido.clone(), enviar: enviar.clone() };
        let emulador = Arc::new(Mutex::new(Term::new(ajustes(), &Tamaño(tamaño), oyente)));

        // Termina cuando se suelta la terminal o el programa deja de leer.
        crear_hilo("terminal-entrada", move || {
            while let Ok(bytes) = recibir.recv() {
                if entrada.write_all(&bytes).is_err() {
                    break;
                }
            }
        })?;
        let espera = {
            let consola = consola.clone();
            crear_hilo("terminal-espera", move || consola.esperar())?
        };
        let (pantalla, avisos) = (emulador.clone(), compartido.clone());
        crear_hilo("terminal-salida", move || {
            let mut interprete = Processor::<SinEspera>::new();
            let mut bytes = vec![0; LECTURA];
            while let Ok(n @ 1..) = salida.read(&mut bytes) {
                interprete.advance(&mut *bloquear(&pantalla), &bytes[..n]);
                avisos.avisar_cambio();
            }
            // Se llega aquí con todo leído: el aviso final es siempre el último.
            let codigo = espera.join().unwrap_or(1);
            (avisos.avisar)(AvisoTerminal::Terminado(codigo));
        })?;
        Ok(Arc::new(EnMarcha { consola, emulador, compartido, enviar }))
    }
}

fn crear_hilo<T: Send + 'static>(
    nombre: &str,
    tarea: impl FnOnce() -> T + Send + 'static,
) -> io::Result<thread::JoinHandle<T>> {
    thread::Builder::new().name(nombre.into()).spawn(tarea)
}

fn ajustes() -> Config {
    Config {
        scrolling_history: HISTORIAL,
        default_cursor_style: CursorStyle { shape: CursorShape::Beam, blinking: false },
        ..Config::default()
    }
}

fn bloquear<T>(dato: &Mutex<T>) -> MutexGuard<'_, T> {
    dato.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Los programas pueden pedir que se espere a que terminen de dibujar. Codia ya agrupa los
/// cambios de cada fotograma, y así ninguno puede dejar la pantalla detenida.
#[derive(Default)]
struct SinEspera;

impl Timeout for SinEspera {
    fn set_timeout(&mut self, _: Duration) {}

    fn clear_timeout(&mut self) {}

    fn pending_timeout(&self) -> bool {
        false
    }
}

struct Tamaño(TamañoTerminal);

impl Dimensions for Tamaño {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        self.0.filas.max(1).into()
    }

    fn columns(&self) -> usize {
        // El emulador necesita al menos dos para los caracteres anchos.
        self.0.columnas.max(2).into()
    }
}

struct Compartido {
    tamaño: Mutex<TamañoTerminal>,
    /// Ya se avisó de un cambio que todavía no se dibujó.
    avisado: AtomicBool,
    avisar: AvisarTerminal,
    paleta: PaletaTerminal,
}

impl Compartido {
    fn avisar_cambio(&self) {
        if !self.avisado.swap(true, Ordering::AcqRel) {
            (self.avisar)(AvisoTerminal::Cambio);
        }
    }
}

/// Atiende lo que los programas piden a la terminal.
struct Oyente {
    compartido: Arc<Compartido>,
    enviar: mpsc::Sender<Vec<u8>>,
}

impl EventListener for Oyente {
    fn send_event(&self, evento: Event) {
        let responder = |texto: String| _ = self.enviar.send(texto.into_bytes());
        match evento {
            Event::PtyWrite(texto) => responder(texto),
            Event::ColorRequest(indice, formato) => {
                let paleta = &self.compartido.paleta;
                let Rgb(r, g, b) = match u8::try_from(indice) {
                    Ok(i) => paleta.color(i),
                    // Tras los 256 colores van el texto y el fondo.
                    Err(_) if indice == 257 => paleta.fondo,
                    Err(_) => paleta.texto,
                };
                responder(formato(Color { r, g, b }));
            }
            Event::TextAreaSizeRequest(formato) => {
                let TamañoTerminal { columnas, filas } = *bloquear(&self.compartido.tamaño);
                let tamaño = WindowSize {
                    num_lines: filas,
                    num_cols: columnas,
                    cell_width: 8,
                    cell_height: 16,
                };
                responder(formato(tamaño));
            }
            // Ningún programa lee ni cambia el portapapeles sin que el usuario lo sepa.
            Event::ClipboardLoad(..) | Event::ClipboardStore(..) => {}
            _ => {}
        }
    }
}

struct EnMarcha {
    consola: Arc<Consola>,
    emulador: Arc<Mutex<Term<Oyente>>>,
    compartido: Arc<Compartido>,
    enviar: mpsc::Sender<Vec<u8>>,
}

impl EnMarcha {
    /// Cambia algo del emulador y pide que se dibuje.
    fn con(&self, cambio: impl FnOnce(&mut Term<Oyente>)) {
        cambio(&mut bloquear(&self.emulador));
        self.compartido.avisar_cambio();
    }
}

/// Celda visible en las coordenadas del emulador, que cuentan desde el final del historial.
fn punto<T>(terminal: &Term<T>, celda: Celda) -> (Point, Side) {
    let subido = terminal.grid().display_offset() as i32;
    let fila = celda.fila.min(terminal.screen_lines() - 1) as i32 - subido;
    let columna = Column(celda.columna.min(terminal.last_column().0));
    let lado = if celda.derecha { Side::Right } else { Side::Left };
    (Point::new(Line(fila), columna), lado)
}

impl Terminal for EnMarcha {
    fn escribir(&self, bytes: Vec<u8>) {
        // Al escribir se vuelve al final, como en cualquier terminal.
        self.desplazar(Desplazamiento::Final);
        // Falla solo si el programa ya terminó.
        _ = self.enviar.send(bytes);
    }

    fn cambiar_tamaño(&self, tamaño: TamañoTerminal) {
        if std::mem::replace(&mut *bloquear(&self.compartido.tamaño), tamaño) == tamaño {
            return;
        }
        self.con(|terminal| terminal.resize(Tamaño(tamaño)));
        self.consola.cambiar_tamaño(tamaño);
    }

    fn contenido(&self) -> ContenidoTerminal {
        // Antes de leer: lo que llegue después avisará de nuevo.
        self.compartido.avisado.store(false, Ordering::Release);
        pantalla::contenido(&bloquear(&self.emulador), &self.compartido.paleta)
    }

    fn desplazar(&self, cuanto: Desplazamiento) {
        let mut terminal = bloquear(&self.emulador);
        let antes = terminal.grid().display_offset();
        terminal.scroll_display(match cuanto {
            Desplazamiento::Filas(n) => Scroll::Delta(n),
            Desplazamiento::PaginaArriba => Scroll::PageUp,
            Desplazamiento::PaginaAbajo => Scroll::PageDown,
            Desplazamiento::Final => Scroll::Bottom,
        });
        let movido = terminal.grid().display_offset() != antes;
        drop(terminal);
        if movido {
            self.compartido.avisar_cambio();
        }
    }

    fn seleccionar(&self, celda: Celda, clase: ClaseSeleccion) {
        self.con(|terminal| {
            let (punto, lado) = punto(terminal, celda);
            let clase = match clase {
                ClaseSeleccion::Libre => SelectionType::Simple,
                ClaseSeleccion::Palabra => SelectionType::Semantic,
                ClaseSeleccion::Linea => SelectionType::Lines,
            };
            terminal.selection = Some(Selection::new(clase, punto, lado));
        });
    }

    fn extender_seleccion(&self, celda: Celda) {
        self.con(|terminal| {
            let (punto, lado) = punto(terminal, celda);
            if let Some(seleccion) = &mut terminal.selection {
                seleccion.update(punto, lado);
            }
        });
    }

    fn quitar_seleccion(&self) {
        self.con(|terminal| terminal.selection = None);
    }

    fn texto_elegido(&self) -> Option<String> {
        bloquear(&self.emulador).selection_to_string().filter(|texto| !texto.is_empty())
    }

    fn linea_en(&self, celda: Celda) -> LineaLogica {
        let terminal = bloquear(&self.emulador);
        pantalla::linea_en(&terminal, punto(&terminal, celda).0)
    }

    fn limpiar(&self) {
        self.con(|terminal| terminal.grid_mut().clear_history());
        // Ctrl+L: el programa sabe volver a dibujar lo que haga falta.
        self.escribir(vec![0x0c]);
    }

    fn cerrar(&self) {
        self.consola.cerrar();
    }
}

impl Drop for EnMarcha {
    fn drop(&mut self) {
        self.consola.cerrar();
    }
}

#[cfg(test)]
mod pruebas;
