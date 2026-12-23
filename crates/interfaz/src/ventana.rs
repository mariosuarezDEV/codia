use std::path::PathBuf;

use codia_aplicacion::{EstadoUv, FalloDisco};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{
    acciones::{
        AbrirAjustes, AbrirCarpeta, COMANDOS, Contexto, Menu, NuevoProyecto, VENTANA, Volver,
    },
    ajustes::Ajustes,
    entorno::Entorno,
    logo,
    pantallas::{Asistente, EventoPantalla, Inicio, PantallaAjustes, VistaProyecto},
    servicios::{DOCUMENTACION_UV, Servicios},
    tema,
    textos::{rellenar, t},
};

enum Pantalla {
    Inicio(Entity<Inicio>),
    Asistente(Entity<Asistente>),
    Proyecto(Entity<VistaProyecto>),
}

/// Ventana principal: barra de título, avisos y la pantalla actual.
pub struct Ventana {
    servicios: Servicios,
    entorno: Entity<Entorno>,
    pantalla: Pantalla,
    aviso: Option<String>,
    foco: FocusHandle,
    _pantalla: Subscription,
    _activacion: Subscription,
    _ajustes: Subscription,
}

impl Ventana {
    pub fn nueva(
        servicios: Servicios,
        carpeta: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let entorno = cx.new(|cx| Entorno::nuevo(servicios.clone(), cx));
        let inicio = cx.new(|cx| Inicio::nuevo(servicios.clone(), entorno.clone(), cx));
        let mut ventana = Self {
            _pantalla: cx.subscribe_in(&inicio, window, Self::al_recibir),
            // Al volver de instalar uv se detecta solo.
            _activacion: cx.observe_window_activation(window, |este, window, cx| {
                Ajustes::revisar_ventana(window, cx);
                let falta = matches!(
                    este.entorno.read(cx).uv,
                    Some(EstadoUv::Ausente | EstadoUv::NoFunciona { .. })
                );
                if falta && window.is_window_active() {
                    este.entorno.update(cx, |entorno, cx| entorno.comprobar(cx));
                }
            }),
            _ajustes: cx.observe_global_in::<Ajustes>(window, |_, window, cx| {
                window.set_background_appearance(tema::fondo_ventana(
                    cx.global::<Ajustes>().transparente,
                ));
                cx.notify();
            }),
            pantalla: Pantalla::Inicio(inicio),
            aviso: None,
            foco: cx.focus_handle(),
            servicios,
            entorno,
        };
        ventana.foco.focus(window, cx);
        // Cerrar a media creación cancela, limpia y entonces cierra. Con un proyecto abierto se
        // pregunta por los cambios y se guarda la sesión.
        let este = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            este.update(cx, |este, cx| match &este.pantalla {
                Pantalla::Asistente(asistente) => {
                    asistente.update(cx, |asistente, cx| asistente.puede_cerrar(cx))
                }
                Pantalla::Proyecto(_) => {
                    este.al_dejar_proyecto(window, cx, |_, window, _| window.remove_window());
                    false
                }
                Pantalla::Inicio(_) => true,
            })
            .unwrap_or(true)
        });
        if let Some(carpeta) = carpeta {
            // La ruta puede ser relativa a la carpeta desde la que se abrió Codia.
            ventana.abrir(std::path::absolute(&carpeta).unwrap_or(carpeta), false, window, cx);
        }
        ventana
    }

    fn al_recibir<P: 'static>(
        &mut self,
        _: &Entity<P>,
        evento: &EventoPantalla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoPantalla::Abrir(ruta) => self.abrir(ruta.clone(), false, window, cx),
            EventoPantalla::Creado(ruta) => self.abrir(ruta.clone(), true, window, cx),
            EventoPantalla::Inicio => {
                self.al_dejar_proyecto(window, cx, |este, window, cx| {
                    este.mostrar_inicio(window, cx);
                });
            }
            EventoPantalla::Aviso(texto) => self.avisar(texto.clone(), cx),
        }
    }

    fn avisar(&mut self, texto: String, cx: &mut Context<Self>) {
        self.aviso = Some(texto);
        cx.notify();
    }

    fn cambiar<P: EventEmitter<EventoPantalla> + 'static>(
        &mut self,
        vista: Entity<P>,
        pantalla: fn(Entity<P>) -> Pantalla,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self._pantalla = cx.subscribe_in(&vista, window, Self::al_recibir);
        self.pantalla = pantalla(vista);
        self.aviso = None;
        cx.notify();
    }

    /// Cierra el proyecto abierto, si lo hay, y continúa. No continúa si el usuario cancela.
    fn al_dejar_proyecto(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        continuar: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let cerrado = match &self.pantalla {
            Pantalla::Proyecto(vista) => vista.update(cx, |vista, cx| vista.cerrar(window, cx)),
            _ => Task::ready(true),
        };
        cx.spawn_in(window, async move |este, cx| {
            if cerrado.await {
                _ = este.update_in(cx, continuar);
            }
        })
        .detach();
    }

    fn mostrar_inicio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inicio = cx.new(|cx| Inicio::nuevo(self.servicios.clone(), self.entorno.clone(), cx));
        self.cambiar(inicio, Pantalla::Inicio, window, cx);
        self.foco.focus(window, cx);
    }

    fn mostrar_asistente(
        &mut self,
        _: &NuevoProyecto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.pantalla, Pantalla::Asistente(_)) {
            return;
        }
        if self.entorno.read(cx).ruta_uv().is_none() {
            return;
        }
        self.al_dejar_proyecto(window, cx, |este, window, cx| {
            let (servicios, entorno) = (este.servicios.clone(), este.entorno.clone());
            let asistente = cx.new(|cx| Asistente::nuevo(servicios, entorno, window, cx));
            este.cambiar(asistente, Pantalla::Asistente, window, cx);
        });
    }

    fn abrir(
        &mut self,
        ruta: PathBuf,
        de_confianza: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (recientes, confianza) =
            (self.servicios.recientes.clone(), self.servicios.confianza.clone());
        cx.spawn_in(window, async move |este, cx| {
            let registro = {
                let ruta = ruta.clone();
                smol::unblock(move || -> Option<Result<(), FalloDisco>> {
                    ruta.is_dir().then(|| {
                        if de_confianza {
                            confianza.cambiar(&ruta, true)?;
                        }
                        recientes.registrar(ruta)
                    })
                })
                .await
            };
            _ = este.update_in(cx, |este, window, cx| {
                let Some(registro) = registro else {
                    let ruta = ruta.to_string_lossy();
                    return este
                        .avisar(rellenar(t().general.no_es_carpeta, &[("ruta", &ruta)]), cx);
                };
                este.al_dejar_proyecto(window, cx, move |este, window, cx| {
                    let servicios = este.servicios.clone();
                    let vista = cx.new(|cx| VistaProyecto::nueva(servicios, ruta, window, cx));
                    este.cambiar(vista, Pantalla::Proyecto, window, cx);
                    if let Err(fallo) = registro {
                        este.avisar(no_se_guardo(&fallo), cx);
                    }
                });
            });
        })
        .detach();
    }

    fn abrir_carpeta(&mut self, _: &AbrirCarpeta, window: &mut Window, cx: &mut Context<Self>) {
        // Cambiar de pantalla a media creación la dejaría sin nadie que la atienda.
        if let Pantalla::Asistente(asistente) = &self.pantalla
            && asistente.read(cx).creando()
        {
            return;
        }
        let elegida = elegir_ruta(true, cx);
        cx.spawn_in(window, async move |este, cx| {
            if let Some(ruta) = elegida.await {
                _ = este.update_in(cx, |este, window, cx| este.abrir(ruta, false, window, cx));
            }
        })
        .detach();
    }

    fn volver(&mut self, _: &Volver, window: &mut Window, cx: &mut Context<Self>) {
        if let Pantalla::Asistente(asistente) = &self.pantalla
            && !asistente.read(cx).creando()
        {
            self.mostrar_inicio(window, cx);
        } else {
            cx.propagate();
        }
    }

    fn abrir_ajustes(&mut self, _: &AbrirAjustes, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let ajustes = cx.new(|cx| PantallaAjustes::nueva(window, cx));
        window.open_dialog(cx, move |dialogo, _, _| {
            dialogo
                .title(t().ajustes.titulo)
                .bg(tema::menu())
                .w(px(600.))
                .margin_top(px(60.))
                .child(ajustes.clone())
                .footer(
                    h_flex().w_full().justify_end().child(
                        Button::new("listo")
                            .primary()
                            .label(t().ajustes.listo)
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }

    fn en_django(&self, cx: &App) -> bool {
        matches!(&self.pantalla, Pantalla::Proyecto(vista) if vista.read(cx).es_django(cx))
    }

    /// Menú con las acciones que valen en la pantalla actual.
    fn menu(&self, id: &'static str, texto: &'static str, menu: Menu) -> impl IntoElement + use<> {
        let ventana = self.foco.clone();
        let proyecto = match &self.pantalla {
            Pantalla::Proyecto(vista) => Some(vista.clone()),
            _ => None,
        };
        Button::new(id).ghost().small().label(texto).dropdown_menu(move |popup, _, cx| {
            // Con el menú abierto el foco está en él: hay que decirle a dónde van las acciones.
            let foco = proyecto.as_ref().map(|p| p.read(cx).foco_de_trabajo(cx));
            let popup = popup.action_context(foco.unwrap_or_else(|| ventana.clone()));
            COMANDOS
                .iter()
                .filter(|c| {
                    c.menu == menu
                        // Las de la terminal están en su propio menú.
                        && c.contexto != Contexto::Terminal
                        && (proyecto.is_some() || c.contexto == Contexto::Siempre)
                })
                .fold(popup, |popup, c| popup.menu((c.texto)(), (c.accion)()))
        })
    }

    fn menu_ayuda(&self) -> impl IntoElement + use<> {
        let entorno = self.entorno.clone();
        let rutas = self.servicios.rutas.clone();
        Button::new("ayuda").ghost().small().label(t().general.ayuda).dropdown_menu(
            move |menu, _, _| {
                let (entorno, registros, plantillas) =
                    (entorno.clone(), rutas.registros.clone(), rutas.plantillas());
                menu.item(
                    PopupMenuItem::new(t().general.documentacion_uv)
                        .on_click(|_, _, cx| cx.open_url(DOCUMENTACION_UV)),
                )
                .item(PopupMenuItem::new(t().general.elegir_uv).on_click(move |_, _, cx| {
                    let (elegida, entorno) = (elegir_ruta(false, cx), entorno.clone());
                    cx.spawn(async move |cx| {
                        if let Some(ruta) = elegida.await {
                            entorno.update(cx, |entorno, cx| entorno.elegir(ruta, cx));
                        }
                    })
                    .detach();
                }))
                .separator()
                .item(
                    PopupMenuItem::new(t().general.abrir_registros)
                        .on_click(move |_, _, cx| mostrar_carpeta(registros.clone(), cx)),
                )
                .item(
                    PopupMenuItem::new(t().general.abrir_plantillas)
                        .on_click(move |_, _, cx| mostrar_carpeta(plantillas.clone(), cx)),
                )
                .separator()
                .when_some(licencias(), |menu, ruta| {
                    menu.item(
                        PopupMenuItem::new(t().general.licencias)
                            .on_click(move |_, _, cx| cx.open_with_system(&ruta)),
                    )
                })
                .label(rellenar(t().general.version, &[("version", env!("CARGO_PKG_VERSION"))]))
            },
        )
    }
}

impl Render for Ventana {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pantalla = match &self.pantalla {
            Pantalla::Inicio(vista) => vista.clone().into_any_element(),
            Pantalla::Asistente(vista) => vista.clone().into_any_element(),
            Pantalla::Proyecto(vista) => vista.clone().into_any_element(),
        };
        let control = match &self.pantalla {
            Pantalla::Proyecto(vista) => {
                Some(vista.update(cx, |vista, cx| vista.control_de_ejecucion(cx)))
            }
            _ => None,
        };
        v_flex()
            .size_full()
            .key_context(VENTANA)
            .track_focus(&self.foco)
            .on_action(cx.listener(Self::mostrar_asistente))
            .on_action(cx.listener(Self::abrir_carpeta))
            .on_action(cx.listener(Self::volver))
            .on_action(cx.listener(Self::abrir_ajustes))
            .child(
                TitleBar::new()
                    .border_0()
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                h_flex().gap_2().child(logo::pequeno()).child(
                                    div().text_sm().font_semibold().child(t().general.codia),
                                ),
                            )
                            .child(
                                h_flex()
                                    // Son botones, no zona para arrastrar la ventana.
                                    .occlude()
                                    .child(self.menu("archivo", t().menus.archivo, Menu::Archivo))
                                    .when(matches!(self.pantalla, Pantalla::Proyecto(_)), |este| {
                                        este.child(self.menu(
                                            "editar",
                                            t().menus.editar,
                                            Menu::Editar,
                                        ))
                                        .child(self.menu("ver", t().menus.ver, Menu::Ver))
                                        .child(self.menu("codigo", t().menus.codigo, Menu::Codigo))
                                        .child(self.menu(
                                            "menu-ejecutar",
                                            t().menus.ejecutar,
                                            Menu::Ejecutar,
                                        ))
                                        .child(self.menu(
                                            "menu-depurar",
                                            t().menus.depurar,
                                            Menu::Depurar,
                                        ))
                                        .child(self.menu(
                                            "menu-pruebas",
                                            t().menus.pruebas,
                                            Menu::Pruebas,
                                        ))
                                        .child(self.menu(
                                            "menu-git",
                                            t().menus.git,
                                            Menu::Git,
                                        ))
                                    })
                                    .when(self.en_django(cx), |este| {
                                        este.child(self.menu(
                                            "menu-django",
                                            t().menus.django,
                                            Menu::Django,
                                        ))
                                    })
                                    .when(matches!(self.pantalla, Pantalla::Proyecto(_)), |este| {
                                        este.child(self.menu(
                                            "menu-claude",
                                            t().menus.claude,
                                            Menu::Claude,
                                        ))
                                    })
                                    .child(self.menu_ayuda()),
                            ),
                    )
                    .children(control),
            )
            .when_some(self.aviso.clone(), |este, aviso| {
                este.child(
                    tema::panel()
                        .mx_6()
                        .mt_2()
                        .p_3()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(Icon::new(IconName::TriangleAlert).text_color(tema::aviso()))
                        .child(div().flex_1().min_w_0().text_sm().child(aviso))
                        .child(
                            Button::new("cerrar-aviso")
                                .ghost()
                                .small()
                                .icon(IconName::X)
                                .tooltip(t().general.cerrar_aviso)
                                .on_click(cx.listener(|este, _, _, cx| {
                                    este.aviso = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().child(pantalla))
    }
}

pub fn no_se_guardo(fallo: &FalloDisco) -> String {
    rellenar(t().general.no_se_guardo, &[("detalle", &fallo.to_string())])
}

/// Abre el diálogo de Windows para elegir una carpeta o un archivo.
pub fn elegir_ruta(carpeta: bool, cx: &App) -> impl Future<Output = Option<PathBuf>> + use<> {
    let respuesta = cx.prompt_for_paths(PathPromptOptions {
        files: !carpeta,
        directories: carpeta,
        multiple: false,
        prompt: carpeta.then(|| t().general.elegir_carpeta.into()),
    });
    async move { respuesta.await.ok()?.ok()??.into_iter().next() }
}

/// Las instala el instalador junto al programa.
fn licencias() -> Option<PathBuf> {
    let ruta = std::env::current_exe().ok()?.with_file_name("licencias.txt");
    ruta.is_file().then_some(ruta)
}

fn mostrar_carpeta(ruta: PathBuf, cx: &mut App) {
    cx.spawn(async move |cx| {
        let ruta = smol::unblock(move || {
            // La carpeta de plantillas no existe hasta que alguien la necesita.
            if let Err(error) = std::fs::create_dir_all(&ruta) {
                log::warn!(target: "codia", "{}: {error}", ruta.display());
            }
            ruta
        })
        .await;
        cx.update(|cx| cx.open_with_system(&ruta));
    })
    .detach();
}
