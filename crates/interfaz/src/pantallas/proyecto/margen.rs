//! Lo que el depurador señala junto al código: puntos de interrupción y la línea actual.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    assets::IconName,
    component::input::{GutterColumn, InputHitArea, LineDecoration, LineDecorationProvider},
    *,
};

use super::{
    Archivo, VistaProyecto,
    panel_depuracion::{PanelDepuracion, aspecto_de_punto},
};
use crate::{
    dialogos::pedir_texto,
    tema,
    textos::{rellenar, t},
};

struct Margen {
    archivo: WeakEntity<Archivo>,
    depuracion: WeakEntity<PanelDepuracion>,
}

impl LineDecorationProvider for Margen {
    fn line_decorations(&self, filas: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let Some((archivo, depuracion)) = self.archivo.upgrade().zip(self.depuracion.upgrade())
        else {
            return vec![];
        };
        let (ruta, depuracion) = (archivo.read(cx).ruta(), depuracion.read(cx));
        let fila = |linea: u32| linea.saturating_sub(1) as usize;
        let actual = depuracion.linea_actual(ruta).map(fila);
        let puntos = depuracion.puntos_de(ruta).filter(|(p, _)| Some(fila(p.linea)) != actual).map(
            |(punto, vale)| {
                let (icono, color) = aspecto_de_punto(punto, vale);
                LineDecoration::new(fila(punto.linea)).with_gutter_icon(icono.path(), color)
            },
        );
        let actual = actual.map(|fila| {
            LineDecoration::new(fila)
                .with_background(tema::aviso().opacity(0.16))
                .with_gutter_icon(IconName::ArrowBigRight.path(), tema::aviso())
        });
        puntos.chain(actual).filter(|_| !filas.is_empty()).collect()
    }

    fn has_gutter_icons(&self) -> bool {
        true
    }
}

impl VistaProyecto {
    /// Prepara el margen de un archivo recién abierto.
    pub(super) fn poner_margen(&self, archivo: &Entity<Archivo>, cx: &mut Context<Self>) {
        if !archivo.read(cx).documento.lenguaje().es_python() {
            return;
        }
        let margen =
            Margen { archivo: archivo.downgrade(), depuracion: self.depuracion.downgrade() };
        let editor = archivo.read(cx).editor.clone();
        editor.update(cx, |e, cx| {
            // Vive tanto como el editor.
            _ = e.create_line_decorations_collection(Rc::new(margen), cx);
        });
    }

    /// Un clic en el margen pone o quita un punto; con el botón derecho, su condición.
    pub(super) fn al_pulsar_margen(
        &mut self,
        archivo: &Entity<Archivo>,
        evento: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let datos = archivo.read(cx);
        if !datos.documento.lenguaje().es_python() {
            return;
        }
        let Some(sitio) = datos.editor.read(cx).hit_test(evento.position) else { return };
        let InputHitArea::Gutter { column, .. } = sitio.area else { return };
        let (Some(fila), false) = (sitio.row, column == Some(GutterColumn::FoldIcons)) else {
            return;
        };
        let (ruta, linea) = (datos.ruta().to_owned(), fila as u32 + 1);
        match evento.button {
            MouseButton::Left => {
                self.depuracion.update(cx, |d, cx| d.alternar(&ruta, linea, cx));
            }
            MouseButton::Right => self.pedir_condicion(ruta, linea, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Archivo de Python abierto y línea del cursor, que empieza en 1.
    pub(super) fn linea_de_python(&self, cx: &App) -> Option<(std::path::PathBuf, u32)> {
        let archivo = self.activo()?.read(cx);
        let linea = archivo.editor.read(cx).cursor_position().line + 1;
        let es_python = archivo.documento.lenguaje().es_python();
        es_python.then(|| (archivo.ruta().to_owned(), linea))
    }

    pub(super) fn pedir_condicion(
        &self,
        ruta: std::path::PathBuf,
        linea: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().depuracion;
        let actual = self.depuracion.read(cx).condicion(&ruta, linea).unwrap_or_default();
        let titulo = rellenar(textos.condicion, &[("linea", &linea.to_string())]);
        // Vacía también vale: se para siempre.
        let texto = pedir_texto(titulo, actual, |_| None, t().ajustes.listo, window, cx);
        cx.spawn(async move |este, cx| {
            if let Some(texto) = texto.await {
                _ = este.update(cx, |este, cx| {
                    este.depuracion.update(cx, |d, cx| d.condicionar(&ruta, linea, &texto, cx));
                });
            }
        })
        .detach();
    }
}
