use codia_infraestructura::{Configuracion, preferir_tarjeta_dedicada, usa_tarjeta_dedicada};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, IndexPath, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        scroll::ScrollableElement as _,
        select::{SearchableVec, Select, SelectEvent, SelectState},
        switch::Switch,
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{
    acciones::{COMANDOS, Comando, ocupada, tecla, tecla_visible},
    ajustes::{Ajustes, TAMAÑOS},
    tema,
    textos::{rellenar, t},
};

type Fuentes = SelectState<SearchableVec<SharedString>>;

/// Preferencias. Cada cambio se aplica al momento.
pub struct PantallaAjustes {
    fuentes: Entity<Fuentes>,
    /// Acción que espera su nueva combinación.
    grabando: Option<&'static str>,
    aviso: Option<String>,
    /// Lo guarda Windows, no Codia: también se puede cambiar en su Configuración.
    tarjeta_dedicada: bool,
    _teclas: Subscription,
    _fuentes: Subscription,
    _ajustes: Subscription,
}

/// Windows no dice qué fuentes son de ancho fijo sin cargarlas todas: se eligen por su nombre.
fn es_para_codigo(fuente: &str) -> bool {
    const INDICIOS: [&str; 8] =
        ["mono", "code", "consol", "courier", "terminal", "typewriter", "hack", "fixed"];
    let nombre = fuente.to_lowercase();
    INDICIOS.iter().any(|i| nombre.contains(i))
}

/// Una letra sola no puede ser atajo: impediría escribirla.
fn es_atajo(pulsada: &Keystroke) -> bool {
    let m = pulsada.modifiers;
    let funcion = pulsada.key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok());
    // En el teclado español, Ctrl+Alt es AltGr: con una letra escribiría un símbolo.
    funcion || (m.control || m.alt) && !(m.control && m.alt && pulsada.key_char.is_some())
}

impl PantallaAjustes {
    pub fn nueva(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let actual = cx.global::<Ajustes>().valores.fuente.clone();
        let mut nombres = cx.text_system().all_font_names();
        nombres.retain(|n| es_para_codigo(n) || *n == actual);
        nombres.sort();
        nombres.dedup();
        let elegida = nombres.iter().position(|n| *n == actual).map(IndexPath::new);
        let nombres: Vec<SharedString> = nombres.into_iter().map(Into::into).collect();
        let fuentes = cx.new(|cx| {
            SelectState::new(SearchableVec::new(nombres), elegida, window, cx).searchable(true)
        });
        let este = cx.weak_entity();
        Self {
            _fuentes: cx.subscribe(&fuentes, |_, _, evento, cx| {
                let SelectEvent::Confirm(fuente) = evento;
                if let Some(fuente) = fuente.clone() {
                    Ajustes::cambiar(cx, move |v| v.fuente = fuente.to_string());
                }
            }),
            _ajustes: cx.observe_global::<Ajustes>(|_, cx| cx.notify()),
            // Se escucha antes que nadie: la combinación puede ser ya un atajo.
            _teclas: cx.intercept_keystrokes(move |evento, _, cx| {
                let pulsada = evento.keystroke.clone();
                _ = este.update(cx, |este, cx| {
                    if este.grabando.is_some() {
                        este.al_grabar(&pulsada, cx);
                        cx.stop_propagation();
                    }
                });
            }),
            fuentes,
            grabando: None,
            aviso: None,
            tarjeta_dedicada: usa_tarjeta_dedicada(),
        }
    }

    fn al_grabar(&mut self, pulsada: &Keystroke, cx: &mut Context<Self>) {
        const SUELTAS: [&str; 6] = ["control", "alt", "shift", "platform", "function", ""];
        cx.notify();
        if SUELTAS.contains(&pulsada.key.as_str()) {
            return;
        }
        let Some(id) = self.grabando.take() else { return };
        self.aviso = None;
        if pulsada.key == "escape" {
            return;
        }
        if !es_atajo(pulsada) {
            self.aviso = Some(t().ajustes.sin_modificador.into());
            return;
        }
        let limpia =
            Keystroke { key_char: None, ..pulsada.clone() }.unparse(OperatingSystem::Windows);
        if let Some(otro) = ocupada(id, &limpia, &cx.global::<Ajustes>().valores.atajos) {
            self.aviso = Some(rellenar(t().ajustes.ocupado, &[("accion", (otro.texto)())]));
            return;
        }
        Ajustes::cambiar(cx, move |v| {
            v.atajos.insert(id.to_owned(), limpia.clone());
        });
    }

    fn restablecer(&mut self, comando: &'static Comando, cx: &mut Context<Self>) {
        let propios = &cx.global::<Ajustes>().valores.atajos;
        self.aviso = ocupada(comando.id, comando.tecla, propios)
            .map(|otro| rellenar(t().ajustes.ocupado, &[("accion", (otro.texto)())]));
        if self.aviso.is_none() {
            Ajustes::cambiar(cx, |v| _ = v.atajos.remove(comando.id));
        }
        cx.notify();
    }

    fn elegir_tarjeta(&mut self, dedicada: bool, cx: &mut Context<Self>) {
        match preferir_tarjeta_dedicada(dedicada) {
            Ok(()) => self.tarjeta_dedicada = dedicada,
            Err(error) => {
                log::warn!(target: "codia", "Tarjeta gráfica sin cambiar: {error}");
                self.aviso = Some(t().ajustes.tarjeta_fallo.into());
            }
        }
        cx.notify();
    }

