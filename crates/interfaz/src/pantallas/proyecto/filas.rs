//! Lo común de las listas largas que se recorren con el ratón o el teclado.

use std::ops::Range;

use gpui_kit::{
    component::{h_flex, scroll::ScrollableElement as _},
    prelude::*,
    *,
};

use crate::tema;

/// Grupo de estilo de una fila: sus botones aparecen al pasar por encima.
pub const FILA: &str = "fila";

/// Lo que ocupa la barra de desplazamiento, que si no taparía los botones de la derecha.
const BARRA: Pixels = px(16.);

pub struct Filas {
    pub elegida: usize,
    desplazamiento: UniformListScrollHandle,
    pub foco: FocusHandle,
}

impl Filas {
    pub fn nuevas(cx: &mut App) -> Self {
        Self { elegida: 0, desplazamiento: UniformListScrollHandle::new(), foco: cx.focus_handle() }
    }

    /// La elegida tiene que existir aunque ahora haya menos.
    pub fn ajustar(&mut self, total: usize) {
        self.elegida = self.elegida.min(total.saturating_sub(1));
    }

    pub fn elegir(&mut self, n: usize) {
        self.elegida = n;
        self.desplazamiento.scroll_to_item(n, ScrollStrategy::Center);
    }

    /// Atiende las teclas que cambian de fila. `false` si no es una de ellas.
    pub fn mover(&mut self, tecla: &str, total: usize) -> bool {
        let Some(ultima) = total.checked_sub(1) else { return false };
        let nueva = match tecla {
            "up" => self.elegida.saturating_sub(1),
            "down" => (self.elegida + 1).min(ultima),
            "home" => 0,
            "end" => ultima,
            _ => return false,
        };
        self.elegir(nueva);
        true
    }

    /// Una fila vacía. `nivel` es lo dentro que está.
    pub fn fila(&self, n: usize, nivel: usize, window: &Window) -> Stateful<Div> {
        let elegida = n == self.elegida && self.foco.is_focused(window);
        h_flex()
            .id((FILA, n))
            .group(FILA)
            .h(px(26.))
            .w_full()
            .pl(px(8. + 14. * nivel as f32))
            .pr(BARRA)
            .gap_1p5()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .hover(|f| f.bg(tema::fondo()))
            .when(elegida, |f| f.bg(tema::fondo_encima()))
    }

    pub fn lista<V: Render>(
        &self,
        total: usize,
        cx: &mut Context<V>,
        fila: fn(&V, usize, &Window, &mut Context<V>) -> AnyElement,
    ) -> impl IntoElement + use<V> {
        div()
            .size_full()
            .child(
                uniform_list(
                    "filas",
                    total,
                    cx.processor(move |este: &mut V, rango: Range<usize>, window, cx| {
                        rango.map(|n| fila(este, n, window, cx)).collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .track_scroll(&self.desplazamiento),
            )
            .vertical_scrollbar(&self.desplazamiento)
    }
}

/// Texto secundario de una fila.
pub fn suave(texto: impl Into<SharedString>) -> Div {
    div().flex_none().text_xs().text_color(tema::texto_suave()).child(texto.into())
}
