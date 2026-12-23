//! Lo que el editor pide mientras se escribe: propuestas, documentación, definiciones y arreglos.

use std::{cell::RefCell, ops::Range, rc::Rc, str::FromStr as _};

use anyhow::Result;
use codia_aplicacion::{
    ClaseSimbolo, Correccion, Descripcion, Lugar, Propuesta, Respuesta, SesionPython,
    ordenar_propuestas,
};
use codia_dominio::{Posicion, Tramo, pide_variable, variable_en};
use gpui_kit::{
    base::input::highlight_characters,
    component::input::{
        CodeActionProvider, CompletionProvider, DefinitionProvider, EditorState, HoverProvider,
        Rope, RopeExt as _,
    },
    *,
};
use lsp_types::{
    CodeAction, CompletionContext, CompletionItem, CompletionItemKind, CompletionItemTag,
    CompletionResponse, CompletionTextEdit, CompletionTriggerKind, Documentation, Hover,
    HoverContents, LocationLink, MarkupContent, MarkupKind, Position, TextEdit, Uri,
};
use url::Url;

use super::{
    posiciones,
    python::{EventoPython, Python},
    variables::Conocida,
};
use crate::textos::{rellenar, t};

const ANCHO_PROPUESTAS: f32 = 460.;

/// Une un editor con el analizador. El editor está ocupado mientras llama a estas funciones:
/// ninguna puede leerlo.
struct Ayudas {
    python: WeakEntity<Python>,
    archivo: EntityId,
    /// Correcciones ofrecidas la última vez; el menú solo recuerda su número.
    correcciones: Rc<RefCell<Vec<Correccion>>>,
}

pub fn conectar(
    python: WeakEntity<Python>,
    archivo: EntityId,
    editor: &Entity<EditorState>,
    cx: &mut App,
) {
    let ayudas = Rc::new(Ayudas { python: python.clone(), archivo, correcciones: Rc::default() });
    editor.update(cx, |editor, _| {
        let lsp = editor.lsp_mut();
        lsp.completion_provider = Some(ayudas.clone());
        lsp.hover_provider = Some(ayudas.clone());
        lsp.definition_provider = Some(ayudas.clone());
        lsp.code_action_providers = vec![ayudas];
        lsp.completion_menu.max_width = px(ANCHO_PROPUESTAS);
        lsp.set_completion_highlighter(Rc::new(highlight_characters));
        lsp.show_document = Some(Rc::new(move |destino, _, cx| {
            let lugar = Url::parse(destino.uri.as_str())
                .ok()
                .and_then(|uri| uri.to_file_path().ok())
                .zip(destino.selection)
                .map(|(ruta, rango)| {
                    let p = |p: Position| Posicion { linea: p.line, columna: p.character };
                    Lugar { ruta, tramo: Tramo { inicio: p(rango.start), fin: p(rango.end) } }
                });
            if let Some(lugar) = lugar {
                _ = python.update(cx, |_, cx| cx.emit(EventoPython::Ir(lugar)));
            }
            true
        }));
    });
}

impl Ayudas {
    /// Nombre de variable de entorno que hay en `byte`, si ahí va uno.
    fn variable_en(&self, texto: &Rope, byte: usize, cx: &App) -> Option<Range<usize>> {
        let python = self.python.upgrade()?;
        if !python.read(cx).es_python(self.archivo) {
            return None;
        }
        // Revisar el archivo entero cuesta: casi nunca se escribe dentro de una cadena.
        let inicio = texto.line_start_offset(texto.offset_to_point(byte).row);
        if !texto.slice(inicio..byte).to_string().contains(['"', '\'']) {
            return None;
        }
        let texto = texto.to_string();
        let rango = variable_en(&texto, byte)?;
        // Con las comillas sin cerrar, lo que sigue en la línea no es parte del nombre.
        let es_nombre = |c: char| c.is_alphanumeric() || c == '_';
        let largo = texto[rango.clone()].find(|c| !es_nombre(c)).unwrap_or(rango.len());
        (byte <= rango.start + largo).then(|| rango.start..rango.start + largo)
    }

    fn lugar_de_variable(&self, texto: &Rope, byte: usize, cx: &App) -> Option<Lugar> {
        let nombre = texto.slice(self.variable_en(texto, byte, cx)?).to_string();
        let python = self.python.upgrade()?;
        python.read(cx).variables.read(cx).buscar(&nombre).map(Conocida::lugar)
    }

