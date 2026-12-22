//! Convierte los datos del protocolo LSP en los de Codia y al revés.

use std::path::{Path, PathBuf};

use codia_aplicacion::{
    CambiosArchivo, ClaseSimbolo, Correccion, Descripcion, Firma, Gravedad, Lugar, Problema,
    Propuesta,
};
use codia_dominio::{CambioTexto, Posicion, Tramo};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use url::Url;

pub fn uri(ruta: &Path) -> String {
    Url::from_file_path(ruta).map(Into::into).unwrap_or_default()
}

pub fn ruta(uri: &str) -> Option<PathBuf> {
    let ruta = Url::parse(uri).ok()?.to_file_path().ok()?;
    // El servidor escribe la unidad en minúscula y Codia compara rutas exactas.
    let mut texto = ruta.into_os_string().into_string().ok()?;
    if texto.as_bytes().get(1) == Some(&b':') {
        texto[..1].make_ascii_uppercase();
    }
    Some(texto.into())
}

pub fn posicion(p: Posicion) -> Value {
    json!({"line": p.linea, "character": p.columna})
}

pub fn tramo(t: Tramo) -> Value {
    json!({"start": posicion(t.inicio), "end": posicion(t.fin)})
}

#[derive(Deserialize, Clone, Copy)]
struct Position {
    line: u32,
    character: u32,
}

#[derive(Deserialize, Clone, Copy)]
pub struct Range {
    start: Position,
    end: Position,
}

