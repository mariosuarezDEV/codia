//! Terminales y programas en marcha del proyecto, que comparten el panel de abajo.

use std::{path::Path, sync::Arc};

use codia_aplicacion::{Interprete, Lanzamiento, PedidoPruebas};
use codia_dominio::Ejecucion;
use gpui_kit::{
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
    prelude::*,
    *,
};

use super::{
    Destino, VistaProyecto,
    inferior::Seccion,
    terminal::{EstadoTerminal, EventoTerminal, TAMAÑO, VistaTerminal},
};
use crate::{
    dialogos::preguntar,
    tema,
    textos::{rellenar, t},
};

/// Qué hay en una terminal, con lo necesario para repetirlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clase {
    Interprete,
    Programa(Ejecucion),
    Depuracion(Ejecucion),
    Pruebas(PedidoPruebas),
    Claude,
}

impl Clase {
    pub fn es_interprete(&self) -> bool {
        matches!(self, Self::Interprete)
    }

    pub fn se_depura(&self) -> bool {
        match self {
            Self::Depuracion(_) => true,
            Self::Pruebas(pedido) => pedido.depurar,
            Self::Interprete | Self::Programa(_) | Self::Claude => false,
        }
    }

    /// Un programa del proyecto, que se puede detener y repetir.
    pub fn es_ejecucion(&self) -> bool {
        !matches!(self, Self::Interprete | Self::Claude)
    }
}

pub struct PestañaTerminal {
    pub id: usize,
    pub titulo: String,
    pub clase: Clase,
    pub vista: Entity<VistaTerminal>,
    _suscripciones: [Subscription; 2],
}

/// Variables y rutas con las que `python` es el del proyecto, como al activar su entorno.
pub(super) fn activar(lanzamiento: &mut Lanzamiento, entorno: &Path) {
    let texto = entorno.to_string_lossy().into_owned();
    lanzamiento.variables.push(("VIRTUAL_ENV".into(), texto));
    lanzamiento.rutas.push(entorno.join("Scripts"));
}

impl VistaProyecto {
    pub(super) fn terminal(&self, id: usize) -> Option<&PestañaTerminal> {
        self.terminales.iter().find(|p| p.id == id)
    }

    pub(super) fn terminal_visible(&self) -> Option<&PestañaTerminal> {
        match self.seccion {
            Some(Seccion::Terminal(id)) => self.terminal(id),
            _ => None,
        }
    }

    /// Programa que detendría el botón: el que se ve o, si no, el último que se inició.
    pub(super) fn ejecucion_en_marcha(&self, cx: &App) -> Option<&PestañaTerminal> {
        let en_marcha =
            |p: &&PestañaTerminal| p.clase.es_ejecucion() && p.vista.read(cx).en_marcha();
        let visible = self.terminal_visible().filter(en_marcha);
        visible.or_else(|| self.terminales.iter().filter(en_marcha).max_by_key(|p| p.id))
    }

