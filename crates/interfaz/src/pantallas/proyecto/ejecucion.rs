//! Ejecutar el archivo abierto o una configuración guardada.

use codia_dominio::{Configuracion, Ejecucion, Objetivo};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        notification::Notification,
    },
    prelude::*,
    *,
};

use super::{VistaProyecto, configuraciones::EditorConfiguraciones, terminales::Clase};
use crate::{
    acciones::{AlternarClaude, Depurar, Detener, EditarConfiguraciones, Ejecutar},
    mensajes, tema,
    textos::t,
};

impl VistaProyecto {
    /// Hace algo que ejecuta código del proyecto. Si no es de confianza, primero pregunta.
    pub(super) fn con_confianza(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        hacer: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.de_confianza {
            return hacer(self, window, cx);
        }
        let confia = self.preguntar_confianza(window, cx);
        cx.spawn_in(window, async move |este, cx| {
            if confia.await {
                _ = este.update_in(cx, hacer);
            }
        })
        .detach();
    }

    /// Guarda lo que haya cambiado. `false` si algo no se pudo guardar.
    pub(super) fn guardar_sucios(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let sucios: Vec<_> = self.archivos().filter(|a| a.read(cx).sucio).cloned().collect();
        let guardados: Vec<_> = sucios.iter().map(|a| self.guardar(a, window, cx)).collect();
        cx.spawn(async move |_, _| {
            let mut todos = true;
            for guardado in guardados {
                todos &= guardado.await;
            }
            todos
        })
    }

    /// Pone en marcha la configuración elegida o, si no hay, el archivo abierto.
    pub(super) fn usar_configuracion(
        &mut self,
        como: fn(Ejecucion) -> Clase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(configuracion) = self.configuraciones.actual() else {
            return self.usar_archivo(como, window, cx);
        };
        match configuracion.preparar() {
            Ok(ejecucion) => {
                let nombre = configuracion.nombre.trim().to_owned();
                self.poner_en_marcha(nombre, como(ejecucion), window, cx);
            }
            Err(motivo) => {
                let aviso = Notification::warning(mensajes::configuracion(&motivo));
                window.push_notification(aviso, cx);
                self.editar_configuraciones(window, cx);
            }
        }
    }

