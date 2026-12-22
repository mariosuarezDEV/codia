//! Mantiene al analizador de Python al día con los editores y les entrega lo que averigua.

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use codia_aplicacion::{
    AnalizadorPython, AvisoPython, Correccion, Firma, Gravedad, Lugar, Problema, Respuesta,
    SesionPython, linea_en,
};
use codia_dominio::{CambioTexto, Lenguaje, desplazar};
use gpui_kit::{
    assets::IconName,
    base::input::{Diagnostic, DiagnosticSeverity, InputEditsEvent},
    component::input::{EditorState, InputEvent, Rope},
    *,
};
use lsp_types::DiagnosticTag;

use super::{
    archivo::Archivo,
    ayudas,
    lista::{Grupo, Hallazgo},
    posiciones,
};
use crate::tema;

/// Con más, el editor tardaría en dibujar y nadie los revisaría.
const PROBLEMAS_MAXIMOS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// El proyecto no es de confianza: analizarlo ejecutaría su Python.
    Apagado,
    Iniciando,
    Activo,
    Reiniciando,
    Detenido,
    Ausente,
}

pub enum EventoPython {
    Ausente,
    /// Se eligió una definición con el ratón.
    Ir(Lugar),
    Corregir(Correccion),
    /// Se escribió en un archivo de Python.
    Editado(PathBuf, Vec<CambioTexto>),
}

struct Senalado {
    rango: Range<usize>,
    problema: Problema,
}

/// Lo que el analizador sabe de un archivo abierto.
struct Enlazado {
    editor: WeakEntity<EditorState>,
    ruta: PathBuf,
    /// Último texto comunicado. El editor puede ir un paso por delante.
    texto: Rope,
    /// No es del proyecto: sus problemas no son asunto del usuario.
    ajeno: bool,
    problemas: Vec<Senalado>,
    _suscripciones: Vec<Subscription>,
}

pub struct FirmaVisible {
    pub archivo: EntityId,
    pub byte: usize,
    pub firma: Firma,
}

pub struct Python {
    analizador: Arc<dyn AnalizadorPython>,
    raiz: PathBuf,
    sesion: Option<Arc<dyn SesionPython>>,
    estado: Estado,
    archivos: HashMap<EntityId, Enlazado>,
    firma: Option<FirmaVisible>,
    _avisos: Task<()>,
    _firma: Task<()>,
}

impl EventEmitter<EventoPython> for Python {}

impl Python {
    pub fn nuevo(analizador: Arc<dyn AnalizadorPython>, raiz: PathBuf) -> Self {
        Self {
            analizador,
            raiz,
            sesion: None,
            estado: Estado::Apagado,
            archivos: HashMap::new(),
            firma: None,
            _avisos: Task::ready(()),
            _firma: Task::ready(()),
        }
    }

    pub fn estado(&self) -> Estado {
        self.estado
    }

    // Sesión ------------------------------------------------------------------------------

    /// Empieza a analizar, o vuelve a empezar si ya lo hacía.
    pub fn iniciar(&mut self, cx: &mut Context<Self>) {
        let (enviar, recibir) = smol::channel::unbounded();
        self.sesion = None;
        self.sesion = Some(
            self.analizador.iniciar(&self.raiz, Box::new(move |aviso| _ = enviar.try_send(aviso))),
        );
        self.cambiar_estado(Estado::Iniciando, cx);
        self._avisos = cx.spawn(async move |este, cx| {
            while let Ok(aviso) = recibir.recv().await {
                if este.update(cx, |este, cx| este.al_avisar(aviso, cx)).is_err() {
                    return;
                }
            }
        });
    }

    pub fn apagar(&mut self, cx: &mut Context<Self>) {
        self.sesion = None;
        self._avisos = Task::ready(());
        self.firma = None;
        self.cambiar_estado(Estado::Apagado, cx);
        for id in self.archivos.keys().copied().collect::<Vec<_>>() {
            self.poner_problemas(id, vec![], cx);
        }
    }

    fn cambiar_estado(&mut self, estado: Estado, cx: &mut Context<Self>) {
        self.estado = estado;
        cx.notify();
    }

