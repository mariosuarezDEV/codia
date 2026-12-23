use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_dominio::similitud;
use gpui_kit::{
    assets::IconName,
    component::command::{Command, CommandItem, CommandState},
    prelude::*,
    *,
};

use super::arbol::nombre;
use crate::{
    acciones::{COMANDOS, tecla_visible},
    tema,
    textos::{rellenar, t},
};

/// Archivos que se muestran. Las acciones salen siempre todas.
const ARCHIVOS: usize = 100;

#[derive(Clone)]
enum Resultado {
    Archivo(PathBuf),
    Accion(usize),
    Linea(usize),
}

pub enum EventoPaleta {
    Abrir(PathBuf),
    Accion(Box<dyn Action>),
    /// Empieza en 0.
    Linea(usize),
    Cerrar,
}

impl EventEmitter<EventoPaleta> for Paleta {}

/// Busca archivos por su nombre, acciones con `>` y líneas con `:`.
pub struct Paleta {
    estado: Entity<CommandState>,
    raiz: PathBuf,
    archivos: Arc<Vec<PathBuf>>,
    resultados: Vec<Resultado>,
    _filtro: Task<()>,
}

impl Paleta {
    pub fn nueva(
        inicio: &'static str,
        raiz: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let estado = cx.new(|cx| CommandState::new(window, cx));
        estado.update(cx, |e, cx| e.set_query(inicio, window, cx));
        estado.update(cx, |e, cx| e.focus(window, cx));
        let mut paleta = Self {
            estado,
            raiz,
            archivos: Arc::default(),
            resultados: vec![],
            _filtro: Task::ready(()),
        };
        paleta.filtrar(inicio, cx);
        paleta
    }

    pub fn poner_archivos(&mut self, mut archivos: Vec<PathBuf>, cx: &mut Context<Self>) {
        archivos.sort();
        self.archivos = Arc::new(archivos);
        let consulta = self.estado.read(cx).query(cx);
        self.filtrar(&consulta, cx);
    }

    fn filtrar(&mut self, consulta: &str, cx: &mut Context<Self>) {
        self._filtro = Task::ready(());
        if let Some(accion) = consulta.strip_prefix('>') {
            let textos = COMANDOS.iter().map(|c| (c.texto)().to_owned());
            self.resultados = ordenar(accion.trim(), textos.enumerate(), Resultado::Accion);
        } else if let Some(linea) = consulta.strip_prefix(':') {
            let linea = linea.trim().parse::<usize>().ok().filter(|n| *n > 0);
            self.resultados = linea.map(|n| Resultado::Linea(n - 1)).into_iter().collect();
        } else {
            let (archivos, raiz) = (self.archivos.clone(), self.raiz.clone());
            let consulta = consulta.trim().to_owned();
            // En proyectos grandes son decenas de miles.
            self._filtro = cx.spawn(async move |este, cx| {
                let resultados = cx
                    .background_spawn(async move {
                        let rutas = archivos.iter().map(|r| (r.clone(), relativa(r, &raiz)));
                        ordenar(&consulta, rutas, Resultado::Archivo)
                    })
                    .await;
                _ = este.update(cx, |este, cx| {
                    este.resultados = resultados;
                    cx.notify();
                });
            });
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn cuantos(&self) -> usize {
        self.resultados.len()
    }

    fn elegir(&mut self, i: usize, cx: &mut Context<Self>) {
        cx.emit(match self.resultados.get(i) {
            Some(Resultado::Archivo(ruta)) => EventoPaleta::Abrir(ruta.clone()),
            Some(Resultado::Accion(i)) => EventoPaleta::Accion((COMANDOS[*i].accion)()),
            Some(Resultado::Linea(n)) => EventoPaleta::Linea(*n),
            None => EventoPaleta::Cerrar,
        });
    }

    fn elemento(&self, resultado: &Resultado) -> CommandItem {
        match resultado {
            Resultado::Archivo(ruta) => {
                let nombre = nombre(ruta);
                let carpeta = relativa(ruta.parent().unwrap_or(ruta), &self.raiz);
                CommandItem::new().label(nombre.clone()).icon(IconName::File).child(move |_, _| {
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .items_baseline()
                        .child(div().flex_none().child(nombre.clone()))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(tema::texto_suave())
                                .child(carpeta.clone()),
                        )
                })
            }
            Resultado::Accion(i) => {
                let comando = &COMANDOS[*i];
                CommandItem::new().label((comando.texto)()).child(move |_, cx| {
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .child((comando.texto)())
                        .children(tecla_visible(comando, cx))
                })
            }
            Resultado::Linea(n) => CommandItem::new()
                .label(rellenar(t().paleta.linea, &[("n", &(n + 1).to_string())]))
                .icon(IconName::ArrowRight),
        }
    }
}

fn relativa(ruta: &Path, raiz: &Path) -> String {
    ruta.strip_prefix(raiz).unwrap_or(ruta).to_string_lossy().into_owned()
}

/// Los más parecidos a la consulta primero.
fn ordenar<T>(
    consulta: &str,
    textos: impl Iterator<Item = (T, String)>,
    resultado: fn(T) -> Resultado,
) -> Vec<Resultado> {
    let mut puntuados: Vec<_> =
        textos.filter_map(|(valor, texto)| Some((similitud(consulta, &texto)?, valor))).collect();
    puntuados.sort_by_key(|(puntos, _)| std::cmp::Reverse(*puntos));
    puntuados
        .into_iter()
        .take(ARCHIVOS.max(COMANDOS.len()))
        .map(|(_, valor)| resultado(valor))
        .collect()
}

impl Render for Paleta {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let este = cx.weak_entity();
        let (al_buscar, al_elegir, al_cerrar) = (este.clone(), este.clone(), este);
        div().w(px(620.)).rounded_lg().bg(tema::menu()).shadow_lg().overflow_hidden().child(
            Command::new(&self.estado)
                .filterable(false)
                .placeholder(t().paleta.ejemplo)
                .aria_label(t().acciones.paleta)
                .max_h(px(420.))
                .items(self.resultados.iter().map(|r| self.elemento(r)))
                .empty(|_, _, _| {
                    div()
                        .p_4()
                        .text_sm()
                        .text_color(tema::texto_suave())
                        .child(t().paleta.sin_resultados)
                })
                .on_query(move |consulta, _, cx| {
                    _ = al_buscar.update(cx, |este, cx| este.filtrar(consulta, cx));
                })
                .on_confirm(move |indice, _, cx| {
                    _ = al_elegir.update(cx, |este, cx| este.elegir(indice.row, cx));
                })
                .on_cancel(move |_, cx| {
                    _ = al_cerrar.update(cx, |_, cx| cx.emit(EventoPaleta::Cerrar));
                }),
        )
    }
}
