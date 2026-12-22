use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_aplicacion::{ArchivosProyecto, Elemento, FalloGestion, GestionArchivos};
use codia_dominio::{Lenguaje, validar_nombre, validar_paquete};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable as _,
        input::{Escape, Input, InputEvent, InputState},
        menu::{ContextMenuExt as _, PopupMenuItem},
        scroll::ScrollableElement as _,
        v_flex,
    },
    prelude::*,
    *,
};

use crate::{
    acciones::{Eliminar, NuevaCarpeta, NuevoArchivo, NuevoPaquete, Renombrar},
    mensajes, tema,
    textos::t,
};

const ALTO_FILA: f32 = 26.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nuevo {
    Archivo,
    Carpeta,
    Paquete,
}

#[derive(Clone, PartialEq, Eq)]
enum Accion {
    Crear(Nuevo),
    Renombrar,
}

/// Nombre que se está escribiendo dentro del árbol.
struct Edicion {
    accion: Accion,
    /// Carpeta donde se crea o elemento que se renombra.
    ruta: PathBuf,
    entrada: Entity<InputState>,
    error: Option<String>,
    enviando: bool,
    _suscripcion: Subscription,
}

#[derive(Clone)]
struct Fila {
    /// `None` en la fila donde se escribe un nombre nuevo.
    elemento: Option<Elemento>,
    nivel: usize,
}

pub enum EventoArbol {
    Abrir(PathBuf),
    /// El usuario pidió eliminar. Lo confirma quien conoce los archivos abiertos.
    Eliminar(PathBuf),
    Movido {
        de: PathBuf,
        a: PathBuf,
    },
    Aviso(String),
    /// Cambió qué carpetas están abiertas.
    Carpetas,
}

impl EventEmitter<EventoArbol> for Arbol {}

/// Archivos del proyecto. Solo lee las carpetas que el usuario abre.
/// Qué cambió en un elemento según Git. La mayor es la que más atención pide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marca {
    Nuevo,
    Cambiado,
    Conflicto,
}

pub struct Arbol {
    archivos: Arc<dyn ArchivosProyecto>,
    gestion: Arc<GestionArchivos>,
    raiz: PathBuf,
    contenido: HashMap<PathBuf, Vec<Elemento>>,
    abiertas: HashSet<PathBuf>,
    filas: Vec<Fila>,
    seleccion: Option<PathBuf>,
    marcas: HashMap<PathBuf, Marca>,
    /// Elemento que se mostrará en cuanto se lean sus carpetas.
    por_revelar: Option<PathBuf>,
    edicion: Option<Edicion>,
    lista: UniformListScrollHandle,
    foco: FocusHandle,
}

/// Lo que se arrastra dentro del árbol.
#[derive(Clone)]
struct Arrastre(PathBuf);

impl Render for Arrastre {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(tema::menu())
            .text_sm()
            .text_color(tema::texto())
            .child(nombre(&self.0))
    }
}

pub fn nombre(ruta: &Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}

/// Ruta equivalente después de mover `de` a `a`. `None` si no estaba dentro.
pub fn trasladada(ruta: &Path, de: &Path, a: &Path) -> Option<PathBuf> {
    let resto = ruta.strip_prefix(de).ok()?;
    Some(if resto.as_os_str().is_empty() { a.to_owned() } else { a.join(resto) })
}

impl Focusable for Arbol {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Arbol {
    pub fn nuevo(
        archivos: Arc<dyn ArchivosProyecto>,
        gestion: Arc<GestionArchivos>,
        raiz: PathBuf,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut arbol = Self {
            archivos,
            gestion,
            contenido: HashMap::new(),
            abiertas: HashSet::from([raiz.clone()]),
            filas: vec![],
            marcas: HashMap::new(),
            seleccion: None,
            por_revelar: None,
            edicion: None,
            lista: UniformListScrollHandle::new(),
            foco: cx.focus_handle(),
            raiz,
        };
        arbol.leer(vec![arbol.raiz.clone()], cx);
        arbol
    }

    /// Carpetas abiertas, sin contar la raíz.
    pub fn carpetas_abiertas(&self) -> Vec<PathBuf> {
        let mut carpetas: Vec<_> =
            self.abiertas.iter().filter(|c| **c != self.raiz).cloned().collect();
        carpetas.sort();
        carpetas
    }

