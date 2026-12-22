//! Panel con las pruebas del proyecto y cómo terminó cada una.

use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use codia_aplicacion::{Cancelacion, FalloPruebas, PedidoPruebas, Relato};
use codia_dominio::{EstadoPrueba, MarcoPruebas, Pruebas, Resultado, SucesoPruebas};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        tooltip::Tooltip,
        v_flex,
    },
    prelude::*,
    *,
};

use super::filas::{FILA, Filas, suave};
use crate::{
    acciones::{ProbarFallidas, ProbarTodo, Volver},
    mensajes,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
};

/// Cada cuánto se mira si hay resultados nuevos.
const RITMO: Duration = Duration::from_millis(100);
/// Guardar varios archivos seguidos los busca una sola vez.
const PAUSA: Duration = Duration::from_secs(1);

pub enum EventoPruebas {
    /// La línea empieza en 1.
    Ir(PathBuf, u32),
    Probar(PedidoPruebas),
    PedirConfianza,
    AgregarPytest,
    /// Se eligió otra forma de probar.
    Cambiado,
    Salir,
}

enum Fila {
    /// Un archivo o una clase con sus pruebas.
    Grupo {
        clave: String,
        nombre: String,
        detalle: String,
        suyas: Range<usize>,
        nivel: usize,
    },
    Prueba {
        i: usize,
        nivel: usize,
    },
    /// Por qué falló la de encima.
    Fallo {
        i: usize,
        nivel: usize,
    },
    Ilegible(usize),
}

struct EnCurso {
    terminal: usize,
    /// El programa terminó: solo falta leer lo último que contó.
    acabada: bool,
}

pub struct PanelPruebas {
    servicios: Servicios,
    raiz: PathBuf,
    pub de_confianza: bool,
    pruebas: Pruebas,
    /// La que pidió el usuario. Sin ella se elige según el proyecto.
    pub marco: Option<MarcoPruebas>,
    usado: Option<MarcoPruebas>,
    disponibles: Vec<MarcoPruebas>,
    /// Lo que se ve corresponde a los archivos de ahora.
    vigente: bool,
    descubierto: bool,
    busqueda: Option<Cancelacion>,
    programada: bool,
    fallo: Option<String>,
    en_curso: Option<EnCurso>,
    plegados: HashSet<String>,
    filas: Vec<Fila>,
    recorrido: Filas,
}

impl EventEmitter<EventoPruebas> for PanelPruebas {}

impl Focusable for PanelPruebas {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.recorrido.foco.clone()
    }
}

fn nombre_de(marco: MarcoPruebas) -> &'static str {
    let textos = &t().pruebas;
    match marco {
        MarcoPruebas::Pytest => textos.pytest,
        MarcoPruebas::Unittest => textos.unittest,
        MarcoPruebas::Django => textos.django,
    }
}

/// Icono, color y nombre de un estado.
fn aspecto(estado: &EstadoPrueba) -> (IconName, Hsla, &'static str) {
    let textos = &t().pruebas;
    match estado {
        EstadoPrueba::SinEjecutar => (IconName::Circle, tema::texto_suave(), textos.sin_ejecutar),
        EstadoPrueba::EnEspera => (IconName::Clock, tema::texto_suave(), textos.en_espera),
        EstadoPrueba::EnMarcha => (IconName::LoaderCircle, tema::acento(), textos.en_marcha),
        EstadoPrueba::Terminada { resultado, .. } => match resultado {
            Resultado::Bien => (IconName::CircleCheck, tema::exito(), textos.bien),
            Resultado::Omitida => (IconName::CircleMinus, tema::texto_suave(), textos.omitida),
            Resultado::Mal => (IconName::CircleX, tema::peligro(), textos.mal),
            Resultado::Error => (IconName::TriangleAlert, tema::peligro(), textos.error),
        },
    }
}

