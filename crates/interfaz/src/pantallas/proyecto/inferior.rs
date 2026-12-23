//! Panel de abajo: problemas del código, referencias de un símbolo y terminales.

use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    prelude::*,
    *,
};

use super::{
    Destino, VistaProyecto,
    lista::{EventoLista, Lista},
    terminal::EstadoTerminal,
    terminales::{Clase, PestañaTerminal},
};
use crate::{
    acciones::AlternarTerminal,
    tema,
    textos::{rellenar, t},
};

pub const ALTO: f32 = 240.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seccion {
    Problemas,
    Referencias,
    Terminal(usize),
}

impl VistaProyecto {
    pub(super) fn lista_de(&self, seccion: Seccion) -> Option<&Entity<Lista>> {
        match seccion {
            Seccion::Problemas => Some(&self.problemas),
            Seccion::Referencias => Some(&self.referencias),
            Seccion::Terminal(_) => None,
        }
    }

    pub(super) fn al_usar_lista(
        &mut self,
        _: &Entity<Lista>,
        evento: &EventoLista,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoLista::Abrir { ruta, rango } => {
                self.abrir(ruta.clone(), Destino::Bytes(rango.clone()), window, cx);
            }
            EventoLista::Salir => self.enfocar(window, cx),
        }
    }

    /// Muestra una sección y le da el teclado.
    pub(super) fn mostrar_seccion(
        &mut self,
        seccion: Seccion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seccion = Some(seccion);
        self.actualizar_problemas(cx);
        if let Seccion::Terminal(id) = seccion {
            self.ultima_terminal = id;
            if let Some(pestaña) = self.terminal(id) {
                pestaña.vista.focus_handle(cx).focus(window, cx);
            }
        } else if let Some(lista) = self.lista_de(seccion).cloned() {
            lista.update(cx, |lista, cx| lista.enfocar(window, cx));
        }
        cx.notify();
    }

    pub(super) fn alternar_problemas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.seccion == Some(Seccion::Problemas) {
            self.cerrar_seccion(window, cx);
        } else {
            self.mostrar_seccion(Seccion::Problemas, window, cx);
        }
    }

    pub(super) fn cerrar_seccion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seccion = None;
        self.enfocar(window, cx);
        cx.notify();
    }

    /// Solo se preparan los problemas si el panel está abierto.
    pub(super) fn actualizar_problemas(&mut self, cx: &mut Context<Self>) {
        if self.seccion.is_some() {
            let grupos = self.python.read(cx).problemas();
            self.problemas.update(cx, |lista, cx| lista.poner(grupos, cx));
        }
    }

    fn pestaña_terminal(
        &self,
        pestaña: &PestañaTerminal,
        elegida: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let textos = &t().terminal;
        let id = pestaña.id;
        let (icono, color, estado) = match pestaña.vista.read(cx).estado() {
            _ if pestaña.clase.es_interprete() => {
                (IconName::SquareTerminal, tema::texto_suave(), String::new())
            }
            EstadoTerminal::EnMarcha if pestaña.clase == Clase::Claude => {
                (IconName::Sparkles, tema::texto_suave(), String::new())
            }
            EstadoTerminal::EnMarcha => {
                let icono = if pestaña.clase.se_depura() { IconName::Bug } else { IconName::Play };
                (icono, tema::exito(), textos.en_marcha.into())
            }
            EstadoTerminal::Deteniendo => {
                (IconName::Square, tema::aviso(), textos.deteniendo.into())
            }
            EstadoTerminal::Terminada(0) => {
                (IconName::Check, tema::texto_suave(), textos.termino_bien.into())
            }
            EstadoTerminal::Terminada(codigo) => {
                let texto = rellenar(textos.termino_mal, &[("codigo", &codigo.to_string())]);
                (IconName::X, tema::peligro(), texto)
            }
        };
        // Dos intérpretes iguales se distinguen por su número.
        let titulo = &pestaña.titulo;
        let iguales: Vec<_> = self
            .terminales
            .iter()
            .filter(|p| {
                p.clase.es_interprete() == pestaña.clase.es_interprete() && p.titulo == *titulo
            })
            .map(|p| p.id)
            .collect();
        let nombre = match iguales.iter().position(|otra| *otra == id) {
            Some(n) if iguales.len() > 1 => format!("{titulo} {}", n + 1),
            _ => titulo.clone(),
        };
        let cerrar = rellenar(textos.cerrar, &[("nombre", &nombre)]);
        h_flex()
            .flex_none()
            .child(
                Button::new(("terminal", id))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(icono).text_color(color))
                    .label(nombre)
                    .when(!estado.is_empty(), |b| b.tooltip(estado))
                    .selected(elegida)
                    .on_click(cx.listener(move |este, _, window, cx| {
                        este.mostrar_seccion(Seccion::Terminal(id), window, cx);
                    })),
            )
            .when(elegida, |este| {
                este.child(
                    Button::new(("cerrar-terminal", id))
                        .ghost()
                        .xsmall()
                        .icon(IconName::X)
                        .tooltip(cerrar)
                        .on_click(cx.listener(move |este, _, window, cx| {
                            este.cerrar_terminal(id, window, cx);
                        })),
                )
            })
    }

    /// Botones de la terminal elegida y los que abren otras.
    fn botones_de_terminal(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().terminal;
        let este = cx.entity();
        let ejecucion = self.terminal_visible().filter(|p| p.clase.es_ejecucion());
        h_flex()
            .flex_none()
            .when_some(ejecucion.map(|p| p.id), |este, id| {
                este.child(
                    Button::new("repetir")
                        .ghost()
                        .xsmall()
                        .icon(IconName::RotateCw)
                        .tooltip(textos.repetir)
                        .on_click(cx.listener(move |este, _, window, cx| {
                            este.repetir(id, window, cx);
                        })),
                )
            })
            .child(
                Button::new("nueva-terminal")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .label(textos.nueva)
                    .tooltip_with_action(textos.nueva_ayuda, &AlternarTerminal, None)
                    .on_click(cx.listener(|este, _, window, cx| {
                        este.nueva_terminal(None, window, cx);
                    })),
            )
            .child(
                Button::new("otros-interpretes")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .tooltip(textos.elegir_interprete)
                    .dropdown_menu(move |menu, _, cx| {
                        let interpretes = este.read(cx).servicios.terminales.interpretes();
                        interpretes.into_iter().fold(menu, |menu, interprete| {
                            let (este, nombre) = (este.clone(), interprete.nombre);
                            let abrir = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                este.update(cx, |este, cx| {
                                    este.nueva_terminal(Some(interprete.clone()), window, cx);
                                });
                            };
                            menu.item(PopupMenuItem::new(nombre).on_click(abrir))
                        })
                    }),
            )
    }

    pub(super) fn panel_inferior(
        &self,
        seccion: Seccion,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let textos = &t().codigo;
        let pestaña = |id: &'static str, texto: &str, suya: Seccion| {
            let n = self.lista_de(suya).map_or(0, |lista| lista.read(cx).total());
            Button::new(id)
                .ghost()
                .xsmall()
                .label(rellenar(texto, &[("n", &n.to_string())]))
                .selected(seccion == suya)
                .on_click(cx.listener(move |este, _, window, cx| {
                    este.mostrar_seccion(suya, window, cx);
                }))
        };
        let problemas = pestaña("ver-problemas", textos.problemas, Seccion::Problemas);
        let referencias = pestaña("ver-referencias", textos.referencias, Seccion::Referencias);
        let contenido = match (self.lista_de(seccion), self.terminal_visible()) {
            (Some(lista), _) => {
                let vacio = lista.read(cx).total() == 0;
                let nada = match seccion {
                    Seccion::Referencias => textos.sin_referencias,
                    _ => textos.sin_problemas,
                };
                div()
                    .size_full()
                    .relative()
                    .child(lista.clone())
                    .when(vacio, |este| {
                        este.child(
                            div()
                                .absolute()
                                .top_2()
                                .left_4()
                                .text_sm()
                                .text_color(tema::texto_suave())
                                .child(nada),
                        )
                    })
                    .into_any_element()
            }
            (_, Some(pestaña)) => pestaña.vista.clone().into_any_element(),
            _ => div().into_any_element(),
        };
        let terminales: Vec<_> = self
            .terminales
            .iter()
            .map(|p| self.pestaña_terminal(p, seccion == Seccion::Terminal(p.id), cx))
            .collect();
        v_flex()
            .id("panel-inferior")
            .size_full()
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .child(problemas)
                    .child(referencias)
                    .child(
                        h_flex()
                            .id("terminales")
                            .flex_1()
                            .min_w_0()
                            .overflow_x_scroll()
                            .gap_1()
                            .children(terminales),
                    )
                    .child(self.botones_de_terminal(cx))
                    .child(
                        Button::new("cerrar-inferior")
                            .ghost()
                            .xsmall()
                            .icon(IconName::PanelBottomClose)
                            .tooltip(textos.cerrar_panel)
                            .on_click(cx.listener(|este, _, window, cx| {
                                este.cerrar_seccion(window, cx);
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(contenido))
    }
}
