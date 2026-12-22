use std::ops::Range;

use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Escape,
    },
    prelude::*,
    *,
};

use super::{
    archivo::{Archivo, EventoArchivo},
    consulta::{CampoConsulta, EventoConsulta},
};
use crate::{
    acciones::{BuscarAnterior, BuscarSiguiente},
    tema,
    textos::{rellenar, t},
};

/// Búsqueda y reemplazo en el archivo activo.
pub struct BarraBusqueda {
    campo: Entity<CampoConsulta>,
    archivo: Option<(Entity<Archivo>, Subscription)>,
    pub visible: bool,
    coincidencias: Vec<Range<usize>>,
    /// Ir a la primera coincidencia cuando termine la búsqueda.
    saltar: bool,
    _busqueda: Task<()>,
    _campo: Subscription,
}

impl BarraBusqueda {
    pub fn nueva(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let campo = cx.new(|cx| CampoConsulta::nuevo(window, cx));
        Self {
            _campo: cx.subscribe_in(&campo, window, |este, _, evento, window, cx| match evento {
                EventoConsulta::Cambio => este.buscar(true, window, cx),
                EventoConsulta::Ir { atras } => este.ir(*atras, window, cx),
                EventoConsulta::Reemplazar => este.reemplazar(window, cx),
            }),
            campo,
            archivo: None,
            visible: false,
            coincidencias: vec![],
            saltar: false,
            _busqueda: Task::ready(()),
        }
    }

    pub fn usar(
        &mut self,
        archivo: Option<Entity<Archivo>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.archivo.as_ref().map(|(a, _)| a) == archivo.as_ref() {
            return;
        }
        if let Some((anterior, _)) = self.archivo.take() {
            anterior.update(cx, |a, cx| a.señalar(&[], cx));
        }
        self.archivo = archivo.map(|archivo| {
            let suscripcion = cx.subscribe_in(&archivo, window, |este, _, evento, window, cx| {
                if matches!(evento, EventoArchivo::Editado) {
                    este.buscar(false, window, cx);
                }
            });
            (archivo, suscripcion)
        });
        self.coincidencias.clear();
        self.buscar(false, window, cx);
    }

    pub fn abrir(&mut self, reemplazo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((archivo, _)) = &self.archivo else { return };
        self.visible = true;
        let elegido = archivo.read(cx).seleccionado(cx);
        self.campo.update(cx, |campo, cx| {
            campo.ver_reemplazo = reemplazo;
            campo.enfocar(elegido, window, cx);
        });
        self.buscar(true, window, cx);
        cx.notify();
    }

    pub fn cerrar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        if let Some((archivo, _)) = &self.archivo {
            archivo.update(cx, |a, cx| a.señalar(&[], cx));
            archivo.read(cx).editor.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn buscar(&mut self, saltar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.saltar |= saltar;
        let Some((archivo, _)) = &self.archivo else { return };
        let archivo = archivo.clone();
        let patron = self.campo.read(cx).patron().ok().flatten();
        let Some(patron) = patron.filter(|_| self.visible) else {
            self.coincidencias.clear();
            self._busqueda = Task::ready(());
            self.saltar = false;
            archivo.update(cx, |a, cx| a.señalar(&[], cx));
            return cx.notify();
        };
        let texto = archivo.read(cx).texto(cx);
        self._busqueda = cx.spawn_in(window, async move |este, cx| {
            let (coincidencias, texto) = cx
                .background_spawn(async move { (patron.buscar(&texto).collect::<Vec<_>>(), texto) })
                .await;
            _ = este.update_in(cx, |este, window, cx| {
                // Una edición posterior ya habrá lanzado otra búsqueda.
                if archivo.read(cx).texto(cx) != texto {
                    return;
                }
                archivo.update(cx, |a, cx| a.señalar(&coincidencias, cx));
                este.coincidencias = coincidencias;
                if std::mem::take(&mut este.saltar) {
                    let desde = archivo.read(cx).editor.read(cx).selected_range().start;
                    let i = este.coincidencias.iter().position(|r| r.start >= desde).unwrap_or(0);
                    este.mostrar(i, window, cx);
                }
                cx.notify();
            });
        });
    }

    fn mostrar(&self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((archivo, _)) = &self.archivo
            && let Some(rango) = self.coincidencias.get(i).cloned()
        {
            archivo.update(cx, |a, cx| a.mostrar(rango, window, cx));
            cx.notify();
        }
    }

    fn actual(&self, cx: &App) -> Option<usize> {
        let elegido = self.archivo.as_ref()?.0.read(cx).editor.read(cx).selected_range();
        self.coincidencias
            .binary_search_by_key(&elegido.start, |r| r.start)
            .ok()
            .filter(|i| self.coincidencias[*i] == elegido)
    }

    /// Va a la coincidencia siguiente o anterior; al llegar al final vuelve al principio.
    pub fn ir(&mut self, atras: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible {
            return self.abrir(false, window, cx);
        }
        let Some((archivo, _)) = &self.archivo else { return };
        let elegido = archivo.read(cx).editor.read(cx).selected_range();
        let ultima = self.coincidencias.len().saturating_sub(1);
        let i = if atras {
            self.coincidencias.iter().rposition(|r| r.start < elegido.start).unwrap_or(ultima)
        } else {
            let hay = self.actual(cx).is_some();
            self.coincidencias
                .iter()
                .position(|r| r.start > elegido.start || (r.start == elegido.start && !hay))
                .unwrap_or(0)
        };
        self.mostrar(i, window, cx);
    }

    fn reemplazar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.actual(cx) else { return self.ir(false, window, cx) };
        let (Some((archivo, _)), Ok(Some(patron))) = (&self.archivo, self.campo.read(cx).patron())
        else {
            return;
        };
        let (rango, nuevo) = (self.coincidencias[i].clone(), self.campo.read(cx).nuevo_texto(cx));
        archivo.update(cx, |a, cx| a.reemplazar(&patron, rango, &nuevo, window, cx));
        self.buscar(true, window, cx);
    }

