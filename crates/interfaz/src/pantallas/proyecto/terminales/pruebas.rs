//! Terminales y ejecución con programas reales de Windows.

use std::sync::Arc;

use codia_aplicacion::{Configuraciones, Lanzador};
use codia_dominio::{Configuracion, Objetivo};
use gpui_kit::{
    ClipboardItem, Focusable as _, Modifiers, MouseButton, TestAppContext,
    component::WindowExt as _, point, px,
};

use super::super::{
    codigo::pruebas::UvFalso,
    inferior::Seccion,
    pruebas::{Caso, abrir_con, hasta},
    terminal::EstadoTerminal,
};

/// Proyecto de confianza cuyos «programas de Python» son órdenes de PowerShell.
async fn abrir(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> (Caso, Arc<UvFalso>) {
    let uv = Arc::new(UvFalso::default());
    let copia = uv.clone();
    let caso = abrir_con(archivos, cx, move |servicios| {
        servicios.lanzador = Arc::new(Lanzador::nuevo(copia.clone(), servicios.entorno.clone()));
        servicios.uv = copia;
    })
    .await;
    caso.con(cx, |v, _, cx| {
        v.de_confianza = true;
        cx.notify();
    });
    (caso, uv)
}

fn texto(caso: &Caso, cx: &TestAppContext) -> String {
    caso.lee(cx, |v, cx| v.terminal_visible().map(|p| p.vista.read(cx).texto()).unwrap_or_default())
}

fn estado(caso: &Caso, cx: &TestAppContext) -> Option<EstadoTerminal> {
    caso.lee(cx, |v, cx| v.terminal_visible().map(|p| p.vista.read(cx).estado()))
}

async fn hasta_ver(caso: &Caso, buscado: &str, cx: &mut TestAppContext) {
    hasta(cx, |cx| {
        caso.asentar(cx);
        texto(caso, cx).contains(buscado)
    })
    .await;
}

#[gpui_kit::test]
async fn ejecuta_el_archivo_abierto_guardandolo_antes(cx: &mut TestAppContext) {
    let (caso, uv) = abrir(&[("a.py", "'viejo'")], cx).await;
    caso.teclas("ctrl-f5", cx);
    assert!(uv.hecho.lock().unwrap().is_empty(), "no hay nada abierto que ejecutar");
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-a", cx);
    caso.escribir("Read-Host nombre", cx);
    caso.teclas("ctrl-f5", cx);
    hasta_ver(&caso, "nombre:", cx).await;
    assert_eq!(caso.en_disco("a.py"), "Read-Host nombre");
    assert!(uv.hecho.lock().unwrap()[0].contains("Suelto"), "sin uv.lock no se toca nada");

    // El teclado pasa al programa, con acentos y borrado.
    caso.escribir("añox", cx);
    caso.teclas("backspace enter", cx);
    hasta(cx, |cx| estado(&caso, cx) == Some(EstadoTerminal::Terminada(0))).await;
    hasta_ver(&caso, "\naño", cx).await;

    // Terminado el programa, Ctrl+P vuelve a ser de Codia.
    caso.teclas("ctrl-p", cx);
    assert!(caso.lee(cx, |v, _| v.paleta.is_some()));
    caso.teclas("escape", cx);

    // Ejecutar de nuevo usa la misma pestaña.
    caso.teclas("ctrl-f5", cx);
    hasta(cx, |cx| estado(&caso, cx) == Some(EstadoTerminal::EnMarcha)).await;
    assert_eq!(caso.lee(cx, |v, _| v.terminales.len()), 1);
}

#[gpui_kit::test]
async fn detiene_un_programa_y_explica_como_termino(cx: &mut TestAppContext) {
    let (caso, _) = abrir(&[("a.py", "'listo'; Start-Sleep 60"), ("b.py", "exit 3")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-shift-f5", cx);
    hasta_ver(&caso, "listo", cx).await;
    // La segunda vez no espera a que termine por las buenas.
    caso.teclas("shift-f5", cx);
    caso.teclas("shift-f5", cx);
    hasta(cx, |cx| matches!(estado(&caso, cx), Some(EstadoTerminal::Terminada(_)))).await;
    assert!(caso.lee(cx, |v, cx| v.ejecucion_en_marcha(cx).is_none()));

    caso.abrir_archivo("b.py", cx).await;
    caso.teclas("ctrl-shift-f5", cx);
    hasta(cx, |cx| estado(&caso, cx) == Some(EstadoTerminal::Terminada(3))).await;
    assert_eq!(caso.lee(cx, |v, _| v.terminales.len()), 2);
}

#[gpui_kit::test]
async fn sin_confianza_no_se_ejecuta_nada(cx: &mut TestAppContext) {
    let (caso, uv) = abrir(&[("a.py", "'hecho'")], cx).await;
    caso.con(cx, |v, _, _| v.de_confianza = false);
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-f5", cx);
    caso.teclas("escape", cx);
    caso.teclas("ctrl-shift-t", cx);
    caso.teclas("escape", cx);
    assert!(uv.hecho.lock().unwrap().is_empty());
    assert!(caso.lee(cx, |v, _| v.terminales.is_empty()));
    // Al confiar, sigue con lo que se había pedido.
    caso.teclas("ctrl-f5", cx);
    caso.teclas("enter", cx);
    hasta_ver(&caso, "hecho", cx).await;
}

#[gpui_kit::test]
async fn abre_varias_terminales_y_vuelve_al_editor(cx: &mut TestAppContext) {
    let (caso, _) = abrir(&[("a.py", "x")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let enfocada = |cx: &mut TestAppContext| {
        caso.con(cx, |v, window, cx| {
            v.terminal_visible().is_some_and(|p| p.vista.focus_handle(cx).is_focused(window))
        })
    };
    caso.teclas("ctrl-shift-t", cx);
    hasta(cx, |cx| caso.lee(cx, |v, _| v.terminales.len()) == 1).await;
    hasta_ver(&caso, ">", cx).await;
    assert!(enfocada(cx));
    // Ctrl+W es del programa: no cierra el archivo.
    caso.teclas("ctrl-w", cx);
    assert_eq!(caso.activo(cx).as_deref(), Some("a.py"));
    caso.escribir("echo uno_dos", cx);
    caso.teclas("enter", cx);
    hasta_ver(&caso, "\nuno_dos", cx).await;

    caso.teclas("ctrl-alt-t", cx);
    hasta(cx, |cx| caso.lee(cx, |v, _| v.terminales.len()) == 2).await;
    caso.teclas("ctrl-shift-t", cx);
    assert_eq!(caso.lee(cx, |v, _| v.seccion), None);
    assert!(!enfocada(cx));
    caso.teclas("ctrl-shift-t", cx);
    assert!(enfocada(cx), "vuelve a la última");
    caso.teclas("ctrl-alt-w", cx);
    assert_eq!(caso.lee(cx, |v, _| v.terminales.len()), 1);
    assert!(texto(&caso, cx).contains("uno_dos"), "queda la otra");

    // Al salir del intérprete se cierra su pestaña y el panel.
    caso.escribir("exit", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.lee(cx, |v, _| v.terminales.is_empty() && v.seccion.is_none())).await;
}

#[gpui_kit::test]
async fn copia_pega_y_abre_enlaces(cx: &mut TestAppContext) {
    let programa = "'en b.py:2: aviso'; Read-Host pega";
    let (caso, _) = abrir(&[("a.py", programa), ("b.py", "uno\ndos\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-f5", cx);
    hasta_ver(&caso, "pega:", cx).await;

    let medidas = |cx: &mut TestAppContext| {
        caso.lee(cx, |v, cx| v.terminal_visible().unwrap().vista.read(cx).lugar_de(0, 4))
    };
    let lugar = medidas(cx);
    let ventana = caso.ventana;
    let mut visual = gpui_kit::VisualTestContext::from_window(ventana, cx);
    visual.simulate_event(gpui_kit::MouseDownEvent {
        position: lugar,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    visual.simulate_mouse_up(lugar, MouseButton::Left, Modifiers::default());
    caso.teclas("ctrl-c", cx);
    let copiado = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(copiado.contains("b.py"), "{copiado}");
    assert_eq!(estado(&caso, cx), Some(EstadoTerminal::EnMarcha), "copiar no interrumpe");

    cx.write_to_clipboard(ClipboardItem::new_string("pegado".into()));
    caso.teclas("ctrl-v enter", cx);
    hasta_ver(&caso, "\npegado", cx).await;

    let mut visual = gpui_kit::VisualTestContext::from_window(ventana, cx);
    visual.simulate_click(lugar, Modifiers { control: true, ..Default::default() });
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("b.py")).await;
    let linea =
        caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).cursor_position().line);
    assert_eq!(linea, 1);
    _ = point(px(0.), px(0.));
}

#[gpui_kit::test]
async fn guarda_y_usa_una_configuracion(cx: &mut TestAppContext) {
    let (caso, _) = abrir(&[("a.py", "\"valor $env:CLAVE\"")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-alt-f5", cx);
    assert!(caso.con(cx, |_, window, cx| window.has_active_dialog(cx)));
    // Un nombre vacío no se acepta.
    caso.teclas("ctrl-a backspace", cx);
    caso.pulsar("guardar-configuraciones", cx);
    assert!(caso.con(cx, |_, window, cx| window.has_active_dialog(cx)));
    caso.pulsar("cancelar", cx);

    let configuracion = Configuracion {
        nombre: "servidor".into(),
        objetivo: Objetivo::Archivo("a.py".into()),
        argumentos: String::new(),
        variables: "CLAVE=secreta".into(),
        archivo_variables: None,
    };
    caso.con(cx, |v, _, _| {
        v.configuraciones = Configuraciones { lista: vec![configuracion.clone()], elegida: None };
    });
    caso.teclas("ctrl-alt-f5", cx);
    caso.pulsar("guardar-configuraciones", cx);
    let elegida = caso.lee(cx, |v, _| v.configuraciones.clone());
    assert_eq!(elegida.actual(), Some(&configuracion), "se conserva tal cual y queda elegida");
    caso.teclas("ctrl-f5", cx);
    hasta_ver(&caso, "valor secreta", cx).await;
    assert!(caso.lee(cx, |v, _| v.seccion.is_some_and(|s| matches!(s, Seccion::Terminal(_)))));
    let guardadas = caso.lee(cx, |v, _| v.servicios.configuraciones.configuraciones(&v.raiz));
    assert_eq!(guardadas, elegida);
    assert!(!caso.ruta("ejecucion.json").exists(), "no se escribe en el proyecto");
}

#[gpui_kit::test]
async fn pregunta_antes_de_cerrar_con_programas_en_marcha(cx: &mut TestAppContext) {
    let (caso, _) = abrir(&[("a.py", "'listo'; Start-Sleep 60")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-f5", cx);
    hasta_ver(&caso, "listo", cx).await;
    let cerrado = caso.con(cx, |v, window, cx| v.cerrar(window, cx));
    caso.asentar(cx);
    caso.teclas("escape", cx);
    assert!(!cerrado.await, "se canceló");
    let cerrado = caso.con(cx, |v, window, cx| v.cerrar(window, cx));
    caso.asentar(cx);
    caso.teclas("enter", cx);
    assert!(cerrado.await);
}
