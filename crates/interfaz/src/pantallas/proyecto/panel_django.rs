//! Panel con las órdenes, las aplicaciones y los paquetes de un proyecto de Django.

use std::path::PathBuf;

use codia_aplicacion::{ProyectoDjango, leer_django};
use codia_dominio::{INTEGRACIONES, Integracion, normalizar_paquete};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        tooltip::Tooltip,
        v_flex,
    },
    prelude::*,
    *,
};

use super::filas::{FILA, Filas, suave};
use crate::{acciones::Volver, servicios::Servicios, tema, textos::t};

const SERVIDOR: &str = "runserver";
/// Las que se usan a diario. Las demás salen de `manage.py help`.
pub const ORDENES: [&str; 6] =
    [SERVIDOR, "makemigrations", "migrate", "createsuperuser", "shell", "check"];
const CELERY: &str = "celery";

/// Procesos que se quedan funcionando mientras se trabaja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Servicio {
    Servidor,
    Worker,
    Beat,
}

impl Servicio {
    pub const TODOS: [Self; 3] = [Self::Servidor, Self::Worker, Self::Beat];

    /// También es el título de su terminal.
    pub fn orden(self) -> &'static str {
        match self {
            Self::Servidor => SERVIDOR,
            Self::Worker => "worker",
            Self::Beat => "beat",
        }
    }

    fn descripcion(self) -> &'static str {
        match self {
            Self::Servidor => t().django.servidor,
            Self::Worker => t().django.worker,
            Self::Beat => t().django.beat,
        }
    }
}

