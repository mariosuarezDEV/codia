//! Preguntas al usuario que se pueden esperar con `await`.

use gpui_kit::{
    component::{
        Sizable as _, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{tema, textos::t};

/// Muestra una pregunta y devuelve el índice de la opción elegida. `None` si se cancela.
/// Intro elige la primera opción y Esc cancela.
pub fn preguntar(
    titulo: String,
    detalle: String,
    opciones: Vec<(&'static str, ButtonVariant)>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Option<usize>> + use<> {
    let (enviar, recibir) = smol::channel::bounded(1);
    window.open_dialog(cx, move |dialogo, _, _| {
        let elegir = |respuesta: Option<usize>| {
            let enviar = enviar.clone();
            move |window: &mut Window, cx: &mut App| {
                // Solo cuenta la primera respuesta.
                _ = enviar.try_send(respuesta);
                window.close_dialog(cx);
            }
        };
        let (primera, cerrar) = (enviar.clone(), enviar.clone());
        dialogo
            .title(titulo.clone())
            .bg(tema::menu())
            .w(px(480.))
            .close_button(false)
            .overlay_closable(false)
            .on_ok(move |_, _, _| {
                _ = primera.try_send(Some(0));
                true
            })
            .on_close(move |_, _, _| _ = cerrar.try_send(None))
            .child(div().text_sm().text_color(tema::texto_suave()).child(detalle.clone()))
            .footer(
                // El diálogo da el foco al primer botón: el principal va primero, aunque se
                // dibuja a la derecha.
                h_flex()
                    .w_full()
                    .gap_2()
                    .flex_row_reverse()
                    .children(opciones.iter().enumerate().map(|(i, (texto, variante))| {
                        let elegir = elegir(Some(i));
                        Button::new(("opcion", i))
                            .with_variant(*variante)
                            .label(*texto)
                            .on_click(move |_, window, cx| elegir(window, cx))
                    }))
                    .child({
                        let cancelar = elegir(None);
                        Button::new("cancelar")
                            .ghost()
                            .label(t().archivo.cancelar)
                            .on_click(move |_, window, cx| cancelar(window, cx))
                    }),
            )
    });
    async move { recibir.recv().await.ok().flatten() }
}

/// Con más opciones se puede escribir para encontrar la que se busca.
const SIN_BUSCAR: usize = 8;

/// Lista de un diálogo. Cada opción lleva una nota a su derecha.
struct Lista {
    opciones: Vec<(String, &'static str)>,
    consulta: Entity<InputState>,
    enviar: smol::channel::Sender<Option<usize>>,
    _suscripcion: Subscription,
}

impl Lista {
    fn halladas(&self, cx: &App) -> Vec<usize> {
        let consulta = self.consulta.read(cx).value().trim().to_lowercase();
        let opciones = self.opciones.iter().enumerate();
        opciones
            .filter(|(_, (o, _))| o.to_lowercase().contains(&consulta))
            .map(|(i, _)| i)
            .collect()
    }

    fn aceptar(&self, i: usize, window: &mut Window, cx: &mut App) {
        _ = self.enviar.try_send(Some(i));
        window.close_dialog(cx);
    }
}

impl Render for Lista {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opciones = self.halladas(cx).into_iter().map(|i| {
            let (texto, nota) = &self.opciones[i];
            Button::new(("elegir", i))
                .ghost()
                .w_full()
                .accessibility_label(texto.clone())
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .justify_between()
                        .child(div().min_w_0().truncate().child(texto.clone()))
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(tema::texto_suave())
                                .child(*nota),
                        ),
                )
                .on_click(cx.listener(move |este, _, window, cx| este.aceptar(i, window, cx)))
        });
        v_flex()
            .gap_2()
            .when(self.opciones.len() > SIN_BUSCAR, |este| {
                este.child(Input::new(&self.consulta).small())
            })
            .child(
                v_flex()
                    .id("opciones")
                    .p_1()
                    .max_h(px(340.))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(opciones.collect::<Vec<_>>()),
            )
    }
}

/// Muestra una lista y devuelve el índice elegido. Cada opción lleva una nota a su derecha.
pub fn elegir(
    titulo: String,
    detalle: String,
    opciones: Vec<(String, &'static str)>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Option<usize>> + use<> {
    let (enviar, recibir) = smol::channel::bounded(1);
    let con_consulta = opciones.len() > SIN_BUSCAR;
    let consulta = cx.new(|cx| InputState::new(window, cx).placeholder(t().general.buscar));
    let lista = cx.new(|cx| Lista {
        _suscripcion: cx.subscribe_in(
            &consulta,
            window,
            |lista: &mut Lista, _, evento, window, cx| match evento {
                InputEvent::PressEnter { .. } => {
                    if let Some(primera) = lista.halladas(cx).first() {
                        lista.aceptar(*primera, window, cx);
                    }
                }
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        ),
        consulta: consulta.clone(),
        opciones,
        enviar: enviar.clone(),
    });
    window.open_dialog(cx, move |dialogo, _, _| {
        let cerrar = enviar.clone();
        dialogo
            .title(titulo.clone())
            .bg(tema::menu())
            .w(px(440.))
            .on_ok(|_, _, _| false)
            .on_close(move |_, _, _| _ = cerrar.try_send(None))
            .child(div().text_sm().text_color(tema::texto_suave()).child(detalle.clone()))
            .child(lista.clone())
    });
    if con_consulta {
        // El diálogo se queda con el foco al abrirse; el campo lo toma después.
        window.defer(cx, move |window, cx| consulta.focus_handle(cx).focus(window, cx));
    }
    async move { recibir.recv().await.ok().flatten() }
}

type Validar = fn(&str) -> Option<&'static str>;

/// Campo de un diálogo con la explicación de lo que está mal.
struct Campo {
    entrada: Entity<InputState>,
    validar: Validar,
    enviar: smol::channel::Sender<Option<String>>,
    _suscripcion: Subscription,
}

impl Campo {
    fn error(&self, cx: &App) -> Option<&'static str> {
        (self.validar)(self.entrada.read(cx).value().trim())
    }

    fn aceptar(&self, window: &mut Window, cx: &mut App) {
        if self.error(cx).is_none() {
            let texto = self.entrada.read(cx).value().trim().to_owned();
            _ = self.enviar.try_send(Some(texto));
            window.close_dialog(cx);
        }
    }
}

impl Render for Campo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Un campo vacío todavía no es un error: falta escribir.
        let vacio = self.entrada.read(cx).value().trim().is_empty();
        let error = self.error(cx).filter(|_| !vacio).unwrap_or_default();
        v_flex()
            .gap_1()
            .child(Input::new(&self.entrada))
            .child(div().h(px(32.)).text_xs().text_color(tema::aviso()).child(error))
    }
}