    /// Nombres que hay en los `.env`, sin sus valores.
    fn completar_variable(
        &self,
        texto: &Rope,
        byte: usize,
        pedidas: bool,
        cx: &App,
    ) -> Option<CompletionResponse> {
        let rango = self.variable_en(texto, byte, cx)?;
        let escrito = texto.slice(rango.start..byte).to_string().to_lowercase();
        let variables = self.python.upgrade()?.read(cx).variables.clone();
        let mut halladas: Vec<_> = variables
            .read(cx)
            .lista()
            .iter()
            .filter(|c| c.variable.nombre.to_lowercase().contains(&escrito))
            .collect();
        halladas.sort_by_key(|c| !c.variable.nombre.to_lowercase().starts_with(&escrito));
        let completa = |c: &&Conocida| c.variable.nombre.to_lowercase() == escrito;
        if !pedidas && halladas.first().is_some_and(completa) {
            halladas.clear();
        }
        let en_editor = posiciones::en_editor(texto, rango);
        let elemento = |c: &Conocida| CompletionItem {
            label: c.variable.nombre.clone(),
            kind: Some(CompletionItemKind::CONSTANT),
            detail: Some(c.archivo()),
            documentation: Some(Documentation::MarkupContent(markdown(describir(c)))),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                en_editor,
                c.variable.nombre.clone(),
            ))),
            ..Default::default()
        };
        Some(CompletionResponse::Array(halladas.into_iter().map(elemento).collect()))
    }

    /// Consulta y convierte la respuesta fuera del hilo de la ventana. Soltar la tarea cancela.
    fn pedir<T: Send + 'static, R: Send + 'static>(
        &self,
        cx: &App,
        consulta: impl FnOnce(&dyn SesionPython, &std::path::Path) -> Respuesta<T> + 'static,
        convertir: impl FnOnce(Option<T>) -> R + Send + 'static,
    ) -> Task<Result<R>> {
        let (python, archivo) = (self.python.clone(), self.archivo);
        // El editor pregunta antes de anunciar lo que se acaba de escribir. Esta tarea empieza
        // después, cuando el analizador ya lo sabe.
        cx.spawn(async move |cx| {
            let respuesta =
                python.read_with(cx, |python, _| python.consultar(archivo, consulta))?;
            cx.background_spawn(async move {
                let datos = match respuesta {
                    Some(respuesta) => respuesta.await,
                    None => None,
                };
                Ok(convertir(datos))
            })
            .await
        })
    }
}

impl CompletionProvider for Ayudas {
    fn completions(
        &self,
        texto: &Rope,
        byte: usize,
        contexto: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let pedidas = contexto.trigger_kind == CompletionTriggerKind::INVOKED;
        if let Some(variables) = self.completar_variable(texto, byte, pedidas, cx) {
            return Task::ready(Ok(variables));
        }
        let palabra = posiciones::palabra_antes(texto, byte);
        let escrito = texto.slice(palabra.clone()).to_string();
        if escrito.starts_with(|c: char| c.is_ascii_digit()) {
            return Task::ready(Ok(CompletionResponse::Array(vec![])));
        }
        let (texto, posicion) = (texto.clone(), posiciones::posicion(texto, byte));
        self.pedir(
            cx,
            move |sesion, ruta| sesion.completar(ruta, posicion),
            move |propuestas| {
                let mut propuestas = propuestas.unwrap_or_default();
                ordenar_propuestas(&mut propuestas, &escrito);
                // Con la palabra completa, Intro debe pasar de línea y no elegir lo ya escrito.
                let completa = |p: &Propuesta| p.texto == escrito && p.adicionales.is_empty();
                if !pedidas && propuestas.first().is_some_and(completa) {
                    propuestas.clear();
                }
                let elemento = |p| elemento(&texto, &palabra, p);
                CompletionResponse::Array(propuestas.into_iter().map(elemento).collect())
            },
        )
    }

    fn is_completion_trigger(&self, byte: usize, nuevo: &str, cx: &mut App) -> bool {
        // El editor escribe las dos comillas a la vez.
        if matches!(nuevo, "\"" | "'" | "\"\"" | "''") {
            return self.python.upgrade().is_some_and(|python| {
                let linea = python.read(cx).linea_hasta(self.archivo, byte);
                pide_variable(linea.trim_end_matches(|c| nuevo.contains(c)), true)
            });
        }
        let mut caracteres = nuevo.chars();
        let (Some(caracter), None) = (caracteres.next(), caracteres.next()) else { return false };
        if caracter != ' ' {
            return caracter.is_alphanumeric() || matches!(caracter, '_' | '.');
        }
        // `import ` y `from ` ya dicen qué toca escribir.
        self.python.upgrade().is_some_and(|python| {
            let linea = python.read(cx).linea_hasta(self.archivo, byte);
            matches!(linea.split_whitespace().next(), Some("import" | "from"))
        })
    }
}

