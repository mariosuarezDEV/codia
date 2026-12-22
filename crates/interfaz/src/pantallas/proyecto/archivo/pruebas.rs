//! Las funciones del editor, probadas con teclas reales sobre una ventana de prueba.

use std::{path::Path, sync::Arc, time::Duration};

use codia_aplicacion::{Documentos, FalloGuardar};
use codia_dominio::Consulta;
use codia_infraestructura::{AlmacenConfiguracion, ArchivosEnDisco, SesionesEnJson};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, Focusable as _, IntoElement, Render,
    TestAppContext, Window, component::Root, component::input::Editor, div, prelude::*, px, size,
};

use super::{Almacen, Archivo, diferencia, lineas_seleccionadas, mover_en_linea, palabra_en};
use crate::{ajustes::Ajustes, lenguajes, pantallas::proyecto::pruebas::hasta};

struct Caso {
    carpeta: tempfile::TempDir,
    almacen: Almacen,
    archivo: Entity<Archivo>,
    ventana: AnyWindowHandle,
}

struct Vista(Entity<Archivo>);

impl Render for Vista {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.0.read(cx).editor.clone();
        div()
            .size_full()
            .key_context("Codigo")
            .on_action(cx.listener(|v, _: &crate::acciones::Comentar, window, cx| {
                v.0.update(cx, |a, cx| a.comentar(window, cx));
            }))
            .on_action(cx.listener(|v, _: &crate::acciones::SeleccionarSiguiente, _, cx| {
                v.0.update(cx, |a, cx| a.seleccionar_siguiente(cx));
            }))
            .on_action(cx.listener(|v, _: &crate::acciones::Plegar, _, cx| {
                v.0.update(cx, |a, cx| a.plegar(true, cx));
            }))
            .on_action(cx.listener(|v, _: &crate::acciones::Desplegar, _, cx| {
                v.0.update(cx, |a, cx| a.plegar(false, cx));
            }))
            .child(Editor::new(&editor).h(px(500.)))
    }
}

fn abrir(texto: &str, cx: &mut TestAppContext) -> Caso {
    // Los archivos se leen y escriben en hilos reales.
    cx.executor().allow_parking();
    let carpeta = tempfile::tempdir().unwrap();
    let ruta = carpeta.path().join("a.py");
    std::fs::write(&ruta, texto).unwrap();
    let almacen = Almacen {
        proyecto: carpeta.path().into(),
        documentos: Arc::new(Documentos::nuevos(Arc::new(ArchivosEnDisco))),
        sesiones: Arc::new(SesionesEnJson::nuevas(carpeta.path().join("sesiones"))),
    };
    let documento = almacen.documentos.abrir(&ruta).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        lenguajes::registrar();
        Ajustes::iniciar(AlmacenConfiguracion::nuevo(carpeta.path().join("c.json")), cx);
    });
    let mut creado = None;
    let ventana = cx.open_window(size(px(800.), px(600.)), |window, cx| {
        let archivo = cx.new(|cx| Archivo::nuevo(almacen.clone(), documento, false, window, cx));
        archivo.read(cx).editor.focus_handle(cx).focus(window, cx);
        creado = Some(archivo.clone());
        let vista = cx.new(|_| Vista(archivo));
        Root::new(vista, window, cx)
    });
    cx.run_until_parked();
    Caso { carpeta, almacen, archivo: creado.unwrap(), ventana: ventana.into() }
}

