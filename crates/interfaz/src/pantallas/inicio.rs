use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use codia_aplicacion::{EstadoUv, FalloDisco, ProyectoReciente, ProyectosRecientes};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        scroll::ScrollableElement as _,
        spinner::Spinner,
        v_flex,
    },
    prelude::*,
    *,
};

use super::EventoPantalla;
use crate::{
    acciones::{AbrirCarpeta, NuevoProyecto},
    entorno::Entorno,
    logo, mensajes,
    servicios::{DOCUMENTACION_UV, Servicios},
    tema,
    textos::{rellenar, t},
    ventana::{elegir_ruta, no_se_guardo},
};

pub struct Inicio {
    servicios: Servicios,
    entorno: Entity<Entorno>,
    /// `None` hasta que se leen.
    recientes: Option<Vec<ProyectoReciente>>,
    _entorno: Subscription,
}

impl EventEmitter<EventoPantalla> for Inicio {}

impl Inicio {
    pub fn nuevo(servicios: Servicios, entorno: Entity<Entorno>, cx: &mut Context<Self>) -> Self {
        let _entorno = cx.observe(&entorno, |_, _, cx| cx.notify());
        let inicio = Self { servicios, entorno, recientes: None, _entorno };
        inicio.cambiar(|_| Ok(()), cx);
        inicio
    }