/// Dónde está una variable. Nunca dice cuánto vale.
fn describir(conocida: &Conocida) -> String {
    let textos = &t().variables;
    let linea = (conocida.variable.linea + 1).to_string();
    let archivo = conocida.archivo();
    let datos =
        [("nombre", conocida.variable.nombre.as_str()), ("archivo", &archivo), ("linea", &linea)];
    let texto = if conocida.es_referencia() { textos.esta_en_onepassword } else { textos.esta_en };
    rellenar(texto, &datos)
}

fn elemento(texto: &Rope, palabra: &Range<usize>, propuesta: Propuesta) -> CompletionItem {
    let cambio = match propuesta.cambio {
        Some(cambio) => posiciones::edicion(texto, cambio),
        None => {
            TextEdit::new(posiciones::en_editor(texto, palabra.clone()), propuesta.texto.clone())
        }
    };
    let adicionales = propuesta.adicionales.into_iter();
    let detalle = propuesta.importa_de.unwrap_or_else(|| nombre_de(propuesta.clase).to_owned());
    CompletionItem {
        label: propuesta.texto,
        kind: Some(clase(propuesta.clase)),
        detail: (!detalle.is_empty()).then_some(detalle),
        documentation: propuesta
            .documentacion
            .and_then(|texto| resumen(&texto))
            .map(|value| Documentation::MarkupContent(markdown(value))),
        text_edit: Some(CompletionTextEdit::Edit(cambio)),
        additional_text_edits: Some(adicionales.map(|c| posiciones::edicion(texto, c)).collect()),
        tags: propuesta.obsoleta.then(|| vec![CompletionItemTag::DEPRECATED]),
        ..Default::default()
    }
}

/// El menú solo enseña la primera línea si no cabe al lado, y en un bloque de código es la valla.
fn resumen(documentacion: &str) -> Option<String> {
    if !documentacion.starts_with("```") {
        return Some(documentacion.trim().to_owned()).filter(|d| !d.is_empty());
    }
    let mut lineas = documentacion.lines().filter(|l| !l.starts_with("```"));
    lineas.find(|l| !l.trim().is_empty()).map(|linea| format!("`{}`", linea.trim()))
}

fn clase(clase: ClaseSimbolo) -> CompletionItemKind {
    match clase {
        ClaseSimbolo::Funcion => CompletionItemKind::FUNCTION,
        ClaseSimbolo::Metodo => CompletionItemKind::METHOD,
        ClaseSimbolo::Clase => CompletionItemKind::CLASS,
        ClaseSimbolo::Modulo => CompletionItemKind::MODULE,
        ClaseSimbolo::Variable => CompletionItemKind::VARIABLE,
        ClaseSimbolo::Constante => CompletionItemKind::CONSTANT,
        ClaseSimbolo::Propiedad => CompletionItemKind::PROPERTY,
        ClaseSimbolo::PalabraClave => CompletionItemKind::KEYWORD,
        ClaseSimbolo::Otra => CompletionItemKind::TEXT,
    }
}

fn nombre_de(clase: ClaseSimbolo) -> &'static str {
    let textos = &t().codigo;
    match clase {
        ClaseSimbolo::Funcion => textos.funcion,
        ClaseSimbolo::Metodo => textos.metodo,
        ClaseSimbolo::Clase => textos.clase,
        ClaseSimbolo::Modulo => textos.modulo,
        ClaseSimbolo::Variable => textos.variable,
        ClaseSimbolo::Constante => textos.constante,
        ClaseSimbolo::Propiedad => textos.propiedad,
        ClaseSimbolo::PalabraClave => textos.palabra_clave,
        ClaseSimbolo::Otra => "",
    }
}

fn markdown(value: String) -> MarkupContent {
    MarkupContent { kind: MarkupKind::Markdown, value }
}

