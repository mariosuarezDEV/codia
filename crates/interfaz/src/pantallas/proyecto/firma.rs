//! Parámetros de la función que se está llamando, encima del cursor.

use gpui_kit::{component::v_flex, prelude::*, *};

use super::{Archivo, VistaProyecto};
use crate::{ajustes::Ajustes, tema};

const ANCHO: f32 = 560.;
/// De una documentación larga basta el principio; entera está en «Ver documentación».
const LINEAS: usize = 3;

impl VistaProyecto {
    pub(super) fn firma(
        &self,
        archivo: &Entity<Archivo>,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let visible = self.python.read(cx).firma(archivo.entity_id())?;
        let sitio =
            archivo.read(cx).editor.read(cx).range_to_bounds(&(visible.byte..visible.byte))?;
        let firma = &visible.firma;
        let marca = HighlightStyle {
            color: Some(tema::acento()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let texto = StyledText::new(firma.texto.clone())
            .with_highlights(firma.parametro.clone().map(|rango| (rango, marca)));
        let documentacion = firma.documentacion.as_ref().map(|d| {
            let lineas = d.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("```"));
            lineas.take(LINEAS).collect::<Vec<_>>().join("\n")
        });
        let fuente = cx.global::<Ajustes>().valores.fuente.clone();
        let cuadro = v_flex()
            .id("firma")
            .occlude()
            .max_w(px(ANCHO))
            .px_3()
            .py_1p5()
            .gap_1()
            .bg(tema::menu())
            .border_1()
            .border_color(tema::borde())
            .rounded_lg()
            .shadow_lg()
            .child(div().text_sm().font_family(fuente).child(texto))
            .children(
                documentacion
                    .filter(|d| !d.is_empty())
                    .map(|d| div().text_xs().text_color(tema::texto_suave()).child(d)),
            );
        Some(deferred(
            anchored()
                .anchor(Anchor::BottomLeft)
                .position(sitio.origin - point(px(0.), px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(cuadro),
        ))
    }
}