    fn atajo(&self, comando: &'static Comando, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().ajustes;
        let propios = &cx.global::<Ajustes>().valores.atajos;
        let cambiado = tecla(comando, propios) != comando.tecla;
        let grabando = self.grabando == Some(comando.id);
        h_flex()
            .py_1()
            .gap_2()
            .child(div().flex_1().min_w_0().text_sm().child((comando.texto)()))
            .when(cambiado, |este| {
                este.child(
                    Button::new(SharedString::from(format!("restablecer-{}", comando.id)))
                        .ghost()
                        .xsmall()
                        .icon(IconName::RotateCcw)
                        .tooltip(textos.restablecer)
                        .on_click(cx.listener(move |este, _, _, cx| este.restablecer(comando, cx))),
                )
            })
            .child(
                Button::new(SharedString::from(format!("atajo-{}", comando.id)))
                    .outline()
                    .small()
                    .min_w(px(150.))
                    .accessibility_label((comando.texto)())
                    .map(|b| match tecla_visible(comando, cx) {
                        _ if grabando => b.label(textos.pulsa),
                        Some(tecla) => b.child(tecla.appearance(false)),
                        None => b.label(comando.tecla),
                    })
                    .on_click(cx.listener(move |este, _, _, cx| {
                        este.grabando = Some(comando.id);
                        este.aviso = None;
                        cx.notify();
                    })),
            )
    }
}

/// Fila con un ajuste que se activa o se desactiva.
fn interruptor(
    id: &'static str,
    texto: &'static str,
    detalle: &'static str,
    activo: bool,
    al_cambiar: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    h_flex()
        .gap_3()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().child(texto))
                .child(div().text_xs().text_color(tema::texto_suave()).child(detalle)),
        )
        .child(Switch::new(id).accessibility_label(texto).checked(activo).on_click(al_cambiar))
}

/// Para un interruptor que cambia una preferencia de Codia.
fn guardar(cambiar: fn(&mut Configuracion, bool)) -> impl Fn(&bool, &mut Window, &mut App) {
    move |activa, _, cx| {
        let activa = *activa;
        Ajustes::cambiar(cx, move |v| cambiar(v, activa));
    }
}

impl Render for PantallaAjustes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().ajustes;
        let ajustes = cx.global::<Ajustes>();
        let (tamaño, pedida) = (ajustes.valores.tamaño_fuente, ajustes.valores.transparencia);
        let negada_por_windows = pedida && !ajustes.transparente;
        let cambiar_tamaño = |id: &'static str, icono, texto, paso: f32| {
            Button::new(id)
                .outline()
                .small()
                .icon(gpui_kit::component::Icon::new(icono))
                .tooltip(texto)
                .disabled(!TAMAÑOS.contains(&(tamaño + paso)))
                .on_click(move |_, _, cx| Ajustes::cambiar(cx, move |v| v.tamaño_fuente += paso))
        };
        let fila =
            |texto: &'static str| h_flex().gap_3().child(div().flex_1().text_sm().child(texto));
        v_flex()
            .gap_4()
            .child(
                fila(textos.fuente).child(
                    Select::new(&self.fuentes)
                        .small()
                        .w(px(260.))
                        .search_placeholder(textos.buscar_fuente),
                ),
            )
            .child(
                fila(textos.tamano)
                    .child(cambiar_tamaño("menor", IconName::Minus, textos.menor, -1.))
                    .child(div().w(px(28.)).text_center().text_sm().child(tamaño.to_string()))
                    .child(cambiar_tamaño("mayor", IconName::Plus, textos.mayor, 1.)),
            )
            .child(interruptor(
                "transparencia",
                textos.transparencia,
                if negada_por_windows {
                    textos.transparencia_windows
                } else {
                    textos.transparencia_detalle
                },
                pedida,
                guardar(|v, activa| v.transparencia = activa),
            ))
            .child(interruptor(
                "tarjeta-dedicada",
                textos.tarjeta,
                textos.tarjeta_detalle,
                self.tarjeta_dedicada,
                cx.listener(|este, dedicada: &bool, _, cx| este.elegir_tarjeta(*dedicada, cx)),
            ))
            .child(interruptor(
                "formato-al-guardar",
                textos.formato,
                textos.formato_detalle,
                ajustes.valores.formato_al_guardar,
                guardar(|v, activa| v.formato_al_guardar = activa),
            ))
            .child(
                v_flex().gap_1().child(div().text_sm().font_semibold().child(textos.atajos)).child(
                    match self.aviso.clone() {
                        Some(aviso) => div().text_xs().text_color(tema::aviso()).child(aviso),
                        None => div()
                            .text_xs()
                            .text_color(tema::texto_suave())
                            .child(textos.atajos_detalle),
                    },
                ),
            )
            .child(tema::panel().h(px(300.)).child(div().size_full().overflow_y_scrollbar().child(
                v_flex().px_4().py_2().children(COMANDOS.iter().map(|c| self.atajo(c, cx))),
            )))
    }
}

#[cfg(test)]
mod pruebas {
    use gpui_kit::Keystroke;

    use super::{es_atajo, es_para_codigo};

    #[test]
    fn solo_acepta_combinaciones_que_no_escriben() {
        let vale = |tecla| es_atajo(&Keystroke::parse(tecla).unwrap());
        assert!(vale("ctrl-g") && vale("f5") && vale("shift-f3") && vale("alt-up"));
        assert!(!vale("a") && !vale("shift-a") && !vale("enter"));
        let arroba =
            Keystroke { key_char: Some("@".into()), ..Keystroke::parse("ctrl-alt-q").unwrap() };
        assert!(!es_atajo(&arroba), "AltGr+Q escribe @");
    }

    #[test]
    fn reconoce_las_fuentes_para_codigo() {
        for fuente in ["Cascadia Code", "Consolas", "JetBrains Mono", "Courier New"] {
            assert!(es_para_codigo(fuente), "{fuente}");
        }
        assert!(!es_para_codigo("Arial") && !es_para_codigo("Segoe UI"));
    }
}