    pub fn restaurar(&mut self, carpetas: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.abiertas.extend(carpetas.iter().cloned());
        self.leer(carpetas, cx);
    }

    // Lectura -----------------------------------------------------------------------------

    fn leer(&mut self, carpetas: Vec<PathBuf>, cx: &mut Context<Self>) {
        if carpetas.is_empty() {
            return;
        }
        let archivos = self.archivos.clone();
        cx.spawn(async move |este, cx| {
            let leidas = smol::unblock(move || {
                carpetas
                    .into_iter()
                    .map(|c| {
                        let contenido = archivos.listar(&c);
                        (c, contenido)
                    })
                    .collect::<Vec<_>>()
            })
            .await;
            _ = este.update(cx, |este, cx| {
                for (carpeta, contenido) in leidas {
                    match contenido {
                        Ok(contenido) => _ = este.contenido.insert(carpeta, contenido),
                        Err(fallo) => {
                            // Es normal que una carpeta abierta desaparezca.
                            if carpeta.exists() {
                                cx.emit(EventoArbol::Aviso(mensajes::disco(&fallo)));
                            }
                            este.contenido.remove(&carpeta);
                            if carpeta != este.raiz {
                                este.abiertas.remove(&carpeta);
                            }
                        }
                    }
                }
                este.ordenar_filas(cx);
            });
        })
        .detach();
    }

    /// Vuelve a leer lo que otro programa pudo cambiar.
    pub fn actualizar(&mut self, rutas: &[PathBuf], cx: &mut Context<Self>) {
        let afectadas: Vec<_> = if rutas.contains(&self.raiz) {
            self.contenido.keys().cloned().collect()
        } else {
            let tocadas: HashSet<&Path> =
                rutas.iter().flat_map(|r| [Some(r.as_path()), r.parent()]).flatten().collect();
            self.contenido.keys().filter(|c| tocadas.contains(c.as_path())).cloned().collect()
        };
        self.leer(afectadas, cx);
    }

