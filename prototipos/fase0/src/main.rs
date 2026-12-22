//! Prueba técnica de la fase 0: Mica, archivo grande y autocompletado real.
//!
//! Uso: `codia-fase0 <archivo.py> [--medir <resultado.json>] [--autocompletado] [--sin-lsp]`

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod lsp;
mod medicion;
mod proveedor;

use std::{path::PathBuf, rc::Rc, time::Instant};

use anyhow::{Context as _, Result};
use gpui_kit::component::{
    ActiveTheme, Theme, ThemeMode,
    highlighter::{Diagnostic, DiagnosticSeverity, LanguageConfig, LanguageRegistry},
    input::{Editor, EditorState, InputEditsEvent, RopeExt as _, TabSize},
};
use gpui_kit::{prelude::*, *};

use crate::proveedor::Python;

pub struct Argumentos {
    archivo: PathBuf,
    medir: Option<PathBuf>,
    con_lsp: bool,
    parte: String,
}

impl Argumentos {
    fn leer() -> Result<Self> {
        let mut argumentos = std::env::args_os().skip(1);
        let (mut archivo, mut medir, mut con_lsp) = (None, None, true);
        let mut parte = String::from("edicion");
        while let Some(argumento) = argumentos.next() {
            match argumento.to_str() {
                Some("--medir") => medir = argumentos.next().map(PathBuf::from),
                Some("--sin-lsp") => con_lsp = false,
                Some("--autocompletado") => parte = "autocompletado".into(),
                _ => archivo = Some(PathBuf::from(argumento)),
            }
        }
        let archivo = archivo.context("falta el archivo que se va a abrir")?;
        Ok(Self {
            archivo: std::path::absolute(archivo)?,
            medir,
            con_lsp,
            parte,
        })
    }
}

pub struct Ventana {
    pub editor: Entity<EditorState>,
    pub python: Option<Rc<Python>>,
    pub problemas: usize,
    titulo: SharedString,
    _suscripcion: Subscription,
}