pub enum EventoDjango {
    Orden { orden: &'static str, depurar: bool },
    OtraOrden,
    NuevaApp,
    Abrir(PathBuf),
    Agregar(String),
    Configurar(&'static Integracion),
    Iniciar(Servicio),
    IniciarTodo,
    DetenerTodo,
    Detener(&'static str),
    Salir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paquete {
    pub nombre: String,
    pub version: String,
}

impl Paquete {
    fn integracion(&self) -> Option<&'static Integracion> {
        let nombre = normalizar_paquete(&self.nombre);
        INTEGRACIONES.iter().find(|i| i.paquete == nombre)
    }
}

#[derive(Clone, Copy)]
enum Fila {
    Titulo(&'static str),
    Orden(&'static str),
    OtraOrden,
    Servicio(Servicio),
    Todo,
    App(usize),
    NuevaApp,
    Paquete(usize),
}

pub struct PanelDjango {
    servicios: Servicios,
    raiz: PathBuf,
    pub proyecto: Option<ProyectoDjango>,
    paquetes: Vec<Paquete>,
    /// Títulos de los programas que están funcionando.
    en_marcha: Vec<String>,
    filas: Vec<Fila>,
    recorrido: Filas,
    _lectura: Task<()>,
}

impl EventEmitter<EventoDjango> for PanelDjango {}

impl Focusable for PanelDjango {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.recorrido.foco.clone()
    }
}

impl PanelDjango {
    pub fn nuevo(servicios: Servicios, raiz: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            servicios,
            raiz,
            proyecto: None,
            paquetes: vec![],
            en_marcha: vec![],
            filas: vec![],
            recorrido: Filas::nuevas(cx),
            _lectura: Task::ready(()),
        }
    }

    /// Vuelve a mirar los archivos. La tarea termina cuando el panel ya está al día.
    pub fn leer(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let (servicios, raiz) = (self.servicios.clone(), self.raiz.clone());
        cx.spawn(async move |este, cx| {
            let leido = smol::unblock(move || {
                leer_django(&*servicios.archivos, &*servicios.buscador, &raiz)
            })
            .await;
            _ = este.update(cx, |este, cx| {
                if este.proyecto != leido {
                    este.proyecto = leido;
                    este.ordenar_filas(cx);
                }
            });
        })
    }

    /// Como `leer`, sin esperar. Varios cambios seguidos se atienden una sola vez.
    pub fn releer(&mut self, cx: &mut Context<Self>) {
        self._lectura = self.leer(cx);
    }

    pub fn poner(
        &mut self,
        paquetes: Vec<Paquete>,
        en_marcha: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.paquetes != paquetes || self.en_marcha != en_marcha {
            (self.paquetes, self.en_marcha) = (paquetes, en_marcha);
            self.ordenar_filas(cx);
        }
    }

    pub fn con_celery(&self) -> bool {
        self.paquetes.iter().any(|p| normalizar_paquete(&p.nombre) == CELERY)
    }

    fn ordenar_filas(&mut self, cx: &mut Context<Self>) {
        let textos = &t().django;
        let mut filas = vec![Fila::Titulo(textos.ordenes)];
        filas.extend(ORDENES.map(Fila::Orden));
        filas.push(Fila::OtraOrden);
        if self.con_celery() {
            filas.push(Fila::Titulo(textos.servicios));
            filas.extend([Servicio::Worker, Servicio::Beat].map(Fila::Servicio));
            filas.push(Fila::Todo);
        }
        filas.push(Fila::Titulo(textos.aplicaciones));
        filas.extend((0..self.proyecto.as_ref().map_or(0, |p| p.apps.len())).map(Fila::App));
        filas.push(Fila::NuevaApp);
        if !self.paquetes.is_empty() {
            filas.push(Fila::Titulo(textos.paquetes));
            filas.extend((0..self.paquetes.len()).map(Fila::Paquete));
        }
        self.filas = filas;
        self.recorrido.ajustar(self.filas.len());
        cx.notify();
    }

    fn funciona(&self, titulo: &str) -> bool {
        self.en_marcha.iter().any(|t| t == titulo)
    }

    /// Alguno de los que inicia «Iniciar todo».
    fn algo_funciona(&self) -> bool {
        Servicio::TODOS.iter().any(|s| self.funciona(s.orden()))
    }

    fn sin_configurar(&self, paquete: &Paquete) -> Option<&'static Integracion> {
        let proyecto = self.proyecto.as_ref()?;
        paquete.integracion().filter(|i| !proyecto.configurados.contains(&i.paquete))
    }

    /// Lo que hace pulsar una fila.
    fn usar(&self, fila: Fila, cx: &mut Context<Self>) {
        let evento = match fila {
            Fila::Titulo(_) => return,
            Fila::Orden(orden) => EventoDjango::Orden { orden, depurar: false },
            Fila::OtraOrden => EventoDjango::OtraOrden,
            Fila::Servicio(servicio) => EventoDjango::Iniciar(servicio),
            Fila::Todo if self.algo_funciona() => EventoDjango::DetenerTodo,
            Fila::Todo => EventoDjango::IniciarTodo,
            Fila::NuevaApp => EventoDjango::NuevaApp,
            Fila::App(i) => {
                let Some(app) = self.proyecto.as_ref().and_then(|p| p.apps.get(i)) else { return };
                EventoDjango::Abrir(app.carpeta.join("apps.py"))
            }
            Fila::Paquete(i) => match self.paquetes.get(i).and_then(Paquete::integracion) {
                Some(integracion) => EventoDjango::Configurar(integracion),
                None => return,
            },
        };
        cx.emit(evento);
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let tecla = evento.keystroke.key.as_str();
        if evento.keystroke.modifiers.modified() {
            return;
        }
        if matches!(tecla, "enter" | "space") {
            if let Some(fila) = self.filas.get(self.recorrido.elegida) {
                self.usar(*fila, cx);
            }
        } else if !self.recorrido.mover(tecla, self.filas.len()) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn fila(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().django;
        let fila = self.filas[n];
        if let Fila::Titulo(titulo) = fila {
            return div()
                .h(px(26.))
                .px_2()
                .flex()
                .items_end()
                .text_xs()
                .font_semibold()
                .text_color(tema::texto_suave())
                .child(titulo)
                .into_any_element();
        }
        let base =
            self.recorrido.fila(n, 0, window).on_click(cx.listener(move |este, _, _, cx| {
                este.recorrido.elegida = n;
                este.usar(fila, cx);
                cx.notify();
            }));
        let icono = |icono, color| Icon::new(icono).small().text_color(color);
        let nombre = |texto: String| div().flex_1().min_w_0().truncate().child(texto);
        let detener = |titulo: &'static str| {
            Button::new(("detener", n))
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Square).text_color(tema::peligro()))
                .tooltip(t().acciones.detener)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(EventoDjango::Detener(titulo));
                }))
        };
        match fila {
            Fila::Titulo(_) => base.into_any_element(),
            Fila::Orden(orden) => {
                let funciona = self.funciona(orden);
                base.child(icono(IconName::Play, tema::exito()))
                    .child(nombre(orden.into()))
                    .when(funciona, |f| f.child(detener(orden)))
                    .when(!funciona, |f| {
                        f.child(
                            div().invisible().group_hover(FILA, |d| d.visible()).child(
                                Button::new(("depurar", n))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Bug)
                                    .tooltip(t().acciones.depurar)
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        cx.emit(EventoDjango::Orden { orden, depurar: true });
                                    })),
                            ),
                        )
                    })
                    .into_any_element()
            }
            Fila::OtraOrden => base
                .child(icono(IconName::Terminal, tema::texto_suave()))
                .child(nombre(t().acciones.otra_orden.into()))
                .into_any_element(),
            Fila::Servicio(servicio) => {
                let orden = servicio.orden();
                base.child(icono(IconName::Play, tema::exito()))
                    .child(nombre(orden.into()))
                    .map(|f| match self.funciona(orden) {
                        true => f.child(detener(orden)),
                        false => f.child(suave(servicio.descripcion())),
                    })
                    .into_any_element()
            }
            Fila::Todo => {
                let (cual, color, texto) = if self.algo_funciona() {
                    (IconName::Square, tema::peligro(), textos.detener_todo)
                } else {
                    (IconName::Play, tema::exito(), textos.iniciar_todo)
                };
                base.child(icono(cual, color)).child(nombre(texto.into())).into_any_element()
            }
            Fila::NuevaApp => base
                .child(icono(IconName::Plus, tema::texto_suave()))
                .child(nombre(t().acciones.nueva_app.into()))
                .into_any_element(),
            Fila::App(i) => {
                let Some(app) = self.proyecto.as_ref().and_then(|p| p.apps.get(i)) else {
                    return base.into_any_element();
                };
                let agregada = app.nombre.clone();
                base.child(icono(IconName::Folder, tema::acento()))
                    .child(nombre(app.nombre.clone()))
                    .when(!app.instalada, |f| {
                        f.child(
                            Button::new(("agregar", n))
                                .ghost()
                                .xsmall()
                                .label(textos.sin_agregar)
                                .text_color(tema::aviso())
                                .tooltip(textos.agregar_app)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(EventoDjango::Agregar(agregada.clone()));
                                })),
                        )
                    })
                    .into_any_element()
            }
            Fila::Paquete(i) => {
                let Some(paquete) = self.paquetes.get(i) else { return base.into_any_element() };
                let falta = self.sin_configurar(paquete).is_some();
                let ayuda = if falta { textos.falta_configurar } else { textos.ver_paquete };
                let (cual, color) = if falta {
                    (IconName::TriangleAlert, tema::aviso())
                } else {
                    (IconName::Package, tema::texto_suave())
                };
                base.when(paquete.integracion().is_some(), |f| {
                    f.tooltip(move |window, cx| Tooltip::new(ayuda).build(window, cx))
                })
                .child(icono(cual, color))
                .child(nombre(paquete.nombre.clone()))
                // Los nombres son largos y el icono ya avisa de que falta algo.
                .when(!falta, |f| f.child(suave(paquete.version.clone())))
                .into_any_element()
            }
        }
    }
}

