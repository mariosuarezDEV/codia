//! Una terminal: dibuja lo que muestra un programa y le envía el teclado y el ratón.

use std::{ops::Range, sync::Arc, time::Duration};

use codia_aplicacion::{
    AvisoTerminal, Celda, ClaseSeleccion, ContenidoTerminal, Desplazamiento, FormaCursor,
    TamañoTerminal, Terminal, Trozo,
};
use codia_dominio::{
    AccionRaton, BotonRaton, Enlace, Modificadores, Rgb, enlace_en, secuencia_de_raton,
    secuencia_de_tecla, texto_pegado,
};
use gpui_kit::{component::menu::ContextMenuExt as _, prelude::*, *};

use crate::{
    acciones::{CopiarTerminal, LimpiarTerminal, PegarTerminal},
    ajustes::Ajustes,
    tema,
    textos::t,
};

/// Tamaño antes de saber cuánto espacio hay.
pub const TAMAÑO: TamañoTerminal = TamañoTerminal { columnas: 100, filas: 12 };
const MARGEN: Pixels = px(8.);
/// Lo que se espera a que un programa termine por las buenas.
const PACIENCIA: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoTerminal {
    EnMarcha,
    /// Se le pidió terminar y todavía no lo hizo.
    Deteniendo,
    Terminada(u32),
}

pub enum EventoTerminal {
    Terminada,
    /// Se pulsó sobre un archivo. La línea empieza en 1.
    Abrir {
        ruta: String,
        linea: usize,
    },
}

/// Fila y columnas de cada parte de un enlace, y a dónde lleva.
type EnlaceVisible = (Vec<(usize, Range<usize>)>, Enlace);

/// Dónde está cada celda en la ventana.
#[derive(Clone, Copy)]
struct Medidas {
    marco: Bounds<Pixels>,
    celda: Size<Pixels>,
}

impl Medidas {
    fn tamaño(&self) -> TamañoTerminal {
        let caben = |espacio: Pixels, celda: Pixels| (espacio / celda).floor().max(1.) as u16;
        TamañoTerminal {
            columnas: caben(self.marco.size.width, self.celda.width),
            filas: caben(self.marco.size.height, self.celda.height),
        }
    }

    fn celda_en(&self, lugar: Point<Pixels>) -> Celda {
        let lugar = lugar - self.marco.origin;
        let columna = (lugar.x / self.celda.width).max(0.);
        let fila = (lugar.y / self.celda.height).max(0.);
        Celda { fila: fila as usize, columna: columna as usize, derecha: columna.fract() >= 0.5 }
    }

    fn tramo(&self, fila: usize, columnas: Range<usize>) -> Bounds<Pixels> {
        // Con bordes enteros no quedan rayas entre fondos vecinos.
        let x = |columna: usize| (self.marco.left() + self.celda.width * columna as f32).round();
        let arriba = self.marco.top() + self.celda.height * fila as f32;
        let (izquierda, derecha) = (x(columnas.start), x(columnas.end));
        Bounds::new(point(izquierda, arriba), size(derecha - izquierda, self.celda.height))
    }
}

pub struct VistaTerminal {
    terminal: Arc<dyn Terminal>,
    contenido: ContenidoTerminal,
    /// Hay algo nuevo que todavía no se pidió.
    pendiente: bool,
    estado: EstadoTerminal,
    /// El programa no atiende el teclado aunque siga en marcha: los atajos son de Codia.
    pub teclado_cedido: bool,
    /// Mayús+Entrar escribe otra línea en vez de enviar, como espera Claude Code.
    pub salto_con_mayus: bool,
    foco: FocusHandle,
    medidas: Option<Medidas>,
    seleccionando: bool,
    enlace: Option<EnlaceVisible>,
    /// Letras a medio componer, como un acento.
    compuesto: String,
    /// Parte de una fila que la rueda todavía no completó.
    rueda: f32,
    _avisos: Task<()>,
}

impl EventEmitter<EventoTerminal> for VistaTerminal {}

