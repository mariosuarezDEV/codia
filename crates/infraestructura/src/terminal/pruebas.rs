//! Programas reales dentro de una terminal.

use std::{
    path::Path,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use super::*;

const TAMAÑO: TamañoTerminal = TamañoTerminal { columnas: 60, filas: 10 };

fn paleta() -> PaletaTerminal {
    PaletaTerminal {
        texto: Rgb(240, 240, 240),
        fondo: Rgb(10, 10, 10),
        basicos: std::array::from_fn(|i| Rgb(i as u8, i as u8, i as u8)),
    }
}

struct Caso {
    terminal: Arc<dyn Terminal>,
    avisos: Receiver<AvisoTerminal>,
}

fn powershell(orden: &str) -> Lanzamiento {
    let sistema = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    Lanzamiento {
        programa: sistema.join(r"WindowsPowerShell\v1.0\powershell.exe"),
        argumentos: ["-NoLogo", "-NoProfile", "-Command", orden].map(OsString::from).into(),
        carpeta: std::env::temp_dir(),
        variables: vec![],
        rutas: vec![],
        con_descendientes: true,
    }
}

fn abrir(lanzamiento: &Lanzamiento) -> Caso {
    let (enviar, avisos) = channel();
    let avisar = Arc::new(move |aviso| _ = enviar.send(aviso));
    let terminales = TerminalesDeWindows::nuevas(Lugares::default());
    let terminal = terminales.abrir(lanzamiento, TAMAÑO, paleta(), avisar).unwrap();
    Caso { terminal, avisos }
}

impl Caso {
    fn texto(&self) -> String {
        let filas = self.terminal.contenido().filas;
        let filas = filas.iter().map(|f| f.iter().map(|t| t.texto.as_str()).collect::<String>());
        filas.collect::<Vec<_>>().join("\n")
    }

    fn hasta(&self, texto: &str) {
        let limite = Instant::now() + Duration::from_secs(30);
        while !self.texto().contains(texto) {
            assert!(Instant::now() < limite, "no apareció {texto:?} en:\n{}", self.texto());
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn codigo(&self) -> u32 {
        loop {
            match self.avisos.recv_timeout(Duration::from_secs(30)).expect("no terminó") {
                AvisoTerminal::Terminado(codigo) => return codigo,
                _ => continue,
            }
        }
    }

    fn escribir(&self, texto: &str) {
        self.terminal.escribir(texto.as_bytes().to_vec());
    }
}

#[test]
fn muestra_todo_y_avisa_al_final_con_el_codigo() {
    // Un programa que termina enseguida es el que más fácilmente pierde el final.
    let caso = abrir(&powershell("1..30 | % { \"línea $_ ñ\" }; exit 7"));
    assert_eq!(caso.codigo(), 7);
    assert!(caso.texto().contains("línea 30 ñ"), "{}", caso.texto());
    let contenido = caso.terminal.contenido();
    assert!(contenido.historial >= 20, "se puede subir a las primeras");
    caso.terminal.desplazar(Desplazamiento::Filas(1000));
    assert!(caso.texto().contains("línea 1 ñ"));
    caso.terminal.desplazar(Desplazamiento::Final);
    assert!(caso.texto().contains("línea 30 ñ"));
}

#[test]
fn conserva_colores_y_responde_a_quien_pregunta() {
    let orden = "$e=[char]27; \"$e[31;1mrojo$e[0m normal $e[48;2;1;2;3mfondo$e[0m\"; $x = Read-Host 'nombre'; \"hola $x\"";
    let caso = abrir(&powershell(orden));
    caso.hasta("nombre:");
    let filas = caso.terminal.contenido().filas;
    let trozo =
        |texto: &str| filas.iter().flatten().find(|t| t.texto.contains(texto)).unwrap().estilo;
    assert_eq!(trozo("rojo").color, paleta().basicos[1]);
    assert!(trozo("rojo").negrita);
    assert_eq!(trozo("normal").color, paleta().texto);
    assert_eq!(trozo("normal").fondo, None);
    assert_eq!(trozo("fondo").fondo, Some(Rgb(1, 2, 3)));
    caso.escribir("Ana\r");
    caso.hasta("hola Ana");
    assert_eq!(caso.codigo(), 0);
}

#[test]
fn ctrl_c_interrumpe_el_programa() {
    let caso = abrir(&powershell("'listo'; Start-Sleep 60; 'no'"));
    caso.hasta("listo");
    let inicio = Instant::now();
    caso.escribir("\x03");
    caso.codigo();
    assert!(inicio.elapsed() < Duration::from_secs(20));
    assert!(!caso.texto().contains("no\n"));
}

/// Si un proceso sigue vivo, no deja borrar la carpeta en la que trabaja.
fn sigue_vivo(marca: &Path) -> bool {
    let Ok(antes) = std::fs::read_to_string(marca) else { return false };
    thread::sleep(Duration::from_millis(700));
    std::fs::read_to_string(marca).is_ok_and(|despues| despues != antes)
}

#[test]
fn detener_cierra_tambien_los_procesos_hijos() {
    let carpeta = tempfile::tempdir().unwrap();
    let marca = carpeta.path().join("latido.txt");
    let hijo = format!(
        "while ($true) {{ [IO.File]::WriteAllText('{}', (Get-Date).Ticks); Start-Sleep -m 100 }}",
        marca.display()
    );
    let bytes: Vec<u8> = hijo.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let codificado = en_base64(&bytes);
    // El hijo tiene su propia consola: solo el grupo de procesos puede cerrarlo.
    let caso = abrir(&powershell(&format!(
        "Start-Process powershell -WindowStyle Hidden -ArgumentList '-NoProfile','-EncodedCommand','{codificado}'; 'listo'; Start-Sleep 60"
    )));
    caso.hasta("listo");
    let limite = Instant::now() + Duration::from_secs(20);
    while !sigue_vivo(&marca) {
        assert!(Instant::now() < limite, "el hijo no arrancó");
    }
    caso.terminal.cerrar();
    caso.codigo();
    assert!(!sigue_vivo(&marca), "quedó un proceso suelto");
}

fn en_base64(bytes: &[u8]) -> String {
    const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let grupos = bytes.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0_u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        (0..4).map(move |i| match i <= c.len() {
            true => LETRAS[(n >> (18 - 6 * i) & 63) as usize] as char,
            false => '=',
        })
    });
    grupos.collect()
}

#[test]
fn selecciona_sigue_enlaces_y_cambia_de_tamaño() {
    let largo = "x".repeat(50);
    let caso = abrir(&powershell(&format!(
        "Write-Host 'uno dos tres'; Write-Host '{largo} src/app.py:12: error'; Start-Sleep 60"
    )));
    caso.hasta("error");
    let celda = |fila, columna| Celda { fila, columna, derecha: false };
    caso.terminal.seleccionar(celda(0, 5), ClaseSeleccion::Palabra);
    assert_eq!(caso.terminal.texto_elegido().as_deref(), Some("dos"));
    caso.terminal.seleccionar(celda(0, 0), ClaseSeleccion::Libre);
    caso.terminal.extender_seleccion(Celda { fila: 0, columna: 6, derecha: true });
    assert_eq!(caso.terminal.texto_elegido().as_deref(), Some("uno dos"));
    assert!(caso.terminal.contenido().filas[0][0].estilo.elegido);
    caso.terminal.quitar_seleccion();
    assert_eq!(caso.terminal.texto_elegido(), None);

    // El enlace empieza en una fila y termina en la siguiente.
    let linea = caso.terminal.linea_en(celda(2, 1));
    let (tramo, enlace) = codia_dominio::enlace_en(&linea.texto, linea.byte).unwrap();
    let esperado = codia_dominio::Enlace::Archivo { ruta: "src/app.py".into(), linea: 12 };
    assert_eq!(enlace, esperado);
    assert_eq!(linea.tramos(tramo).len(), 2);

    caso.terminal.cambiar_tamaño(TamañoTerminal { columnas: 100, filas: 6 });
    assert_eq!(caso.terminal.contenido().filas.len(), 6);
    caso.hasta("src/app.py:12: error");
}

#[test]
fn un_programa_que_no_existe_es_un_error() {
    let lanzamiento = Lanzamiento { programa: "C:/no/existe.exe".into(), ..powershell("") };
    let terminales = TerminalesDeWindows::nuevas(Lugares::default());
    let abierta = terminales.abrir(&lanzamiento, TAMAÑO, paleta(), Arc::new(|_| ()));
    assert_eq!(abierta.err().unwrap().kind(), io::ErrorKind::NotFound);
}

#[test]
fn hay_al_menos_un_interprete() {
    let hallados = TerminalesDeWindows::nuevas(Lugares::del_sistema()).interpretes();
    assert!(hallados.iter().any(|i| i.nombre == "Windows PowerShell"));
    assert!(hallados.iter().all(|i| i.ruta.is_absolute()));
}