/// Paquetes que el proyecto pide, sin los que solo están porque otro los necesita.
pub fn paquetes_de(dependencias: &[codia_dominio::Dependencia]) -> Vec<Paquete> {
    let instaladas = dependencias
        .iter()
        .filter_map(|d| Some(Paquete { nombre: d.nombre.clone(), version: d.instalada.clone()? }));
    instaladas.collect()
}

impl Render for PanelDjango {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().django;
        let modulo = self.proyecto.as_ref().map(|p| p.modulo.clone().unwrap_or_default());
        v_flex()
            .id("django")
            .key_context("Django")
            .track_focus(&self.recorrido.foco)
            .on_key_down(cx.listener(Self::al_pulsar))
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoDjango::Salir)))
            .size_full()
            .px_2()
            .pb_2()
            .gap_2()
            .child(div().text_sm().font_semibold().child(textos.titulo))
            .map(|este| match modulo {
                None => este.child(suave(textos.sin_manage)),
                Some(modulo) => este.child(suave(modulo)).child(
                    div().flex_1().min_h_0().child(self.recorrido.lista(
                        self.filas.len(),
                        cx,
                        Self::fila,
                    )),
                ),
            })
    }
}

#[cfg(test)]
impl PanelDjango {
    /// Lo que se lee en cada fila.
    pub fn textos(&self) -> Vec<String> {
        let texto = |fila: &Fila| match *fila {
            Fila::Titulo(titulo) => format!("# {titulo}"),
            Fila::Orden(orden) => orden.to_owned(),
            Fila::OtraOrden => t().acciones.otra_orden.to_owned(),
            Fila::NuevaApp => t().acciones.nueva_app.to_owned(),
            Fila::Servicio(s) => s.orden().to_owned(),
            Fila::Todo if self.algo_funciona() => t().django.detener_todo.to_owned(),
            Fila::Todo => t().django.iniciar_todo.to_owned(),
            Fila::App(i) => {
                let app = &self.proyecto.as_ref().unwrap().apps[i];
                format!("{} {}", app.nombre, if app.instalada { "sí" } else { "no" })
            }
            Fila::Paquete(i) => {
                let falta = self.sin_configurar(&self.paquetes[i]).is_some();
                format!("{}{}", self.paquetes[i].nombre, if falta { " falta" } else { "" })
            }
        };
        self.filas.iter().map(texto).collect()
    }
}
