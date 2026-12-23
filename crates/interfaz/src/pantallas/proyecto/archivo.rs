use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use codia_aplicacion::{
    AlmacenSesiones, ArchivoSesion, CambioExterno, Documento, Documentos, FalloDisco, FalloGuardar,
    Leido, Respaldo,
};
use codia_dominio::{Patron, alternar_comentario};
use gpui_kit::{
    base::input::RangeDecorationCollection,
    component::input::{
        EditorState, InputEvent, RangeDecoration, RangeDecorationStyle, RopeExt as _, TabSize,
    },
    prelude::*,
    *,
};

use crate::tema;

/// Lo máximo que se pierde si Codia o Windows se cierran de golpe, más lo que tarde el disco.
const ESPERA_RESPALDO: Duration = Duration::from_secs(2);
/// Más coincidencias señaladas a la vez no ayudan y hacen lento el dibujo.
const SEÑALADAS_MAXIMAS: usize = 2000;

/// Dónde se guardan los archivos de un proyecto y sus respaldos.
#[derive(Clone)]
pub struct Almacen {
    pub proyecto: Arc<Path>,
    pub documentos: Arc<Documentos>,
    pub sesiones: Arc<dyn AlmacenSesiones>,
}

/// Un archivo abierto en una pestaña.
pub struct Archivo {
    almacen: Almacen,
    pub documento: Documento,
    pub editor: Entity<EditorState>,
    /// Tiene cambios sin guardar.
    pub sucio: bool,
    /// Lo que otro programa escribió mientras había cambios propios.
    pub conflicto: Option<Leido>,
    /// Código de una biblioteca: se puede leer, no cambiar.
    pub solo_lectura: bool,
    guardando: bool,
    señaladas: RangeDecorationCollection,
    respaldo_programado: bool,
    respaldado: bool,
    /// Escrituras de respaldo en curso. Van de una en una para que gane siempre la última.
    respaldos: Task<()>,
    _suscripcion: Subscription,
}

pub enum EventoArchivo {
    /// Cambió el texto.
    Editado,
    Fallo(FalloDisco),
}

impl EventEmitter<EventoArchivo> for Archivo {}