    /// Aplica un cambio a los recientes y vuelve a leerlos, sin bloquear la interfaz.
    fn cambiar(
        &self,
        cambio: impl FnOnce(&ProyectosRecientes) -> Result<(), FalloDisco> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let recientes = self.servicios.recientes.clone();
        cx.spawn(async move |este, cx| {
            let (resultado, lista) =
                smol::unblock(move || (cambio(&recientes), recientes.listar())).await;
            _ = este.update(cx, |este, cx| {
                este.recientes = Some(lista);
                if let Err(fallo) = resultado {
                    cx.emit(EventoPantalla::Aviso(no_se_guardo(&fallo)));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn localizar(&mut self, anterior: PathBuf, cx: &mut Context<Self>) {
        let elegida = elegir_ruta(true, cx);
        cx.spawn(async move |este, cx| {
            if let Some(nueva) = elegida.await {
                _ = este.update(cx, |este, cx| {
                    este.cambiar(move |r| r.reubicar(&anterior, nueva), cx);
                });
            }
        })
        .detach();
    }

    fn estado_uv(&self, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().uv;
        let (titulo, detalle) = match &self.entorno.read(cx).uv {
            None => {
                return h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(tema::texto_suave())
                    .child(Spinner::new().small())
                    .child(textos.buscando)
                    .into_any_element();
            }
            Some(EstadoUv::Disponible { version, .. }) => {
                return h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(tema::texto_suave())
                    .child(Icon::new(IconName::Check).small().text_color(tema::exito()))
                    .child(rellenar(textos.disponible, &[("version", version)]))
                    .into_any_element();
            }
            Some(EstadoUv::Ausente) => (textos.ausente, textos.ausente_detalle.to_owned()),
            Some(EstadoUv::NoFunciona { ruta, .. }) => (
                textos.no_funciona,
                rellenar(textos.no_funciona_detalle, &[("ruta", &ruta.to_string_lossy())]),
            ),
        };
        tema::panel()
            .p_4()
            .flex()
            .gap_3()
            .child(Icon::new(IconName::TriangleAlert).mt_1().text_color(tema::aviso()))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(div().font_semibold().child(titulo))
                    .child(div().text_sm().text_color(tema::texto_suave()).child(detalle))
                    .child(
                        h_flex()
                            .gap_2()
                            .pt_1()
                            .child(
                                Button::new("documentacion")
                                    .outline()
                                    .small()
                                    .icon(IconName::ExternalLink)
                                    .label(textos.ver_documentacion)
                                    .on_click(|_, _, cx| cx.open_url(DOCUMENTACION_UV)),
                            )
                            .child(
                                Button::new("comprobar")
                                    .outline()
                                    .small()
                                    .icon(IconName::RefreshCw)
                                    .label(textos.volver_a_comprobar)
                                    .on_click(cx.listener(|este, _, _, cx| {
                                        este.entorno.update(cx, |e, cx| e.comprobar(cx));
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn lista(&self, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().inicio;
        let mensaje = match &self.recientes {
            Some(lista) if !lista.is_empty() => {
                let ahora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                return v_flex()
                    .p_2()
                    .gap_1()
                    .children(lista.iter().enumerate().map(|(i, p)| self.fila(i, p, ahora, cx)))
                    .into_any_element();
            }
            Some(_) => textos.sin_recientes,
            None => textos.cargando,
        };
        div()
            .p_8()
            .text_center()
            .text_sm()
            .text_color(tema::texto_suave())
            .child(mensaje)
            .into_any_element()
    }

    fn fila(
        &self,
        indice: usize,
        proyecto: &ProyectoReciente,
        ahora: u64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let textos = &t().inicio;
        let ruta = proyecto.reciente.ruta.clone();
        let nombre = proyecto.reciente.nombre();
        let (existe, fijado) = (proyecto.existe, proyecto.reciente.fijado);
        let estado = if existe {
            mensajes::hace(ahora, proyecto.reciente.abierto_en)
        } else {
            textos.no_encontrado.into()
        };
        let con_ruta = |accion: fn(&mut Self, &Path, &mut Context<Self>)| {
            let ruta = ruta.clone();
            cx.listener(move |este: &mut Self, _: &ClickEvent, _, cx| accion(este, &ruta, cx))
        };
        let icono = |id: &'static str, icono: IconName, texto: &'static str| {
            Button::new((id, indice)).ghost().small().icon(icono).tooltip(texto)
        };
        h_flex()
            .gap_1()
            .pr_2()
            .rounded_lg()
            .hover(|fila| fila.bg(tema::fondo_encima()))
            .child(
                Button::new(("abrir", indice))
                    .ghost()
                    .flex_1()
                    .min_w_0()
                    .h(px(54.))
                    .justify_start()
                    .disabled(!existe)
                    .accessibility_label(rellenar(textos.abrir_proyecto, &[("nombre", &nombre)]))
                    .on_click(con_ruta(|_, ruta, cx| {
                        cx.emit(EventoPantalla::Abrir(ruta.to_owned()));
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_3()
                            .child(Icon::new(IconName::Folder).text_color(if existe {
                                tema::acento()
                            } else {
                                tema::texto_suave()
                            }))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_start()
                                    .child(div().font_medium().truncate().child(nombre))
                                    .child(
                                        div()
                                            .w_full()
                                            .text_xs()
                                            .text_color(tema::texto_suave())
                                            .truncate()
                                            .child(ruta.to_string_lossy().into_owned()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(if existe {
                                        tema::texto_suave()
                                    } else {
                                        tema::aviso()
                                    })
                                    .child(estado),
                            ),
                    ),
            )
            .when(!existe, |fila| {
                fila.child(
                    icono("localizar", IconName::FolderSearch, textos.localizar)
                        .on_click(con_ruta(|este, ruta, cx| este.localizar(ruta.to_owned(), cx))),
                )
            })
            .child(
                icono(
                    "fijar",
                    if fijado { IconName::PinOff } else { IconName::Pin },
                    if fijado { textos.desfijar } else { textos.fijar },
                )
                .on_click(con_ruta(|este, ruta, cx| {
                    let ruta = ruta.to_owned();
                    este.cambiar(move |r| r.alternar_fijado(&ruta), cx);
                })),
            )
            .child(icono("quitar", IconName::X, textos.quitar).on_click(con_ruta(
                |este, ruta, cx| {
                    let ruta = ruta.to_owned();
                    este.cambiar(move |r| r.quitar(&ruta), cx);
                },
            )))
    }
}

impl Render for Inicio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().inicio;
        let puede_crear = self.entorno.read(cx).ruta_uv().is_some();
        v_flex().size_full().items_center().px_8().pt_8().pb_6().child(
            v_flex()
                .size_full()
                .max_w(px(820.))
                .gap_6()
                .child(
                    h_flex()
                        .justify_between()
                        .items_end()
                        .child(
                            h_flex().gap_4().child(logo::grande()).child(
                                v_flex()
                                    .gap_1()
                                    .child(div().text_3xl().font_bold().child(t().general.codia))
                                    .child(
                                        div().text_color(tema::texto_suave()).child(textos.lema),
                                    ),
                            ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    Button::new("abrir-carpeta")
                                        .outline()
                                        .icon(IconName::FolderOpen)
                                        .label(textos.abrir)
                                        .tooltip_with_action(textos.abrir, &AbrirCarpeta, None)
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(AbrirCarpeta), cx);
                                        }),
                                )
                                .child(
                                    Button::new("nuevo")
                                        .primary()
                                        .icon(IconName::Plus)
                                        .label(textos.nuevo)
                                        .disabled(!puede_crear)
                                        .tooltip_with_action(textos.nuevo, &NuevoProyecto, None)
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(NuevoProyecto), cx);
                                        }),
                                ),
                        ),
                )
                .child(self.estado_uv(cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .gap_2()
                        .child(div().text_sm().font_semibold().child(textos.recientes))
                        .child(tema::panel().min_h_0().overflow_hidden().child(
                            div().max_h_full().overflow_y_scrollbar().child(self.lista(cx)),
                        )),
                ),
        )
    }
}