impl Focusable for VistaTerminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl VistaTerminal {
    pub fn nueva(
        terminal: Arc<dyn Terminal>,
        avisos: smol::channel::Receiver<AvisoTerminal>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            contenido: terminal.contenido(),
            terminal,
            pendiente: false,
            estado: EstadoTerminal::EnMarcha,
            teclado_cedido: false,
            salto_con_mayus: false,
            foco: cx.focus_handle(),
            medidas: None,
            seleccionando: false,
            enlace: None,
            compuesto: String::new(),
            rueda: 0.,
            _avisos: cx.spawn(async move |este, cx| {
                while let Ok(aviso) = avisos.recv().await {
                    let seguir = este.update(cx, |este, cx| {
                        match aviso {
                            // El contenido se pide al dibujar: una vez por fotograma como mucho.
                            AvisoTerminal::Cambio => este.pendiente = true,
                            AvisoTerminal::Terminado(codigo) => {
                                este.estado = EstadoTerminal::Terminada(codigo);
                                este.pendiente = true;
                                cx.emit(EventoTerminal::Terminada);
                            }
                        }
                        cx.notify();
                    });
                    if seguir.is_err() {
                        return;
                    }
                }
            }),
        }
    }

    pub fn estado(&self) -> EstadoTerminal {
        self.estado
    }

    pub fn en_marcha(&self) -> bool {
        !matches!(self.estado, EstadoTerminal::Terminada(_))
    }

    /// Cierra el programa ya.
    pub fn cerrar(&self) {
        self.terminal.cerrar();
    }

    /// Pide al programa que termine, como Ctrl+C. Si no hace caso, o si se vuelve a pedir, lo
    /// cierra.
    pub fn detener(&mut self, cx: &mut Context<Self>) {
        match self.estado {
            EstadoTerminal::Terminada(_) => {}
            EstadoTerminal::Deteniendo => self.terminal.cerrar(),
            EstadoTerminal::EnMarcha => {
                self.estado = EstadoTerminal::Deteniendo;
                self.terminal.escribir(vec![3]);
                cx.spawn(async move |este, cx| {
                    cx.background_executor().timer(PACIENCIA).await;
                    _ = este.update(cx, |este, _| {
                        if este.en_marcha() {
                            este.terminal.cerrar();
                        }
                    });
                })
                .detach();
                cx.notify();
            }
        }
    }

    pub fn copiar(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(texto) = self.terminal.texto_elegido() else { return false };
        cx.write_to_clipboard(ClipboardItem::new_string(texto));
        self.terminal.quitar_seleccion();
        true
    }

    pub fn pegar(&mut self, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.escribir(texto_pegado(&texto, self.contenido.modos));
        }
    }

    /// Escribe un texto como si se pegara. `false` si el programa todavía no lo admite: así no
    /// se confunde con teclas pulsadas.
    pub fn pegar_texto(&mut self, texto: &str) -> bool {
        // Lo último que pidió el programa puede no estar dibujado aún.
        let modos = self.terminal.contenido().modos;
        self.pendiente = true;
        if !self.en_marcha() || !modos.pegado_marcado {
            return false;
        }
        self.escribir(texto_pegado(texto, modos));
        true
    }

    pub fn limpiar(&mut self) {
        self.terminal.limpiar();
    }

    #[cfg(test)]
    pub fn texto(&self) -> String {
        let filas = self.contenido.filas.iter();
        let fila = |f: &Vec<Trozo>| f.iter().map(|t| t.texto.as_str()).collect::<String>();
        filas.map(fila).collect::<Vec<_>>().join("\n")
    }

    /// Centro de una celda en la ventana.
    #[cfg(test)]
    pub fn lugar_de(&self, fila: usize, columna: usize) -> Point<Pixels> {
        self.medidas.unwrap().tramo(fila, columna..columna + 1).center()
    }

    pub fn escribir(&mut self, texto: String) {
        if self.en_marcha() && !texto.is_empty() {
            self.terminal.quitar_seleccion();
            self.terminal.escribir(texto.into_bytes());
        }
    }

    // Teclado -----------------------------------------------------------------------------

    fn al_pulsar_tecla(
        &mut self,
        evento: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Keystroke { modifiers, key, .. } = &evento.keystroke;
        // AltGr llega como Ctrl+Alt, pero lo que se quiere es su carácter.
        if evento.prefer_character_input || modifiers.platform || modifiers.function {
            return;
        }
        let mods = modificadores(modifiers);
        match (key.as_str(), mods.ctrl, mods.mayus, mods.alt) {
            ("c", true, false, false) if self.copiar(cx) => {}
            ("insert", true, false, false) => _ = self.copiar(cx),
            ("v", true, false, false) | ("insert", false, true, false) => self.pegar(cx),
            ("pageup", false, true, false) => {
                self.terminal.desplazar(Desplazamiento::PaginaArriba);
            }
            ("pagedown", false, true, false) => {
                self.terminal.desplazar(Desplazamiento::PaginaAbajo);
            }
            ("end", false, true, false) => self.terminal.desplazar(Desplazamiento::Final),
            _ if !self.en_marcha() => return,
            // Lo mismo que Ctrl+J.
            ("enter", false, true, false) if self.salto_con_mayus => self.escribir("\n".into()),
            _ => match secuencia_de_tecla(key, mods, self.contenido.modos) {
                Some(secuencia) => self.escribir(secuencia),
                None => return,
            },
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    // Ratón -------------------------------------------------------------------------------

    /// Avisa al programa si atiende el ratón. Con Mayús, el ratón es siempre de la terminal.
    fn raton_del_programa(
        &self,
        accion: AccionRaton,
        lugar: Point<Pixels>,
        modifiers: &Modifiers,
    ) -> bool {
        let modos = self.contenido.modos;
        if !modos.raton || modifiers.shift || !self.en_marcha() {
            return false;
        }
        if let Some(medidas) = self.medidas {
            let celda = medidas.celda_en(lugar);
            let lugar = (celda.fila, celda.columna);
            let mods = modificadores(modifiers);
            if let Some(bytes) = secuencia_de_raton(accion, lugar, mods, modos) {
                self.terminal.escribir(bytes);
            }
        }
        true
    }

    fn al_pulsar_raton(
        &mut self,
        evento: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.foco.focus(window, cx);
        let Some(medidas) = self.medidas else { return };
        let celda = medidas.celda_en(evento.position);
        if evento.button == MouseButton::Left && evento.modifiers.control {
            match self.enlace_en(celda).map(|(_, enlace)| enlace) {
                Some(Enlace::Web(direccion)) => return cx.open_url(&direccion),
                Some(Enlace::Archivo { ruta, linea }) => {
                    return cx.emit(EventoTerminal::Abrir { ruta, linea });
                }
                None => {}
            }
        }
        let accion = boton(evento.button).map(AccionRaton::Pulsar);
        if accion.is_some_and(|a| self.raton_del_programa(a, evento.position, &evento.modifiers))
            || evento.button != MouseButton::Left
        {
            return;
        }
        if evento.modifiers.shift && self.terminal.texto_elegido().is_some() {
            self.terminal.extender_seleccion(celda);
        } else {
            let clase = match evento.click_count {
                1 => ClaseSeleccion::Libre,
                2 => ClaseSeleccion::Palabra,
                _ => ClaseSeleccion::Linea,
            };
            self.terminal.seleccionar(celda, clase);
        }
        self.seleccionando = true;
    }

    fn al_soltar_raton(&mut self, evento: &MouseUpEvent) {
        if !std::mem::take(&mut self.seleccionando)
            && let Some(boton) = boton(evento.button)
        {
            let accion = AccionRaton::Soltar(boton);
            self.raton_del_programa(accion, evento.position, &evento.modifiers);
        }
    }

    /// También llega lo que ocurre fuera, para seguir una selección que sale de la terminal.
    fn al_mover_raton(&mut self, evento: &MouseMoveEvent, encima: bool, cx: &mut Context<Self>) {
        let Some(medidas) = self.medidas else { return };
        if self.seleccionando {
            if evento.pressed_button != Some(MouseButton::Left) {
                self.seleccionando = false;
                return;
            }
            if evento.position.y < medidas.marco.top() {
                self.terminal.desplazar(Desplazamiento::Filas(1));
            } else if evento.position.y > medidas.marco.bottom() {
                self.terminal.desplazar(Desplazamiento::Filas(-1));
            }
            return self.terminal.extender_seleccion(medidas.celda_en(evento.position));
        }
        if !encima {
            return;
        }
        let pulsado = evento.pressed_button.and_then(boton);
        if let Some(boton) = pulsado.filter(|_| self.contenido.modos.arrastre) {
            let accion = AccionRaton::Arrastrar(boton);
            self.raton_del_programa(accion, evento.position, &evento.modifiers);
        }
        let enlace = evento
            .modifiers
            .control
            .then(|| self.enlace_en(medidas.celda_en(evento.position)))
            .flatten();
        if enlace != self.enlace {
            self.enlace = enlace;
            cx.notify();
        }
    }

    fn al_girar_rueda(&mut self, evento: &ScrollEvent) {
        let Some(medidas) = self.medidas else { return };
        self.rueda += evento.delta.pixel_delta(medidas.celda.height).y / medidas.celda.height;
        let filas = self.rueda.trunc() as i32;
        self.rueda -= filas as f32;
        if filas == 0 {
            return;
        }
        let modos = self.contenido.modos;
        if modos.raton && !evento.modifiers.shift {
            let accion = if filas > 0 { AccionRaton::RuedaArriba } else { AccionRaton::RuedaAbajo };
            for _ in 0..filas.unsigned_abs() {
                self.raton_del_programa(accion, evento.position, &evento.modifiers);
            }
        } else if modos.pantalla_completa {
            // Sin historial que recorrer, la rueda mueve el propio programa, como `less`.
            let flecha = if filas > 0 { "up" } else { "down" };
            if let Some(tecla) = secuencia_de_tecla(flecha, Modificadores::default(), modos) {
                self.escribir(tecla.repeat(filas.unsigned_abs() as usize));
            }
        } else {
            self.terminal.desplazar(Desplazamiento::Filas(filas));
        }
    }

    fn enlace_en(&self, celda: Celda) -> Option<EnlaceVisible> {
        let linea = self.terminal.linea_en(celda);
        let (bytes, enlace) = enlace_en(&linea.texto, linea.byte)?;
        Some((linea.tramos(bytes), enlace))
    }

    // Dibujo ------------------------------------------------------------------------------

    fn medir(&mut self, marco: Bounds<Pixels>, celda: Size<Pixels>) {
        let medidas = Medidas { marco, celda };
        self.medidas = Some(medidas);
        self.terminal.cambiar_tamaño(medidas.tamaño());
    }

    fn pintar(&self, letra: &Letra, activa: bool, window: &mut Window, cx: &mut App) {
        let Some(medidas) = self.medidas else { return };
        for (n, fila) in self.contenido.filas.iter().enumerate() {
            for trozo in fila {
                let marco = || medidas.tramo(n, trozo.columna..trozo.columna + trozo.columnas);
                if let Some(fondo) = trozo.estilo.fondo {
                    window.paint_quad(fill(marco(), color(fondo)));
                }
                if trozo.estilo.elegido {
                    window.paint_quad(fill(marco(), tema::seleccion()));
                }
            }
        }
        let cursor = self.contenido.cursor.filter(|_| self.en_marcha());
        if let Some((fila, columna, forma)) = cursor {
            let mut marco = medidas.tramo(fila, columna..columna + 1);
            match forma {
                _ if !activa => {
                    window.paint_quad(outline(marco, tema::texto_suave(), BorderStyle::Solid));
                }
                FormaCursor::Bloque => {
                    window.paint_quad(fill(marco, tema::acento().opacity(0.5)));
                }
                FormaCursor::Barra => {
                    marco.size.width = px(2.);
                    window.paint_quad(fill(marco, tema::acento()));
                }
                FormaCursor::Subrayado => {
                    marco.origin.y = marco.bottom() - px(2.);
                    marco.size.height = px(2.);
                    window.paint_quad(fill(marco, tema::acento()));
                }
            }
        }
        for (n, fila) in self.contenido.filas.iter().enumerate() {
            for trozo in fila.iter().filter(|t| !t.texto.trim().is_empty()) {
                let lugar = medidas.tramo(n, trozo.columna..trozo.columna).origin;
                letra.escribir(trozo, lugar, medidas.celda, window, cx);
            }
        }
        for (fila, columnas) in self.enlace.iter().flat_map(|(tramos, _)| tramos) {
            let mut marco = medidas.tramo(*fila, columnas.clone());
            marco.origin.y = marco.bottom() - px(1.);
            marco.size.height = px(1.);
            window.paint_quad(fill(marco, tema::acento()));
        }
        if let (false, Some((fila, columna, _))) = (self.compuesto.is_empty(), cursor) {
            let columnas = self.compuesto.chars().count();
            let marco = medidas.tramo(fila, columna..columna + columnas);
            window.paint_quad(fill(marco, tema::menu()));
            let trozo = Trozo {
                columna,
                columnas,
                texto: self.compuesto.clone(),
                estilo: codia_aplicacion::EstiloTrozo {
                    color: tema::PALETA_TERMINAL.texto,
                    fondo: None,
                    negrita: false,
                    cursiva: false,
                    subrayado: true,
                    tachado: false,
                    elegido: false,
                },
            };
            letra.escribir(&trozo, marco.origin, medidas.celda, window, cx);
        }
        self.pintar_posicion(medidas, window);
    }

    /// Señala qué parte del historial se ve, solo al subir.
    fn pintar_posicion(&self, medidas: Medidas, window: &mut Window) {
        let ContenidoTerminal { historial, subido, .. } = self.contenido;
        if subido == 0 {
            return;
        }
        let visibles = self.contenido.filas.len();
        let total = (historial + visibles) as f32;
        let alto = medidas.marco.size.height;
        let marco = Bounds::new(
            point(
                medidas.marco.right() + px(1.),
                medidas.marco.top() + alto * ((historial - subido.min(historial)) as f32 / total),
            ),
            size(px(4.), (alto * (visibles as f32 / total)).max(px(16.))),
        );
        window.paint_quad(fill(marco, tema::borde()).corner_radii(px(2.)));
    }
}

fn modificadores(m: &Modifiers) -> Modificadores {
    Modificadores { ctrl: m.control, alt: m.alt, mayus: m.shift }
}

fn boton(boton: MouseButton) -> Option<BotonRaton> {
    Some(match boton {
        MouseButton::Left => BotonRaton::Izquierdo,
        MouseButton::Middle => BotonRaton::Central,
        MouseButton::Right => BotonRaton::Derecho,
        MouseButton::Navigate(_) => return None,
    })
}

fn color(Rgb(r, g, b): Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, r, g, b])).into()
}