impl From<Range> for Tramo {
    fn from(r: Range) -> Self {
        let p = |p: Position| Posicion { linea: p.line, columna: p.character };
        Self { inicio: p(r.start), fin: p(r.end) }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TextEdit {
    range: Range,
    new_text: String,
}

impl From<TextEdit> for CambioTexto {
    fn from(e: TextEdit) -> Self {
        // El editor separa las líneas solo con `\n`.
        Self { tramo: e.range.into(), nuevo: e.new_text.replace("\r\n", "\n") }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Documentation {
    Texto(String),
    Marcado { value: String },
}

impl From<Documentation> for String {
    fn from(d: Documentation) -> Self {
        match d {
            Documentation::Texto(texto) | Documentation::Marcado { value: texto } => texto,
        }
    }
}

fn leer<T: DeserializeOwned>(valor: Value) -> Option<T> {
    serde_json::from_value(valor)
        .inspect_err(|e| log::warn!("Respuesta del analizador no reconocida: {e}"))
        .ok()
}

/// Una respuesta nula significa «nada», no un fallo.
fn leer_lista<T: DeserializeOwned>(valor: Value) -> Option<Vec<T>> {
    leer::<Option<Vec<T>>>(valor).map(Option::unwrap_or_default)
}

// Problemas -----------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Diagnostic {
    range: Range,
    severity: Option<u8>,
    message: String,
    code: Option<Value>,
    #[serde(default)]
    tags: Vec<u8>,
}

pub fn problemas(diagnosticos: Value) -> Vec<Problema> {
    let lista: Vec<Diagnostic> = leer_lista(diagnosticos).unwrap_or_default();
    lista
        .into_iter()
        .map(|d| Problema {
            tramo: d.range.into(),
            gravedad: match d.severity {
                Some(2) => Gravedad::Aviso,
                Some(3) => Gravedad::Informacion,
                Some(4) => Gravedad::Pista,
                _ => Gravedad::Error,
            },
            // Usa espacios duros para la sangría de los detalles.
            mensaje: d.message.replace('\u{a0}', " "),
            codigo: d.code.and_then(|c| match c {
                Value::String(texto) => Some(texto),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }),
            sin_uso: d.tags.contains(&1),
            obsoleto: d.tags.contains(&2),
        })
        .collect()
}

/// Diagnósticos, sin traducir, que tocan un tramo.
pub fn que_tocan(diagnosticos: &Value, tramo: Tramo) -> Vec<Value> {
    let toca = |d: &&Value| {
        Range::deserialize(&d["range"])
            .map(Tramo::from)
            .is_ok_and(|t| t.inicio <= tramo.fin && tramo.inicio <= t.fin)
    };
    diagnosticos.as_array().into_iter().flatten().filter(toca).cloned().collect()
}

// Propuestas ----------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(untagged)]
enum Completion {
    Lista { items: Vec<CompletionItem> },
    Sueltas(Vec<CompletionItem>),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompletionItem {
    label: String,
    kind: Option<u8>,
    sort_text: Option<String>,
    label_details: Option<LabelDetails>,
    documentation: Option<Documentation>,
    insert_text: Option<String>,
    text_edit: Option<TextEdit>,
    #[serde(default)]
    additional_text_edits: Vec<TextEdit>,
    #[serde(default)]
    tags: Vec<u8>,
}

#[derive(Deserialize)]
struct LabelDetails {
    description: Option<String>,
}

fn clase(kind: Option<u8>) -> ClaseSimbolo {
    match kind {
        Some(2 | 4) => ClaseSimbolo::Metodo,
        Some(3) => ClaseSimbolo::Funcion,
        Some(7 | 8 | 13 | 22) => ClaseSimbolo::Clase,
        Some(9 | 17 | 19) => ClaseSimbolo::Modulo,
        Some(6) => ClaseSimbolo::Variable,
        Some(20 | 21) => ClaseSimbolo::Constante,
        Some(5 | 10) => ClaseSimbolo::Propiedad,
        Some(14) => ClaseSimbolo::PalabraClave,
        _ => ClaseSimbolo::Otra,
    }
}

pub fn propuestas(valor: Value) -> Option<Vec<Propuesta>> {
    let mut lista = match leer::<Option<Completion>>(valor)? {
        Some(Completion::Lista { items } | Completion::Sueltas(items)) => items,
        None => vec![],
    };
    lista.sort_by(|a, b| {
        let orden = |i: &CompletionItem| i.sort_text.clone().unwrap_or_else(|| i.label.clone());
        orden(a).cmp(&orden(b))
    });
    let traducir = |i: CompletionItem| {
        let cambio = i.text_edit.map(CambioTexto::from);
        Propuesta {
            texto: i.insert_text.filter(|_| cambio.is_none()).unwrap_or(i.label),
            clase: clase(i.kind),
            importa_de: (!i.additional_text_edits.is_empty())
                .then_some(i.label_details)
                .flatten()
                .and_then(|d| d.description),
            documentacion: i.documentation.map(Into::into),
            cambio,
            adicionales: i.additional_text_edits.into_iter().map(Into::into).collect(),
            obsoleta: i.tags.contains(&1),
        }
    };
    Some(lista.into_iter().map(traducir).collect())
}

// Documentación y firma -----------------------------------------------------------------------

/// Quita «(function) » y similares: están en inglés y la definición ya lo dice.
fn sin_etiqueta(texto: String) -> String {
    let Some((valla, resto)) = texto.split_once("\n(") else { return texto };
    match resto.split_once(") ") {
        Some((etiqueta, codigo))
            if valla.starts_with("```")
                && etiqueta.chars().all(|c| c.is_ascii_lowercase() || c == ' ') =>
        {
            format!("{valla}\n{codigo}")
        }
        _ => texto,
    }
}

pub fn descripcion(valor: Value) -> Option<Descripcion> {
    #[derive(Deserialize)]
    struct Hover {
        contents: Documentation,
        range: Option<Range>,
    }
    let hover = leer::<Option<Hover>>(valor)??;
    let texto = sin_etiqueta(String::from(hover.contents));
    (!texto.trim().is_empty()).then(|| Descripcion { texto, tramo: hover.range.map(Into::into) })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignatureHelp {
    signatures: Vec<SignatureInformation>,
    active_signature: Option<usize>,
    active_parameter: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignatureInformation {
    label: String,
    documentation: Option<Documentation>,
    #[serde(default)]
    parameters: Vec<ParameterInformation>,
    active_parameter: Option<usize>,
}

#[derive(Deserialize)]
struct ParameterInformation {
    label: ParameterLabel,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ParameterLabel {
    /// Inicio y fin en UTF-16.
    Tramo([u32; 2]),
    Texto(String),
}

pub fn firma(valor: Value) -> Option<Firma> {
    let mut ayuda = leer::<Option<SignatureHelp>>(valor)??;
    let activa = ayuda.active_signature.unwrap_or(0);
    if ayuda.signatures.len() <= activa {
        return None;
    }
    let firma = ayuda.signatures.swap_remove(activa);
    let parametro = firma
        .active_parameter
        .or(ayuda.active_parameter)
        .and_then(|i| firma.parameters.get(i))
        .and_then(|p| match &p.label {
            ParameterLabel::Tramo([inicio, fin]) => {
                let byte =
                    |columna| codia_dominio::byte_de(&firma.label, Posicion { linea: 0, columna });
                Some(byte(*inicio)..byte(*fin))
            }
            ParameterLabel::Texto(texto) => {
                firma.label.find(texto.as_str()).map(|i| i..i + texto.len())
            }
        })
        .filter(|r| r.start < r.end);
    Some(Firma {
        parametro,
        documentacion: firma.documentation.map(String::from).filter(|d| !d.trim().is_empty()),
        texto: firma.label,
    })
}

// Lugares y cambios ---------------------------------------------------------------------------

pub fn lugares(valor: Value) -> Option<Vec<Lugar>> {
    #[derive(Deserialize)]
    #[serde(untagged, rename_all_fields = "camelCase")]
    enum Location {
        Sitio { uri: String, range: Range },
        Enlace { target_uri: String, target_selection_range: Range },
    }
    // El protocolo admite un solo lugar sin lista.
    let valor = if valor.is_object() { json!([valor]) } else { valor };
    let traducir = |l| {
        let (uri, rango) = match l {
            Location::Sitio { uri, range } => (uri, range),
            Location::Enlace { target_uri, target_selection_range } => {
                (target_uri, target_selection_range)
            }
        };
        Some(Lugar { ruta: ruta(&uri)?, tramo: rango.into() })
    };
    Some(leer_lista(valor)?.into_iter().filter_map(traducir).collect())
}

/// `None` si pide algo más que cambiar textos: aplicarlo a medias rompería el código.
pub fn cambios(valor: Value) -> Option<Vec<CambiosArchivo>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct WorkspaceEdit {
        document_changes: Option<Vec<DocumentChange>>,
        changes: Option<std::collections::BTreeMap<String, Vec<TextEdit>>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DocumentChange {
        text_document: TextDocument,
        edits: Vec<TextEdit>,
    }
    #[derive(Deserialize)]
    struct TextDocument {
        uri: String,
    }
    let edicion = leer::<Option<WorkspaceEdit>>(valor)??;
    let por_uri: Vec<_> = match (edicion.document_changes, edicion.changes) {
        (Some(lista), _) => lista.into_iter().map(|c| (c.text_document.uri, c.edits)).collect(),
        (None, Some(mapa)) => mapa.into_iter().collect(),
        (None, None) => vec![],
    };
    let mut archivos: Vec<CambiosArchivo> = vec![];
    for (uri, ediciones) in por_uri {
        let ruta = ruta(&uri)?;
        let ediciones = ediciones.into_iter().map(CambioTexto::from);
        match archivos.iter_mut().find(|a| a.ruta == ruta) {
            Some(archivo) => archivo.cambios.extend(ediciones),
            None => archivos.push(CambiosArchivo { ruta, cambios: ediciones.collect() }),
        }
    }
    Some(archivos)
}

pub fn correcciones(valor: Value) -> Option<Vec<Correccion>> {
    #[derive(Deserialize)]
    struct CodeAction {
        title: String,
        edit: Option<Value>,
    }
    let traducir = |a: CodeAction| {
        let archivos = cambios(a.edit?)?;
        Some(Correccion {
            silencia: a.title.contains("pyright: ignore"),
            titulo: a.title,
            archivos,
        })
    };
    Some(leer_lista(valor)?.into_iter().filter_map(traducir).collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn rango(l1: u32, c1: u32, l2: u32, c2: u32) -> Value {
        let p = |linea, columna| Posicion { linea, columna };
        tramo(Tramo { inicio: p(l1, c1), fin: p(l2, c2) })
    }

    #[test]
    fn las_rutas_van_y_vuelven() {
        for original in [r"C:\Mis proyectos\año #1\a%20b.py", r"C:\p\[x]\ñ.py"] {
            let ida = uri(Path::new(original));
            assert!(ida.starts_with("file:///") && !ida.contains(' '), "{ida}");
            assert_eq!(ruta(&ida).unwrap(), Path::new(original));
        }
        // Así las escribe basedpyright.
        assert_eq!(ruta("file:///c%3A/p/a.py").unwrap(), Path::new(r"C:\p\a.py"));
        assert_eq!(ruta("untitled:1"), None);
    }

    #[test]
    fn ordena_las_propuestas_y_conserva_la_importacion() {
        let valor = json!({"isIncomplete": true, "items": [
            {"label": "Path", "kind": 7, "sortText": "15", "labelDetails": {"description": "pathlib"},
             "textEdit": {"range": rango(3, 0, 3, 2), "newText": "Path"},
             "additionalTextEdits": [{"range": rango(0, 0, 0, 0), "newText": "from pathlib import Path\n\n"}]},
            {"label": "pasos", "kind": 6, "sortText": "02", "tags": [1]},
        ]});
        let [pasos, path] = &propuestas(valor).unwrap()[..] else { panic!("dos propuestas") };
        assert_eq!((pasos.texto.as_str(), pasos.obsoleta), ("pasos", true));
        assert_eq!(pasos.importa_de, None);
        assert_eq!(path.importa_de.as_deref(), Some("pathlib"));
        assert_eq!(path.adicionales[0].nuevo, "from pathlib import Path\n\n");
        assert_eq!(propuestas(Value::Null).unwrap(), []);
        assert_eq!(propuestas(json!("otra cosa")), None);
    }

    #[test]
    fn señala_el_parametro_activo() {
        let valor = json!({"signatures": [{"label": "(ñ: int, b: str) -> None",
            "parameters": [{"label": [1, 7]}, {"label": [9, 15]}], "activeParameter": 1}],
            "activeSignature": 0});
        let firma = firma(valor).unwrap();
        assert_eq!(&firma.texto[firma.parametro.unwrap()], "b: str");
        assert_eq!(super::firma(Value::Null), None);
        assert_eq!(super::firma(json!({"signatures": []})), None);
    }

    #[test]
    fn junta_los_cambios_de_cada_archivo() {
        let edicion = |texto: &str| json!({"range": rango(0, 0, 0, 1), "newText": texto});
        let documento = |nombre: &str, texto: &str| {
            json!({"textDocument": {"uri": format!("file:///C:/{nombre}"), "version": null},
                   "edits": [edicion(texto)]})
        };
        let lista = json!({"documentChanges": [documento("a", "1"), documento("b", "2"), documento("a", "3\r\n")]});
        let archivos = cambios(lista).unwrap();
        assert_eq!(archivos.len(), 2);
        assert_eq!(archivos[0].cambios[1].nuevo, "3\n");
        // Renombrar un archivo no está admitido: no se aplica solo una parte.
        let mixta = json!({"documentChanges": [documento("a", "1"), {"kind": "rename"}]});
        assert_eq!(cambios(mixta), None);
    }

    #[test]
    fn traduce_los_problemas() {
        let valor = json!([
            {"range": rango(1, 0, 1, 5), "message": "a\n\u{a0}\u{a0}b", "code": "reglaX"},
            {"range": rango(2, 0, 2, 5), "message": "sobra", "severity": 4, "tags": [1]},
        ]);
        let lista = problemas(valor.clone());
        assert_eq!((lista[0].gravedad, lista[0].mensaje.as_str()), (Gravedad::Error, "a\n  b"));
        assert_eq!(lista[0].codigo.as_deref(), Some("reglaX"));
        assert!(lista[1].sin_uso && lista[1].gravedad == Gravedad::Pista);
        let p = |linea, columna| Posicion { linea, columna };
        let tocan = |t| que_tocan(&valor, t).len();
        assert_eq!(tocan(Tramo { inicio: p(1, 5), fin: p(1, 5) }), 1, "el borde también cuenta");
        assert_eq!(tocan(Tramo { inicio: p(0, 0), fin: p(9, 0) }), 2);
        assert_eq!(tocan(Tramo { inicio: p(5, 0), fin: p(5, 0) }), 0);
    }

    #[test]
    fn la_descripcion_no_lleva_etiquetas_en_ingles() {
        let de = |texto: &str| {
            let valor = json!({"contents": {"kind": "markdown", "value": texto}});
            descripcion(valor).unwrap().texto
        };
        assert_eq!(
            de("```python\n(type alias) A: int\n```\n(x) y"),
            "```python\nA: int\n```\n(x) y"
        );
        assert_eq!(de("Dice\n(algo) así"), "Dice\n(algo) así");
        assert_eq!(de("```python\nclass A\n```"), "```python\nclass A\n```");
    }
}
