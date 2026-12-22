//! Convierte la pantalla del emulador en trozos de texto listos para dibujar.

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::Dimensions as _,
    index::{Column, Line, Point},
    term::{
        TermMode,
        cell::{Cell, Flags},
        color::Colors,
    },
    vte::ansi::{Color, CursorShape, NamedColor},
};
use codia_aplicacion::{ContenidoTerminal, EstiloTrozo, FormaCursor, LineaLogica, Trozo};
use codia_dominio::{ModosTerminal, PaletaTerminal, Rgb};

/// Filas que se siguen hacia arriba o abajo para completar una línea muy larga.
const FILAS_POR_LINEA: i32 = 50;

pub fn contenido<T: EventListener>(
    terminal: &Term<T>,
    paleta: &PaletaTerminal,
) -> ContenidoTerminal {
    let visible = terminal.renderable_content();
    let subido = visible.display_offset as i32;
    let mut filas: Vec<Vec<Trozo>> = vec![vec![]; terminal.screen_lines()];
    for celda in visible.display_iter {
        if celda.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let Some(fila) = filas.get_mut((celda.point.line.0 + subido) as usize) else { continue };
        let elegido = visible.selection.is_some_and(|s| s.contains(celda.point));
        agregar(
            fila,
            &celda,
            celda.point.column.0,
            estilo(&celda, elegido, visible.colors, paleta),
        );
    }
    for fila in &mut filas {
        while let Some(trozo) = fila.last_mut() {
            let e = &trozo.estilo;
            if e.fondo.is_some() || e.elegido || e.subrayado || e.tachado {
                break;
            }
            let largo = trozo.texto.trim_end_matches(' ').len();
            trozo.columnas -= trozo.texto.len() - largo;
            trozo.texto.truncate(largo);
            if largo > 0 {
                break;
            }
            fila.pop();
        }
    }
    let forma = match visible.cursor.shape {
        CursorShape::Hidden => None,
        CursorShape::Beam => Some(FormaCursor::Barra),
        CursorShape::Underline => Some(FormaCursor::Subrayado),
        CursorShape::Block | CursorShape::HollowBlock => Some(FormaCursor::Bloque),
    };
    let fila = usize::try_from(visible.cursor.point.line.0 + subido).ok();
    let cursor = forma.zip(fila.filter(|f| *f < filas.len()));
    ContenidoTerminal {
        filas,
        cursor: cursor.map(|(forma, fila)| (fila, visible.cursor.point.column.0, forma)),
        historial: terminal.history_size(),
        subido: visible.display_offset,
        modos: modos(*terminal.mode()),
    }
}

/// Junta una celda con la anterior si se ven igual y están seguidas.
fn agregar(fila: &mut Vec<Trozo>, celda: &Cell, columna: usize, estilo: EstiloTrozo) {
    let ancha = celda.flags.contains(Flags::WIDE_CHAR);
    let extras = celda.zerowidth().unwrap_or_default();
    // Un carácter ancho o compuesto va solo: así no descoloca a los que le siguen.
    let suelta = ancha || !extras.is_empty();
    let letra =
        if celda.flags.contains(Flags::HIDDEN) || celda.c.is_control() { ' ' } else { celda.c };
    if !suelta
        && let Some(ultimo) = fila.last_mut()
        && ultimo.estilo == estilo
        && ultimo.columna + ultimo.columnas == columna
        && ultimo.columnas == ultimo.texto.chars().count()
    {
        ultimo.texto.push(letra);
        ultimo.columnas += 1;
        return;
    }
    let texto = std::iter::once(letra).chain(extras.iter().copied()).collect();
    fila.push(Trozo { columna, columnas: if ancha { 2 } else { 1 }, texto, estilo });
}

fn estilo(celda: &Cell, elegido: bool, cambiados: &Colors, paleta: &PaletaTerminal) -> EstiloTrozo {
    let color = |c: Color| color(c, cambiados, paleta);
    let mut texto = color(celda.fg).unwrap_or(paleta.texto);
    let mut fondo = color(celda.bg);
    if celda.flags.contains(Flags::DIM) {
        texto = texto.atenuado();
    }
    if celda.flags.contains(Flags::INVERSE) {
        (texto, fondo) = (fondo.unwrap_or(paleta.fondo), Some(texto));
    }
    EstiloTrozo {
        color: texto,
        fondo,
        negrita: celda.flags.contains(Flags::BOLD),
        cursiva: celda.flags.contains(Flags::ITALIC),
        subrayado: celda.flags.intersects(Flags::ALL_UNDERLINES),
        tachado: celda.flags.contains(Flags::STRIKEOUT),
        elegido,
    }
}

/// `None` si es el fondo normal, que lo pone la interfaz.
fn color(color: Color, cambiados: &Colors, paleta: &PaletaTerminal) -> Option<Rgb> {
    let del_programa = |indice: usize| cambiados[indice].map(|c| Rgb(c.r, c.g, c.b));
    match color {
        Color::Spec(c) => Some(Rgb(c.r, c.g, c.b)),
        Color::Indexed(i) => Some(del_programa(i.into()).unwrap_or_else(|| paleta.color(i))),
        Color::Named(NamedColor::Background) => del_programa(NamedColor::Background as usize),
        Color::Named(nombre) => {
            let indice = nombre as usize;
            let normal = match u8::try_from(indice) {
                Ok(i) => paleta.color(i),
                // Los apagados siguen el mismo orden que los ocho básicos.
                Err(_) => match indice.checked_sub(NamedColor::DimBlack as usize) {
                    Some(i @ 0..8) => paleta.basicos[i].atenuado(),
                    _ => paleta.texto,
                },
            };
            Some(del_programa(indice).unwrap_or(normal))
        }
    }
}

pub fn modos(modos: TermMode) -> ModosTerminal {
    ModosTerminal {
        flechas_de_aplicacion: modos.contains(TermMode::APP_CURSOR),
        pegado_marcado: modos.contains(TermMode::BRACKETED_PASTE),
        raton: modos.intersects(TermMode::MOUSE_MODE),
        arrastre: modos.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION),
        raton_sgr: modos.contains(TermMode::SGR_MOUSE),
        pantalla_completa: modos.contains(TermMode::ALT_SCREEN),
    }
}

/// Une las filas de una línea que no cupo en el ancho de la terminal.
pub fn linea_en<T>(terminal: &Term<T>, punto: Point) -> LineaLogica {
    let ultima = terminal.last_column();
    let continua = |fila: Line| terminal.grid()[fila][ultima].flags.contains(Flags::WRAPLINE);
    let mut primera = punto.line;
    while primera > terminal.topmost_line()
        && punto.line.0 - primera.0 < FILAS_POR_LINEA
        && continua(primera - 1)
    {
        primera -= 1;
    }
    let subido = terminal.grid().display_offset() as i32;
    let mut linea = LineaLogica::default();
    let mut fila = primera;
    loop {
        for columna in 0..=ultima.0 {
            let celda = &terminal.grid()[fila][Column(columna)];
            if (fila, columna) == (punto.line, punto.column.0) {
                linea.byte = linea.texto.len();
            }
            if celda.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            linea.celdas.push((linea.texto.len(), fila.0 + subido, columna));
            linea.texto.push(celda.c);
        }
        let seguir = fila < terminal.bottommost_line()
            && fila.0 - punto.line.0 < FILAS_POR_LINEA
            && continua(fila);
        if !seguir {
            return linea;
        }
        fila += 1;
    }
}