    fn ordenar_filas(&mut self, cx: &mut Context<Self>) {
        let mut filas = vec![];
        self.agregar_filas(&self.raiz, 0, &mut filas);
        self.filas = filas;
        if let Some(ruta) = self.por_revelar.clone()
            && let Some(i) = self.indice(&ruta)
        {
            self.por_revelar = None;
            self.seleccion = Some(ruta);
            self.lista.scroll_to_item(i, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn agregar_filas(&self, carpeta: &Path, nivel: usize, filas: &mut Vec<Fila>) {
        if let Some(edicion) = &self.edicion
            && edicion.accion != Accion::Renombrar
            && edicion.ruta == carpeta
        {
            filas.push(Fila { elemento: None, nivel });
        }
        for elemento in self.contenido.get(carpeta).into_iter().flatten() {
            filas.push(Fila { elemento: Some(elemento.clone()), nivel });
            if elemento.es_carpeta && self.abiertas.contains(&elemento.ruta) {
                self.agregar_filas(&elemento.ruta, nivel + 1, filas);
            }
        }
    }

    #[cfg(test)]
    pub fn leido(&self) -> bool {
        self.contenido.contains_key(&self.raiz)
    }

    #[cfg(test)]
    pub fn nombres_visibles(&self) -> Vec<String> {
        self.filas.iter().flat_map(|f| &f.elemento).map(|e| nombre(&e.ruta)).collect()
    }

    fn indice(&self, ruta: &Path) -> Option<usize> {
        self.filas.iter().position(|f| f.elemento.as_ref().is_some_and(|e| e.ruta == ruta))
    }

    // Navegación --------------------------------------------------------------------------

    fn abrir_carpeta(&mut self, ruta: &Path, abrir: bool, cx: &mut Context<Self>) {
        if abrir {
            self.abiertas.insert(ruta.to_owned());
            // Se lee siempre: pudo cambiar mientras estaba cerrada.
            self.leer(vec![ruta.to_owned()], cx);
        } else {
            self.abiertas.remove(ruta);
        }
        self.ordenar_filas(cx);
        cx.emit(EventoArbol::Carpetas);
    }

    fn activar(&mut self, elemento: &Elemento, cx: &mut Context<Self>) {
        self.seleccion = Some(elemento.ruta.clone());
        if elemento.es_carpeta {
            let abrir = !self.abiertas.contains(&elemento.ruta);
            self.abrir_carpeta(&elemento.ruta, abrir, cx);
        } else {
            cx.emit(EventoArbol::Abrir(elemento.ruta.clone()));
            cx.notify();
        }
    }

    /// Abre las carpetas necesarias y selecciona el elemento.
    pub fn revelar(&mut self, ruta: &Path, cx: &mut Context<Self>) {
        if self.seleccion.as_deref() == Some(ruta) || !ruta.starts_with(&self.raiz) {
            return;
        }
        let nuevas: Vec<_> = ruta
            .ancestors()
            .skip(1)
            .take_while(|c| c.starts_with(&self.raiz))
            .filter(|c| !self.abiertas.contains(*c))
            .map(Path::to_owned)
            .collect();
        self.abiertas.extend(nuevas.iter().cloned());
        self.por_revelar = Some(ruta.to_owned());
        self.leer(nuevas, cx);
        self.ordenar_filas(cx);
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.edicion.is_some() || evento.keystroke.modifiers.modified() {
            return;
        }
        let actual = self.seleccion.as_deref().and_then(|r| self.indice(r));
        let fila = actual.and_then(|i| self.filas[i].elemento.clone());
        let ultimo = self.filas.len().saturating_sub(1);
        let destino = match evento.keystroke.key.as_str() {
            "down" => actual.map_or(0, |i| (i + 1).min(ultimo)),
            "up" => actual.map_or(0, |i| i.saturating_sub(1)),
            "home" => 0,
            "end" => ultimo,
            "enter" | "space" => {
                if let Some(elemento) = fila {
                    self.activar(&elemento, cx);
                }
                return cx.stop_propagation();
            }
            tecla @ ("right" | "left") => {
                let Some(elemento) = fila else { return };
                cx.stop_propagation();
                let abierta = elemento.es_carpeta && self.abiertas.contains(&elemento.ruta);
                let padre = elemento.ruta.parent().and_then(|p| self.indice(p));
                match (tecla, abierta) {
                    ("right", false) if elemento.es_carpeta => {
                        return self.abrir_carpeta(&elemento.ruta, true, cx);
                    }
                    ("left", true) => return self.abrir_carpeta(&elemento.ruta, false, cx),
                    ("right", true) => actual.map_or(0, |i| (i + 1).min(ultimo)),
                    ("left", false) if padre.is_some() => padre.unwrap_or(0),
                    _ => return,
                }
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(elemento) = self.filas.get(destino).and_then(|f| f.elemento.as_ref()) {
            self.seleccion = Some(elemento.ruta.clone());
            self.lista.scroll_to_item(destino, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    // Crear, renombrar, mover y eliminar --------------------------------------------------

    fn carpeta_de(&self, elemento: &Elemento) -> PathBuf {
        if elemento.es_carpeta {
            elemento.ruta.clone()
        } else {
            elemento.ruta.parent().unwrap_or(&self.raiz).to_owned()
        }
    }

    pub fn elegido(&self) -> Option<Elemento> {
        self.filas[self.indice(self.seleccion.as_ref()?)?].elemento.clone()
    }

    pub fn crear(&mut self, nuevo: Nuevo, window: &mut Window, cx: &mut Context<Self>) {
        let carpeta = self.elegido().map_or(self.raiz.clone(), |e| self.carpeta_de(&e));
        if !self.abiertas.contains(&carpeta) {
            self.abrir_carpeta(&carpeta, true, cx);
        }
        self.editar(Accion::Crear(nuevo), carpeta, window, cx);
        if let Some(i) = self.filas.iter().position(|f| f.elemento.is_none()) {
            self.lista.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    pub fn renombrar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(elemento) = self.elegido() {
            self.editar(Accion::Renombrar, elemento.ruta, window, cx);
        }
    }

    pub fn pedir_eliminar(&mut self, cx: &mut Context<Self>) {
        if let Some(elemento) = self.elegido() {
            cx.emit(EventoArbol::Eliminar(elemento.ruta));
        }
    }

    fn editar(
        &mut self,
        accion: Accion,
        ruta: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().arbol;
        let (ejemplo, inicial) = match accion {
            Accion::Crear(Nuevo::Archivo) => (textos.nombre_archivo, String::new()),
            Accion::Crear(Nuevo::Carpeta) => (textos.nombre_carpeta, String::new()),
            Accion::Crear(Nuevo::Paquete) => (textos.nombre_paquete, String::new()),
            Accion::Renombrar => ("", nombre(&ruta)),
        };
        // Al renombrar se selecciona el nombre sin la extensión.
        let sin_extension =
            if ruta.is_file() { inicial.rfind('.').filter(|i| *i > 0) } else { None };
        let fin = sin_extension.unwrap_or(inicial.len());
        let entrada = cx.new(|cx| {
            let mut entrada =
                InputState::new(window, cx).placeholder(ejemplo).default_value(inicial);
            entrada.set_selected_range(0..fin, cx);
            entrada
        });
        entrada.focus_handle(cx).focus(window, cx);
        self.edicion = Some(Edicion {
            _suscripcion: cx.subscribe_in(&entrada, window, |este, _, evento, window, cx| {
                match evento {
                    InputEvent::Change => este.validar(cx),
                    InputEvent::PressEnter { .. } => este.confirmar(window, cx),
                    // Cambiar de ventana no descarta lo escrito.
                    InputEvent::Blur if window.is_window_active() => este.cancelar(cx),
                    _ => {}
                }
            }),
            accion,
            ruta,
            entrada,
            error: None,
            enviando: false,
        });
        self.ordenar_filas(cx);
    }

    fn validar(&mut self, cx: &mut Context<Self>) {
        let Some(edicion) = &mut self.edicion else { return };
        let texto = edicion.entrada.read(cx).value();
        let resultado = if edicion.accion == Accion::Crear(Nuevo::Paquete) {
            validar_paquete(&texto).map(|_| ())
        } else {
            validar_nombre(&texto).map(|_| ())
        };
        edicion.error = resultado.err().and_then(|e| mensajes::nombre_invalido(&e));
        cx.notify();
    }

    fn cancelar(&mut self, cx: &mut Context<Self>) {
        if self.edicion.as_ref().is_some_and(|e| !e.enviando) {
            self.edicion = None;
            self.ordenar_filas(cx);
        }
    }

    fn confirmar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.validar(cx);
        let Some(edicion) = &mut self.edicion else { return };
        let texto = edicion.entrada.read(cx).value().trim().to_owned();
        if edicion.error.is_some() || edicion.enviando {
            return;
        }
        if texto.is_empty() {
            self.cancelar(cx);
            return self.foco.focus(window, cx);
        }
        edicion.enviando = true;
        let (accion, ruta, gestion) =
            (edicion.accion.clone(), edicion.ruta.clone(), self.gestion.clone());
        cx.spawn_in(window, async move |este, cx| {
            let resultado = {
                let (accion, ruta) = (accion.clone(), ruta.clone());
                smol::unblock(move || match accion {
                    Accion::Crear(Nuevo::Archivo) => gestion.crear_archivo(&ruta, &texto),
                    Accion::Crear(Nuevo::Carpeta) => gestion.crear_carpeta(&ruta, &texto),
                    Accion::Crear(Nuevo::Paquete) => gestion.crear_paquete(&ruta, &texto),
                    Accion::Renombrar => gestion.renombrar(&ruta, &texto),
                })
                .await
            };
            _ = este.update_in(cx, |este, window, cx| match resultado {
                Ok(nueva) => {
                    este.edicion = None;
                    este.foco.focus(window, cx);
                    if accion == Accion::Renombrar {
                        este.trasladar(&ruta, &nueva, cx);
                    } else {
                        este.por_revelar = Some(nueva.clone());
                        este.leer(vec![ruta], cx);
                        if accion == Accion::Crear(Nuevo::Archivo) {
                            cx.emit(EventoArbol::Abrir(nueva));
                        }
                    }
                    este.ordenar_filas(cx);
                }
                Err(fallo) => {
                    if let Some(edicion) = &mut este.edicion {
                        edicion.enviando = false;
                        edicion.error = mensajes::gestion(&fallo);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn marcar(&mut self, marcas: HashMap<PathBuf, Marca>, cx: &mut Context<Self>) {
        if self.marcas != marcas {
            self.marcas = marcas;
            cx.notify();
        }
    }

    fn trasladar(&mut self, de: &Path, a: &Path, cx: &mut Context<Self>) {
        if de == a {
            return;
        }
        let mover = |ruta: &PathBuf| trasladada(ruta, de, a).unwrap_or_else(|| ruta.clone());
        self.abiertas = self.abiertas.iter().map(mover).collect();
        self.contenido.retain(|carpeta, _| !carpeta.starts_with(de));
        self.por_revelar = Some(a.to_owned());
        let mut leer: Vec<_> = self.abiertas.iter().filter(|c| c.starts_with(a)).cloned().collect();
        leer.extend([de, a].into_iter().filter_map(Path::parent).map(Path::to_owned));
        self.leer(leer, cx);
        cx.emit(EventoArbol::Movido { de: de.to_owned(), a: a.to_owned() });
        cx.emit(EventoArbol::Carpetas);
    }

    fn mover(&mut self, origen: PathBuf, carpeta: PathBuf, cx: &mut Context<Self>) {
        if origen.parent() == Some(&carpeta) || origen == carpeta {
            return;
        }
        let gestion = self.gestion.clone();
        cx.spawn(async move |este, cx| {
            let resultado = {
                let origen = origen.clone();
                smol::unblock(move || gestion.mover(&origen, &carpeta)).await
            };
            _ = este.update(cx, |este, cx| match resultado {
                Ok(nueva) => {
                    if let Some(carpeta) = nueva.parent() {
                        este.abiertas.insert(carpeta.to_owned());
                    }
                    este.trasladar(&origen, &nueva, cx);
                }
                Err(FalloGestion::Nombre(_)) => {}
                Err(fallo) => {
                    if let Some(texto) = mensajes::gestion(&fallo) {
                        cx.emit(EventoArbol::Aviso(texto));
                    }
                }
            });
        })
        .detach();
    }

    // Dibujo ------------------------------------------------------------------------------

    fn fila(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Fila { elemento, nivel } = &self.filas[i];
        let base = div()
            .id(("fila", i))
            .h(px(ALTO_FILA))
            .w_full()
            .pl(px(8. + *nivel as f32 * 14.))
            .pr_2()
            .flex()
            .items_center()
            .gap_1p5()
            .text_sm();
        let editar = |edicion: &Edicion| {
            Input::new(&edicion.entrada)
                .xsmall()
                .when(edicion.error.is_some(), |e| e.border_color(tema::peligro()))
        };
        let Some(elemento) = elemento.clone() else {
            return base.children(self.edicion.as_ref().map(editar)).into_any_element();
        };
        if let Some(edicion) = &self.edicion
            && edicion.accion == Accion::Renombrar
            && edicion.ruta == elemento.ruta
        {
            return base.child(editar(edicion)).into_any_element();
        }
        let abierta = elemento.es_carpeta && self.abiertas.contains(&elemento.ruta);
        let (icono, color) = match (elemento.es_carpeta, abierta) {
            (true, true) => (IconName::FolderOpen, tema::acento()),
            (true, false) => (IconName::Folder, tema::acento()),
            _ if Lenguaje::de(&elemento.ruta).es_python() => (IconName::FileCode, tema::exito()),
            _ => (IconName::File, tema::texto_suave()),
        };
        let elegida = self.seleccion.as_ref() == Some(&elemento.ruta);
        let carpeta = self.carpeta_de(&elemento);
        let color_nombre = self.marcas.get(&elemento.ruta).map(|marca| match marca {
            Marca::Nuevo => tema::exito(),
            Marca::Cambiado => tema::aviso(),
            Marca::Conflicto => tema::peligro(),
        });
        base.role(Role::TreeItem)
            .aria_label(nombre(&elemento.ruta))
            .aria_selected(elegida)
            .when(elemento.es_carpeta, |f| f.aria_expanded(abierta))
            .rounded_md()
            .cursor_pointer()
            .hover(|f| f.bg(tema::fondo()))
            .when(elegida, |f| f.bg(tema::fondo_encima()))
            .child(Icon::new(icono).small().text_color(color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when_some(color_nombre, |d, color| d.text_color(color))
                    .child(nombre(&elemento.ruta)),
            )
            .on_mouse_down(MouseButton::Right, {
                let ruta = elemento.ruta.clone();
                cx.listener(move |este, _, window, cx| {
                    este.seleccion = Some(ruta.clone());
                    este.foco.focus(window, cx);
                    cx.notify();
                })
            })
            .on_drag(Arrastre(elemento.ruta.clone()), |arrastre, _, _, cx| {
                let arrastre = arrastre.clone();
                cx.new(|_| arrastre)
            })
            .drag_over::<Arrastre>(|estilo, _, _, _| estilo.bg(tema::fondo_encima()))
            .on_drop(cx.listener(move |este, Arrastre(origen): &Arrastre, _, cx| {
                cx.stop_propagation();
                este.mover(origen.clone(), carpeta.clone(), cx);
            }))
            .on_click(cx.listener(move |este, _, window, cx| {
                // Si llegara al hueco de detrás, este quitaría la selección.
                cx.stop_propagation();
                este.foco.focus(window, cx);
                este.activar(&elemento, cx);
            }))
            .into_any_element()
    }
}

impl Render for Arbol {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let este = cx.weak_entity();
        let foco = self.foco.clone();
        let error = self.edicion.as_ref().and_then(|e| e.error.clone());
        let vacio = self.filas.is_empty() && self.contenido.contains_key(&self.raiz);
        v_flex()
            .id("arbol")
            .role(Role::Tree)
            .aria_label(t().proyecto.archivos)
            .size_full()
            .key_context("Arbol")
            .track_focus(&self.foco)
            .on_key_down(cx.listener(Self::al_pulsar))
            .capture_action(cx.listener(|este, _: &Escape, window, cx| {
                if este.edicion.is_some() {
                    este.cancelar(cx);
                    este.foco.focus(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|este, Arrastre(origen): &Arrastre, _, cx| {
                este.mover(origen.clone(), este.raiz.clone(), cx);
            }))
            .child(
                div()
                    .id("filas")
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    // Pulsar en el hueco elige la raíz del proyecto.
                    .on_click(cx.listener(|este, _, window, cx| {
                        este.seleccion = None;
                        este.foco.focus(window, cx);
                        cx.notify();
                    }))
                    .child(if vacio {
                        div()
                            .p_4()
                            .text_sm()
                            .text_color(tema::texto_suave())
                            .child(t().arbol.vacio)
                            .into_any_element()
                    } else {
                        uniform_list(
                            "lista",
                            self.filas.len(),
                            cx.processor(|este, rango: std::ops::Range<usize>, _, cx| {
                                rango.map(|i| este.fila(i, cx)).collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.lista)
                        .into_any_element()
                    })
                    .vertical_scrollbar(&self.lista)
                    .context_menu(move |menu, _, cx| {
                        let Some(arbol) = este.upgrade() else { return menu };
                        let elegido = arbol.read(cx).elegido();
                        let ruta = elegido
                            .as_ref()
                            .map_or(arbol.read(cx).raiz.clone(), |e| e.ruta.clone());
                        let textos = &t().acciones;
                        let (mostrar, copiar) = (ruta.clone(), ruta.clone());
                        menu.action_context(foco.clone())
                            .menu(textos.nuevo_archivo, Box::new(NuevoArchivo))
                            .menu(textos.nueva_carpeta, Box::new(NuevaCarpeta))
                            .menu(textos.nuevo_paquete, Box::new(NuevoPaquete))
                            .separator()
                            .when(elegido.is_some(), |menu| {
                                menu.menu(textos.renombrar, Box::new(Renombrar))
                                    .menu(textos.eliminar, Box::new(Eliminar))
                                    .separator()
                            })
                            .item(
                                PopupMenuItem::new(t().arbol.mostrar_en_explorador)
                                    .on_click(move |_, _, cx| cx.reveal_path(&mostrar)),
                            )
                            .when(elegido.is_some_and(|e| !e.es_carpeta), |menu| {
                                menu.item(
                                    PopupMenuItem::new(t().arbol.abrir_fuera)
                                        .on_click(move |_, _, cx| cx.open_with_system(&ruta)),
                                )
                            })
                            .item(PopupMenuItem::new(t().arbol.copiar_ruta).on_click(
                                move |_, _, cx| {
                                    let texto = copiar.to_string_lossy().into_owned();
                                    cx.write_to_clipboard(ClipboardItem::new_string(texto));
                                },
                            ))
                    }),
            )
            .when_some(error, |este, error| {
                este.child(div().px_3().py_2().text_xs().text_color(tema::peligro()).child(error))
            })
    }
}
