//! Une basedpyright con los puntos de extensión del editor.

use std::{cell::Cell, path::Path, rc::Rc, sync::Arc};

use anyhow::{Context as _, Result};
use gpui_kit::component::input::{
    CompletionProvider, DefinitionProvider, HoverProvider, InputEdit, Point, Rope, RopeExt as _,
};
use gpui_kit::{App, AppContext as _, Task, Window};
use lsp_types::{
    CompletionContext, CompletionResponse, CompletionTextEdit, Hover, LocationLink, Position,
    TextEdit,
};
use serde_json::{Value, json};
use smol::channel::Receiver;

use crate::lsp::ClienteLsp;

pub struct Python {
    pub cliente: Arc<ClienteLsp>,
    uri: String,
    version: Cell<i32>,
    completado_en_curso: Rc<Cell<Option<i64>>>,
}

impl Python {
    pub fn iniciar(archivo: &Path, texto: &str, cx: &App) -> Result<(Self, Receiver<Value>)> {
        let raiz = archivo.parent().context("el archivo no tiene carpeta")?;
        let ejecutable = std::env::home_dir()
            .context("sin carpeta de usuario")?
            .join(".local/bin/basedpyright-langserver.exe");
        let (cliente, avisos) = ClienteLsp::iniciar(&ejecutable, raiz)?;
        let uri = uri_de(archivo);
        let uri_raiz = uri_de(raiz);

        let respuesta = cliente.pedir(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": uri_raiz,
                "workspaceFolders": [{"uri": uri_raiz, "name": "prueba"}],
                "capabilities": {
                    "workspace": {"configuration": true, "workspaceFolders": true},
                    "textDocument": {
                        "synchronization": {"didSave": true},
                        "completion": {"contextSupport": true, "completionItem": {
                            "documentationFormat": ["markdown", "plaintext"]
                        }},
                        "hover": {"contentFormat": ["markdown", "plaintext"]},
                        "definition": {"linkSupport": true},
                        "publishDiagnostics": {}
                    }
                }
            }),
        );
        let abrir = json!({"textDocument": {
            "uri": uri, "languageId": "python", "version": 1, "text": texto
        }});
        cx.background_spawn({
            let cliente = cliente.clone();
            async move {
                respuesta.await?;
                cliente.notificar("initialized", json!({}));
                cliente.notificar("textDocument/didOpen", abrir);
                anyhow::Ok(())
            }
        })
        .detach();
        Ok((
            Self {
                cliente,
                uri,
                version: Cell::new(1),
                completado_en_curso: Rc::default(),
            },
            avisos,
        ))
    }

    /// Envía solo lo que cambió: reenviar 50 000 líneas por tecla sería inviable.
    pub fn sincronizar(&self, ediciones: &[(InputEdit, Rope)]) {
        let cambios: Vec<Value> = ediciones
            .iter()
            .map(|(edicion, despues)| {
                // El inicio es igual antes y después; el final antiguo solo se conoce en
                // bytes de línea, exactos mientras lo borrado sea ASCII (basta en la prueba).
                let inicio = a_utf16(despues, edicion.start_byte);
                let fin = fin_antiguo(edicion, inicio);
                let nuevo = despues
                    .slice(edicion.start_byte..edicion.new_end_byte)
                    .to_string();
                json!({"range": {"start": inicio, "end": fin}, "text": nuevo})
            })
            .collect();
        self.version.set(self.version.get() + 1);
        self.cliente.notificar(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": self.uri, "version": self.version.get()},
                "contentChanges": cambios
            }),
        );
    }

    pub fn posicion(&self, texto: &Rope, byte: usize) -> Value {
        json!({"textDocument": {"uri": self.uri}, "position": a_utf16(texto, byte)})
    }
}

fn fin_antiguo(edicion: &InputEdit, inicio: Position) -> Position {
    let Point {
        row: fila_inicio,
        column: columna_inicio,
        ..
    } = edicion.start_position;
    let Point {
        row: fila_fin,
        column: columna_fin,
        ..
    } = edicion.old_end_position;
    if fila_inicio == fila_fin {
        Position::new(
            inicio.line,
            inicio.character + (columna_fin - columna_inicio) as u32,
        )
    } else {
        Position::new(fila_fin as u32, columna_fin as u32)
    }
}

/// LSP cuenta columnas en UTF-16; el editor, en caracteres.
pub fn a_utf16(texto: &Rope, byte: usize) -> Position {
    let punto = texto.offset_to_point(byte);
    let linea = texto.slice_line(punto.row);
    Position::new(
        punto.row as u32,
        linea.byte_to_utf16_idx(punto.column) as u32,
    )
}

