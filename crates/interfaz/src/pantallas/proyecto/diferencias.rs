//! Lo que cambió en un archivo, lado a lado o en una columna, y sus conflictos.

use std::{path::PathBuf, sync::Arc};

use codia_aplicacion::{ControlVersiones, FalloAbrir, Repositorio};
use codia_dominio::{CambioGit, quedan_marcas};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        diff::{Diff, DiffEvent, DiffFile, DiffHunkSeparator, DiffMode, DiffState},
        h_flex, v_flex,
    },
    prelude::*,
    *,
};

use super::{
    arbol::nombre,
    panel_git::{Grupo, separar_ruta},
};
use crate::{
    acciones::Volver,
    ajustes::Ajustes,
    mensajes,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
};

/// Con más texto, el visor tardaría en responder y nadie lo leería entero.
const MAXIMO: usize = 4 * 1024 * 1024;

pub enum EventoDiferencias {
    Abrir(PathBuf),
    /// Prepara el cambio o deja de prepararlo.
    Alternar(CambioGit, Grupo),
    /// Todos los conflictos tienen una versión elegida: este es el archivo sin marcas.
    Resolver(CambioGit, String),
    /// Muestra el cambio que está detrás o delante.
    Otro(isize),
    Dividir(bool),
    Cerrar,
}

enum Contenido {
    Cargando,
    Listo,
    /// No hay diferencias de texto que enseñar.
    Nota(String),
}

pub struct Diferencias {
    servicios: Servicios,
    repositorio: Repositorio,
    pub cambio: CambioGit,
    pub grupo: Grupo,
    dividido: bool,
    contenido: Contenido,
    /// De dónde salió lo que se ve. Si vuelve a ser igual, se conserva la vista.
    origen: Arc<str>,
    visor: Entity<DiffState>,
    /// El visor no está en la ventana mientras se lee o si no hay nada que enseñar.
    foco: FocusHandle,
    _suscripciones: [Subscription; 2],
}

impl EventEmitter<EventoDiferencias> for Diferencias {}

impl Focusable for Diferencias {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

/// Lo que hay que enseñar y el texto del que sale.
fn leer(
    servicios: &Servicios,
    repositorio: &Repositorio,
    cambio: &CambioGit,
    grupo: Grupo,
) -> Result<(String, Vec<DiffFile>), String> {
    let git: &dyn ControlVersiones = &*servicios.versiones.git;
    let ruta = repositorio.en_disco(&cambio.ruta);
    let texto = if grupo == Grupo::Conflictos {
        servicios.documentos.abrir(&ruta).map(|d| d.guardado.to_string()).map_err(|fallo| {
            match fallo {
                FalloAbrir::Disco(_) if !ruta.exists() => t().git.conflicto_borrado.into(),
                fallo => mensajes::abrir(&fallo, &nombre(&ruta)),
            }
        })?
    } else {
        git.diferencias(repositorio, cambio, grupo == Grupo::Preparados)
            .map_err(|fallo| mensajes::git(&fallo))?
    };
    if texto.len() > MAXIMO {
        return Err(t().git.muy_grande.into());
    }
    let archivos = if grupo == Grupo::Conflictos {
        // Una rama lo cambió y la otra lo borró, o las marcas ya se quitaron a mano.
        if !quedan_marcas(&texto) {
            return Err(t().git.sin_marcas.into());
        }
        let archivo = DiffFile::parse_conflicts(cambio.ruta.clone(), &texto);
        archivo.map(|archivo| vec![archivo]).map_err(|_| t().git.conflicto_ilegible.to_owned())?
    } else {
        // Git conserva el retorno de carro de Windows, que aquí se vería como un símbolo.
        DiffFile::parse(&texto.replace("\r\n", "\n")).map_err(|fallo| {
            log::warn!(target: "codia", "Diferencias de {}: {fallo}", cambio.ruta);
            t().git.sin_vista.to_owned()
        })?
    };
    if archivos.is_empty() {
        return Err(t().git.solo_formato.into());
    }
    Ok((texto, archivos))
}

impl Diferencias {
    pub fn nuevas(
        servicios: Servicios,
        repositorio: Repositorio,
        (cambio, grupo): (CambioGit, Grupo),
        dividido: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let modo = if dividido { DiffMode::Split } else { DiffMode::Unified };
        let visor = cx.new(|cx| DiffState::new([], cx).with_mode(modo));
        let mut este = Self {
            _suscripciones: [
                cx.subscribe(&visor, |_, _, evento, cx| {
                    if let DiffEvent::ConflictResolved(..) = evento {
                        cx.notify();
                    }
                }),
                cx.observe_global::<Ajustes>(|_, cx| cx.notify()),
            ],
            servicios,
            repositorio,
            cambio,
            grupo,
            dividido,
            contenido: Contenido::Cargando,
            origen: "".into(),
            visor,
            foco: cx.focus_handle(),
        };
        este.actualizar(cx);
        este
    }

