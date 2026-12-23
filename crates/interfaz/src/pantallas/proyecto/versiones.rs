//! Une el panel de Git con el resto del proyecto.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use codia_dominio::{CambioGit, ClaseCambio, EstadoGit};
use gpui_kit::{
    component::{WindowExt as _, notification::Notification},
    prelude::*,
    *,
};

use super::{
    Destino, Lateral, VistaProyecto,
    arbol::Marca,
    diferencias::{Diferencias, EventoDiferencias},
    panel_git::{EventoGit, Grupo, PanelGit, Pedido},
};
use crate::textos::t;

/// Cómo se ve cada archivo cambiado en el árbol, y las carpetas que los contienen.
fn marcas(
    raiz: &Path,
    en_disco: impl Fn(&str) -> PathBuf,
    estado: &EstadoGit,
) -> HashMap<PathBuf, Marca> {
    let mut marcas = HashMap::new();
    for cambio in &estado.cambios {
        let clases = [cambio.preparado, cambio.pendiente];
        let nuevo = [ClaseCambio::SinSeguir, ClaseCambio::Agregado, ClaseCambio::Copiado];
        let marca = if cambio.conflicto {
            Marca::Conflicto
        } else if clases.iter().flatten().any(|c| nuevo.contains(c)) {
            Marca::Nuevo
        } else {
            Marca::Cambiado
        };
        let ruta = en_disco(&cambio.ruta);
        for (i, parte) in ruta.ancestors().take_while(|r| *r != raiz).enumerate() {
            // Una carpeta con algo nuevo es una carpeta cambiada.
            let marca = if i > 0 { marca.max(Marca::Cambiado) } else { marca };
            let anterior = marcas.entry(parte.to_owned()).or_insert(marca);
            *anterior = marca.max(*anterior);
        }
    }
    marcas
}

