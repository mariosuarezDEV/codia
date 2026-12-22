use std::{
    collections::HashSet,
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use codia_aplicacion::{ArchivoHallado, Buscador, Cancelacion, lineas_halladas};
use codia_dominio::Patron;
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    prelude::*,
    *,
};

use super::{
    consulta::{CampoConsulta, EventoConsulta},
    lista::{EventoLista, Grupo, Lista},
};
use crate::{
    tema,
    textos::{rellenar, t},
};

/// Más resultados no se pueden revisar y ocuparían memoria sin utilidad.
const MAXIMO: usize = 5000;
const PAUSA: Duration = Duration::from_millis(250);

pub enum EventoBusqueda {
    Abrir { ruta: PathBuf, rango: Range<usize> },
    Reemplazar { patron: Box<Patron>, nuevo: String, rutas: Vec<PathBuf>, cambios: usize },
}

impl EventEmitter<EventoBusqueda> for BusquedaGlobal {}

/// Archivos abiertos con cambios: su texto manda sobre el del disco.
type SinGuardar = Rc<dyn Fn(&App) -> Vec<(PathBuf, String)>>;

/// Búsqueda y reemplazo en todo el proyecto.
pub struct BusquedaGlobal {
    buscador: Arc<dyn Buscador>,
    raiz: PathBuf,
    sin_guardar: SinGuardar,
    pub campo: Entity<CampoConsulta>,
    lista: Entity<Lista>,
    buscando: bool,
    limitado: bool,
    cancelacion: Cancelacion,
    _busqueda: Task<()>,
    _suscripciones: [Subscription; 2],
}

impl BusquedaGlobal {
    pub fn nueva(
        buscador: Arc<dyn Buscador>,
        raiz: PathBuf,
        sin_guardar: SinGuardar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let campo = cx.new(|cx| CampoConsulta::nuevo(window, cx));
        let lista = cx.new(|cx| Lista::nueva(raiz.clone(), cx));
        Self {
            _suscripciones: [
                cx.subscribe_in(&campo, window, |este, _, evento, window, cx| match evento {
                    EventoConsulta::Cambio => este.buscar(cx),
                    // Desde ahí se recorren los resultados con las flechas.
                    EventoConsulta::Ir { .. } => {
                        este.lista.update(cx, |lista, cx| lista.enfocar(window, cx));
                    }
                    EventoConsulta::Reemplazar => este.pedir_reemplazo(cx),
                }),
                cx.subscribe_in(&lista, window, |este, _, evento, window, cx| match evento {
                    EventoLista::Abrir { ruta, rango } => {
                        cx.emit(EventoBusqueda::Abrir { ruta: ruta.clone(), rango: rango.clone() })
                    }
                    EventoLista::Salir => {
                        este.campo.update(cx, |campo, cx| campo.enfocar(None, window, cx));
                    }
                }),
            ],
            lista,
            campo,
            buscador,
            raiz,
            sin_guardar,
            buscando: false,
            limitado: false,
            cancelacion: Cancelacion::default(),
            _busqueda: Task::ready(()),
        }
    }

