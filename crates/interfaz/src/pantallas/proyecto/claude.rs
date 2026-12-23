//! Claude Code en una terminal del proyecto. Codia solo lo abre: la cuenta, los permisos y las
//! conversaciones son suyos.

use codia_aplicacion::Lanzamiento;
use codia_dominio::{lineas_de, referencia_para_claude};
use gpui_kit::{
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
    prelude::*,
    *,
};

use super::{
    VistaProyecto,
    inferior::Seccion,
    terminales::{Clase, PestañaTerminal, activar},
};
use crate::{dialogos::proponer, textos::t};

/// Una conversación necesita más sitio que la salida de un programa.
const ALTO: f32 = 380.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conversacion {
    Nueva,
    Ultima,
    Elegir,
}

impl Conversacion {
    fn argumentos(self) -> &'static [&'static str] {
        match self {
            Self::Nueva => &[],
            Self::Ultima => &["--continue"],
            Self::Elegir => &["--resume"],
        }
    }
}

impl VistaProyecto {
    pub(super) fn claude_en_marcha(&self, cx: &App) -> Option<&PestañaTerminal> {
        self.terminales.iter().find(|p| p.clase == Clase::Claude && p.vista.read(cx).en_marcha())
    }

    /// Lleva a Claude Code y lo abre si hace falta. Desde él, vuelve al editor.
    pub(super) fn alternar_claude(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let con_foco = self.terminal_visible().is_some_and(|p| {
            p.clase == Clase::Claude && p.vista.focus_handle(cx).is_focused(window)
        });
        if con_foco && self.claude_en_marcha(cx).is_some() {
            self.enfocar(window, cx);
        } else {
            self.abrir_claude(Conversacion::Nueva, None, window, cx);
        }
    }

    /// Si ya está abierto, solo lo muestra. `aviso` se enseña al abrirlo.
    pub(super) fn abrir_claude(
        &mut self,
        conversacion: Conversacion,
        aviso: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.claude_en_marcha(cx).map(|p| p.id) {
            if conversacion != Conversacion::Nueva {
                window.push_notification(Notification::info(t().claude.ya_abierto), cx);
            }
            return self.mostrar_seccion(Seccion::Terminal(id), window, cx);
        }
        self.con_confianza(window, cx, move |este, window, cx| {
            let (servicios, raiz) = (este.servicios.clone(), este.raiz.clone());
            cx.spawn_in(window, async move |este, cx| {
                let lanzamiento = smol::unblock(move || {
                    let mut lanzamiento = Lanzamiento {
                        programa: servicios.terminales.claude()?,
                        argumentos: conversacion.argumentos().iter().map(Into::into).collect(),
                        variables: vec![],
                        rutas: vec![],
                        con_descendientes: false,
                        carpeta: raiz,
                    };
                    // Así, el `python` que use Claude es el del proyecto.
                    if let Some(entorno) = servicios.entorno.leer(&lanzamiento.carpeta).entorno {
                        activar(&mut lanzamiento, &entorno);
                    }
                    Some(lanzamiento)
                })
                .await;
                _ = este.update_in(cx, |este, window, cx| {
                    let Some(lanzamiento) = lanzamiento else {
                        return Self::explicar_instalacion(window, cx);
                    };
                    if let Some(aviso) = aviso {
                        window.push_notification(Notification::info(aviso), cx);
                    }
                    let titulo = t().claude.titulo.to_owned();
                    este.lanzar(titulo, Clase::Claude, lanzamiento, window, cx, |este, _, _| {
                        este.alto_inferior = este.alto_inferior.max(ALTO);
                    });
                });
            })
            .detach();
        });
    }

    /// Enseña la orden oficial. Instalarlo es cosa del usuario.
    fn explicar_instalacion(window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().claude;
        let respuesta = proponer(
            textos.falta_titulo.into(),
            textos.falta_detalle.into(),
            textos.orden_instalar.into(),
            vec![(textos.copiar_orden, ButtonVariant::Primary)],
            window,
            cx,
        );
        cx.spawn(async move |_, cx| {
            if respuesta.await.is_some() {
                cx.update(|cx| {
                    let orden = t().claude.orden_instalar.to_owned();
                    cx.write_to_clipboard(ClipboardItem::new_string(orden));
                });
            }
        })
        .detach();
    }

    /// Escribe en Claude Code dónde está lo que se ve, sin enviarlo.
    pub(super) fn referir_a_claude(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().claude;
        let Some(archivo) = self.activo().cloned() else {
            return window.push_notification(Notification::info(textos.sin_archivo), cx);
        };
        let Some((id, vista)) = self.claude_en_marcha(cx).map(|p| (p.id, p.vista.clone())) else {
            // Recién abierto puede estar preguntando algo, y lo escrito parecería una respuesta.
            return self.abrir_claude(Conversacion::Nueva, Some(textos.espera), window, cx);
        };
        // Claude lee del disco. Dar formato al guardar puede mover las líneas.
        let guardado = self.guardar(&archivo, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            if !guardado.await {
                return;
            }
            _ = este.update_in(cx, |este, window, cx| {
                let datos = archivo.read(cx);
                let lineas = lineas_de(&datos.texto(cx), datos.seleccion(cx));
                let ruta = datos.ruta();
                let ruta = ruta.strip_prefix(&este.raiz).unwrap_or(ruta).to_string_lossy();
                let referencia = referencia_para_claude(&ruta, lineas) + " ";
                if !vista.update(cx, |vista, _| vista.pegar_texto(&referencia)) {
                    window.push_notification(Notification::info(textos.espera), cx);
                }
                este.mostrar_seccion(Seccion::Terminal(id), window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod pruebas;