impl PanelPruebas {
    pub fn nuevo(servicios: Servicios, raiz: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            servicios,
            raiz,
            de_confianza: false,
            pruebas: Pruebas::default(),
            marco: None,
            usado: None,
            disponibles: vec![],
            vigente: false,
            descubierto: false,
            busqueda: None,
            programada: false,
            fallo: None,
            en_curso: None,
            plegados: HashSet::new(),
            filas: vec![],
            recorrido: Filas::nuevas(cx),
        }
    }

    // Descubrir ---------------------------------------------------------------------------

    /// Busca las pruebas. Importa los archivos: solo se hace en un proyecto de confianza.
    pub fn descubrir(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if !self.de_confianza {
            return Task::ready(());
        }
        if let Some(anterior) = self.busqueda.take() {
            anterior.cancelar();
        }
        let cancelacion = Cancelacion::default();
        self.busqueda = Some(cancelacion.clone());
        self.vigente = true;
        cx.notify();
        let (probar, raiz, marco) = (self.servicios.probar.clone(), self.raiz.clone(), self.marco);
        cx.spawn(async move |este, cx| {
            let nuestra = cancelacion.clone();
            let hallado = smol::unblock(move || probar.descubrir(&raiz, marco, &cancelacion)).await;
            _ = este.update(cx, |este, cx| {
                // Otra búsqueda más reciente ocupa su lugar.
                if nuestra.cancelada() {
                    return;
                }
                este.busqueda = None;
                este.descubierto = true;
                este.fallo = None;
                match hallado {
                    Ok(hallado) => {
                        este.usado = hallado.marco;
                        este.disponibles = hallado.disponibles;
                        este.pruebas.descubrir(hallado.pruebas, hallado.ilegibles);
                    }
                    Err(FalloPruebas::Cancelado) => {}
                    Err(fallo) => {
                        este.vigente = false;
                        este.fallo = Some(mensajes::pruebas(&fallo));
                    }
                }
                este.ordenar(cx);
            });
        })
    }

    /// Las busca si nunca se hizo o si el código cambió.
    pub fn poner_al_dia(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if self.vigente && self.busqueda.is_none() {
            return Task::ready(());
        }
        self.descubrir(cx)
    }

    /// El código cambió. Si se están viendo, se buscan otra vez.
    pub fn caducar(&mut self, a_la_vista: bool, cx: &mut Context<Self>) {
        self.vigente = false;
        if !a_la_vista || std::mem::replace(&mut self.programada, true) {
            return;
        }
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(PAUSA).await;
            _ = este.update(cx, |este, cx| {
                este.programada = false;
                este.poner_al_dia(cx).detach();
            });
        })
        .detach();
    }

    pub fn usar_marco(&mut self, marco: Option<MarcoPruebas>, cx: &mut Context<Self>) {
        self.marco = marco;
        // Los identificadores de cada uno son distintos.
        self.pruebas = Pruebas::default();
        self.ordenar(cx);
        self.descubrir(cx).detach();
        cx.emit(EventoPruebas::Cambiado);
    }

    pub fn en_linea(&self, archivo: &Path, linea: u32) -> Vec<String> {
        self.pruebas.en_linea(archivo, linea)
    }

    pub fn fallidas(&self) -> Vec<String> {
        self.pruebas.fallidas()
    }

    // Ejecutar ----------------------------------------------------------------------------

    fn probar(&self, pruebas: Vec<String>, depurar: bool, cx: &mut Context<Self>) {
        cx.emit(EventoPruebas::Probar(self.pedido(pruebas, depurar)));
    }

    pub fn pedido(&self, pruebas: Vec<String>, depurar: bool) -> PedidoPruebas {
        // Con el marco que las descubrió: sus identificadores son los suyos.
        PedidoPruebas { descubrir: false, marco: self.usado.or(self.marco), pruebas, depurar }
    }

    /// Va mostrando lo que cuenta una ejecución que ya está en una terminal.
    pub fn seguir(
        &mut self,
        terminal: usize,
        elegidas: &[String],
        relato: Box<dyn Relato>,
        cx: &mut Context<Self>,
    ) {
        self.en_curso = Some(EnCurso { terminal, acabada: false });
        self.pruebas.terminar();
        self.pruebas.preparar(elegidas);
        self.ordenar(cx);
        let relato = Arc::new(Mutex::new(relato));
        cx.spawn(async move |este, cx| {
            loop {
                cx.background_executor().timer(RITMO).await;
                // Antes de leer: lo que se escriba después de esto se lee en otra vuelta.
                let Ok(Some(acabada)) = este.read_with(cx, |este, _| {
                    este.en_curso.as_ref().filter(|e| e.terminal == terminal).map(|e| e.acabada)
                }) else {
                    return;
                };
                let relato = relato.clone();
                let sucesos = smol::unblock(move || {
                    relato.lock().unwrap_or_else(PoisonError::into_inner).nuevos()
                })
                .await;
                _ = este.update(cx, |este, cx| este.contar(terminal, sucesos, acabada, cx));
                if acabada {
                    return;
                }
            }
        })
        .detach();
    }

    fn contar(
        &mut self,
        terminal: usize,
        sucesos: Vec<SucesoPruebas>,
        acabada: bool,
        cx: &mut Context<Self>,
    ) {
        if self.en_curso.as_ref().is_none_or(|e| e.terminal != terminal) {
            return;
        }
        if sucesos.is_empty() && !acabada {
            return;
        }
        for suceso in sucesos {
            self.pruebas.aplicar(suceso);
        }
        if acabada {
            self.en_curso = None;
            self.pruebas.terminar();
        }
        self.ordenar(cx);
    }

    /// El programa de una terminal terminó o se cerró.
    pub fn terminar(&mut self, terminal: usize) {
        if let Some(en_curso) = self.en_curso.as_mut().filter(|e| e.terminal == terminal) {
            en_curso.acabada = true;
        }
    }

    // Filas -------------------------------------------------------------------------------

    fn ordenar(&mut self, cx: &mut Context<Self>) {
        self.filas.clear();
        self.filas.extend((0..self.pruebas.ilegibles.len()).map(Fila::Ilegible));
        let lista = self.pruebas.lista();
        let mut i = 0;
        for del_archivo in lista.chunk_by(|(a, _), (b, _)| a.archivo == b.archivo) {
            let archivo = &del_archivo[0].0.archivo;
            let relativa = archivo.strip_prefix(&self.raiz).unwrap_or(archivo);
            let clave = relativa.to_string_lossy().into_owned();
            let plegado = self.plegados.contains(&clave);
            let texto = |parte: Option<&std::ffi::OsStr>| {
                parte.unwrap_or_default().to_string_lossy().into_owned()
            };
            self.filas.push(Fila::Grupo {
                nombre: texto(relativa.file_name()),
                detalle: texto(relativa.parent().map(Path::as_os_str)),
                suyas: i..i + del_archivo.len(),
                nivel: 0,
                clave: clave.clone(),
            });
            for de_la_clase in del_archivo.chunk_by(|(a, _), (b, _)| a.clases == b.clases) {
                let suyas = i..i + de_la_clase.len();
                i = suyas.end;
                if plegado {
                    continue;
                }
                let clases = &de_la_clase[0].0.clases;
                let mut nivel = 1;
                if !clases.is_empty() {
                    let nombre = clases.join(".");
                    let clave = format!("{clave}:{nombre}");
                    let plegada = self.plegados.contains(&clave);
                    let suyas = suyas.clone();
                    self.filas.push(Fila::Grupo {
                        clave,
                        nombre,
                        detalle: String::new(),
                        suyas,
                        nivel: 1,
                    });
                    if plegada {
                        continue;
                    }
                    nivel = 2;
                }
                for i in suyas {
                    self.filas.push(Fila::Prueba { i, nivel });
                    if let EstadoPrueba::Terminada { fallo: Some(_), .. } = &lista[i].1 {
                        self.filas.push(Fila::Fallo { i, nivel: nivel + 1 });
                    }
                }
            }
        }
        self.recorrido.ajustar(self.filas.len());
        cx.notify();
    }

    fn plegar(&mut self, clave: String, plegar: Option<bool>, cx: &mut Context<Self>) {
        if plegar.unwrap_or(!self.plegados.contains(&clave)) {
            self.plegados.insert(clave);
        } else {
            self.plegados.remove(&clave);
        }
        self.ordenar(cx);
    }

    fn usar(&mut self, n: usize, cx: &mut Context<Self>) {
        self.recorrido.elegida = n;
        cx.notify();
        let lugar = match self.filas.get(n) {
            Some(Fila::Grupo { clave, .. }) => return self.plegar(clave.clone(), None, cx),
            Some(Fila::Prueba { i, .. }) => {
                let prueba = &self.pruebas.lista()[*i].0;
                Some((prueba.archivo.clone(), prueba.linea.unwrap_or(1)))
            }
            Some(Fila::Fallo { i, .. }) => match &self.pruebas.lista()[*i] {
                (prueba, EstadoPrueba::Terminada { fallo: Some(fallo), .. }) => {
                    // Sin saber dónde falló, al menos se ve la prueba.
                    let suyo = (prueba.archivo.clone(), prueba.linea.unwrap_or(1));
                    Some(fallo.lugar.clone().unwrap_or(suyo))
                }
                _ => None,
            },
            Some(Fila::Ilegible(i)) => self.pruebas.ilegibles[*i].lugar.clone(),
            None => None,
        };
        if let Some((ruta, linea)) = lugar {
            cx.emit(EventoPruebas::Ir(ruta, linea));
        }
    }

    /// Las pruebas de una fila.
    fn de_la_fila(&self, n: usize) -> Vec<String> {
        let rango = match self.filas.get(n) {
            Some(Fila::Grupo { suyas, .. }) => suyas.clone(),
            Some(Fila::Prueba { i, .. } | Fila::Fallo { i, .. }) => *i..i + 1,
            _ => return vec![],
        };
        self.pruebas.lista()[rango].iter().map(|(p, _)| p.id.clone()).collect()
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let n = self.recorrido.elegida;
        match evento.keystroke.key.as_str() {
            tecla if self.recorrido.mover(tecla, self.filas.len()) => {}
            tecla @ ("left" | "right") => {
                if let Some(Fila::Grupo { clave, .. }) = self.filas.get(n) {
                    self.plegar(clave.clone(), Some(tecla == "left"), cx);
                }
            }
            "enter" => self.usar(n, cx),
            "space" => {
                let elegidas = self.de_la_fila(n);
                if !elegidas.is_empty() {
                    self.probar(elegidas, evento.keystroke.modifiers.shift, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    // Dibujo ------------------------------------------------------------------------------

    fn botones(&self, n: usize, nombre: &str, cx: &mut Context<Self>) -> Div {
        let textos = &t().pruebas;
        let boton = |id: &'static str, icono, texto: &'static str, depurar: bool| {
            let nombre = rellenar(texto, &[("nombre", nombre)]);
            Button::new((id, n)).ghost().xsmall().icon(icono).tooltip(nombre).on_click(cx.listener(
                move |este, _, _, cx| {
                    cx.stop_propagation();
                    este.probar(este.de_la_fila(n), depurar, cx);
                },
            ))
        };
        h_flex()
            .flex_none()
            .when(n != self.recorrido.elegida, |b| b.invisible().group_hover(FILA, |b| b.visible()))
            .child(boton("probar", IconName::Play, textos.probar_una, false))
            .child(boton("depurar-prueba", IconName::Bug, textos.depurar_una, true))
    }

    fn fila(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let nivel = match &self.filas[n] {
            Fila::Grupo { nivel, .. } | Fila::Prueba { nivel, .. } | Fila::Fallo { nivel, .. } => {
                *nivel
            }
            Fila::Ilegible(_) => 0,
        };
        let base = self
            .recorrido
            .fila(n, nivel, window)
            .on_click(cx.listener(move |este, _, _, cx| este.usar(n, cx)));
        let icono = |estado: &EstadoPrueba| {
            let (icono, color, texto) = aspecto(estado);
            div()
                .id(("estado", n))
                .flex_none()
                .tooltip(move |window, cx| Tooltip::new(texto).build(window, cx))
                .child(Icon::new(icono).small().text_color(color))
        };
        let nombre = |texto: &str| div().flex_1().min_w_0().truncate().child(texto.to_owned());
        let explicado = |fila: Stateful<Div>, mensaje: &str, color: Hsla| {
            let completo = SharedString::from(mensaje.to_owned());
            fila.child(
                nombre(mensaje.lines().find(|l| !l.trim().is_empty()).unwrap_or_default())
                    .text_xs()
                    .text_color(color),
            )
            .tooltip(move |window, cx| Tooltip::new(completo.clone()).build(window, cx))
            .into_any_element()
        };
        match &self.filas[n] {
            Fila::Grupo { clave, nombre: texto, detalle, suyas, .. } => {
                let resumen =
                    Pruebas::resumir(self.pruebas.lista()[suyas.clone()].iter().map(|(_, e)| e));
                let flecha = if self.plegados.contains(clave) {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                };
                base.child(Icon::new(flecha).small().text_color(tema::texto_suave()))
                    .child(icono(&resumen.estado()))
                    .child(div().flex_none().max_w_full().truncate().child(texto.clone()))
                    .child(suave(detalle.clone()).flex_1().min_w_0().truncate())
                    .child(self.botones(n, texto, cx))
                    .into_any_element()
            }
            Fila::Prueba { i, .. } => {
                let (prueba, estado) = &self.pruebas.lista()[*i];
                let segundos = match estado {
                    EstadoPrueba::Terminada { segundos, .. } if *segundos >= 0.01 => {
                        let cifra = format!("{segundos:.2}").replace('.', ",");
                        Some(rellenar(t().pruebas.segundos, &[("n", &cifra)]))
                    }
                    _ => None,
                };
                // Donde los grupos tienen la flecha, para que se vea qué va dentro de qué.
                base.child(div().flex_none().size_3p5())
                    .child(icono(estado))
                    .child(nombre(&prueba.nombre))
                    .children(segundos.map(suave))
                    .child(self.botones(n, &prueba.nombre, cx))
                    .into_any_element()
            }
            Fila::Fallo { i, .. } => match &self.pruebas.lista()[*i].1 {
                EstadoPrueba::Terminada { fallo: Some(fallo), resultado, .. } => {
                    let color = if *resultado == Resultado::Omitida {
                        tema::texto_suave()
                    } else {
                        tema::peligro()
                    };
                    explicado(base.child(div().flex_none().size_3p5()), &fallo.mensaje, color)
                }
                _ => base.into_any_element(),
            },
            Fila::Ilegible(i) => {
                let fallo = &self.pruebas.ilegibles[*i];
                let archivo = fallo.lugar.as_ref().and_then(|(ruta, _)| ruta.file_name());
                let archivo = archivo.unwrap_or_default().to_string_lossy().into_owned();
                let base = base
                    .child(Icon::new(IconName::TriangleAlert).small().text_color(tema::peligro()))
                    .child(div().flex_none().child(archivo));
                explicado(base, &fallo.mensaje, tema::peligro())
            }
        }
    }

    fn herramientas(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().pruebas;
        let este = cx.entity();
        let elegido = self.marco;
        let disponibles = self.disponibles.clone();
        let hay = !self.pruebas.esta_vacio();
        h_flex()
            .gap_1()
            .child(
                Button::new("probar-todo")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Play).text_color(tema::exito()))
                    .tooltip_with_action(t().acciones.probar_todo, &ProbarTodo, None)
                    .accessibility_label(t().acciones.probar_todo)
                    .disabled(!hay)
                    .on_click(cx.listener(|este, _, _, cx| este.probar(vec![], false, cx))),
            )
            .child(
                Button::new("probar-fallidas")
                    .ghost()
                    .small()
                    .icon(IconName::ListRestart)
                    .tooltip_with_action(t().acciones.probar_fallidas, &ProbarFallidas, None)
                    .accessibility_label(t().acciones.probar_fallidas)
                    .disabled(self.pruebas.resumen().mal == 0)
                    .on_click(cx.listener(|este, _, _, cx| {
                        este.probar(este.fallidas(), false, cx);
                    })),
            )
            .child(
                Button::new("buscar-pruebas")
                    .ghost()
                    .small()
                    .icon(IconName::RefreshCw)
                    .tooltip(textos.buscar)
                    .accessibility_label(textos.buscar)
                    .on_click(cx.listener(|este, _, _, cx| este.descubrir(cx).detach())),
            )
            .child(div().flex_1())
            .child(
                Button::new("marco-pruebas")
                    .ghost()
                    .small()
                    .label(self.usado.or(self.marco).map_or(textos.automatico, nombre_de))
                    .dropdown_caret(true)
                    .tooltip(textos.elegir_marco)
                    .dropdown_menu(move |menu, _, _| {
                        let opcion = |marco: Option<MarcoPruebas>| {
                            let este = este.clone();
                            PopupMenuItem::new(marco.map_or(textos.automatico, nombre_de))
                                .checked(marco == elegido)
                                .on_click(move |_, _, cx| {
                                    este.update(cx, |este, cx| este.usar_marco(marco, cx));
                                })
                        };
                        disponibles
                            .iter()
                            .fold(menu.item(opcion(None)), |menu, m| menu.item(opcion(Some(*m))))
                    }),
            )
    }

    /// Lo que hay que saber además de la lista.
    fn estado(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().pruebas;
        let aviso = |texto: String| div().text_sm().text_color(tema::texto_suave()).child(texto);
        let boton = |id: &'static str, texto| Button::new(id).outline().small().label(texto);
        let resumen = self.pruebas.resumen();
        let base = v_flex().gap_2();
        if !self.de_confianza {
            return base.child(aviso(textos.sin_confianza.into())).child(
                boton("confiar-pruebas", t().codigo.decidir)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoPruebas::PedirConfianza))),
            );
        }
        if let Some(fallo) = &self.fallo {
            return base.child(
                div()
                    .id("fallo-pruebas")
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .text_sm()
                    .text_color(tema::aviso())
                    .child(fallo.clone()),
            );
        }
        if !self.descubierto || (self.busqueda.is_some() && resumen.total == 0) {
            return base.child(aviso(textos.buscando.into()));
        }
        if resumen.total == 0 && self.pruebas.ilegibles.is_empty() {
            let sin_pytest = !self.disponibles.contains(&MarcoPruebas::Pytest)
                && !self.disponibles.contains(&MarcoPruebas::Django);
            return base.child(aviso(textos.ninguna.into())).when(sin_pytest, |este| {
                este.child(
                    boton("agregar-pytest", textos.agregar_pytest)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoPruebas::AgregarPytest))),
                )
            });
        }
        let datos = [
            ("total", resumen.total),
            ("bien", resumen.bien),
            ("mal", resumen.mal),
            ("omitidas", resumen.omitidas),
            ("hechas", resumen.total - resumen.en_curso),
        ]
        .map(|(clave, n)| (clave, n.to_string()));
        let datos = datos.each_ref().map(|(clave, n)| (*clave, n.as_str()));
        let texto = if resumen.en_curso > 0 {
            textos.probando
        } else if resumen.bien + resumen.mal + resumen.omitidas > 0 {
            textos.resumen
        } else {
            textos.halladas
        };
        base.child(aviso(rellenar(texto, &datos)))
    }
}