    fn al_avisar(&mut self, aviso: AvisoPython, cx: &mut Context<Self>) {
        match aviso {
            AvisoPython::Listo => {
                self.cambiar_estado(Estado::Activo, cx);
                for enlazado in self.archivos.values() {
                    self.abrir(enlazado);
                }
            }
            AvisoPython::Reiniciando => self.cambiar_estado(Estado::Reiniciando, cx),
            AvisoPython::Detenido => self.cambiar_estado(Estado::Detenido, cx),
            AvisoPython::Ausente => {
                self.cambiar_estado(Estado::Ausente, cx);
                cx.emit(EventoPython::Ausente);
            }
            AvisoPython::Problemas { ruta, mut problemas } => {
                let Some((id, enlazado)) = self.archivos.iter().find(|(_, e)| e.ruta == ruta)
                else {
                    return;
                };
                if enlazado.ajeno {
                    return;
                }
                problemas.truncate(PROBLEMAS_MAXIMOS);
                let mut problemas: Vec<_> = problemas
                    .into_iter()
                    .map(|problema| Senalado {
                        rango: posiciones::bytes(&enlazado.texto, problema.tramo),
                        problema,
                    })
                    .collect();
                problemas.sort_by_key(|s| (s.rango.start, s.rango.end));
                self.poner_problemas(*id, problemas, cx);
            }
        }
    }

    /// Avisa de cambios en el disco. Mira cada ruta, así que no se hace en el hilo de la ventana.
    pub fn disco_cambiado(&self, rutas: Vec<PathBuf>) {
        if let Some(sesion) = self.sesion.clone() {
            smol::unblock(move || sesion.disco_cambiado(&rutas)).detach();
        }
    }

    // Archivos ----------------------------------------------------------------------------

    /// Empieza a seguir un archivo. Los que no son de Python se siguen por si cambian de nombre.
    pub fn conectar(&mut self, archivo: &Entity<Archivo>, cx: &mut Context<Self>) {
        let id = archivo.entity_id();
        let (editor, ruta, ajeno) = {
            let datos = archivo.read(cx);
            (datos.editor.clone(), datos.ruta().to_owned(), datos.solo_lectura)
        };
        let enlazado = Enlazado {
            texto: editor.read(cx).text().clone(),
            _suscripciones: vec![
                cx.subscribe(&editor, move |este, _, evento: &InputEditsEvent, cx| {
                    este.al_editar(id, evento, cx);
                }),
                cx.subscribe(&editor, move |este, _, evento: &InputEvent, cx| {
                    if matches!(evento, InputEvent::Blur) {
                        este.cerrar_firma(cx);
                    }
                }),
                cx.observe(&editor, move |este, editor, cx| {
                    let abierta = este.firma.as_ref().filter(|f| f.archivo == id);
                    if abierta.is_some_and(|f| f.byte != editor.read(cx).cursor()) {
                        este.pedir_firma(id, cx);
                    }
                }),
                cx.observe(archivo, move |este, archivo, cx| {
                    let ruta = archivo.read(cx).ruta().to_owned();
                    este.al_cambiar_ruta(id, ruta, cx);
                }),
                cx.observe_release(archivo, move |este, _, cx| {
                    if let Some(enlazado) = este.archivos.remove(&id) {
                        este.cerrar(&enlazado.ruta);
                        cx.notify();
                    }
                }),
            ],
            editor: editor.downgrade(),
            ruta,
            ajeno,
            problemas: vec![],
        };
        self.abrir(&enlazado);
        self.archivos.insert(id, enlazado);
        ayudas::conectar(cx.weak_entity(), id, &editor, cx);
    }

    fn abrir(&self, enlazado: &Enlazado) {
        if let Some(sesion) = &self.sesion
            && Lenguaje::de(&enlazado.ruta).es_python()
        {
            sesion.abrir(&enlazado.ruta, enlazado.texto.to_string());
        }
    }

    fn cerrar(&self, ruta: &Path) {
        if let Some(sesion) = &self.sesion {
            sesion.cerrar(ruta);
        }
    }

    fn al_cambiar_ruta(&mut self, id: EntityId, ruta: PathBuf, cx: &mut Context<Self>) {
        let Some(enlazado) = self.archivos.get_mut(&id).filter(|e| e.ruta != ruta) else { return };
        let anterior = std::mem::replace(&mut enlazado.ruta, ruta);
        self.cerrar(&anterior);
        self.abrir(&self.archivos[&id]);
        self.poner_problemas(id, vec![], cx);
    }