impl Caso {
    fn teclas(&self, teclas: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.ventana, teclas);
        cx.run_until_parked();
    }

    fn escribir(&self, texto: &str, cx: &mut TestAppContext) {
        cx.simulate_input(self.ventana, texto);
        cx.run_until_parked();
    }

    fn texto(&self, cx: &mut TestAppContext) -> String {
        self.archivo.read_with(cx, |a, cx| a.texto(cx))
    }

    fn seleccion(&self, rango: std::ops::Range<usize>, cx: &mut TestAppContext) {
        self.con(cx, |a, _, cx| a.editor.update(cx, |e, cx| e.set_selected_range(rango, cx)));
    }

    fn con<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Archivo, &mut Window, &mut Context<Archivo>) -> R,
    ) -> R {
        let archivo = self.archivo.clone();
        cx.update_window(self.ventana, |_, window, cx| archivo.update(cx, |a, cx| f(a, window, cx)))
            .unwrap()
    }

    fn en_disco(&self) -> String {
        std::fs::read_to_string(self.carpeta.path().join("a.py")).unwrap()
    }

    fn escribir_fuera(&self, texto: &str) {
        std::fs::write(self.carpeta.path().join("a.py"), texto).unwrap();
    }
}

#[gpui_kit::test]
fn deshace_y_rehace(cx: &mut TestAppContext) {
    let caso = abrir("a\n", cx);
    caso.escribir("x", cx);
    assert_eq!(caso.texto(cx), "xa\n");
    caso.teclas("ctrl-z", cx);
    assert_eq!(caso.texto(cx), "a\n");
    assert!(!caso.archivo.read_with(cx, |a, _| a.sucio), "volvió a lo guardado");
    caso.teclas("ctrl-y", cx);
    assert_eq!(caso.texto(cx), "xa\n");
    assert!(caso.archivo.read_with(cx, |a, _| a.sucio));
}

#[gpui_kit::test]
fn sangra_al_abrir_un_bloque_y_cierra_parentesis(cx: &mut TestAppContext) {
    let caso = abrir("", cx);
    caso.escribir("def f(", cx);
    assert_eq!(caso.texto(cx), "def f()");
    caso.escribir("):", cx);
    caso.teclas("enter", cx);
    caso.escribir("x = [", cx);
    caso.teclas("enter", cx);
    caso.escribir("1", cx);
    assert_eq!(caso.texto(cx), "def f():\n    x = [\n        1\n    ]");
    caso.teclas("shift-tab", cx);
    assert_eq!(caso.texto(cx), "def f():\n    x = [\n    1\n    ]");
}

#[gpui_kit::test]
fn comenta_con_el_atajo_y_conserva_el_cursor(cx: &mut TestAppContext) {
    let caso = abrir("def f():\n    a = 1\n    b = 2\n", cx);
    caso.seleccion(17..27, cx);
    caso.teclas("ctrl-shift-c", cx);
    assert_eq!(caso.texto(cx), "def f():\n    # a = 1\n    # b = 2\n");
    caso.teclas("ctrl-shift-c", cx);
    assert_eq!(caso.texto(cx), "def f():\n    a = 1\n    b = 2\n");
    let seleccion = caso.archivo.read_with(cx, |a, cx| a.editor.read(cx).selected_range());
    assert_eq!(seleccion, 17..27);
    caso.teclas("ctrl-z ctrl-z", cx);
    assert_eq!(caso.texto(cx), "def f():\n    a = 1\n    b = 2\n");
}

#[gpui_kit::test]
fn edita_con_varios_cursores(cx: &mut TestAppContext) {
    let caso = abrir("año = 1\nx = año\naño2 = año\n", cx);
    caso.teclas("ctrl-d ctrl-d", cx);
    caso.escribir("y", cx);
    assert_eq!(caso.texto(cx), "y = 1\nx = y\naño2 = año\n");
    let caso = abrir("a\nb\n", cx);
    caso.teclas("ctrl-alt-down", cx);
    caso.escribir("-", cx);
    assert_eq!(caso.texto(cx), "-a\n-b\n");
}