/// Pide un texto. `None` si se cancela. No deja aceptar mientras `validar` dé una explicación.
pub fn pedir_texto(
    titulo: String,
    inicial: String,
    validar: Validar,
    aceptar: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Option<String>> + use<> {
    let (enviar, recibir) = smol::channel::bounded(1);
    let entrada = cx.new(|cx| {
        let largo = inicial.len();
        let mut entrada = InputState::new(window, cx).default_value(inicial);
        entrada.set_selected_range(0..largo, cx);
        entrada
    });
    let campo = cx.new(|cx| Campo {
        _suscripcion: cx.subscribe_in(
            &entrada,
            window,
            |campo: &mut Campo, _, evento, window, cx| match evento {
                InputEvent::PressEnter { .. } => campo.aceptar(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        ),
        entrada: entrada.clone(),
        validar,
        enviar: enviar.clone(),
    });
    window.open_dialog(cx, move |dialogo, _, _| {
        let cerrar = enviar.clone();
        let campo_boton = campo.clone();
        dialogo
            .title(titulo.clone())
            .bg(tema::menu())
            .w(px(480.))
            .close_button(false)
            .overlay_closable(false)
            // Intro lo atiende el campo, que sabe si el texto vale.
            .on_ok(|_, _, _| false)
            .on_close(move |_, _, _| _ = cerrar.try_send(None))
            .child(campo.clone())
            .footer(
                h_flex()
                    .w_full()
                    .gap_2()
                    .flex_row_reverse()
                    .child(Button::new("aceptar").primary().label(aceptar).on_click(
                        move |_, window, cx| {
                            campo_boton.update(cx, |campo, cx| campo.aceptar(window, cx));
                        },
                    ))
                    .child(
                        Button::new("cancelar")
                            .ghost()
                            .label(t().archivo.cancelar)
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
    // El diálogo se queda con el foco al abrirse; el campo lo toma después.
    window.defer(cx, move |window, cx| entrada.focus_handle(cx).focus(window, cx));
    async move { recibir.recv().await.ok().flatten() }
}