impl Ventana {
    fn nueva(argumentos: &Argumentos, window: &mut Window, cx: &mut Context<Self>) -> Result<Self> {
        let texto = std::fs::read_to_string(&argumentos.archivo)?;
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("python")
                .line_number(true)
                .indent_guides(true)
                .folding(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: false,
                })
                .default_value(texto.clone())
        });

        let python = if argumentos.con_lsp {
            let (python, avisos) = Python::iniciar(&argumentos.archivo, &texto, cx)?;
            let python = Rc::new(python);
            editor.update(cx, |editor, _| {
                let lsp = editor.lsp_mut();
                lsp.completion_provider = Some(python.clone());
                lsp.hover_provider = Some(python.clone());
                lsp.definition_provider = Some(python.clone());
            });
            cx.spawn(async move |ventana, cx| {
                while let Ok(aviso) = avisos.recv().await {
                    if aviso["method"] == "textDocument/publishDiagnostics"
                        && ventana
                            .update(cx, |v, cx| v.mostrar_problemas(&aviso, cx))
                            .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Some(python)
        } else {
            None
        };

        let suscripcion = cx.subscribe(&editor, |ventana, _, evento: &InputEditsEvent, _| {
            if let Some(python) = &ventana.python {
                python.sincronizar(evento.edits());
            }
        });
        let foco = editor.focus_handle(cx);
        window.defer(cx, move |window, cx| foco.focus(window, cx));

        Ok(Self {
            editor,
            python,
            problemas: 0,
            titulo: argumentos.archivo.display().to_string().into(),
            _suscripcion: suscripcion,
        })
    }

    fn mostrar_problemas(&mut self, aviso: &serde_json::Value, cx: &mut Context<Self>) {
        let Ok(mut recibidos) = serde_json::from_value::<Vec<lsp_types::Diagnostic>>(
            aviso["params"]["diagnostics"].clone(),
        ) else {
            return;
        };
        self.problemas = recibidos.len();
        // Si dos avisos ocupan el mismo rango, se pinta solo el más grave (LSP: 1 = error).
        let gravedad = |d: &lsp_types::Diagnostic| match d.severity {
            Some(lsp_types::DiagnosticSeverity::ERROR) => 1,
            Some(lsp_types::DiagnosticSeverity::WARNING) => 2,
            _ => 3,
        };
        recibidos.sort_by_key(|d| (d.range.start, d.range.end, gravedad(d)));
        recibidos.dedup_by_key(|d| d.range);
        self.editor.update(cx, |editor, cx| {
            let texto = editor.text().clone();
            let Some(problemas) = editor.diagnostics_mut() else {
                return;
            };
            problemas.reset(&texto);
            problemas.extend(recibidos.into_iter().map(|d| {
                let inicio = proveedor::desde_utf16(&texto, d.range.start);
                let fin = proveedor::desde_utf16(&texto, d.range.end);
                let gravedad = match d.severity {
                    Some(lsp_types::DiagnosticSeverity::ERROR) => DiagnosticSeverity::Error,
                    Some(lsp_types::DiagnosticSeverity::WARNING) => DiagnosticSeverity::Warning,
                    Some(lsp_types::DiagnosticSeverity::INFORMATION) => DiagnosticSeverity::Info,
                    _ => DiagnosticSeverity::Hint,
                };
                Diagnostic::new(
                    texto.offset_to_position(inicio)..texto.offset_to_position(fin),
                    d.message,
                )
                .with_severity(gravedad)
            }));
            cx.notify();
        });
        cx.notify();
    }
}

impl Render for Ventana {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let posicion = self.editor.read(cx).cursor_position();
        // Los paneles son translúcidos para dejar ver Mica; el código va sobre un fondo casi opaco.
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(cx.theme().foreground)
            .child(div().px_4().py_2().text_sm().child(self.titulo.clone()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx_2()
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(hsla(0., 0., 1., 0.10))
                    .bg(hsla(0.62, 0.15, 0.09, 0.88))
                    .font_family("Cascadia Code")
                    .text_sm()
                    .child(
                        Editor::new(&self.editor)
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.)),
                    ),
            )
            .child(
                div()
                    .px_4()
                    .py_1()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .child(format!("Problemas: {}", self.problemas))
                    .child(format!(
                        "Línea {}, columna {}",
                        posicion.line + 1,
                        posicion.character + 1
                    )),
            )
    }
}

fn registrar_python() {
    LanguageRegistry::singleton().register(
        "python",
        &LanguageConfig::new(
            "python",
            tree_sitter_python::LANGUAGE.into(),
            vec![],
            // La consulta oficial no marca `type` como palabra clave (PEP 695).
            &format!(
                "{}\n(type_alias_statement \"type\" @keyword)",
                tree_sitter_python::HIGHLIGHTS_QUERY
            ),
            "",
            "",
        ),
    );
}

fn main() -> Result<()> {
    let inicio = Instant::now();
    let argumentos = Argumentos::leer()?;
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            registrar_python();
            Theme::change(ThemeMode::Dark, None, cx);
            // La raíz de gpui-kit pinta este color sobre toda la ventana y taparía Mica.
            Theme::update(cx, |tema| tema.background = transparent_black());
            cx.on_window_closed(|cx, _| cx.quit()).detach();

            let opciones = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
                window_background: WindowBackgroundAppearance::MicaBackdrop,
                // Sin foco se limitaría a 30 fps y falsearía las mediciones.
                inactive_frame_interval: None,
                titlebar: Some(TitlebarOptions {
                    title: Some("Codia - fase 0".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let medir = argumentos.medir.clone();
            let parte = argumentos.parte.clone();
            let abierta = gpui_kit::open_window(opciones, cx, move |window, cx| {
                cx.new(|cx| {
                    Ventana::nueva(&argumentos, window, cx).expect("no se pudo abrir el archivo")
                })
            });
            cx.spawn(async move |cx| {
                let (ventana, vista) = abierta.await?;
                if let Some(destino) = medir
                    && let Err(error) =
                        medicion::ejecutar(ventana, vista, inicio, &destino, &parte, cx).await
                {
                    std::fs::write(
                        &destino,
                        serde_json::json!({"error": format!("{error:#}")}).to_string(),
                    )?;
                }
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
        });
    Ok(())
}
