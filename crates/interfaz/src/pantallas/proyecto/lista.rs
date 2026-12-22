//! Lista de sitios del código agrupados por archivo, para ir a ellos con el ratón o el teclado.

use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
};

use codia_aplicacion::{ArchivoHallado, LineaHallada};
use gpui_kit::{
    assets::IconName,
    component::{Icon, Sizable as _},
    prelude::*,
    *,
};

use super::{
    arbol::nombre,
    filas::{Filas, suave},
};
use crate::{acciones::Volver, tema};

pub struct Hallazgo {
    pub icono: Option<(IconName, Hsla)>,
    pub linea: LineaHallada,
}

pub struct Grupo {
    pub ruta: PathBuf,
    pub hallazgos: Vec<Hallazgo>,
}

impl From<ArchivoHallado> for Grupo {
    fn from(archivo: ArchivoHallado) -> Self {
        let hallazgo = |linea| Hallazgo { icono: None, linea };
        Self { ruta: archivo.ruta, hallazgos: archivo.lineas.into_iter().map(hallazgo).collect() }
    }
}

pub enum EventoLista {
    Abrir {
        ruta: PathBuf,
        rango: Range<usize>,
    },
    /// Se pulsó Esc.
    Salir,
}

pub struct Lista {
    raiz: PathBuf,
    grupos: Vec<Grupo>,
    plegados: HashSet<PathBuf>,
    /// Grupo y, si no es su cabecera, posición dentro de él.
    filas: Vec<(usize, Option<usize>)>,
    recorrido: Filas,
}

impl EventEmitter<EventoLista> for Lista {}

impl Focusable for Lista {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.recorrido.foco.clone()
    }
}

impl Lista {
    pub fn nueva(raiz: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            raiz,
            grupos: vec![],
            plegados: HashSet::new(),
            filas: vec![],
            recorrido: Filas::nuevas(cx),
        }
    }

    pub fn grupos(&self) -> &[Grupo] {
        &self.grupos
    }

    pub fn total(&self) -> usize {
        self.grupos.iter().map(|g| g.hallazgos.len()).sum()
    }

    pub fn poner(&mut self, grupos: Vec<Grupo>, cx: &mut Context<Self>) {
        self.grupos.clear();
        self.agregar(grupos, cx);
    }

    pub fn agregar(&mut self, grupos: Vec<Grupo>, cx: &mut Context<Self>) {
        self.grupos.extend(grupos);
        self.grupos.sort_by(|a, b| a.ruta.cmp(&b.ruta));
        self.ordenar_filas(cx);
    }

    fn ordenar_filas(&mut self, cx: &mut Context<Self>) {
        self.filas.clear();
        for (i, grupo) in self.grupos.iter().enumerate() {
            self.filas.push((i, None));
            if !self.plegados.contains(&grupo.ruta) {
                self.filas.extend((0..grupo.hallazgos.len()).map(|j| (i, Some(j))));
            }
        }
        self.recorrido.ajustar(self.filas.len());
        cx.notify();
    }

    /// Elige el primer sitio y recibe el teclado.
    pub fn enfocar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recorrido.elegir(self.filas.iter().position(|(_, j)| j.is_some()).unwrap_or(0));
        self.recorrido.foco.focus(window, cx);
        cx.notify();
    }

    fn plegar(&mut self, grupo: usize, plegar: Option<bool>, cx: &mut Context<Self>) {
        let ruta = self.grupos[grupo].ruta.clone();
        if plegar.unwrap_or(!self.plegados.contains(&ruta)) {
            self.plegados.insert(ruta);
        } else {
            self.plegados.remove(&ruta);
        }
        if let Some(n) = self.filas.iter().position(|f| *f == (grupo, None)) {
            self.recorrido.elegida = n;
        }
        self.ordenar_filas(cx);
    }

    fn usar(&mut self, n: usize, cx: &mut Context<Self>) {
        self.recorrido.elegida = n;
        cx.notify();
        match self.filas.get(n) {
            Some((i, None)) => self.plegar(*i, None, cx),
            Some((i, Some(j))) => {
                let grupo = &self.grupos[*i];
                cx.emit(EventoLista::Abrir {
                    ruta: grupo.ruta.clone(),
                    rango: grupo.hallazgos[*j].linea.en_archivo.clone(),
                });
            }
            None => {}
        }
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((grupo, _)) = self.filas.get(self.recorrido.elegida).copied() else { return };
        match evento.keystroke.key.as_str() {
            tecla if self.recorrido.mover(tecla, self.filas.len()) => {}
            "left" => self.plegar(grupo, Some(true), cx),
            "right" => self.plegar(grupo, Some(false), cx),
            "enter" => self.usar(self.recorrido.elegida, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn fila(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (i, posicion) = self.filas[n];
        let grupo = &self.grupos[i];
        let nivel = usize::from(posicion.is_some());
        let base = self
            .recorrido
            .fila(n, nivel, window)
            .on_click(cx.listener(move |este, _, _, cx| este.usar(n, cx)));
        let Some(hallazgo) = posicion.map(|j| &grupo.hallazgos[j]) else {
            let relativa = grupo.ruta.strip_prefix(&self.raiz).unwrap_or(&grupo.ruta);
            let carpeta = relativa.parent().unwrap_or(Path::new("")).to_string_lossy();
            let icono = if self.plegados.contains(&grupo.ruta) {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            };
            return base
                .child(Icon::new(icono).small().text_color(tema::texto_suave()))
                .child(div().flex_none().child(nombre(&grupo.ruta)))
                .child(suave(carpeta.into_owned()).flex_1().min_w_0().truncate())
                .child(suave(grupo.hallazgos.len().to_string()))
                .into_any_element();
        };
        let linea = &hallazgo.linea;
        let marca = HighlightStyle {
            background_color: Some(tema::aviso().opacity(0.28)),
            ..Default::default()
        };
        base.children(
            hallazgo.icono.map(|(icono, color)| Icon::new(icono).small().text_color(color)),
        )
        .child(suave((linea.numero + 1).to_string()))
        .child(div().flex_1().min_w_0().truncate().child(
            StyledText::new(linea.texto.clone()).with_highlights([(linea.en_texto.clone(), marca)]),
        ))
        .into_any_element()
    }
}

impl Render for Lista {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("lista")
            .key_context("Lista")
            .track_focus(&self.recorrido.foco)
            .on_key_down(cx.listener(Self::al_pulsar))
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoLista::Salir)))
            .size_full()
            .px_1()
            .child(self.recorrido.lista(self.filas.len(), cx, Self::fila))
    }
}