/// Tipo y tamaño de letra de la terminal.
struct Letra {
    fuente: Font,
    tamaño: Pixels,
}

impl Letra {
    fn actual(cx: &App) -> Self {
        let valores = &cx.global::<Ajustes>().valores;
        let mut fuente = font(valores.fuente.clone());
        // Una ligadura ocuparía varias celdas.
        fuente.features = FontFeatures::disable_ligatures();
        Self { fuente, tamaño: px(valores.tamaño_fuente) }
    }

    fn celda(&self, window: &Window) -> Size<Pixels> {
        let textos = window.text_system();
        let id = textos.resolve_font(&self.fuente);
        let ancho = textos.ch_advance(id, self.tamaño).unwrap_or(self.tamaño * 0.6);
        size(ancho, (self.tamaño * 1.35).round())
    }

    fn escribir(
        &self,
        trozo: &Trozo,
        lugar: Point<Pixels>,
        celda: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let estilo = &trozo.estilo;
        let tinta = color(estilo.color);
        let mut fuente = self.fuente.clone();
        if estilo.negrita {
            fuente.weight = FontWeight::BOLD;
        }
        if estilo.cursiva {
            fuente.style = FontStyle::Italic;
        }
        let texto = TextRun {
            len: trozo.texto.len(),
            font: fuente,
            color: tinta,
            background_color: None,
            underline: estilo.subrayado.then(|| UnderlineStyle {
                color: Some(tinta),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: estilo
                .tachado
                .then(|| StrikethroughStyle { color: Some(tinta), thickness: px(1.) }),
        };
        // Cada carácter en su celda, aunque la letra venga de otra fuente.
        let ancho = (trozo.texto.is_ascii() || trozo.columnas == trozo.texto.chars().count())
            .then_some(celda.width);
        let linea = window.text_system().shape_line(
            trozo.texto.clone().into(),
            self.tamaño,
            &[texto],
            ancho,
        );
        _ = linea.paint(lugar, celda.height, TextAlign::Left, None, window, cx);
    }
}

/// Recibe el texto que escribe el usuario, con sus acentos y métodos de entrada.
impl EntityInputHandler for VistaTerminal {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.compuesto.is_empty()).then(|| 0..self.compuesto.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.compuesto.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        texto: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compuesto.clear();
        self.escribir(texto.to_owned());
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        texto: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        texto.clone_into(&mut self.compuesto);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (fila, columna, _) = self.contenido.cursor?;
        Some(self.medidas?.tramo(fila, columna..columna + 1))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for VistaTerminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.pendiente) {
            self.contenido = self.terminal.contenido();
        }
        let activa = self.foco.is_focused(window) && window.is_window_active();
        let (este, para_pintar) = (cx.entity(), cx.entity());
        let programa_con_raton = self.contenido.modos.raton;
        let terminal = div()
            .id("terminal")
            .role(Role::Terminal)
            .aria_label(t().terminal.titulo)
            // Sin programa, las teclas vuelven a ser atajos de Codia.
            .key_context(if self.en_marcha() && !self.teclado_cedido {
                "Terminal"
            } else {
                "Terminal terminada"
            })
            .track_focus(&self.foco)
            .size_full()
            .overflow_hidden()
            .bg(tema::codigo())
            .px(MARGEN)
            .py_1()
            .cursor(if self.enlace.is_some() {
                CursorStyle::PointingHand
            } else if programa_con_raton {
                CursorStyle::Arrow
            } else {
                CursorStyle::IBeam
            })
            .on_key_down(cx.listener(Self::al_pulsar_tecla))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::al_pulsar_raton))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::al_pulsar_raton))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::al_pulsar_raton))
            .on_mouse_up(MouseButton::Left, cx.listener(|este, e, _, _| este.al_soltar_raton(e)))
            .on_mouse_up(MouseButton::Middle, cx.listener(|este, e, _, _| este.al_soltar_raton(e)))
            .on_mouse_up(MouseButton::Right, cx.listener(|este, e, _, _| este.al_soltar_raton(e)))
            .on_scroll(cx.listener(|este, evento, _, cx| {
                este.al_girar_rueda(evento);
                cx.stop_propagation();
            }))
            .child(
                canvas(
                    move |marco, window, cx| {
                        let letra = Letra::actual(cx);
                        let celda = letra.celda(window);
                        este.update(cx, |este, _| este.medir(marco, celda));
                        letra
                    },
                    move |marco, letra, window, cx| {
                        let vista = para_pintar.read(cx);
                        let foco = vista.foco.clone();
                        let entrada = ElementInputHandler::new(marco, para_pintar.clone());
                        window.handle_input(&foco, entrada, cx);
                        let vista = para_pintar.clone();
                        window.on_mouse_event(move |evento: &MouseMoveEvent, fase, _, cx| {
                            if fase == DispatchPhase::Bubble {
                                let encima = marco.contains(&evento.position);
                                vista.update(cx, |v, cx| v.al_mover_raton(evento, encima, cx));
                            }
                        });
                        para_pintar.update(cx, |vista, cx| {
                            vista.pintar(&letra, activa, window, cx);
                        });
                    },
                )
                .size_full(),
            );
        if programa_con_raton {
            // El botón derecho es del programa.
            return terminal.into_any_element();
        }
        let foco = self.foco.clone();
        let menu = terminal.context_menu(move |menu, _, _| {
            menu.action_context(foco.clone())
                .menu(t().acciones.copiar_terminal, Box::new(CopiarTerminal))
                .menu(t().acciones.pegar_terminal, Box::new(PegarTerminal))
                .separator()
                .menu(t().acciones.limpiar_terminal, Box::new(LimpiarTerminal))
        });
        menu.into_any_element()
    }
}