    fn reemplazar_todo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((archivo, _)), Ok(Some(patron))) = (&self.archivo, self.campo.read(cx).patron())
        else {
            return;
        };
        let nuevo = self.campo.read(cx).nuevo_texto(cx);
        archivo.update(cx, |a, cx| a.reemplazar_todo(&patron, &nuevo, window, cx));
    }
}

impl Render for BarraBusqueda {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().busqueda;
        let (total, con_reemplazo) = (self.coincidencias.len(), self.campo.read(cx).ver_reemplazo);
        let cuenta = if total == 0 {
            textos.nada.to_owned()
        } else {
            let actual = self.actual(cx).map_or("–".to_owned(), |i| (i + 1).to_string());
            rellenar(textos.cuenta, &[("actual", &actual), ("total", &total.to_string())])
        };
        let boton = |id: &'static str, icono: IconName, texto: &'static str| {
            Button::new(id).ghost().xsmall().icon(icono).tooltip(texto)
        };
        h_flex()
            .id("barra-busqueda")
            .w_full()
            .p_2()
            .gap_2()
            .items_start()
            .border_b_1()
            .border_color(tema::borde())
            .capture_action(cx.listener(|este, _: &Escape, window, cx| {
                este.cerrar(window, cx);
                cx.stop_propagation();
            }))
            .child(div().flex_1().min_w_0().child(self.campo.clone()))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .h(px(28.))
                    .child(div().text_xs().text_color(tema::texto_suave()).child(cuenta))
                    .child(
                        boton("anterior", IconName::ChevronUp, textos.anterior)
                            .tooltip_with_action(textos.anterior, &BuscarAnterior, None)
                            .disabled(total == 0)
                            .on_click(cx.listener(|e, _, window, cx| e.ir(true, window, cx))),
                    )
                    .child(
                        boton("siguiente", IconName::ChevronDown, textos.siguiente)
                            .tooltip_with_action(textos.siguiente, &BuscarSiguiente, None)
                            .disabled(total == 0)
                            .on_click(cx.listener(|e, _, window, cx| e.ir(false, window, cx))),
                    )
                    .when(con_reemplazo, |este| {
                        este.child(
                            boton("reemplazar-uno", IconName::Replace, textos.uno)
                                .disabled(total == 0)
                                .on_click(cx.listener(|e, _, w, cx| e.reemplazar(w, cx))),
                        )
                        .child(
                            boton("reemplazar-todo", IconName::ReplaceAll, textos.todos)
                                .disabled(total == 0)
                                .on_click(cx.listener(|e, _, w, cx| e.reemplazar_todo(w, cx))),
                        )
                    })
                    .child(
                        boton("cerrar-busqueda", IconName::X, textos.cerrar)
                            .on_click(cx.listener(|e, _, window, cx| e.cerrar(window, cx))),
                    ),
            )
    }
}