    /// Lanza la búsqueda. Los resultados anteriores se ven hasta que llegan los nuevos.
    pub fn buscar(&mut self, cx: &mut Context<Self>) {
        self.cancelacion.cancelar();
        let Ok(Some(patron)) = self.campo.read(cx).patron() else {
            self._busqueda = Task::ready(());
            self.buscando = false;
            self.limitado = false;
            self.lista.update(cx, |lista, cx| lista.poner(vec![], cx));
            return cx.notify();
        };
        let cancelacion = Cancelacion::default();
        self.cancelacion = cancelacion.clone();
        self.buscando = true;
        cx.notify();
        let (buscador, raiz) = (self.buscador.clone(), self.raiz.clone());
        self._busqueda = cx.spawn(async move |este, cx| {
            cx.background_executor().timer(PAUSA).await;
            let Ok(editados) = este.update(cx, |este, cx| (este.sin_guardar)(cx)) else { return };
            let (enviar, recibir) = smol::channel::bounded(64);
            cx.background_spawn(smol::unblock(move || {
                let omitir: HashSet<_> = editados.iter().map(|(r, _)| r.clone()).collect();
                let total = AtomicUsize::new(0);
                let hallar = |archivo: ArchivoHallado| {
                    let antes = total.fetch_add(archivo.lineas.len(), Ordering::Relaxed);
                    antes < MAXIMO && enviar.send_blocking(archivo).is_ok()
                };
                for (ruta, texto) in editados {
                    let lineas = lineas_halladas(&texto, &patron);
                    if !lineas.is_empty() && !hallar(ArchivoHallado { ruta, lineas }) {
                        return;
                    }
                }
                buscador.buscar(&raiz, &patron, &cancelacion, &|archivo| {
                    omitir.contains(&archivo.ruta) || hallar(archivo)
                });
            }))
            .detach();
            let mut nuevos = vec![];
            let mut total = 0;
            let mut primera = true;
            while let Ok(archivo) = recibir.recv().await {
                nuevos.push(archivo);
                // Se juntan los que ya estén listos para no redibujar por cada archivo.
                while let Ok(archivo) = recibir.try_recv() {
                    nuevos.push(archivo);
                }
                let lote = std::mem::take(&mut nuevos);
                total += lote.iter().map(|a| a.lineas.len()).sum::<usize>();
                let seguir = este.update(cx, |este, cx| {
                    let lote = lote.into_iter().map(Grupo::from).collect();
                    este.lista.update(cx, |lista, cx| {
                        if std::mem::take(&mut primera) {
                            lista.poner(lote, cx);
                        } else {
                            lista.agregar(lote, cx);
                        }
                    });
                    cx.notify();
                });
                if seguir.is_err() {
                    return;
                }
            }
            _ = este.update(cx, |este, cx| {
                if primera {
                    este.lista.update(cx, |lista, cx| lista.poner(vec![], cx));
                }
                este.buscando = false;
                este.limitado = total >= MAXIMO;
                cx.notify();
            });
        });
    }

    /// Archivos y coincidencias. `None` mientras busca.
    #[cfg(test)]
    pub fn cuenta(&self, cx: &App) -> Option<(usize, usize)> {
        let lista = self.lista.read(cx);
        (!self.buscando).then(|| (lista.grupos().len(), lista.total()))
    }

    fn pedir_reemplazo(&mut self, cx: &mut Context<Self>) {
        // Con una búsqueda a medias no se sabría qué se va a cambiar.
        let lista = self.lista.read(cx);
        if self.buscando || lista.grupos().is_empty() {
            return;
        }
        let campo = self.campo.read(cx);
        if let Ok(Some(patron)) = campo.patron() {
            cx.emit(EventoBusqueda::Reemplazar {
                patron: Box::new(patron),
                nuevo: campo.nuevo_texto(cx),
                rutas: lista.grupos().iter().map(|g| g.ruta.clone()).collect(),
                cambios: lista.total(),
            });
        }
    }
}

impl Render for BusquedaGlobal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().busqueda;
        let con_reemplazo = self.campo.read(cx).ver_reemplazo;
        let hay_consulta = matches!(self.campo.read(cx).patron(), Ok(Some(_)));
        let (archivos, total) = {
            let lista = self.lista.read(cx);
            (lista.grupos().len(), lista.total())
        };
        let estado = if self.buscando && archivos == 0 {
            textos.buscando.to_owned()
        } else if self.limitado {
            rellenar(textos.limitado, &[("n", &MAXIMO.to_string())])
        } else if archivos == 0 {
            if hay_consulta { textos.nada.to_owned() } else { String::new() }
        } else {
            let datos = [("n", &*total.to_string()), ("archivos", &*archivos.to_string())];
            rellenar(textos.resumen, &datos)
        };
        v_flex()
            .id("busqueda-global")
            .size_full()
            .child(
                h_flex()
                    .p_2()
                    .gap_1()
                    .items_start()
                    .child(
                        Button::new("ver-reemplazo")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Replace)
                            .tooltip(textos.mostrar_reemplazo)
                            .selected(con_reemplazo)
                            .on_click(cx.listener(|este, _, _, cx| {
                                este.campo.update(cx, |campo, cx| {
                                    campo.ver_reemplazo = !campo.ver_reemplazo;
                                    cx.notify();
                                });
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1().min_w_0().child(self.campo.clone())),
            )
            .child(
                h_flex()
                    .px_3()
                    .pb_1()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(tema::texto_suave())
                            .child(estado),
                    )
                    .when(con_reemplazo, |este| {
                        este.child(
                            Button::new("reemplazar-en-proyecto")
                                .ghost()
                                .xsmall()
                                .label(textos.todos)
                                .disabled(self.buscando || archivos == 0)
                                .on_click(cx.listener(|este, _, _, cx| este.pedir_reemplazo(cx))),
                        )
                    }),
            )
            .child(div().flex_1().min_h_0().child(self.lista.clone()))
    }
}