    /// Vuelve a leer las diferencias. Lo que se ve no se mueve si no cambió nada.
    pub fn actualizar(&mut self, cx: &mut Context<Self>) {
        let (servicios, repositorio) = (self.servicios.clone(), self.repositorio.clone());
        let (cambio, grupo) = (self.cambio.clone(), self.grupo);
        cx.spawn(async move |este, cx| {
            let leido = smol::unblock(move || leer(&servicios, &repositorio, &cambio, grupo)).await;
            _ = este.update(cx, |este, cx| {
                match leido {
                    Ok((texto, archivos)) => {
                        if *este.origen != *texto || !matches!(este.contenido, Contenido::Listo) {
                            este.origen = texto.into();
                            este.visor.update(cx, |visor, cx| visor.set_files(archivos, cx));
                        }
                        este.contenido = Contenido::Listo;
                    }
                    Err(nota) => este.contenido = Contenido::Nota(nota),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn dividir(&mut self, dividido: bool, cx: &mut Context<Self>) {
        self.dividido = dividido;
        let modo = if dividido { DiffMode::Split } else { DiffMode::Unified };
        self.visor.update(cx, |visor, cx| visor.set_mode(modo, cx));
        cx.emit(EventoDiferencias::Dividir(dividido));
        cx.notify();
    }

    /// El archivo con todos los conflictos resueltos, si ya lo están.
    fn resuelto(&self, cx: &App) -> Option<String> {
        self.visor.read(cx).resolved_text(&self.cambio.ruta)
    }

    fn cuenta(&self, cx: &App) -> Option<(usize, usize)> {
        let archivo = self.visor.read(cx).files().first()?;
        (self.grupo != Grupo::Conflictos).then(|| (archivo.additions(), archivo.deletions()))
    }

    fn cabecera(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().git;
        let (archivo, carpeta) = separar_ruta(&self.cambio.ruta);
        let boton = |id: &'static str, icono, texto: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::new(icono))
                .tooltip(texto)
                .accessibility_label(texto)
        };
        let cuenta = |texto, n: usize, color| {
            div().text_color(color).child(rellenar(texto, &[("n", &n.to_string())]))
        };
        let conflicto = self.grupo == Grupo::Conflictos;
        h_flex()
            .px_3()
            .py_1p5()
            .gap_2()
            .border_b_1()
            .border_color(tema::borde())
            .text_sm()
            .child(Icon::new(IconName::FileDiff).small().text_color(tema::acento()))
            .child(div().flex_none().child(archivo.to_owned()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(tema::texto_suave())
                    .child(match &self.cambio.anterior {
                        Some(anterior) => rellenar(textos.antes, &[("nombre", anterior)]),
                        None => carpeta.to_owned(),
                    }),
            )
            .children(self.cuenta(cx).map(|(agregadas, quitadas)| {
                h_flex()
                    .gap_2()
                    .text_xs()
                    .child(cuenta(textos.agregadas, agregadas, tema::exito()))
                    .child(cuenta(textos.quitadas, quitadas, tema::peligro()))
            }))
            .child(div().text_xs().text_color(tema::texto_suave()).child(self.grupo.nombre()))
            .when(!conflicto, |este| {
                let preparado = self.grupo == Grupo::Preparados;
                let (icono, texto) = if preparado {
                    (IconName::Minus, textos.no_preparar)
                } else {
                    (IconName::Plus, textos.preparar)
                };
                este.child(boton("alternar-cambio", icono, texto).on_click(cx.listener(
                    |este, _, _, cx| {
                        let cambio = este.cambio.clone();
                        cx.emit(EventoDiferencias::Alternar(cambio, este.grupo));
                    },
                )))
                .child(
                    boton("dividir-diferencias", IconName::Columns2, textos.lado_a_lado)
                        .selected(self.dividido)
                        .on_click(cx.listener(|este, _, _, cx| este.dividir(!este.dividido, cx))),
                )
            })
            .child(
                boton("cambio-anterior", IconName::ArrowUp, textos.anterior)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoDiferencias::Otro(-1)))),
            )
            .child(
                boton("cambio-siguiente", IconName::ArrowDown, textos.siguiente)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoDiferencias::Otro(1)))),
            )
            .child(boton("abrir-cambio", IconName::FilePen, textos.abrir).on_click(cx.listener(
                |este, _, _, cx| {
                    let ruta = este.repositorio.en_disco(&este.cambio.ruta);
                    cx.emit(EventoDiferencias::Abrir(ruta));
                },
            )))
            .child(
                boton("cerrar-diferencias", IconName::X, textos.cerrar)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoDiferencias::Cerrar))),
            )
    }

    fn para_resolver(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().git;
        let resuelto = self.resuelto(cx).is_some();
        let texto = if resuelto { textos.resuelto } else { textos.elige_versiones };
        h_flex()
            .p_2()
            .gap_2()
            .border_b_1()
            .border_color(tema::borde())
            .child(Icon::new(IconName::GitMerge).small().text_color(tema::aviso()))
            .child(div().flex_1().min_w_0().text_sm().child(texto))
            .child(
                Button::new("usar-resuelto")
                    .primary()
                    .xsmall()
                    .label(textos.usar_resuelto)
                    .disabled(!resuelto)
                    .on_click(cx.listener(|este, _, _, cx| {
                        if let Some(texto) = este.resuelto(cx) {
                            cx.emit(EventoDiferencias::Resolver(este.cambio.clone(), texto));
                        }
                    })),
            )
    }
}