impl Render for PanelPruebas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("pruebas")
            .key_context("Pruebas")
            .track_focus(&self.recorrido.foco)
            .on_key_down(cx.listener(Self::al_pulsar))
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoPruebas::Salir)))
            .size_full()
            .px_2()
            .pb_2()
            .gap_2()
            .child(div().text_sm().font_semibold().child(t().pruebas.titulo))
            .child(self.herramientas(cx))
            .child(self.estado(cx))
            .child(div().flex_1().min_h_0().child(self.recorrido.lista(
                self.filas.len(),
                cx,
                Self::fila,
            )))
    }
}

#[cfg(test)]
impl PanelPruebas {
    pub fn en_calma(&self) -> bool {
        self.descubierto && self.busqueda.is_none() && self.en_curso.is_none()
    }

    /// Lo que se lee en cada fila, con su nivel y su estado.
    pub fn textos(&self) -> Vec<String> {
        let lista = self.pruebas.lista();
        let estado = |estado: &EstadoPrueba| match aspecto(estado).2 {
            x if x == t().pruebas.sin_ejecutar => "sin_ejecutar",
            x if x == t().pruebas.bien => "bien",
            x if x == t().pruebas.mal => "mal",
            _ => "en_marcha",
        };
        let texto = |fila: &Fila| match fila {
            Fila::Grupo { nombre, suyas, nivel, .. } => {
                let resumen = Pruebas::resumir(lista[suyas.clone()].iter().map(|(_, e)| e));
                format!("{}{nombre} {}", "  ".repeat(*nivel), estado(&resumen.estado()))
            }
            Fila::Prueba { i, nivel } => {
                format!("{}{} {}", "  ".repeat(*nivel), lista[*i].0.nombre, estado(&lista[*i].1))
            }
            Fila::Fallo { i, nivel } => match &lista[*i].1 {
                EstadoPrueba::Terminada { fallo: Some(f), .. } => {
                    format!("{}{}", "  ".repeat(*nivel), f.mensaje.trim())
                }
                _ => String::new(),
            },
            Fila::Ilegible(i) => self.pruebas.ilegibles[*i].mensaje.clone(),
        };
        self.filas.iter().map(texto).collect()
    }
}