impl Archivo {
    pub fn nuevo(
        almacen: Almacen,
        documento: Documento,
        solo_lectura: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lenguaje = documento.lenguaje();
        let texto = SharedString::from(documento.guardado.to_string());
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(lenguaje.id)
                .line_number(true)
                .indent_guides(true)
                .folding(true)
                .soft_wrap(false)
                // Codia tiene su propia búsqueda, con expresiones regulares.
                .searchable(false)
                .tab_size(TabSize {
                    tab_size: if matches!(lenguaje.id, "python" | "text") { 4 } else { 2 },
                    hard_tabs: false,
                })
                .default_value(texto)
        });
        let señaladas = editor.update(cx, |e, cx| {
            e.set_readonly(solo_lectura, cx);
            e.create_range_decorations_collection(vec![], cx)
        });
        Self {
            _suscripcion: cx.subscribe(&editor, |este, _, evento: &InputEvent, cx| {
                if matches!(evento, InputEvent::Change) {
                    este.al_editar(cx);
                }
            }),
            almacen,
            documento,
            editor,
            sucio: false,
            conflicto: None,
            solo_lectura,
            guardando: false,
            señaladas,
            respaldo_programado: false,
            respaldado: false,
            respaldos: Task::ready(()),
        }
    }

    pub fn ruta(&self) -> &Path {
        &self.documento.ruta
    }

    pub fn nombre(&self) -> String {
        self.ruta().file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// El archivo ya no está en el disco.
    pub fn borrado(&self) -> bool {
        self.documento.huella.is_none()
    }

    pub fn texto(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    fn al_editar(&mut self, cx: &mut Context<Self>) {
        self.revisar_estado(cx);
        cx.emit(EventoArchivo::Editado);
    }

    fn revisar_estado(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let guardado = &*self.documento.guardado;
        let sucio = self.borrado()
            || editor.text().len() != guardado.len()
            || !editor
                .text()
                .chunks()
                .scan(0, |i, trozo| {
                    let inicio = *i;
                    *i += trozo.len();
                    Some(guardado.as_bytes().get(inicio..*i) == Some(trozo.as_bytes()))
                })
                .all(|igual| igual);
        if sucio != self.sucio {
            self.sucio = sucio;
            cx.notify();
        }
        if sucio {
            self.programar_respaldo(cx);
        } else {
            self.olvidar_respaldo(cx);
        }
    }

    // Respaldos ---------------------------------------------------------------------------

    fn programar_respaldo(&mut self, cx: &mut Context<Self>) {
        if self.respaldo_programado {
            return;
        }
        self.respaldo_programado = true;
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(ESPERA_RESPALDO).await;
            _ = este.update(cx, |este, cx| {
                este.respaldo_programado = false;
                if este.sucio {
                    este.respaldar(cx);
                }
            });
        })
        .detach();
    }

    pub fn respaldar(&mut self, cx: &mut Context<Self>) {
        let respaldo = Respaldo {
            ruta: self.documento.ruta.clone(),
            texto: self.texto(cx),
            huella: self.documento.huella.unwrap_or_default(),
        };
        self.respaldado = true;
        self.encolar(cx, move |a| a.sesiones.respaldar(&a.proyecto, &respaldo));
    }

    pub fn olvidar_respaldo(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.respaldado) {
            let ruta = self.documento.ruta.clone();
            self.encolar(cx, move |a| a.sesiones.olvidar(&a.proyecto, &ruta));
        }
    }

    fn encolar(
        &mut self,
        cx: &mut Context<Self>,
        tarea: impl FnOnce(Almacen) -> Result<(), FalloDisco> + Send + 'static,
    ) {
        let anterior = std::mem::replace(&mut self.respaldos, Task::ready(()));
        let almacen = self.almacen.clone();
        self.respaldos = cx.background_spawn(async move {
            anterior.await;
            if let Err(fallo) = smol::unblock(move || tarea(almacen)).await {
                log::warn!(target: "codia", "Respaldo: {fallo}");
            }
        });
    }

    /// Termina cuando no quedan respaldos por escribir o borrar.
    pub fn respaldos_terminados(&mut self) -> Task<()> {
        std::mem::replace(&mut self.respaldos, Task::ready(()))
    }

    /// Recupera los cambios de un cierre inesperado.
    pub fn recuperar(&mut self, respaldo: &Respaldo, window: &mut Window, cx: &mut Context<Self>) {
        self.respaldado = true;
        let en_disco = self.documento.huella;
        if en_disco.is_some_and(|h| h != respaldo.huella)
            && *self.documento.guardado != *respaldo.texto
        {
            // El archivo cambió después del cierre: decide el usuario.
            self.conflicto = Some(Leido {
                texto: self.documento.guardado.to_string(),
                formato: self.documento.formato.clone(),
                huella: en_disco.unwrap_or_default(),
            });
        }
        self.sustituir_todo(&respaldo.texto, window, cx);
        self.revisar_estado(cx);
    }

    // Disco -------------------------------------------------------------------------------

    /// Guarda. Con un conflicto pendiente no escribe nada hasta que el usuario elija.
    pub fn guardar(&mut self, cx: &mut Context<Self>) -> Task<Result<(), FalloGuardar>> {
        if let Some(leido) = &self.conflicto {
            return Task::ready(Err(FalloGuardar::Conflicto(Box::new(leido.clone()))));
        }
        if self.guardando || !self.sucio {
            return Task::ready(Ok(()));
        }
        self.guardando = true;
        let (documento, texto) = (self.documento.clone(), self.texto(cx));
        let documentos = self.almacen.documentos.clone();
        cx.spawn(async move |este, cx| {
            let resultado =
                smol::unblock(move || documentos.guardar(&documento, &texto, false)).await;
            este.update(cx, |este, cx| {
                este.guardando = false;
                let resultado = match resultado {
                    Ok(guardado) => {
                        // Se pudo renombrar mientras se guardaba.
                        let ruta = std::mem::take(&mut este.documento.ruta);
                        este.documento = Documento { ruta, ..guardado };
                        este.revisar_estado(cx);
                        Ok(())
                    }
                    Err(fallo) => {
                        if let FalloGuardar::Conflicto(leido) = &fallo {
                            este.conflicto = Some((**leido).clone());
                        }
                        Err(fallo)
                    }
                };
                cx.notify();
                resultado
            })
            .unwrap_or(Ok(()))
        })
    }

    /// Mira si otro programa cambió el archivo.
    pub fn comprobar_disco(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Guardar ya hace esta comprobación.
        if self.guardando {
            return;
        }
        let (documento, texto) = (self.documento.clone(), self.texto(cx));
        let documentos = self.almacen.documentos.clone();
        cx.spawn_in(window, async move |este, cx| {
            let (cambio, documento, texto) = smol::unblock(move || {
                (documentos.comparar(&documento, Some(&texto)), documento, texto)
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                // Si mientras tanto se guardó o se siguió escribiendo, el resultado ya no vale.
                if este.guardando || este.documento != documento {
                    return;
                }
                if este.texto(cx) != texto {
                    return este.comprobar_disco(window, cx);
                }
                match cambio {
                    Ok(CambioExterno::Ninguno) => return,
                    Ok(CambioExterno::Recargar(leido)) => este.usar_disco(&leido, window, cx),
                    Ok(CambioExterno::Conflicto(leido)) => este.conflicto = Some(leido),
                    Ok(CambioExterno::Borrado) => {
                        este.documento.huella = None;
                        este.revisar_estado(cx);
                    }
                    Err(fallo) => cx.emit(EventoArchivo::Fallo(fallo)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn usar_disco(&mut self, leido: &Leido, window: &mut Window, cx: &mut Context<Self>) {
        self.documento.aceptar(leido);
        self.conflicto = None;
        self.sustituir_todo(&leido.texto, window, cx);
        self.revisar_estado(cx);
        cx.notify();
    }

    /// Resuelve el conflicto. La versión descartada se recupera con Deshacer o, si se conserva
    /// la propia, sigue en disco hasta que se guarde.
    pub fn resolver(&mut self, usar_disco: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(leido) = self.conflicto.take() else { return };
        if usar_disco {
            self.usar_disco(&leido, window, cx);
        } else {
            self.documento.aceptar(&leido);
            self.revisar_estado(cx);
            cx.notify();
        }
    }

    pub fn cambiar_ruta(&mut self, ruta: PathBuf, cx: &mut Context<Self>) {
        let lenguaje = self.documento.lenguaje();
        self.olvidar_respaldo(cx);
        self.documento.ruta = ruta;
        let nuevo = self.documento.lenguaje();
        if nuevo != lenguaje {
            self.editor.update(cx, |e, cx| e.set_highlighter(nuevo.id, cx));
        }
        if self.sucio {
            self.respaldar(cx);
        }
        cx.notify();
    }

    // Edición -----------------------------------------------------------------------------

    /// Cambia un trozo como si lo hubiera escrito el usuario: se puede deshacer.
    fn sustituir(
        &self,
        rango: Range<usize>,
        nuevo: &str,
        seleccion: Vec<(Range<usize>, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(rango, cx);
            editor.replace(nuevo.to_owned(), window, cx);
            editor.set_selections(seleccion, cx);
        });
    }

    /// Cambia solo lo que difiere, para no mover el cursor ni la vista.
    pub fn sustituir_todo(&self, nuevo: &str, window: &mut Window, cx: &mut Context<Self>) {
        let actual = self.texto(cx);
        let Some((rango, medio)) = diferencia(&actual, nuevo) else { return };
        let mismas_lineas =
            actual[rango.clone()].matches('\n').count() == medio.matches('\n').count();
        let mover = |i: usize| {
            if mismas_lineas {
                return mover_en_linea(&actual, nuevo, i);
            }
            let i = if i <= rango.start {
                i
            } else if i >= rango.end {
                i - rango.end + rango.start + medio.len()
            } else {
                rango.start + medio.len().min(i - rango.start)
            };
            nuevo.floor_char_boundary(i.min(nuevo.len()))
        };
        self.sustituir_moviendo(nuevo, mover, window, cx);
    }

    /// Como `sustituir_todo`, con `mover` para saber a dónde va el cursor.
    pub fn sustituir_moviendo(
        &self,
        nuevo: &str,
        mover: impl Fn(usize) -> usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let actual = self.texto(cx);
        let Some((rango, medio)) = diferencia(&actual, nuevo) else { return };
        let (selecciones, vista) = {
            let editor = self.editor.read(cx);
            (editor.selections(), editor.scroll_offset())
        };
        let selecciones =
            selecciones.into_iter().map(|(r, inv)| (mover(r.start)..mover(r.end), inv)).collect();
        self.sustituir(rango, medio, selecciones, window, cx);
        self.editor.update(cx, |e, cx| e.set_scroll_offset(vista, cx));
    }

    pub fn comentar(&self, window: &mut Window, cx: &mut Context<Self>) {
        let marca = self.documento.lenguaje().comentario.filter(|_| !self.solo_lectura);
        let Some(marca) = marca else { return };
        let texto = self.texto(cx);
        let selecciones = self.editor.read(cx).selections();
        let mut nuevo = texto.clone();
        // De abajo arriba, para que los cambios no muevan lo que falta.
        for bloque in lineas_seleccionadas(&texto, &selecciones).into_iter().rev() {
            let comentado = alternar_comentario(&texto[bloque.clone()], marca);
            nuevo.replace_range(bloque, &comentado);
        }
        let selecciones = selecciones
            .into_iter()
            .map(|(r, inv)| {
                (
                    mover_en_linea(&texto, &nuevo, r.start)..mover_en_linea(&texto, &nuevo, r.end),
                    inv,
                )
            })
            .collect();
        if let Some((rango, medio)) = diferencia(&texto, &nuevo) {
            self.sustituir(rango, medio, selecciones, window, cx);
        }
    }

    /// Selecciona la palabra del cursor y, después, su siguiente aparición.
    pub fn seleccionar_siguiente(&self, cx: &mut Context<Self>) {
        let texto = self.texto(cx);
        self.editor.update(cx, |editor, cx| {
            let selecciones = editor.selections();
            let activa = selecciones[0].0.clone();
            if activa.is_empty() {
                let palabra = palabra_en(&texto, activa.start);
                if !palabra.is_empty() {
                    editor.set_selected_range(palabra, cx);
                }
                return;
            }
            let buscado = &texto[activa];
            let ocupada = |r: &Range<usize>| selecciones.iter().any(|(s, _)| s == r);
            let ultima = selecciones.iter().map(|(r, _)| r.end).max().unwrap_or(0);
            let desde = |inicio: usize| {
                texto[inicio..]
                    .match_indices(buscado)
                    .map(move |(i, m)| inicio + i..inicio + i + m.len())
                    .find(|r| !ocupada(r))
            };
            if let Some(siguiente) = desde(ultima).or_else(|| desde(0)) {
                editor.add_selection(siguiente, cx);
            }
        });
    }

    /// Pliega o despliega el bloque que contiene el cursor.
    pub fn plegar(&self, plegar: bool, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let linea = editor.cursor_position().line as usize;
            // Los bloques van ordenados por inicio: el último que contiene la línea es el interior.
            let bloque = editor
                .fold_candidates()
                .iter()
                .rfind(|b| b.start_line <= linea && linea <= b.end_line)
                .map(|b| b.start_line);
            if let Some(inicio) = bloque {
                editor.set_folded(inicio, plegar, cx);
                if plegar {
                    // El cursor no puede quedar escondido.
                    let fin = editor.text().line_end_offset(inicio);
                    editor.set_selected_range(fin..fin, cx);
                }
            }
        });
    }

    pub fn plegar_todo(&self, plegar: bool, cx: &mut Context<Self>) {
        self.editor.update(
            cx,
            |editor, cx| {
                if plegar { editor.fold_all(cx) } else { editor.unfold_all(cx) }
            },
        );
    }

    /// `linea` y `columna` empiezan en 0.
    pub fn cursor(&self, cx: &App) -> usize {
        self.editor.read(cx).cursor()
    }

    pub fn seleccion(&self, cx: &App) -> Range<usize> {
        self.editor.read(cx).selected_range()
    }

    pub fn ir_a(&self, linea: usize, window: &mut Window, cx: &mut Context<Self>) {
        let inicio = {
            let texto = self.editor.read(cx).text();
            texto.line_start_offset(linea.min(texto.lines_len().saturating_sub(1)))
        };
        self.mostrar(inicio..inicio, window, cx);
    }

    /// Selecciona un trozo, lo despliega si estaba oculto y lo pone a la vista.
    pub fn mostrar(&self, rango: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let posicion = editor.text().offset_to_position(rango.start.min(editor.text().len()));
            editor.unfold_at(posicion, cx);
            editor.set_selected_range(rango, cx);
        });
    }

    // Búsqueda ----------------------------------------------------------------------------

    pub fn señalar(&self, coincidencias: &[Range<usize>], cx: &mut App) {
        let marcas = coincidencias.iter().take(SEÑALADAS_MAXIMAS).map(|rango| {
            RangeDecoration::new(rango.clone())
                .with_style(RangeDecorationStyle::Fill)
                .with_color(tema::aviso().opacity(0.28))
        });
        self.señaladas.set(marcas.collect(), cx);
    }

    /// Reemplaza una coincidencia y deja el cursor detrás.
    pub fn reemplazar(
        &self,
        patron: &Patron,
        rango: Range<usize>,
        nuevo: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.solo_lectura {
            return;
        }
        let nuevo = patron.sustituto(&self.texto(cx), &rango, nuevo);
        let fin = rango.start + nuevo.len();
        self.sustituir(rango, &nuevo, vec![(fin..fin, false)], window, cx);
    }

    /// Devuelve cuántos cambios hizo. Se deshacen todos a la vez.
    pub fn reemplazar_todo(
        &self,
        patron: &Patron,
        nuevo: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        match patron.reemplazar_todo(&self.texto(cx), nuevo) {
            Some((texto, cuantos)) if !self.solo_lectura => {
                self.sustituir_todo(&texto, window, cx);
                cuantos
            }
            _ => 0,
        }
    }

    /// Muestra la explicación del problema que hay en `byte`, como al pasar el ratón.
    pub fn explicar_problema(&self, byte: usize, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let problema = editor.diagnostics_mut().and_then(|p| p.for_offset(byte)).cloned();
            if let Some(problema) = problema {
                editor.present_diagnostic(problema, cx);
            }
        });
    }

    // Sesión ------------------------------------------------------------------------------

    /// Texto seleccionado, si cabe en una línea.
    pub fn seleccionado(&self, cx: &App) -> Option<String> {
        let editor = self.editor.read(cx);
        let texto = editor.text().slice(editor.selected_range()).to_string();
        (!texto.is_empty() && !texto.contains('\n')).then_some(texto)
    }

    pub fn sesion(&self, cx: &App) -> ArchivoSesion {
        let editor = self.editor.read(cx);
        ArchivoSesion {
            ruta: self.documento.ruta.clone(),
            cursor: editor.cursor(),
            desplazamiento: f32::from(editor.scroll_offset().y),
        }
    }

    pub fn restaurar(&self, sesion: &ArchivoSesion, cx: &mut Context<Self>) {
        let cursor = {
            let texto = self.texto(cx);
            texto.floor_char_boundary(sesion.cursor.min(texto.len()))
        };
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(cursor..cursor, cx);
            if sesion.desplazamiento.is_finite() {
                editor.set_scroll_offset(point(px(0.), px(sesion.desplazamiento.min(0.))), cx);
            }
        });
    }
}