impl Render for Diferencias {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.contenido, Contenido::Listo) && self.foco.is_focused(window) {
            // Así las flechas y Copiar funcionan sin tener que hacer clic.
            let visor = self.visor.focus_handle(cx);
            window.defer(cx, move |window, cx| visor.focus(window, cx));
        }
        let valores = &cx.global::<Ajustes>().valores;
        let (fuente, tamaño) = (valores.fuente.clone(), valores.tamaño_fuente);
        let nota = |texto: String| {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p_4()
                .text_sm()
                .text_color(tema::texto_suave())
                .child(texto)
                .into_any_element()
        };
        let conflicto =
            self.grupo == Grupo::Conflictos && matches!(self.contenido, Contenido::Listo);
        v_flex()
            .id("diferencias")
            .key_context("Diferencias")
            .track_focus(&self.foco)
            .size_full()
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoDiferencias::Cerrar)))
            .child(self.cabecera(cx))
            .when(conflicto, |este| este.child(self.para_resolver(cx)))
            .child(
                div().flex_1().min_h_0().bg(tema::codigo()).child(match &self.contenido {
                    Contenido::Cargando => div().into_any_element(),
                    Contenido::Nota(texto) => nota(texto.clone()),
                    Contenido::Listo => Diff::new(&self.visor)
                        .header_visible(false)
                        .hunk_separator(DiffHunkSeparator::LineInfo)
                        // Con líneas partidas, los botones de cada conflicto caben siempre.
                        .soft_wrap(conflicto)
                        .size_full()
                        .font_family(fuente)
                        .text_size(px(tamaño))
                        .into_any_element(),
                }),
            )
    }
}

#[cfg(test)]
impl Diferencias {
    pub fn visor(&self) -> &Entity<DiffState> {
        &self.visor
    }
}