    pub(super) fn alternar_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(visible) = self.terminal_visible() {
            if visible.vista.focus_handle(cx).is_focused(window) {
                return self.cerrar_seccion(window, cx);
            }
            return visible.vista.focus_handle(cx).focus(window, cx);
        }
        let ultima = self.terminal(self.ultima_terminal).or_else(|| self.terminales.last());
        match ultima.map(|p| p.id) {
            Some(id) => self.mostrar_seccion(Seccion::Terminal(id), window, cx),
            None => self.nueva_terminal(None, window, cx),
        }
    }

    /// Abre un intérprete de órdenes en el proyecto. Sin elegir uno, el recomendado.
    pub(super) fn nueva_terminal(
        &mut self,
        interprete: Option<Interprete>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.abrir_interprete(interprete, String::new(), window, cx);
    }

    /// Deja una orden escrita en una terminal, sin ejecutarla.
    pub(super) fn escribir_en_terminal(
        &mut self,
        orden: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let libre = |p: &&PestañaTerminal| p.clase.es_interprete() && p.vista.read(cx).en_marcha();
        let visible = self.terminal_visible().filter(libre);
        let abierta = visible.or_else(|| self.terminales.iter().rfind(libre));
        match abierta.map(|p| (p.id, p.vista.clone())) {
            Some((id, vista)) => {
                vista.update(cx, |vista, _| vista.escribir(orden));
                self.mostrar_seccion(Seccion::Terminal(id), window, cx);
            }
            None => self.abrir_interprete(None, orden, window, cx),
        }
    }

    fn abrir_interprete(
        &mut self,
        interprete: Option<Interprete>,
        orden: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.con_confianza(window, cx, move |este, window, cx| {
            let (servicios, raiz) = (este.servicios.clone(), este.raiz.clone());
            cx.spawn_in(window, async move |este, cx| {
                let preparado = smol::unblock(move || {
                    let interprete = interprete
                        .or_else(|| servicios.terminales.interpretes().into_iter().next())?;
                    let mut lanzamiento = Lanzamiento {
                        programa: interprete.ruta,
                        argumentos: interprete.argumentos,
                        variables: vec![],
                        rutas: vec![],
                        con_descendientes: false,
                        carpeta: raiz,
                    };
                    let entorno = servicios.entorno.leer(&lanzamiento.carpeta).entorno;
                    if let Some(entorno) = entorno {
                        activar(&mut lanzamiento, &entorno);
                    }
                    Some((interprete.nombre, lanzamiento))
                })
                .await;
                _ = este.update_in(cx, |este, window, cx| {
                    let Some((nombre, lanzamiento)) = preparado else {
                        let aviso = Notification::error(t().terminal.sin_interprete);
                        return window.push_notification(aviso, cx);
                    };
                    este.lanzar(
                        nombre.into(),
                        Clase::Interprete,
                        lanzamiento,
                        window,
                        cx,
                        move |este, id, cx| {
                            if let Some(pestaña) = este.terminal(id) {
                                pestaña.vista.clone().update(cx, |v, _| v.escribir(orden));
                            }
                        },
                    );
                });
            })
            .detach();
        });
    }

    /// Abre un programa en una terminal. Una ejecución reemplaza a la anterior del mismo nombre.
    pub(super) fn lanzar(
        &mut self,
        titulo: String,
        clase: Clase,
        lanzamiento: Lanzamiento,
        window: &mut Window,
        cx: &mut Context<Self>,
        al_abrir: impl FnOnce(&mut Self, usize, &mut Context<Self>) + 'static,
    ) {
        if clase.es_ejecucion()
            && let Some(anterior) = self
                .terminales
                .iter()
                .find(|p| p.clase.es_ejecucion() && p.titulo == titulo)
                .map(|p| p.vista.clone())
        {
            // Antes de abrir el nuevo: podría estar usando el mismo puerto.
            anterior.update(cx, |anterior, _| anterior.cerrar());
        }
        let terminales = self.servicios.terminales.clone();
        cx.spawn_in(window, async move |este, cx| {
            let (enviar, avisos) = smol::channel::unbounded();
            let programa = lanzamiento.programa.to_string_lossy().into_owned();
            let abierta = smol::unblock(move || {
                let avisar = Arc::new(move |aviso| _ = enviar.try_send(aviso));
                let paleta = tema::PALETA_TERMINAL;
                terminales.abrir(&lanzamiento, TAMAÑO, paleta, avisar)
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                let terminal = match abierta {
                    Ok(terminal) => terminal,
                    Err(error) => {
                        let datos = [("programa", programa), ("detalle", error.to_string())];
                        let datos = datos.each_ref().map(|(k, v)| (*k, v.as_str()));
                        let texto = rellenar(t().terminal.no_se_abrio, &datos);
                        let aviso = Notification::error(texto).autohide(false);
                        return window.push_notification(aviso, cx);
                    }
                };
                // Se pidió dos veces antes de que se abriera: basta con el primero.
                if clase == Clase::Claude
                    && let Some(id) = este.claude_en_marcha(cx).map(|p| p.id)
                {
                    return este.mostrar_seccion(Seccion::Terminal(id), window, cx);
                }
                este.siguiente_terminal += 1;
                let id = este.siguiente_terminal;
                let vista = cx.new(|cx| {
                    let mut vista = VistaTerminal::nueva(terminal, avisos, cx);
                    vista.salto_con_mayus = clase == Clase::Claude;
                    vista
                });
                let pestaña = PestañaTerminal {
                    id,
                    _suscripciones: [
                        cx.subscribe_in(&vista, window, move |este, _, evento, window, cx| {
                            este.al_usar_terminal(id, evento, window, cx);
                        }),
                        cx.observe(&vista, |este, _, cx| {
                            este.poner_al_dia_django(cx);
                            cx.notify();
                        }),
                    ],
                    vista,
                    titulo,
                    clase,
                };
                let igual = |p: &PestañaTerminal| {
                    // De Claude solo puede quedar una pestaña que terminó mal.
                    p.clase.es_ejecucion() == pestaña.clase.es_ejecucion()
                        && !p.clase.es_interprete()
                        && p.titulo == pestaña.titulo
                };
                match este.terminales.iter().position(igual) {
                    Some(i) => {
                        let anterior = std::mem::replace(&mut este.terminales[i], pestaña);
                        este.al_terminar(anterior.id, cx);
                    }
                    None => este.terminales.push(pestaña),
                }
                este.poner_al_dia_django(cx);
                al_abrir(este, id, cx);
                este.mostrar_seccion(Seccion::Terminal(id), window, cx);
            });
        })
        .detach();
    }

    fn al_usar_terminal(
        &mut self,
        id: usize,
        evento: &EventoTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            // El programa pudo cambiar el entorno, por ejemplo con `uv add`.
            EventoTerminal::Terminada => {
                self.al_terminar(id, cx);
                self.dependencias.update(cx, |d, cx| d.leer(cx));
                let sobra = self.terminal(id).is_some_and(|p| match p.clase {
                    Clase::Interprete => true,
                    // Si falló, hay que poder leer por qué.
                    Clase::Claude => p.vista.read(cx).estado() == EstadoTerminal::Terminada(0),
                    _ => false,
                });
                if sobra {
                    self.cerrar_terminal(id, window, cx);
                }
            }
            EventoTerminal::Abrir { ruta, linea } => {
                let destino = Destino::linea(u32::try_from(*linea).unwrap_or(u32::MAX));
                self.abrir(self.raiz.join(ruta), destino, window, cx);
            }
        }
    }

    pub(super) fn cerrar_terminal(
        &mut self,
        id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(i) = self.terminales.iter().position(|p| p.id == id) else { return };
        let con_foco = self.terminales[i].vista.focus_handle(cx).is_focused(window);
        // Al soltarla se cierra también el programa.
        self.terminales.remove(i);
        self.poner_al_dia_django(cx);
        self.al_terminar(id, cx);
        cx.notify();
        if self.seccion != Some(Seccion::Terminal(id)) {
            return;
        }
        match self.terminales.get(i.min(self.terminales.len().saturating_sub(1))) {
            Some(vecina) if con_foco => {
                self.mostrar_seccion(Seccion::Terminal(vecina.id), window, cx);
            }
            Some(vecina) => self.seccion = Some(Seccion::Terminal(vecina.id)),
            None if con_foco => self.cerrar_seccion(window, cx),
            None => self.seccion = None,
        }
    }

    pub(super) fn detener(&mut self, cx: &mut Context<Self>) {
        let preparando = self.depuracion.update(cx, |d, cx| {
            cx.notify();
            d.preparando.take()
        });
        if let Some(preparando) = preparando {
            return preparando.cancelar();
        }
        if let Some(vista) = self.ejecucion_en_marcha(cx).map(|p| p.vista.clone()) {
            vista.update(cx, |vista, cx| {
                // Parado en una línea no puede atender Ctrl+C.
                if vista.teclado_cedido { vista.cerrar() } else { vista.detener(cx) }
            });
        }
    }

    /// Vuelve a abrir el mismo programa de una pestaña.
    pub(super) fn repetir(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.terminal(id) {
            self.poner_en_marcha(p.titulo.clone(), p.clase.clone(), window, cx);
        }
    }

    /// Pregunta antes de cerrar programas en marcha. `false` si el usuario prefiere seguir.
    pub(super) fn permite_cerrar_programas(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let activas: Vec<_> = self
            .terminales
            .iter()
            .filter(|p| !p.clase.es_interprete() && p.vista.read(cx).en_marcha())
            .map(|p| p.titulo.as_str())
            .collect();
        if activas.is_empty() {
            return Task::ready(true);
        }
        let textos = &t().terminal;
        let detalle = rellenar(textos.cerrar_detalle, &[("lista", &activas.join(", "))]);
        let opciones = vec![(textos.cerrar_programas, ButtonVariant::Danger)];
        let respuesta = preguntar(textos.cerrar_titulo.into(), detalle, opciones, window, cx);
        cx.spawn(async move |_, _| respuesta.await.is_some())
    }
}

#[cfg(test)]
mod pruebas;