/// Trozo de `antes` que cambia y lo que ocupa su lugar en `despues`. `None` si son iguales.
fn diferencia<'a>(antes: &str, despues: &'a str) -> Option<(Range<usize>, &'a str)> {
    if antes == despues {
        return None;
    }
    let iguales = |(a, b): &(u8, u8)| a == b;
    let inicio = antes.bytes().zip(despues.bytes()).take_while(iguales).count();
    let inicio = antes.floor_char_boundary(inicio);
    let (resto_antes, resto_despues) = (&antes[inicio..], &despues[inicio..]);
    let mut fin =
        resto_antes.bytes().rev().zip(resto_despues.bytes().rev()).take_while(iguales).count();
    while !antes.is_char_boundary(antes.len() - fin) {
        fin -= 1;
    }
    Some((inicio..antes.len() - fin, &despues[inicio..despues.len() - fin]))
}

/// Líneas completas que toca cada selección, sin repetir y en orden.
fn lineas_seleccionadas(texto: &str, selecciones: &[(Range<usize>, bool)]) -> Vec<Range<usize>> {
    let mut bloques: Vec<Range<usize>> = selecciones
        .iter()
        .map(|(r, _)| {
            let inicio = texto[..r.start].rfind('\n').map_or(0, |i| i + 1);
            // Si la selección acaba al principio de una línea, esa línea no cuenta.
            let ultimo =
                if r.end > r.start && texto[..r.end].ends_with('\n') { r.end - 1 } else { r.end };
            let fin = texto[ultimo..].find('\n').map_or(texto.len(), |i| ultimo + i);
            inicio..fin
        })
        .collect();
    bloques.sort_by_key(|b| b.start);
    bloques.dedup_by(|b, a| {
        let juntos = b.start <= a.end + 1;
        if juntos {
            a.end = a.end.max(b.end);
        }
        juntos
    });
    bloques
}

