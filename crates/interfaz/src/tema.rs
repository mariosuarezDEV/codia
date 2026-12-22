//! Aspecto de Codia: siempre oscuro, con paneles de cristal sobre el fondo Mica de Windows.

use codia_dominio::{PaletaTerminal, Rgb};
use gpui_kit::{
    component::{Theme, ThemeMode},
    prelude::*,
    *,
};

const TEXTO: u32 = 0xF2F4F8FF;
const TEXTO_SUAVE: u32 = 0xC6CCD8FF;
const ACENTO: u32 = 0x74B6FFFF;
const SOBRE_ACENTO: u32 = 0x06121FFF;
const EXITO: u32 = 0x74E0A6FF;
const AVISO: u32 = 0xFFC970FF;
const PELIGRO: u32 = 0xFF9C9CFF;
/// Puntos de interrupción: más vivo que un error para verse en el margen.
const PUNTO: u32 = 0xFF6B6BFF;
const PANEL: u32 = 0xFFFFFF0D;
const PANEL_ENCIMA: u32 = 0xFFFFFF14;
const SELECCION: u32 = 0x3D6FA8B0;
const NUMERO_LINEA: u32 = 0x8E96A6FF;
const BORDE: u32 = 0xFFFFFF1F;
const CAMPO: u32 = 0x0000004D;
/// El código necesita un fondo uniforme: apenas deja ver lo que hay detrás.
const CODIGO: u32 = 0x12141AE6;
/// Fondo de la ventana cuando no hay transparencia.
const SOLIDO: u32 = 0x1C1E25FF;
/// Los menús tapan otros textos, así que son opacos.
const MENU: u32 = 0x262A34FF;

/// Colores de los programas de terminal. Todos, salvo el negro, se leen sobre el código.
pub const PALETA_TERMINAL: PaletaTerminal = PaletaTerminal {
    texto: Rgb(0xF2, 0xF4, 0xF8),
    fondo: Rgb(0x12, 0x14, 0x1A),
    basicos: [
        Rgb(0x2A, 0x2E, 0x38),
        Rgb(0xFF, 0x7B, 0x7B),
        Rgb(0x74, 0xE0, 0xA6),
        Rgb(0xFF, 0xC9, 0x70),
        Rgb(0x74, 0xB6, 0xFF),
        Rgb(0xD3, 0x9C, 0xFF),
        Rgb(0x6F, 0xDC, 0xE8),
        Rgb(0xD5, 0xDA, 0xE4),
        Rgb(0x8E, 0x96, 0xA6),
        Rgb(0xFF, 0x9C, 0x9C),
        Rgb(0x9B, 0xF0, 0xC2),
        Rgb(0xFF, 0xDC, 0x9E),
        Rgb(0xA3, 0xCF, 0xFF),
        Rgb(0xE4, 0xC1, 0xFF),
        Rgb(0xA3, 0xEE, 0xF5),
        Rgb(0xFF, 0xFF, 0xFF),
    ],
};

pub fn seleccion() -> Hsla {
    rgba(SELECCION).into()
}

pub fn texto() -> Hsla {
    rgba(TEXTO).into()
}

pub fn fondo() -> Hsla {
    rgba(PANEL).into()
}

pub fn texto_suave() -> Hsla {
    rgba(TEXTO_SUAVE).into()
}

pub fn acento() -> Hsla {
    rgba(ACENTO).into()
}

pub fn exito() -> Hsla {
    rgba(EXITO).into()
}

pub fn aviso() -> Hsla {
    rgba(AVISO).into()
}

pub fn peligro() -> Hsla {
    rgba(PELIGRO).into()
}

pub fn punto() -> Hsla {
    rgba(PUNTO).into()
}

pub fn codigo() -> Hsla {
    rgba(CODIGO).into()
}

pub fn borde() -> Hsla {
    rgba(BORDE).into()
}

pub fn menu() -> Hsla {
    rgba(MENU).into()
}