impl VistaProyecto {
    pub(super) fn al_usar_git(
        &mut self,
        _: &Entity<PanelGit>,
        evento: &EventoGit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoGit::Leido => self.al_leer_git(window, cx),
            EventoGit::Ver(cambio, grupo) => {
                self.ver_diferencias(cambio.clone(), *grupo, window, cx);
            }
            EventoGit::Abrir(ruta) => self.abrir(ruta.clone(), Destino::Ninguno, window, cx),
            EventoGit::Pedir(pedido) => self.pedir_a_git(pedido.clone(), window, cx),
            EventoGit::PedirConfianza => self.preguntar_confianza(window, cx).detach(),
            EventoGit::Salir => self.enfocar(window, cx),
        }
    }

    fn al_leer_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.revisar_variables_en_git(window, cx);
        let git = self.git.read(cx);
        let marcas = git.repositorio().map(|(repositorio, estado)| {
            marcas(&self.raiz, |ruta| repositorio.en_disco(ruta), estado)
        });
        let sigue = self.diferencias.as_ref().map(|(vista, _)| {
            let vista = vista.read(cx);
            git.repositorio().is_some_and(|(_, estado)| {
                estado.cambios.iter().any(|c| {
                    c.ruta == vista.cambio.ruta
                        && match vista.grupo {
                            Grupo::Conflictos => c.conflicto,
                            Grupo::Preparados => c.preparado.is_some(),
                            Grupo::Pendientes => c.pendiente.is_some(),
                        }
                })
            })
        });
        self.arbol.update(cx, |arbol, cx| arbol.marcar(marcas.unwrap_or_default(), cx));
        match sigue {
            Some(true) => self.actualizar_diferencias(cx),
            // Se preparó, se confirmó o se descartó: ya no hay nada que comparar.
            Some(false) => _ = self.cerrar_diferencias(window, cx),
            None => {}
        }
        cx.notify();
    }

    /// Guarda lo abierto y hace algo que confirma los archivos o los cambia por otros.
    pub(super) fn pedir_a_git(
        &mut self,
        pedido: Pedido,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.con_git(window, cx, |este, window, cx| {
            este.con_todo_guardado(window, cx, |este, window, cx| {
                este.git.update(cx, |git, cx| git.hacer(pedido, window, cx));
            });
        });
    }

    /// Guarda lo abierto y espera a que Git lo sepa. Si algo no se pudo guardar, no sigue.
    fn con_todo_guardado(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        hacer: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let guardados = self.guardar_sucios(window, cx);
        cx.spawn_in(window, async move |este, cx| {
            if !guardados.await {
                return;
            }
            let Ok(leido) =
                este.update(cx, |este, cx| este.git.update(cx, |git, cx| git.releer(cx)))
            else {
                return;
            };
            leido.await;
            _ = este.update_in(cx, hacer);
        })
        .detach();
    }

    /// Hace algo si el proyecto es de confianza y tiene un repositorio; si no, lo explica.
    pub(super) fn con_git(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        hacer: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.con_confianza(window, cx, |este, window, cx| {
            if este.git.read(cx).repositorio().is_some() {
                hacer(este, window, cx);
            } else {
                este.ver_git(window, cx);
            }
        });
    }

    pub(super) fn ver_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Git, cx);
        self.git.focus_handle(cx).focus(window, cx);
    }

    /// Lo que se hace ahí se ve en el panel, que tiene que estar abierto.
    pub(super) fn en_panel_git(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        hacer: impl FnOnce(&mut PanelGit, &mut Window, &mut Context<PanelGit>) + 'static,
    ) {
        self.con_git(window, cx, |este, window, cx| {
            este.ver_lateral(Lateral::Git, cx);
            este.git.update(cx, |git, cx| hacer(git, window, cx));
        });
    }

    // Diferencias -------------------------------------------------------------------------

    fn ver_diferencias(
        &mut self,
        cambio: CambioGit,
        grupo: Grupo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((repositorio, _)) = self.git.read(cx).repositorio() else { return };
        let (repositorio, servicios) = (repositorio.clone(), self.servicios.clone());
        let dividido = self.diferencias_divididas;
        let vista =
            cx.new(|cx| Diferencias::nuevas(servicios, repositorio, (cambio, grupo), dividido, cx));
        let suscripcion = cx.subscribe_in(&vista, window, Self::al_usar_diferencias);
        self.diferencias = Some((vista, suscripcion));
        cx.notify();
    }

    pub(super) fn ver_cambios_del_archivo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ruta) = self.activo().map(|a| a.read(cx).ruta().to_owned()) else { return };
        self.con_git(window, cx, |este, window, cx| {
            este.con_todo_guardado(window, cx, move |este, window, cx| {
                let Some((cambio, grupo)) = este.git.read(cx).cambio_de(&ruta) else {
                    let aviso = Notification::info(t().git.archivo_sin_cambios);
                    return window.push_notification(aviso, cx);
                };
                este.ver_diferencias(cambio, grupo, window, cx);
                if let Some((vista, _)) = &este.diferencias {
                    vista.focus_handle(cx).focus(window, cx);
                }
            });
        });
    }

    pub(super) fn actualizar_diferencias(&self, cx: &mut Context<Self>) {
        if let Some((vista, _)) = &self.diferencias {
            vista.update(cx, |vista, cx| vista.actualizar(cx));
        }
    }

    /// `true` si había unas diferencias a la vista.
    pub(super) fn cerrar_diferencias(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((vista, _)) = self.diferencias.take() else { return false };
        // Quien estaba en la lista sigue en la lista.
        if vista.focus_handle(cx).contains_focused(window, cx) {
            if self.a_la_vista(Lateral::Git) {
                self.git.focus_handle(cx).focus(window, cx);
            } else {
                self.enfocar(window, cx);
            }
        }
        cx.notify();
        true
    }

    fn al_usar_diferencias(
        &mut self,
        _: &Entity<Diferencias>,
        evento: &EventoDiferencias,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoDiferencias::Abrir(ruta) => {
                self.abrir(ruta.clone(), Destino::Ninguno, window, cx);
            }
            EventoDiferencias::Alternar(cambio, grupo) => {
                self.git.update(cx, |git, cx| git.alternar(cambio, *grupo, window, cx));
            }
            EventoDiferencias::Resolver(cambio, texto) => {
                let (cambio, texto) = (cambio.clone(), texto.clone());
                self.git.update(cx, |git, cx| git.resolver(cambio, texto, window, cx));
            }
            EventoDiferencias::Otro(paso) => {
                self.git.update(cx, |git, cx| git.ver_otro(*paso, cx));
            }
            EventoDiferencias::Dividir(dividido) => self.diferencias_divididas = *dividido,
            EventoDiferencias::Cerrar => _ = self.cerrar_diferencias(window, cx),
        }
    }
}

#[cfg(test)]
mod pruebas;