/// Posición equivalente cuando solo cambia lo que hay dentro de cada línea.
fn mover_en_linea(antes: &str, despues: &str, i: usize) -> usize {
    let numero = antes[..i].matches('\n').count();
    let vieja = antes.split('\n').nth(numero).unwrap_or_default();
    let columna = i - antes[..i].rfind('\n').map_or(0, |i| i + 1);
    let mut inicio = 0;
    let mut nueva = "";
    for (n, linea) in despues.split('\n').enumerate() {
        nueva = linea;
        if n == numero {
            break;
        }
        inicio += linea.len() + 1;
    }
    let comun = vieja.bytes().zip(nueva.bytes()).take_while(|(a, b)| a == b).count();
    let movida = if columna <= comun && columna < vieja.len() && nueva.len() < vieja.len() {
        columna
    } else {
        (columna + nueva.len()).saturating_sub(vieja.len())
    };
    inicio + nueva.floor_char_boundary(movida.min(nueva.len()))
}

fn palabra_en(texto: &str, i: usize) -> Range<usize> {
    let de_palabra = |c: &char| c.is_alphanumeric() || *c == '_';
    let antes: usize = texto[..i].chars().rev().take_while(de_palabra).map(char::len_utf8).sum();
    let despues: usize = texto[i..].chars().take_while(de_palabra).map(char::len_utf8).sum();
    i - antes..i + despues
}

#[cfg(test)]
mod pruebas;
