use codia_dominio::{Consulta, Patron, PatronInvalido};
use gpui_kit::{
    assets::IconName,
    component::{
        Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{acciones::PasarAReemplazo, tema, textos::t};

/// Qué buscar y por qué cambiarlo. Lo comparten la búsqueda del archivo y la del proyecto.
pub struct CampoConsulta {
    pub buscar: Entity<InputState>,
    reemplazo: Entity<InputState>,
    consulta: Consulta,
    pub ver_reemplazo: bool,
    _suscripciones: [Subscription; 2],
}

pub enum EventoConsulta {
    Cambio,
    /// Intro en el campo de búsqueda; con Mayús va hacia atrás.
    Ir {
        atras: bool,
    },
    /// Intro en el campo de reemplazo.
    Reemplazar,
}

impl EventEmitter<EventoConsulta> for CampoConsulta {}

impl CampoConsulta {
    pub fn nuevo(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut campo =
            |texto: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(texto));
        let (buscar, reemplazo) = (campo(t().busqueda.buscar), campo(t().busqueda.reemplazar));
        Self {
            _suscripciones: [
                cx.subscribe(&buscar, |este, entrada, evento, cx| match evento {
                    InputEvent::Change => {
                        este.consulta.texto = entrada.read(cx).value().to_string();
                        cx.emit(EventoConsulta::Cambio);
                        cx.notify();
                    }
                    InputEvent::PressEnter { shift, .. } => {
                        cx.emit(EventoConsulta::Ir { atras: *shift });
                    }
                    _ => {}
                }),
                cx.subscribe(&reemplazo, |_, _, evento, cx| {
                    if matches!(evento, InputEvent::PressEnter { .. }) {
                        cx.emit(EventoConsulta::Reemplazar);
                    }
                }),
            ],
            buscar,
            reemplazo,
            consulta: Consulta::default(),
            ver_reemplazo: false,
        }
    }

    pub fn patron(&self) -> Result<Option<Patron>, PatronInvalido> {
        self.consulta.compilar()
    }

    pub fn nuevo_texto(&self, cx: &App) -> String {
        self.reemplazo.read(cx).value().to_string()
    }

    /// Pone el foco en la búsqueda, con lo seleccionado en el editor si cabe en una línea.
    pub fn enfocar(&mut self, texto: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.buscar.update(cx, |entrada, cx| {
            if let Some(texto) = texto {
                entrada.set_value(texto, window, cx);
            }
            let fin = entrada.value().len();
            entrada.set_selected_range(0..fin, cx);
        });
        self.buscar.focus_handle(cx).focus(window, cx);
        let texto = self.buscar.read(cx).value().to_string();
        if self.consulta.texto != texto {
            self.consulta.texto = texto;
            cx.emit(EventoConsulta::Cambio);
        }
        cx.notify();
    }

    fn opcion(
        &self,
        id: &'static str,
        icono: IconName,
        texto: &'static str,
        campo: fn(&mut Consulta) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let puesta = *campo(&mut self.consulta.clone());
        Button::new(id).ghost().xsmall().icon(icono).tooltip(texto).selected(puesta).on_click(
            cx.listener(move |este, _, _, cx| {
                let opcion = campo(&mut este.consulta);
                *opcion = !*opcion;
                cx.emit(EventoConsulta::Cambio);
                cx.notify();
            }),
        )
    }
}

impl Render for CampoConsulta {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().busqueda;
        let error = self.patron().is_err();
        let opciones = h_flex()
            .gap_0p5()
            .child(self.opcion(
                "mayusculas",
                IconName::CaseSensitive,
                textos.mayusculas,
                |c| &mut c.mayusculas,
                cx,
            ))
            .child(self.opcion(
                "palabra",
                IconName::WholeWord,
                textos.palabra,
                |c| &mut c.palabra,
                cx,
            ))
            .child(self.opcion("regex", IconName::Regex, textos.regex, |c| &mut c.regex, cx));
        v_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .key_context("Consulta")
                    // Del texto se pasa al reemplazo; las opciones quedan después.
                    .on_action(cx.listener(|este, _: &PasarAReemplazo, window, cx| {
                        if este.ver_reemplazo {
                            este.reemplazo.focus_handle(cx).focus(window, cx);
                        } else {
                            cx.propagate();
                        }
                    }))
                    .child(
                        Input::new(&self.buscar)
                            .small()
                            .aria_label(textos.buscar)
                            .when(error, |e| e.border_color(tema::peligro()))
                            .suffix(opciones),
                    ),
            )
            .when(self.ver_reemplazo, |este| {
                este.child(Input::new(&self.reemplazo).small().aria_label(textos.reemplazar))
            })
            .when(error, |este| {
                este.child(
                    div().text_xs().text_color(tema::peligro()).child(textos.regex_no_valida),
                )
            })
    }
}
