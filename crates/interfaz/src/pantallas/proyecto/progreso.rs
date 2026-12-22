//! Lo que un panel cuenta de una operación larga: cómo va, si falló y qué dijo el programa.

use std::time::Duration;

use codia_aplicacion::Cancelacion;
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        progress::Progress,
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{tema, textos::t};

/// Líneas del programa que se conservan para explicar un error.
const LINEAS: usize = 200;
/// Lo que termina antes no llega a verse: solo parpadearía.
const DISCRECION: Duration = Duration::from_millis(300);

/// Por qué no se pudo hacer algo, con lo que dijo el programa.
pub struct Fallo {
    pub texto: String,
    pub salida: String,
}

struct Operacion {
    titulo: String,
    linea: String,
    cancelacion: Cancelacion,
    a_la_vista: bool,
}

#[derive(Default)]
pub struct Progreso {
    operacion: Option<Operacion>,
    pub fallo: Option<Fallo>,
    ver_salida: bool,
    /// Resultado de la última operación, cuando hay algo que contar.
    pub nota: Option<String>,
}

impl Progreso {
    pub fn ocupado(&self) -> bool {
        self.operacion.is_some()
    }

    pub fn terminar(&mut self, fallo: Option<Fallo>) {
        self.operacion = None;
        self.fallo = fallo;
    }

    /// Empieza una operación. Lo que se envíe por el canal se muestra como su último paso.
    /// `suyo` indica dónde guarda el panel su progreso.
    pub fn empezar<V: 'static>(
        &mut self,
        titulo: String,
        suyo: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> (Cancelacion, smol::channel::Sender<String>) {
        let cancelacion = Cancelacion::default();
        *self = Self {
            operacion: Some(Operacion {
                titulo,
                linea: String::new(),
                cancelacion: cancelacion.clone(),
                a_la_vista: false,
            }),
            ..Self::default()
        };
        let (enviar, lineas) = smol::channel::unbounded::<String>();
        cx.spawn(async move |este, cx| {
            let cambiar = |cx: &mut AsyncApp, cambio: &mut dyn FnMut(&mut Operacion)| {
                _ = este.update(cx, |este, cx| {
                    if let Some(operacion) = &mut suyo(este).operacion {
                        cambio(operacion);
                        cx.notify();
                    }
                });
            };
            let espera = cx.background_executor().timer(DISCRECION);
            // El canal se cierra al terminar: entonces no hay nada que enseñar.
            let cerrado = smol::future::or(
                async {
                    espera.await;
                    false
                },
                async {
                    while !lineas.is_closed() {
                        cx.background_executor().timer(DISCRECION / 10).await;
                    }
                    true
                },
            );
            if cerrado.await {
                return;
            }
            cambiar(cx, &mut |operacion| operacion.a_la_vista = true);
            while let Ok(mut linea) = lineas.recv().await {
                // Llegan muchas seguidas: solo se muestra la última.
                while let Ok(siguiente) = lineas.try_recv() {
                    linea = siguiente;
                }
                cambiar(cx, &mut |operacion| operacion.linea.clone_from(&linea));
            }
        })
        .detach();
        cx.notify();
        (cancelacion, enviar)
    }

    pub fn dibujar<V: Render>(
        &self,
        suyo: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> Option<impl IntoElement + use<V>> {
        let operacion = self.operacion.as_ref().filter(|o| o.a_la_vista);
        if operacion.is_none() && self.fallo.is_none() && self.nota.is_none() {
            return None;
        }
        Some(
            v_flex()
                .gap_3()
                .children(operacion.map(|o| Self::en_curso(o, suyo, cx)))
                .children(self.fallo.as_ref().map(|f| self.explicacion(f, suyo, cx)))
                .children(
                    self.nota
                        .clone()
                        .map(|nota| div().text_sm().text_color(tema::texto_suave()).child(nota)),
                ),
        )
    }

    fn en_curso<V: Render>(
        operacion: &Operacion,
        suyo: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let cancelando = operacion.cancelacion.cancelada();
        v_flex()
            .id("operacion")
            .gap_2()
            .p_2()
            .rounded_lg()
            .bg(tema::fondo())
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().text_sm().child(operacion.titulo.clone()))
                    .child(
                        Button::new("cancelar-operacion")
                            .ghost()
                            .xsmall()
                            .label(if cancelando {
                                t().creacion.cancelando
                            } else {
                                t().creacion.cancelar
                            })
                            .disabled(cancelando)
                            .on_click(cx.listener(move |este, _, _, cx| {
                                if let Some(operacion) = &suyo(este).operacion {
                                    operacion.cancelacion.cancelar();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(Progress::new("progreso").loading(true))
            .child(
                div()
                    .h(px(16.))
                    .text_xs()
                    .truncate()
                    .text_color(tema::texto_suave())
                    .child(operacion.linea.clone()),
            )
    }

    fn explicacion<V: Render>(
        &self,
        fallo: &Fallo,
        suyo: fn(&mut V) -> &mut Self,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let textos = &t().fallo;
        v_flex()
            .gap_2()
            .p_2()
            .rounded_lg()
            .bg(tema::fondo())
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(Icon::new(IconName::TriangleAlert).small().text_color(tema::aviso()))
                    .child(div().flex_1().min_w_0().text_sm().child(fallo.texto.clone())),
            )
            .when(!fallo.salida.is_empty(), |este| {
                let copia = fallo.salida.clone();
                este.child(
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new("ver-salida")
                                .ghost()
                                .xsmall()
                                .label(if self.ver_salida {
                                    textos.ocultar_salida
                                } else {
                                    textos.ver_salida
                                })
                                .aria_expanded(self.ver_salida)
                                .on_click(cx.listener(move |este, _, _, cx| {
                                    let suyo = suyo(este);
                                    suyo.ver_salida = !suyo.ver_salida;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("copiar-salida")
                                .ghost()
                                .xsmall()
                                .label(textos.copiar)
                                .on_click(move |_, _, cx| {
                                    let texto = ClipboardItem::new_string(copia.clone());
                                    cx.write_to_clipboard(texto);
                                }),
                        ),
                )
            })
            .when(self.ver_salida, |este| {
                let lineas: Vec<_> = fallo.salida.lines().collect();
                let ultimas = lineas[lineas.len().saturating_sub(LINEAS)..].join("\n");
                este.child(
                    div()
                        .id("salida")
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .text_xs()
                        .text_color(tema::texto_suave())
                        .child(ultimas),
                )
            })
    }
}