    fn al_editar(&mut self, id: EntityId, evento: &InputEditsEvent, cx: &mut Context<Self>) {
        let Some(enlazado) = self.archivos.get_mut(&id) else { return };
        let mut cambios = Vec::with_capacity(evento.edits().len());
        for (edicion, despues) in evento.edits() {
            cambios.push(posiciones::cambio(&enlazado.texto, edicion, despues));
            let cambiado = edicion.start_byte..edicion.old_end_byte;
            let largo = edicion.new_end_byte - edicion.start_byte;
            enlazado.problemas.retain_mut(|señalado| {
                match desplazar(señalado.rango.clone(), cambiado.clone(), largo) {
                    Some(rango) => {
                        señalado.rango = rango;
                        true
                    }
                    None => false,
                }
            });
            enlazado.texto = despues.clone();
        }
        // Escribir una llamada enseña sus parámetros.
        let llama = matches!(&cambios[..], [c] if matches!(c.nuevo.as_str(), "(" | "()" | ","));
        cx.emit(EventoPython::Editado(enlazado.ruta.clone(), cambios.clone()));
        if let Some(sesion) = &self.sesion {
            sesion.cambiar(&enlazado.ruta, cambios);
        }
        // El editor los borra en cada cambio; hasta que lleguen otros valen los de antes.
        self.pintar(id, cx);
        if llama || self.firma.as_ref().is_some_and(|f| f.archivo == id) {
            self.pedir_firma(id, cx);
        }
    }

    /// Hace una consulta sobre un archivo. `None` si no se está analizando.
    pub fn consultar<T>(
        &self,
        id: EntityId,
        consulta: impl FnOnce(&dyn SesionPython, &Path) -> Respuesta<T>,
    ) -> Option<Respuesta<T>> {
        let enlazado = self.archivos.get(&id)?;
        Some(consulta(&**self.sesion.as_ref()?, &enlazado.ruta))
    }

    /// Texto que hay antes de `byte` en su línea.
    pub fn linea_hasta(&self, id: EntityId, byte: usize) -> String {
        let Some(enlazado) = self.archivos.get(&id) else { return String::new() };
        let texto = &enlazado.texto;
        let columna = posiciones::posicion(texto, byte);
        let inicio = codia_dominio::Posicion { columna: 0, ..columna };
        texto
            .slice(posiciones::bytes(texto, codia_dominio::Tramo { inicio, fin: columna }))
            .to_string()
    }

    // Problemas ---------------------------------------------------------------------------

    fn poner_problemas(&mut self, id: EntityId, problemas: Vec<Senalado>, cx: &mut Context<Self>) {
        if let Some(enlazado) = self.archivos.get_mut(&id)
            && !(enlazado.problemas.is_empty() && problemas.is_empty())
        {
            enlazado.problemas = problemas;
            self.pintar(id, cx);
            cx.notify();
        }
    }

    fn pintar(&self, id: EntityId, cx: &mut Context<Self>) {
        let enlazado = &self.archivos[&id];
        let Some(editor) = enlazado.editor.upgrade() else { return };
        editor.update(cx, |editor, cx| {
            // La explicación abierta puede ser de un problema que ya no está ahí.
            editor.clear_diagnostic_popover(cx);
            let texto = editor.text().clone();
            let Some(señalados) = editor.diagnostics_mut() else { return };
            if señalados.is_empty() && enlazado.problemas.is_empty() {
                return;
            }
            señalados.reset(&texto);
            señalados.extend(enlazado.problemas.iter().map(|s| diagnostico(&enlazado.texto, s)));
            cx.notify();
        });
    }

    /// Cuántos errores y avisos hay en los archivos abiertos.
    pub fn cuentas(&self) -> (usize, usize) {
        let cuenta = |gravedad| {
            let problemas = self.archivos.values().flat_map(|e| &e.problemas);
            problemas.filter(|s| s.problema.gravedad == gravedad).count()
        };
        (cuenta(Gravedad::Error), cuenta(Gravedad::Aviso))
    }

    /// Problemas de los archivos abiertos, sin las sugerencias, que solo se ven en el código.
    pub fn problemas(&self) -> Vec<Grupo> {
        let grupo = |enlazado: &Enlazado| {
            let hallazgos: Vec<_> = enlazado
                .problemas
                .iter()
                .filter(|s| s.problema.gravedad != Gravedad::Pista)
                .map(|s| {
                    let numero = posiciones::posicion(&enlazado.texto, s.rango.start).linea;
                    let mut linea = linea_en("", numero as usize, 0..0);
                    // Los detalles van en las líneas siguientes y se ven en el editor.
                    linea.texto = s.problema.mensaje.lines().next().unwrap_or_default().into();
                    linea.en_archivo = s.rango.clone();
                    Hallazgo { icono: Some(icono(s.problema.gravedad)), linea }
                })
                .collect();
            (!hallazgos.is_empty()).then(|| Grupo { ruta: enlazado.ruta.clone(), hallazgos })
        };
        let mut grupos: Vec<_> = self.archivos.values().filter_map(grupo).collect();
        grupos.sort_by(|a, b| a.ruta.cmp(&b.ruta));
        grupos
    }