pub fn fondo_ventana(transparente: bool) -> WindowBackgroundAppearance {
    if transparente {
        WindowBackgroundAppearance::MicaBackdrop
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

pub fn aplicar(cx: &mut App, transparente: bool) {
    // También la ventana: con Windows en modo claro, Mica sería blanco.
    cx.set_window_appearance(Some(WindowAppearance::Dark));
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |tema| {
        // Arriba taparían las pestañas y la búsqueda.
        tema.notification.placement = Anchor::BottomRight;
        let color = |valor| Hsla::from(rgba(valor));
        // Un fondo opaco taparía Mica.
        tema.background = if transparente { transparent_black() } else { color(SOLIDO) };
        tema.title_bar = transparent_black();
        tema.foreground = color(TEXTO);
        tema.muted_foreground = color(TEXTO_SUAVE);
        tema.border = color(BORDE);
        tema.input = color(BORDE);
        tema.ring = color(ACENTO);
        tema.primary = color(ACENTO);
        tema.primary_foreground = color(SOBRE_ACENTO);
        tema.button_primary = color(ACENTO);
        tema.button_primary_hover = color(0x93C6FFFF);
        tema.button_primary_active = color(0x5FA6F2FF);
        tema.button_primary_foreground = color(SOBRE_ACENTO);
        tema.popover = color(MENU);
        tema.popover_foreground = color(TEXTO);
        tema.accent = color(PANEL_ENCIMA);
        tema.accent_foreground = color(TEXTO);
        tema.progress_bar = color(ACENTO);
        tema.tab_bar = transparent_black();
        tema.tab_active = color(CODIGO);
        tema.list_active = color(PANEL_ENCIMA);
        tema.list_hover = color(PANEL);
        tema.secondary_active = color(PANEL_ENCIMA);
        tema.selection = color(SELECCION);
        let mut resaltado = (*tema.highlight_theme).clone();
        resaltado.style.editor_background = Some(transparent_black());
        resaltado.style.editor_gutter_background = Some(transparent_black());
        resaltado.style.editor_active_line = Some(color(PANEL));
        resaltado.style.editor_line_number = Some(color(NUMERO_LINEA));
        resaltado.style.editor_active_line_number = Some(color(TEXTO_SUAVE));
        tema.highlight_theme = resaltado.into();
    });
}

/// Panel de cristal: translúcido, con un borde fino.
pub fn panel() -> Div {
    div().bg(rgba(PANEL)).border_1().border_color(rgba(BORDE)).rounded_xl()
}

pub fn fondo_campo() -> Hsla {
    rgba(CAMPO).into()
}

pub fn fondo_encima() -> Hsla {
    rgba(PANEL_ENCIMA).into()
}

#[cfg(test)]
mod pruebas {
    use gpui_kit::rgba;

    use super::{
        ACENTO, AVISO, CAMPO, CODIGO, EXITO, MENU, NUMERO_LINEA, PALETA_TERMINAL, PANEL,
        PANEL_ENCIMA, PELIGRO, SELECCION, SOBRE_ACENTO, SOLIDO, TEXTO, TEXTO_SUAVE,
    };

    /// El Mica oscuro de Windows es #202020 con un leve tinte del fondo de pantalla. Se
    /// comprueba también un valor mucho más claro que cualquiera de los medidos.
    const FONDOS_MICA: [u32; 4] = [0x000000FF, 0x202020FF, 0x3A3A3AFF, SOLIDO];

    fn mezclar(encima: u32, debajo: [f32; 3]) -> [f32; 3] {
        let c = rgba(encima);
        let canal = |arriba: f32, abajo: f32| arriba * c.a + abajo * (1. - c.a);
        [canal(c.r, debajo[0]), canal(c.g, debajo[1]), canal(c.b, debajo[2])]
    }

    fn luminancia(color: [f32; 3]) -> f32 {
        let [r, g, b] =
            color.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contraste(texto: u32, fondo: [f32; 3]) -> f32 {
        let (a, b) = (luminancia(mezclar(texto, fondo)), luminancia(fondo));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn comprobar(textos: &[u32], fondo: [f32; 3]) {
        for texto in textos {
            let valor = contraste(*texto, fondo);
            assert!(valor >= 4.5, "{texto:08X} sobre {fondo:?}: {valor:.2}");
        }
    }

    #[test]
    fn todo_el_texto_se_lee_bien() {
        for mica in FONDOS_MICA {
            let mica = mezclar(mica, [0.; 3]);
            let panel = mezclar(PANEL, mica);
            let fondos = [
                mica,
                panel,
                mezclar(PANEL_ENCIMA, panel),
                mezclar(CAMPO, panel),
                mezclar(MENU, mica),
            ];
            for fondo in fondos {
                comprobar(&[TEXTO, TEXTO_SUAVE, EXITO, AVISO], fondo);
            }
            let codigo = mezclar(CODIGO, mica);
            comprobar(&[TEXTO, NUMERO_LINEA, AVISO, PELIGRO], codigo);
            comprobar(&[TEXTO], mezclar(SELECCION, codigo));
            let de_terminal = PALETA_TERMINAL.basicos[1..]
                .iter()
                .map(|c| u32::from_be_bytes([c.0, c.1, c.2, 0xFF]))
                .collect::<Vec<_>>();
            comprobar(&de_terminal, codigo);
            // Estos dos nunca se usan como texto sobre una fila señalada.
            comprobar(&[ACENTO, PELIGRO], mica);
            comprobar(&[ACENTO, PELIGRO], panel);
        }
        assert!(contraste(SOBRE_ACENTO, mezclar(ACENTO, [0.; 3])) >= 4.5);
    }
}
