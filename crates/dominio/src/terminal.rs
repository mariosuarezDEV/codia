//! Lenguaje de las terminales: colores, y qué se le envía a un programa por cada tecla,
//! movimiento del ratón o texto pegado.

use std::{ops::Range, sync::LazyLock};

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Más apagado, para el texto que un programa marca como secundario.
    pub fn atenuado(self) -> Self {
        let bajar = |c: u8| (u16::from(c) * 2 / 3) as u8;
        Self(bajar(self.0), bajar(self.1), bajar(self.2))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletaTerminal {
    pub texto: Rgb,
    pub fondo: Rgb,
    /// Los ocho colores normales y los ocho brillantes.
    pub basicos: [Rgb; 16],
}

impl PaletaTerminal {
    /// Color de la paleta estándar de 256: básicos, cubo de 6×6×6 y grises.
    pub fn color(&self, indice: u8) -> Rgb {
        match indice {
            0..16 => self.basicos[usize::from(indice)],
            16..232 => {
                let i = indice - 16;
                let nivel = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
                Rgb(nivel(i / 36), nivel(i / 6 % 6), nivel(i % 6))
            }
            232.. => {
                let gris = 8 + (indice - 232) * 10;
                Rgb(gris, gris, gris)
            }
        }
    }
}

/// Lo que el programa de la terminal pidió sobre el teclado y el ratón.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModosTerminal {
    pub flechas_de_aplicacion: bool,
    /// Quiere saber dónde empieza y termina lo pegado.
    pub pegado_marcado: bool,
    pub raton: bool,
    /// Quiere saber también por dónde pasa el ratón con un botón pulsado.
    pub arrastre: bool,
    /// Coordenadas del ratón sin límite de tamaño.
    pub raton_sgr: bool,
    /// Ocupa toda la pantalla y no usa el historial, como un editor.
    pub pantalla_completa: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modificadores {
    pub ctrl: bool,
    pub alt: bool,
    pub mayus: bool,
}

impl Modificadores {
    /// Número con el que las terminales los indican. 1 es ninguno.
    fn numero(self) -> u8 {
        1 + u8::from(self.mayus) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

/// Lo que recibe el programa al pulsar una tecla. `None` si es texto normal, que llega por
/// otra vía para respetar acentos y distribuciones de teclado.
pub fn secuencia_de_tecla(
    tecla: &str,
    modificadores: Modificadores,
    modos: ModosTerminal,
) -> Option<String> {
    let Modificadores { ctrl, alt, mayus } = modificadores;
    let con_escape = |texto: &str| Some(if alt { format!("\x1b{texto}") } else { texto.into() });
    let numero = modificadores.numero();
    // Flechas, inicio, fin y F1-F4.
    let con_letra = |letra: char, sola: &str| {
        Some(if numero > 1 { format!("\x1b[1;{numero}{letra}") } else { format!("{sola}{letra}") })
    };
    let flecha =
        |letra| con_letra(letra, if modos.flechas_de_aplicacion { "\x1bO" } else { "\x1b[" });
    let con_codigo = |codigo: u8| {
        Some(if numero > 1 {
            format!("\x1b[{codigo};{numero}~")
        } else {
            format!("\x1b[{codigo}~")
        })
    };
    match tecla {
        "enter" => con_escape("\r"),
        "tab" if mayus => Some("\x1b[Z".into()),
        "tab" => con_escape("\t"),
        "escape" => con_escape("\x1b"),
        "backspace" => con_escape(if ctrl { "\x08" } else { "\x7f" }),
        "space" if ctrl => con_escape("\0"),
        "up" => flecha('A'),
        "down" => flecha('B'),
        "right" => flecha('C'),
        "left" => flecha('D'),
        "home" => flecha('H'),
        "end" => flecha('F'),
        "f1" => con_letra('P', "\x1bO"),
        "f2" => con_letra('Q', "\x1bO"),
        "f3" => con_letra('R', "\x1bO"),
        "f4" => con_letra('S', "\x1bO"),
        "insert" => con_codigo(2),
        "delete" => con_codigo(3),
        "pageup" => con_codigo(5),
        "pagedown" => con_codigo(6),
        "f5" => con_codigo(15),
        "f6" => con_codigo(17),
        "f7" => con_codigo(18),
        "f8" => con_codigo(19),
        "f9" => con_codigo(20),
        "f10" => con_codigo(21),
        "f11" => con_codigo(23),
        "f12" => con_codigo(24),
        _ => {
            let mut letras = tecla.chars();
            let (letra, None) = (letras.next()?, letras.next()) else { return None };
            if ctrl {
                // Ctrl con una letra es su posición en el alfabeto: Ctrl+C es 3.
                let codigo = match letra {
                    'a'..='z' | '[' | '\\' | ']' | '^' | '_' => letra.to_ascii_uppercase() as u8,
                    _ => return None,
                };
                return con_escape(&char::from(codigo & 0x1f).to_string());
            }
            alt.then(|| {
                let letra = if mayus { letra.to_ascii_uppercase() } else { letra };
                format!("\x1b{letra}")
            })
        }
    }
}

/// Prepara un texto para pegarlo sin que pueda hacerse pasar por teclas.
pub fn texto_pegado(texto: &str, modos: ModosTerminal) -> String {
    let limpio: String = texto
        .replace("\r\n", "\r")
        .replace('\n', "\r")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect();
    if modos.pegado_marcado { format!("\x1b[200~{limpio}\x1b[201~") } else { limpio }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccionRaton {
    Pulsar(BotonRaton),
    Soltar(BotonRaton),
    Arrastrar(BotonRaton),
    RuedaArriba,
    RuedaAbajo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotonRaton {
    Izquierdo,
    Central,
    Derecho,
}

/// Aviso del ratón para el programa. `None` si no lo pidió. Fila y columna empiezan en 0.
pub fn secuencia_de_raton(
    accion: AccionRaton,
    (fila, columna): (usize, usize),
    modificadores: Modificadores,
    modos: ModosTerminal,
) -> Option<Vec<u8>> {
    if !modos.raton || (matches!(accion, AccionRaton::Arrastrar(_)) && !modos.arrastre) {
        return None;
    }
    let codigo = match accion {
        AccionRaton::Pulsar(b) | AccionRaton::Soltar(b) => b as usize,
        AccionRaton::Arrastrar(b) => 32 + b as usize,
        AccionRaton::RuedaArriba => 64,
        AccionRaton::RuedaAbajo => 65,
    } + 4 * usize::from(modificadores.mayus)
        + 8 * usize::from(modificadores.alt)
        + 16 * usize::from(modificadores.ctrl);
    let soltar = matches!(accion, AccionRaton::Soltar(_));
    if modos.raton_sgr {
        let fin = if soltar { 'm' } else { 'M' };
        return Some(format!("\x1b[<{codigo};{};{}{fin}", columna + 1, fila + 1).into_bytes());
    }
    // El formato antiguo no distingue qué botón se soltó ni llega más allá de la columna 223.
    let codigo = if soltar { codigo | 3 } else { codigo };
    let byte = |n: usize| u8::try_from(n + 32).ok();
    Some(vec![0x1b, b'[', b'M', byte(codigo)?, byte(columna + 1)?, byte(fila + 1)?])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Enlace {
    Web(String),
    /// La línea empieza en 1.
    Archivo {
        ruta: String,
        linea: usize,
    },
}

/// Enlace que hay en un byte de una línea de la terminal, con el tramo que ocupa.
pub fn enlace_en(texto: &str, byte: usize) -> Option<(Range<usize>, Enlace)> {
    static PATRONES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [
            r#"https?://[^\s"'<>\x60]+"#,
            // Así indica Python cada paso de un error.
            r#"File "(?P<ruta>[^"]+)", line (?P<linea>\d+)"#,
            // Así lo hacen ruff, pytest o basedpyright.
            r#"(?P<ruta>(?:[A-Za-z]:)?[^\s:"'<>|*?()\[\]]+\.\w+):(?P<linea>\d+)"#,
        ]
        .map(|p| Regex::new(p).expect("los patrones son fijos"))
    });
    PATRONES.iter().find_map(|patron| {
        let hallado = patron
            .captures_iter(texto)
            .find(|c| c.get(0).is_some_and(|m| m.range().contains(&byte)))?;
        let todo = hallado.get(0)?;
        let Some(ruta) = hallado.name("ruta") else {
            // El punto o el paréntesis final suele ser de la frase, no de la dirección.
            let web = todo.as_str().trim_end_matches(['.', ',', ';', ':', ')', ']', '!', '?']);
            return Some((todo.start()..todo.start() + web.len(), Enlace::Web(web.to_owned())));
        };
        let linea = hallado.name("linea")?.as_str().parse().ok()?;
        Some((todo.range(), Enlace::Archivo { ruta: ruta.as_str().to_owned(), linea }))
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const NADA: Modificadores = Modificadores { ctrl: false, alt: false, mayus: false };
    const CTRL: Modificadores = Modificadores { ctrl: true, ..NADA };
    const ALT: Modificadores = Modificadores { alt: true, ..NADA };
    const MAYUS: Modificadores = Modificadores { mayus: true, ..NADA };

    #[test]
    fn traduce_las_teclas_como_una_terminal() {
        let aplicacion = ModosTerminal { flechas_de_aplicacion: true, ..Default::default() };
        let normal = ModosTerminal::default();
        for (tecla, modificadores, modos, esperado) in [
            ("c", CTRL, normal, Some("\x03")),
            ("z", CTRL, normal, Some("\x1a")),
            ("[", CTRL, normal, Some("\x1b")),
            ("space", CTRL, normal, Some("\0")),
            ("enter", NADA, normal, Some("\r")),
            ("tab", NADA, normal, Some("\t")),
            ("tab", MAYUS, normal, Some("\x1b[Z")),
            ("backspace", NADA, normal, Some("\x7f")),
            ("backspace", CTRL, normal, Some("\x08")),
            ("up", NADA, normal, Some("\x1b[A")),
            ("up", NADA, aplicacion, Some("\x1bOA")),
            ("left", CTRL, aplicacion, Some("\x1b[1;5D")),
            ("home", NADA, normal, Some("\x1b[H")),
            ("f1", NADA, normal, Some("\x1bOP")),
            ("f4", MAYUS, normal, Some("\x1b[1;2S")),
            ("f12", NADA, normal, Some("\x1b[24~")),
            ("delete", CTRL, normal, Some("\x1b[3;5~")),
            ("b", ALT, normal, Some("\x1bb")),
            ("b", Modificadores { mayus: true, ..ALT }, normal, Some("\x1bB")),
            // El texto normal lo entrega el teclado de Windows, con sus acentos.
            ("a", NADA, normal, None),
            ("ñ", CTRL, normal, None),
            ("volumeup", NADA, normal, None),
        ] {
            let obtenido = secuencia_de_tecla(tecla, modificadores, modos);
            assert_eq!(obtenido.as_deref(), esperado, "{modificadores:?} {tecla}");
        }
    }

    #[test]
    fn lo_pegado_no_puede_fingir_teclas() {
        let marcado = ModosTerminal { pegado_marcado: true, ..Default::default() };
        let malo = "ls\r\npwd\n\x1b[201~\x03rm";
        assert_eq!(texto_pegado(malo, ModosTerminal::default()), "ls\rpwd\r[201~rm");
        assert_eq!(texto_pegado(malo, marcado), "\x1b[200~ls\rpwd\r[201~rm\x1b[201~");
    }

    #[test]
    fn avisa_del_raton_solo_si_se_pide() {
        use {AccionRaton::*, BotonRaton::*};
        let sgr =
            ModosTerminal { raton: true, arrastre: true, raton_sgr: true, ..Default::default() };
        let antiguo = ModosTerminal { raton: true, ..Default::default() };
        let avisar =
            |accion, modificadores, modos| secuencia_de_raton(accion, (4, 9), modificadores, modos);
        assert_eq!(avisar(Pulsar(Izquierdo), NADA, ModosTerminal::default()), None);
        assert_eq!(avisar(Pulsar(Derecho), CTRL, sgr).unwrap(), b"\x1b[<18;10;5M");
        assert_eq!(avisar(Soltar(Izquierdo), NADA, sgr).unwrap(), b"\x1b[<0;10;5m");
        assert_eq!(avisar(Arrastrar(Central), NADA, sgr).unwrap(), b"\x1b[<33;10;5M");
        assert_eq!(avisar(RuedaAbajo, NADA, sgr).unwrap(), b"\x1b[<65;10;5M");
        assert_eq!(avisar(RuedaArriba, NADA, antiguo).unwrap(), b"\x1b[M`*%");
        assert_eq!(avisar(Soltar(Derecho), NADA, antiguo).unwrap(), b"\x1b[M#*%");
        assert_eq!(avisar(Arrastrar(Izquierdo), NADA, antiguo), None);
        let lejos = secuencia_de_raton(Pulsar(Izquierdo), (0, 300), NADA, antiguo);
        assert_eq!(lejos, None, "no cabe en el formato antiguo");
    }

    #[test]
    fn calcula_la_paleta_de_256() {
        let paleta = PaletaTerminal {
            texto: Rgb(1, 1, 1),
            fondo: Rgb(0, 0, 0),
            basicos: std::array::from_fn(|i| Rgb(i as u8, 0, 0)),
        };
        for (indice, color) in [
            (9, Rgb(9, 0, 0)),
            (16, Rgb(0, 0, 0)),
            (208, Rgb(255, 135, 0)),
            (231, Rgb(255, 255, 255)),
            (232, Rgb(8, 8, 8)),
            (255, Rgb(238, 238, 238)),
        ] {
            assert_eq!(paleta.color(indice), color, "{indice}");
        }
        assert_eq!(Rgb(255, 90, 0).atenuado(), Rgb(170, 60, 0));
    }

    #[test]
    fn encuentra_enlaces_en_la_salida() {
        let archivo = |ruta: &str, linea| Enlace::Archivo { ruta: ruta.into(), linea };
        for (texto, en, esperado) in [
            (r#"  File "C:\a b\x.py", line 12, in f"#, "x.py", archivo(r"C:\a b\x.py", 12)),
            ("src/app.py:7:4: F401 sin usar", "app", archivo("src/app.py", 7)),
            (r"C:\p\test_a.py:30: AssertionError", "test", archivo(r"C:\p\test_a.py", 30)),
            (
                "Abre http://127.0.0.1:8000/docs.",
                "docs",
                Enlace::Web("http://127.0.0.1:8000/docs".into()),
            ),
        ] {
            let (tramo, enlace) = enlace_en(texto, texto.find(en).unwrap()).unwrap();
            assert_eq!(enlace, esperado, "{texto}");
            assert!(texto[tramo].contains(en));
        }
        assert_eq!(enlace_en("a las 10:30 no hay nada", 7), None);
        assert_eq!(enlace_en("src/app.py:7 y más", 15), None, "fuera del enlace");
    }
}