    /// Problema que sigue (o precede) a un sitio, pasando de un archivo a otro.
    pub fn problema_junto_a(
        &self,
        ruta: &Path,
        byte: usize,
        atras: bool,
    ) -> Option<(PathBuf, Range<usize>)> {
        let grupos = self.problemas();
        let todos: Vec<_> = grupos
            .iter()
            .flat_map(|g| g.hallazgos.iter().map(|h| (&*g.ruta, &h.linea.en_archivo)))
            .collect();
        let clave = |(ruta, rango): &(&Path, &Range<usize>)| (ruta.to_path_buf(), rango.start);
        let aqui = (ruta.to_path_buf(), byte);
        let elegido = if atras {
            todos.iter().rfind(|p| clave(p) < aqui).or(todos.last())
        } else {
            todos.iter().find(|p| clave(p) > aqui).or(todos.first())
        };
        elegido.map(|(ruta, rango)| (ruta.to_path_buf(), (*rango).clone()))
    }

    // Firma -------------------------------------------------------------------------------

    pub fn firma(&self, archivo: EntityId) -> Option<&FirmaVisible> {
        self.firma.as_ref().filter(|f| f.archivo == archivo)
    }

    pub fn cerrar_firma(&mut self, cx: &mut Context<Self>) {
        self._firma = Task::ready(());
        if self.firma.take().is_some() {
            cx.notify();
        }
    }

    pub fn pedir_firma(&mut self, id: EntityId, cx: &mut Context<Self>) {
        let editor = self.archivos.get(&id).and_then(|e| e.editor.upgrade());
        let Some(editor) = editor else { return };
        let (byte, posicion) = {
            let editor = editor.read(cx);
            (editor.cursor(), posiciones::posicion(editor.text(), editor.cursor()))
        };
        if let Some(firma) = &mut self.firma {
            firma.byte = byte;
        }
        let Some(respuesta) = self.consultar(id, |s, ruta| s.firma(ruta, posicion)) else { return };
        self._firma = cx.spawn(async move |este, cx| {
            let firma = respuesta.await;
            _ = este.update(cx, |este, cx| {
                este.firma = firma.map(|firma| FirmaVisible { archivo: id, byte, firma });
                cx.notify();
            });
        });
    }
}

fn icono(gravedad: Gravedad) -> (IconName, Hsla) {
    match gravedad {
        Gravedad::Error => (IconName::CircleX, tema::peligro()),
        Gravedad::Aviso => (IconName::TriangleAlert, tema::aviso()),
        Gravedad::Informacion | Gravedad::Pista => (IconName::Info, tema::acento()),
    }
}

/// El editor interpreta los mensajes como Markdown: `__init__` saldría en negrita y los saltos de
/// línea se perderían.
fn en_markdown(mensaje: &str) -> String {
    let mut texto = String::with_capacity(mensaje.len() + 8);
    for c in mensaje.chars() {
        match c {
            '\n' => texto.push_str("  "),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' | '~' | '&' => {
                texto.push('\\')
            }
            _ => {}
        }
        texto.push(c);
    }
    texto
}

fn diagnostico(texto: &Rope, señalado: &Senalado) -> Diagnostic {
    let problema = &señalado.problema;
    let rango = posiciones::en_editor(texto, señalado.rango.clone());
    let mut diagnostico = Diagnostic::new(rango.start..rango.end, en_markdown(&problema.mensaje))
        .with_severity(match problema.gravedad {
            Gravedad::Error => DiagnosticSeverity::Error,
            Gravedad::Aviso => DiagnosticSeverity::Warning,
            Gravedad::Informacion => DiagnosticSeverity::Info,
            Gravedad::Pista => DiagnosticSeverity::Hint,
        });
    if let Some(codigo) = &problema.codigo {
        diagnostico = diagnostico.with_code(codigo.clone());
    }
    let etiquetas = [
        (problema.sin_uso, DiagnosticTag::UNNECESSARY),
        (problema.obsoleto, DiagnosticTag::DEPRECATED),
    ];
    let etiquetas: Vec<_> = etiquetas.into_iter().filter(|(si, _)| *si).map(|(_, e)| e).collect();
    diagnostico.tags = (!etiquetas.is_empty()).then_some(etiquetas);
    diagnostico
}

#[cfg(test)]
mod pruebas {
    use super::en_markdown;

    #[test]
    fn los_mensajes_se_leen_tal_cual() {
        assert_eq!(en_markdown("a.__x__\n<b>"), "a.\\_\\_x\\_\\_  \n\\<b\\>");
    }
}