#[gpui_kit::test]
async fn pliega_y_despliega_bloques(cx: &mut TestAppContext) {
    let caso = abrir("def f():\n    if a:\n        b\n        c\n    d\n\nx = 1\n", cx);
    let archivo = caso.archivo.clone();
    hasta(cx, |cx| archivo.read_with(cx, |a, cx| a.editor.read(cx).fold_candidates().len() >= 2))
        .await;
    let ocultas = |cx: &mut TestAppContext| {
        archivo.read_with(cx, |a, cx| {
            let editor = a.editor.read(cx);
            (0..7).filter(|l| editor.display_map().is_buffer_line_hidden(*l)).collect::<Vec<_>>()
        })
    };
    caso.seleccion(33..33, cx);
    caso.teclas("ctrl-k", cx);
    assert!(!ocultas(cx).is_empty());
    caso.teclas("ctrl-j", cx);
    assert!(ocultas(cx).is_empty());
    caso.con(cx, |a, _, cx| a.plegar_todo(true, cx));
    assert!(!ocultas(cx).is_empty());
    caso.con(cx, |a, window, cx| a.mostrar(33..34, window, cx));
    assert!(!ocultas(cx).contains(&2), "lo que se muestra se despliega");
}

#[gpui_kit::test]
async fn guarda_y_respalda(cx: &mut TestAppContext) {
    let caso = abrir("a\r\nb\r\n", cx);
    let sesiones = caso.almacen.sesiones.clone();
    let proyecto = caso.carpeta.path().to_owned();
    caso.escribir("ñ", cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    hasta(cx, |_| sesiones.respaldos(&proyecto).len() == 1).await;
    assert_eq!(sesiones.respaldos(&proyecto)[0].texto, "ña\nb\n");
    assert_eq!(caso.en_disco(), "a\r\nb\r\n");
    caso.con(cx, |a, _, cx| a.guardar(cx)).await.unwrap();
    assert_eq!(caso.en_disco(), "ña\r\nb\r\n");
    hasta(cx, |_| sesiones.respaldos(&proyecto).is_empty()).await;
    assert!(!caso.archivo.read_with(cx, |a, _| a.sucio));
}

#[gpui_kit::test]
async fn recarga_sin_mover_el_cursor(cx: &mut TestAppContext) {
    let caso = abrir("uno\ndos\ntres\n", cx);
    caso.seleccion(8..12, cx);
    caso.escribir_fuera("cero\nuno\ndos\ntres\n");
    caso.con(cx, |a, window, cx| a.comprobar_disco(window, cx));
    let archivo = caso.archivo.clone();
    hasta(cx, |cx| archivo.read_with(cx, |a, cx| a.texto(cx).starts_with("cero"))).await;
    let (sucio, seleccion) =
        archivo.read_with(cx, |a, cx| (a.sucio, a.editor.read(cx).selected_range()));
    assert_eq!((sucio, seleccion), (false, 13..17));
}

#[gpui_kit::test]
async fn un_conflicto_no_pierde_ninguna_version(cx: &mut TestAppContext) {
    let caso = abrir("base\n", cx);
    caso.escribir("mío ", cx);
    caso.escribir_fuera("ajeno\n");
    let guardar = caso.con(cx, |a, _, cx| a.guardar(cx)).await;
    assert!(matches!(guardar, Err(FalloGuardar::Conflicto(_))));
    assert_eq!((caso.en_disco(), caso.texto(cx)), ("ajeno\n".into(), "mío base\n".into()));
    // Mientras no se elija, guardar tampoco pisa nada.
    assert!(caso.con(cx, |a, _, cx| a.guardar(cx)).await.is_err());
    caso.con(cx, |a, window, cx| a.resolver(true, window, cx));
    assert_eq!(caso.texto(cx), "ajeno\n");
    caso.teclas("ctrl-z", cx);
    assert_eq!(caso.texto(cx), "mío base\n", "lo propio se recupera al deshacer");
    caso.con(cx, |a, _, cx| a.guardar(cx)).await.unwrap();
    assert_eq!(caso.en_disco(), "mío base\n");
}

#[gpui_kit::test]
async fn un_archivo_borrado_fuera_se_puede_volver_a_guardar(cx: &mut TestAppContext) {
    let caso = abrir("a\n", cx);
    std::fs::remove_file(caso.carpeta.path().join("a.py")).unwrap();
    caso.con(cx, |a, window, cx| a.comprobar_disco(window, cx));
    let archivo = caso.archivo.clone();
    hasta(cx, |cx| archivo.read_with(cx, |a, _| a.borrado() && a.sucio)).await;
    caso.con(cx, |a, _, cx| a.guardar(cx)).await.unwrap();
    assert_eq!(caso.en_disco(), "a\n");
    assert!(!archivo.read_with(cx, |a, _| a.sucio || a.borrado()));
}

#[gpui_kit::test]
fn recupera_cambios_y_detecta_si_el_archivo_cambio(cx: &mut TestAppContext) {
    let caso = abrir("a\n", cx);
    let huella = caso.archivo.read_with(cx, |a, _| a.documento.huella.unwrap());
    let ruta = Path::new("a.py").to_owned();
    let respaldo = codia_aplicacion::Respaldo { ruta, texto: "a\nperdido\n".into(), huella };
    caso.con(cx, |a, window, cx| a.recuperar(&respaldo, window, cx));
    assert_eq!(caso.texto(cx), "a\nperdido\n");
    assert!(caso.archivo.read_with(cx, |a, _| a.sucio && a.conflicto.is_none()));
    let viejo = codia_aplicacion::Respaldo { huella: huella ^ 1, ..respaldo };
    caso.con(cx, |a, window, cx| a.recuperar(&viejo, window, cx));
    assert!(caso.archivo.read_with(cx, |a, _| a.conflicto.is_some()));
}

#[gpui_kit::test]
fn reemplaza_y_se_deshace_de_una_vez(cx: &mut TestAppContext) {
    let caso = abrir("a1 b2 a3\n", cx);
    let consulta = Consulta { texto: r"a(\d)".into(), regex: true, ..Default::default() };
    let patron = consulta.compilar().unwrap().unwrap();
    let cuantos = caso.con(cx, |a, window, cx| a.reemplazar_todo(&patron, "$1ñ", window, cx));
    assert_eq!((cuantos, caso.texto(cx)), (2, "1ñ b2 3ñ\n".into()));
    caso.teclas("ctrl-z", cx);
    assert_eq!(caso.texto(cx), "a1 b2 a3\n");
}

#[test]
fn halla_la_parte_que_cambia() {
    assert_eq!(diferencia("igual", "igual"), None);
    assert_eq!(diferencia("abc", "abXc"), Some((2..2, "X")));
    assert_eq!(diferencia("aa", "aaa"), Some((2..2, "a")));
    // `ñ` y `ò` comparten el primer byte; `é` y `ũ`, el último.
    assert_eq!(diferencia("ñ", "ò"), Some((0..2, "ò")));
    assert_eq!(diferencia("xé", "xũ"), Some((1..3, "ũ")));
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn agrupa_las_lineas_seleccionadas() {
    let texto = "ab\ncd\nef\ngh";
    let lineas = |s: &[std::ops::Range<usize>]| {
        let s: Vec<_> = s.iter().map(|r| (r.clone(), false)).collect();
        lineas_seleccionadas(texto, &s).into_iter().map(|r| &texto[r]).collect::<Vec<_>>()
    };
    assert_eq!(lineas(&[4..4]), ["cd"]);
    assert_eq!(lineas(&[1..6]), ["ab\ncd"], "acaba al principio de «ef»");
    assert_eq!(lineas(&[10..10, 0..0]), ["ab", "gh"]);
    assert_eq!(lineas(&[0..1, 3..4]), ["ab\ncd"]);
}

#[test]
fn el_cursor_sigue_a_su_texto() {
    assert_eq!(mover_en_linea("a\n  b", "a\n  # b", 4), 6);
    assert_eq!(mover_en_linea("a\n  # b", "a\n  b", 6), 4);
    assert_eq!(mover_en_linea("a\n  # b", "a\n  b", 3), 3);
    assert_eq!(palabra_en("un año_2 x", 6), 3..9);
    assert_eq!(palabra_en("a  b", 2), 2..2);
}