impl HoverProvider for Ayudas {
    fn hover(
        &self,
        texto: &Rope,
        byte: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        if let Some(rango) = self.variable_en(texto, byte, cx)
            && let Some(python) = self.python.upgrade()
        {
            let nombre = texto.slice(rango.clone()).to_string();
            let hallada = python.read(cx).variables.read(cx).buscar(&nombre).map(describir);
            // De la que falta ya informa su problema.
            return Task::ready(Ok(hallada.map(|texto_visible| Hover {
                contents: HoverContents::Markup(markdown(texto_visible)),
                range: Some(posiciones::en_editor(texto, rango)),
            })));
        }
        let (texto, posicion) = (texto.clone(), posiciones::posicion(texto, byte));
        self.pedir(
            cx,
            move |sesion, ruta| sesion.describir(ruta, posicion),
            move |descripcion| {
                descripcion.map(|d: Descripcion| Hover {
                    contents: HoverContents::Markup(markdown(d.texto)),
                    range: d
                        .tramo
                        .map(|t| posiciones::en_editor(&texto, posiciones::bytes(&texto, t))),
                })
            },
        )
    }
}

impl DefinitionProvider for Ayudas {
    fn definitions(
        &self,
        texto: &Rope,
        byte: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        // Sobre un espacio no hay nada que buscar.
        if texto.word_range(byte).is_none() {
            return Task::ready(Ok(vec![]));
        }
        if let Some(lugar) = self.lugar_de_variable(texto, byte, cx) {
            return Task::ready(Ok(enlace(&lugar).into_iter().collect()));
        }
        let posicion = posiciones::posicion(texto, byte);
        self.pedir(
            cx,
            move |sesion, ruta| sesion.definiciones(ruta, posicion),
            |lugares| lugares.unwrap_or_default().iter().filter_map(enlace).collect(),
        )
    }
}

/// Las posiciones van sin convertir: dependen del texto de destino, que quizá no está abierto.
fn enlace(lugar: &Lugar) -> Option<LocationLink> {
    let p = |p: Posicion| Position::new(p.linea, p.columna);
    let rango = lsp_types::Range::new(p(lugar.tramo.inicio), p(lugar.tramo.fin));
    Some(LocationLink {
        origin_selection_range: None,
        target_uri: Uri::from_str(Url::from_file_path(&lugar.ruta).ok()?.as_str()).ok()?,
        target_range: rango,
        target_selection_range: rango,
    })
}

impl CodeActionProvider for Ayudas {
    fn id(&self) -> SharedString {
        "python".into()
    }

    fn code_actions(
        &self,
        editor: Entity<EditorState>,
        rango: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<CodeAction>>> {
        let tramo = posiciones::tramo(editor.read(cx).text(), rango);
        let correcciones = self.pedir(
            cx,
            move |sesion, ruta| sesion.correcciones(ruta, tramo),
            Option::unwrap_or_default,
        );
        let ofrecidas = self.correcciones.clone();
        cx.spawn(async move |_| {
            let correcciones = correcciones.await?;
            let acciones = correcciones.iter().enumerate().map(accion).collect();
            ofrecidas.replace(correcciones);
            Ok(acciones)
        })
    }

    fn perform_code_action(
        &self,
        _: Entity<EditorState>,
        accion: CodeAction,
        _: bool,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<()>> {
        let elegida = accion.data.and_then(|n| n.as_u64()).unwrap_or_default() as usize;
        if let Some(correccion) = self.correcciones.borrow().get(elegida).cloned() {
            _ = self.python.update(cx, |_, cx| cx.emit(EventoPython::Corregir(correccion)));
        }
        Task::ready(Ok(()))
    }
}

fn accion((n, correccion): (usize, &Correccion)) -> CodeAction {
    let textos = &t().codigo;
    let titulo = &correccion.titulo;
    let importa = titulo.starts_with("from ") || titulo.starts_with("import ");
    let title = if correccion.silencia {
        textos.silenciar.to_owned()
    } else if importa {
        rellenar(textos.agregar, &[("texto", titulo)])
    } else {
        titulo.clone()
    };
    CodeAction { title, data: Some(n.into()), ..Default::default() }
}

#[cfg(test)]
mod pruebas {
    use super::resumen;

    #[test]
    fn el_resumen_nunca_queda_vacio() {
        let importa = "```\nfrom pathlib import Path\n```";
        assert_eq!(resumen(importa).as_deref(), Some("`from pathlib import Path`"));
        assert_eq!(resumen(" Hace algo.\nMás.").as_deref(), Some("Hace algo.\nMás."));
        assert_eq!((resumen("```\n\n```"), resumen(" ")), (None, None));
    }
}