    pub(super) fn usar_archivo(
        &mut self,
        como: fn(Ejecucion) -> Clase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ruta) = self.archivo_ejecutable(cx) else {
            let aviso = Notification::info(t().ejecucion.sin_archivo);
            return window.push_notification(aviso, cx);
        };
        let ejecucion = Ejecucion {
            objetivo: Objetivo::Archivo(ruta.clone()),
            argumentos: vec![],
            variables: vec![],
            archivo_variables: None,
        };
        self.poner_en_marcha(ruta, como(ejecucion), window, cx);
    }

    /// Ruta, desde el proyecto, del archivo de Python abierto.
    pub(super) fn archivo_ejecutable(&self, cx: &App) -> Option<String> {
        let archivo = self.activo()?.read(cx);
        let es_python = archivo.documento.lenguaje().es_python();
        let ruta = archivo.ruta().strip_prefix(&self.raiz).ok().filter(|_| es_python)?;
        Some(ruta.to_str()?.to_owned())
    }

    // Configuraciones ---------------------------------------------------------------------

    pub(super) fn editar_configuraciones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let (valores, archivo) = (self.configuraciones.clone(), self.archivo_ejecutable(cx));
        let editor = cx.new(|cx| EditorConfiguraciones::nuevo(valores, archivo, window, cx));
        let este = cx.weak_entity();
        EditorConfiguraciones::abrir(&editor, window, cx, move |valores, window, cx| {
            _ = este.update(cx, |este, cx| {
                este.configuraciones = valores;
                este.guardar_configuraciones(window, cx);
            });
        });
    }

    fn elegir_configuracion(
        &mut self,
        elegida: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.configuraciones.elegida = elegida;
        self.guardar_configuraciones(window, cx);
    }

    fn guardar_configuraciones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let (almacen, raiz) = (self.servicios.configuraciones.clone(), self.raiz.clone());
        let valores = self.configuraciones.clone();
        cx.spawn_in(window, async move |_, cx| {
            let guardadas =
                smol::unblock(move || almacen.guardar_configuraciones(&raiz, &valores)).await;
            if let Err(fallo) = guardadas {
                _ = cx.update(|window, cx| {
                    window.push_notification(Notification::error(mensajes::disco(&fallo)), cx);
                });
            }
        })
        .detach();
    }

    /// Qué se ejecuta, ejecutar y detener, para la barra de título.
    pub fn control_de_ejecucion(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().ejecucion;
        let actual = self.configuraciones.actual().map(|c| c.nombre.clone());
        let este = cx.entity();
        h_flex()
            .gap_1()
            // La barra de título es zona de arrastre: sin esto Windows mueve la ventana al pulsar
            // un botón y el clic no llega a completarse.
            .occlude()
            .child(
                Button::new("que-ejecutar")
                    .ghost()
                    .small()
                    .max_w(px(220.))
                    .label(actual.unwrap_or_else(|| textos.archivo_actual.into()))
                    .dropdown_caret(true)
                    .tooltip(textos.que_ejecutar)
                    .dropdown_menu(move |menu, _, cx| {
                        let vista = este.read(cx);
                        let elegir = |elegida: Option<usize>| {
                            let este = este.clone();
                            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                este.update(cx, |este, cx| {
                                    este.elegir_configuracion(elegida, window, cx);
                                });
                            }
                        };
                        let opcion = |nombre: String, elegida: Option<usize>| {
                            PopupMenuItem::new(nombre)
                                .checked(vista.configuraciones.elegida == elegida)
                                .on_click(elegir(elegida))
                        };
                        let nombres = vista.configuraciones.lista.iter().map(|c| c.nombre.clone());
                        let menu = menu
                            .action_context(vista.foco_de_trabajo(cx))
                            .item(opcion(textos.archivo_actual.into(), None));
                        nombres
                            .enumerate()
                            .fold(menu, |menu, (i, nombre)| menu.item(opcion(nombre, Some(i))))
                            .separator()
                            .menu(
                                t().acciones.editar_configuraciones,
                                Box::new(EditarConfiguraciones),
                            )
                    }),
            )
            .child(
                Button::new("ejecutar")
                    .accessibility_label(t().acciones.ejecutar)
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Play).text_color(tema::exito()))
                    .tooltip_with_action(t().acciones.ejecutar, &Ejecutar, None)
                    .on_click(cx.listener(|este, _, window, cx| {
                        este.usar_configuracion(Clase::Programa, window, cx);
                    })),
            )
            .child(
                Button::new("depurar")
                    .accessibility_label(t().acciones.depurar)
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Bug).text_color(tema::exito()))
                    .tooltip_with_action(t().acciones.depurar, &Depurar, None)
                    .on_click(cx.listener(|este, _, window, cx| este.depurar(window, cx))),
            )
            .child(
                Button::new("claude")
                    .ghost()
                    .small()
                    .icon(IconName::Sparkles)
                    .label(t().claude.titulo)
                    .tooltip_with_action(t().acciones.alternar_claude, &AlternarClaude, None)
                    .on_click(cx.listener(|este, _, window, cx| este.alternar_claude(window, cx))),
            )
            .when(
                self.ejecucion_en_marcha(cx).is_some()
                    || self.depuracion.read(cx).preparando.is_some(),
                |este| {
                    este.child(
                        Button::new("detener")
                            .accessibility_label(t().acciones.detener)
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::Square).text_color(tema::peligro()))
                            .tooltip_with_action(t().acciones.detener, &Detener, None)
                            .on_click(cx.listener(|este, _, _, cx| este.detener(cx))),
                    )
                },
            )
    }

    /// Configuración nueva para el archivo abierto.
    pub(super) fn configuracion_para(archivo: Option<String>, nombre: String) -> Configuracion {
        Configuracion {
            nombre,
            objetivo: Objetivo::Archivo(archivo.unwrap_or_default()),
            argumentos: String::new(),
            variables: String::new(),
            archivo_variables: None,
        }
    }
}