pub fn desde_utf16(texto: &Rope, posicion: Position) -> usize {
    let fila = posicion.line as usize;
    if fila >= texto.lines_len() {
        return texto.len();
    }
    let linea = texto.slice_line(fila);
    let columna = (posicion.character as usize).min(linea.len_utf16());
    texto.line_start_offset(fila) + linea.utf16_to_byte_idx(columna)
}

fn a_editor(texto: &Rope, rango: lsp_types::Range) -> lsp_types::Range {
    lsp_types::Range::new(
        texto.offset_to_position(desde_utf16(texto, rango.start)),
        texto.offset_to_position(desde_utf16(texto, rango.end)),
    )
}

fn palabra_antes(texto: &Rope, byte: usize) -> lsp_types::Range {
    let antes = texto
        .slice(texto.line_start_offset(texto.offset_to_point(byte).row)..byte)
        .to_string();
    let largo: usize = antes
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum();
    lsp_types::Range::new(
        texto.offset_to_position(byte - largo),
        texto.offset_to_position(byte),
    )
}

fn uri_de(ruta: &Path) -> String {
    let mut uri = String::from("file:///");
    for byte in ruta.to_string_lossy().replace('\\', "/").bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

impl CompletionProvider for Python {
    fn completions(
        &self,
        texto: &Rope,
        byte: usize,
        _: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let cliente = self.cliente.clone();
        let posicion = self.posicion(texto, byte);
        let texto = texto.clone();
        // El editor llama aquí antes de emitir la edición. Una tarea del hilo principal se
        // ejecuta después de `sincronizar`, así el servidor ya conoce el texto nuevo.
        let en_curso = self.completado_en_curso.clone();
        let respuesta = cx.spawn(async move |_| {
            if let Some(anterior) = en_curso.take() {
                cliente.cancelar(anterior);
            }
            let (id, respuesta) = cliente.pedir_con_id("textDocument/completion", posicion);
            en_curso.set(Some(id));
            respuesta.await
        });
        cx.background_spawn(async move {
            let respuesta: Option<CompletionResponse> = serde_json::from_value(respuesta.await?)?;
            let mut elementos = match respuesta {
                Some(CompletionResponse::Array(elementos)) => elementos,
                Some(CompletionResponse::List(lista)) => lista.items,
                None => vec![],
            };
            elementos.sort_by(|a, b| {
                a.sort_text
                    .as_ref()
                    .unwrap_or(&a.label)
                    .cmp(b.sort_text.as_ref().unwrap_or(&b.label))
            });
            let convertir =
                |edicion: &mut TextEdit| edicion.range = a_editor(&texto, edicion.range);
            let palabra = palabra_antes(&texto, byte);
            for elemento in &mut elementos {
                if let Some(CompletionTextEdit::Edit(edicion)) = &mut elemento.text_edit {
                    convertir(edicion);
                } else if elemento.text_edit.is_none() {
                    // basedpyright no envía el rango: se reemplaza la palabra que se está escribiendo.
                    let nuevo = elemento
                        .insert_text
                        .take()
                        .unwrap_or_else(|| elemento.label.clone());
                    elemento.text_edit =
                        Some(CompletionTextEdit::Edit(TextEdit::new(palabra, nuevo)));
                }
                elemento
                    .additional_text_edits
                    .iter_mut()
                    .flatten()
                    .for_each(convertir);
            }
            Ok(CompletionResponse::Array(elementos))
        })
    }

    fn is_completion_trigger(&self, _: usize, nuevo: &str, _: &mut App) -> bool {
        nuevo
            .chars()
            .last()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
    }
}

impl HoverProvider for Python {
    fn hover(
        &self,
        texto: &Rope,
        byte: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let pedido = self
            .cliente
            .pedir("textDocument/hover", self.posicion(texto, byte));
        let texto = texto.clone();
        cx.background_spawn(async move {
            let mut hover: Option<Hover> = serde_json::from_value(pedido.await?)?;
            if let Some(rango) = hover.as_mut().and_then(|h| h.range.as_mut()) {
                *rango = a_editor(&texto, *rango);
            }
            Ok(hover)
        })
    }
}

impl DefinitionProvider for Python {
    fn definitions(
        &self,
        texto: &Rope,
        byte: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let pedido = self
            .cliente
            .pedir("textDocument/definition", self.posicion(texto, byte));
        cx.background_spawn(async move {
            Ok(
                serde_json::from_value::<Option<Vec<LocationLink>>>(pedido.await?)?
                    .unwrap_or_default(),
            )
        })
    }
}
