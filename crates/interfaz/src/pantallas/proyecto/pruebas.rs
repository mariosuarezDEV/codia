//! Uso completo de un proyecto con teclado y ratón, sobre archivos reales.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use codia_infraestructura::Rutas;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Focusable as _, TestAppContext, Window,
    component::Root, px, size, test::TestWindowExt as _,
};

use super::{Destino, Lateral, VistaProyecto};
use crate::{
    acciones::COMANDOS, ajustes::Ajustes, lenguajes, servicios::Servicios, ventana::Ventana,
};

/// Espera a que el trabajo de otros hilos deje la condición cumplida.
#[track_caller]
pub fn hasta(
    cx: &mut TestAppContext,
    mut cumple: impl FnMut(&mut TestAppContext) -> bool,
) -> impl Future<Output = ()> {
    let quien = std::panic::Location::caller();
    async move {
        let inicio = std::time::Instant::now();
        // Con todas las pruebas a la vez, abrir un programa puede tardar.
        while inicio.elapsed() < Duration::from_secs(20) {
            cx.run_until_parked();
            if cumple(cx) {
                return;
            }
            cx.executor().advance_clock(Duration::from_millis(10));
            smol::unblock(|| std::thread::sleep(Duration::from_millis(10))).await;
        }
        panic!("no ocurrió a tiempo: {quien}");
    }
}

pub struct Caso {
    carpeta: tempfile::TempDir,
    vista: Entity<VistaProyecto>,
    pub ventana: AnyWindowHandle,
}

fn servicios(carpeta: &Path) -> Servicios {
    let datos = carpeta.join("datos");
    Servicios::nuevos(Rutas {
        datos: datos.clone(),
        registros: datos.join("registros"),
        sesiones: datos.join("sesiones"),
        herramientas: datos.join("herramientas"),
    })
}

fn iniciar(carpeta: &Path, cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let configuracion = servicios(carpeta).configuracion;
    cx.update(|cx| {
        gpui_kit::init(cx);
        lenguajes::registrar();
        Ajustes::iniciar(configuracion, cx);
    });
}

async fn abrir(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> Caso {
    abrir_con(archivos, cx, |_| ()).await
}

/// Abre un proyecto cambiando antes algún servicio.
pub async fn abrir_con(
    archivos: &[(&str, &str)],
    cx: &mut TestAppContext,
    cambiar: impl FnOnce(&mut Servicios),
) -> Caso {
    let carpeta = tempfile::tempdir().unwrap();
    let raiz = carpeta.path().join("p");
    fs::create_dir(&raiz).unwrap();
    for (ruta, texto) in archivos {
        let ruta = raiz.join(ruta);
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(ruta, texto).unwrap();
    }
    iniciar(carpeta.path(), cx);
    let mut servicios = servicios(carpeta.path());
    cambiar(&mut servicios);
    mostrar(carpeta, servicios, cx).await
}

async fn reabrir(carpeta: tempfile::TempDir, cx: &mut TestAppContext) -> Caso {
    let servicios = servicios(carpeta.path());
    mostrar(carpeta, servicios, cx).await
}

async fn mostrar(
    carpeta: tempfile::TempDir,
    servicios: Servicios,
    cx: &mut TestAppContext,
) -> Caso {
    let mut creada = None;
    let ventana = cx.open_window(size(px(1100.), px(700.)), |window, cx| {
        let raiz = carpeta.path().join("p");
        let vista = cx.new(|cx| VistaProyecto::nueva(servicios, raiz, window, cx));
        creada = Some(vista.clone());
        Root::new(vista, window, cx)
    });
    let caso = Caso { carpeta, vista: creada.unwrap(), ventana: ventana.into() };
    let vista = caso.vista.clone();
    hasta(cx, |cx| vista.read_with(cx, |v, cx| v.restaurada && v.arbol.read(cx).leido())).await;
    caso
}

impl Caso {
    pub fn ruta(&self, relativa: &str) -> PathBuf {
        self.carpeta.path().join("p").join(relativa)
    }

    pub fn en_disco(&self, relativa: &str) -> String {
        fs::read_to_string(self.ruta(relativa)).unwrap()
    }

    pub fn con<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut VistaProyecto, &mut Window, &mut Context<VistaProyecto>) -> R,
    ) -> R {
        let vista = self.vista.clone();
        let resultado = cx
            .update_window(self.ventana, |_, w, cx| vista.update(cx, |v, cx| f(v, w, cx)))
            .unwrap();
        cx.run_until_parked();
        resultado
    }

    pub fn lee<R>(&self, cx: &TestAppContext, f: impl FnOnce(&VistaProyecto, &App) -> R) -> R {
        self.vista.read_with(cx, |v, cx| f(v, cx))
    }

    pub fn teclas(&self, teclas: &str, cx: &mut TestAppContext) {
        for tecla in teclas.split(' ') {
            // Pulsa y suelta: los botones responden al soltar.
            cx.update_window(self.ventana, |_, window, cx| window.press(tecla, cx)).unwrap();
            self.asentar(cx);
        }
    }

    /// Los diálogos aparecen y devuelven el foco con una breve animación.
    pub fn asentar(&self, cx: &mut TestAppContext) {
        for _ in 0..4 {
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.update_window(self.ventana, |_, window, cx| window.render_frame(cx)).unwrap();
        }
        cx.run_until_parked();
    }

    pub fn escribir(&self, texto: &str, cx: &mut TestAppContext) {
        cx.simulate_input(self.ventana, texto);
        cx.run_until_parked();
    }

    pub fn pulsar(&self, id: impl Into<gpui_kit::ElementId>, cx: &mut TestAppContext) {
        cx.update_window(self.ventana, |_, window, cx| window.click(id, cx)).unwrap();
        self.asentar(cx);
    }

    pub async fn abrir_archivo(&self, relativa: &str, cx: &mut TestAppContext) {
        let ruta = self.ruta(relativa);
        self.con(cx, |v, window, cx| v.abrir(ruta, Destino::Ninguno, window, cx));
        let nombre = relativa.rsplit('/').next().unwrap();
        hasta(cx, |cx| self.activo(cx).as_deref() == Some(nombre)).await;
    }

    pub fn activo(&self, cx: &TestAppContext) -> Option<String> {
        self.lee(cx, |v, cx| v.activo().map(|a| a.read(cx).nombre()))
    }

    pub fn texto(&self, cx: &TestAppContext) -> String {
        self.lee(cx, |v, cx| v.activo().unwrap().read(cx).texto(cx))
    }

    /// Nombres de las pestañas de cada panel.
    fn pestañas(&self, cx: &TestAppContext) -> Vec<Vec<String>> {
        self.lee(cx, |v, cx| {
            let nombres =
                |p: &super::Panel| p.pestañas.iter().map(|x| x.archivo.read(cx).nombre()).collect();
            v.paneles.iter().map(nombres).collect()
        })
    }

    fn arbol(&self, cx: &TestAppContext) -> Vec<String> {
        self.lee(cx, |v, cx| v.arbol.read(cx).nombres_visibles())
    }
}

#[gpui_kit::test]
async fn crea_archivos_carpetas_y_paquetes_con_el_teclado(cx: &mut TestAppContext) {
    let caso = abrir(&[], cx).await;
    caso.teclas("ctrl-n", cx);
    caso.escribir("año.py", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("año.py")).await;
    assert_eq!(caso.en_disco("año.py"), "");
    caso.teclas("ctrl-alt-n", cx);
    caso.escribir("mal nombre", cx);
    caso.teclas("enter", cx);
    assert!(!caso.ruta("mal nombre").exists(), "Python no podría importarlo");
    caso.teclas("ctrl-a", cx);
    caso.escribir("util", cx);
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.ruta("util/__init__.py").exists()).await;
    hasta(cx, |cx| caso.arbol(cx) == ["util", "año.py"]).await;
    // Con el paquete elegido, lo nuevo va dentro.
    caso.teclas("ctrl-shift-n", cx);
    caso.escribir("datos", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.arbol(cx) == ["util", "datos", "__init__.py", "año.py"]).await;
    // Un nombre repetido no pisa nada y se puede corregir o cancelar.
    caso.teclas("ctrl-n", cx);
    caso.teclas("escape", cx);
    assert_eq!(caso.arbol(cx).len(), 4);
}

#[gpui_kit::test]
async fn renombrar_una_carpeta_actualiza_los_archivos_abiertos(cx: &mut TestAppContext) {
    let caso = abrir(&[("vieja/a.py", "x = 1\n"), ("vieja/b.txt", "")], cx).await;
    caso.abrir_archivo("vieja/a.py", cx).await;
    caso.escribir("y", cx);
    caso.teclas("ctrl-shift-e up f2", cx);
    caso.escribir("nueva", cx);
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.ruta("nueva/a.py").exists()).await;
    let ruta = caso.ruta("nueva/a.py");
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).ruta() == ruta)).await;
    hasta(cx, |cx| caso.arbol(cx) == ["nueva", "a.py", "b.txt"]).await;
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| caso.en_disco("nueva/a.py") == "yx = 1\n").await;
    assert!(!caso.ruta("vieja").exists());
}

#[gpui_kit::test]
async fn cancelar_no_elimina_nada(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "")], cx).await;
    caso.teclas("ctrl-shift-e down delete", cx);
    caso.pulsar("cancelar", cx);
    assert!(caso.ruta("a.py").exists());
}

#[gpui_kit::test]
async fn cerrar_con_cambios_pregunta(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "a\n"), ("b.py", "b\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir("1", cx);
    caso.teclas("ctrl-w", cx);
    caso.pulsar("cancelar", cx);
    assert_eq!(caso.pestañas(cx), [["a.py"]]);
    // Intro elige «Guardar».
    caso.teclas("ctrl-w enter", cx);
    hasta(cx, |cx| caso.activo(cx).is_none()).await;
    assert_eq!(caso.en_disco("a.py"), "1a\n");
    caso.abrir_archivo("b.py", cx).await;
    caso.escribir("2", cx);
    caso.teclas("ctrl-w", cx);
    caso.pulsar(("opcion", 1usize), cx);
    hasta(cx, |cx| caso.activo(cx).is_none()).await;
    assert_eq!(caso.en_disco("b.py"), "b\n");
    // Sin cambios se cierra sin preguntar.
    caso.abrir_archivo("b.py", cx).await;
    caso.teclas("ctrl-w", cx);
    hasta(cx, |cx| caso.activo(cx).is_none()).await;
}

#[gpui_kit::test]
async fn reparte_las_pestañas_en_paneles(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", ""), ("b.py", ""), ("c.py", "")], cx).await;
    for archivo in ["a.py", "b.py", "c.py"] {
        caso.abrir_archivo(archivo, cx).await;
    }
    caso.teclas("ctrl-tab", cx);
    assert_eq!(caso.activo(cx).unwrap(), "a.py", "da la vuelta");
    caso.teclas("ctrl-shift-tab", cx);
    caso.teclas("ctrl-shift-d", cx);
    assert_eq!(caso.pestañas(cx), [vec!["a.py", "b.py"], vec!["c.py"]]);
    caso.teclas("f6", cx);
    assert_eq!(caso.activo(cx).unwrap(), "b.py");
    // Abrir algo ya abierto va a su panel en lugar de duplicarlo.
    caso.abrir_archivo("c.py", cx).await;
    assert_eq!(caso.pestañas(cx), [vec!["a.py", "b.py"], vec!["c.py"]]);
    caso.teclas("ctrl-w", cx);
    assert_eq!(caso.pestañas(cx), [["a.py", "b.py"]], "un panel vacío desaparece");
}

#[gpui_kit::test]
async fn refleja_los_cambios_de_otros_programas(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "a\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    // La vigilancia arranca en otro hilo.
    let mut n = 0;
    hasta(cx, |cx| {
        n += 1;
        fs::write(caso.ruta("nuevo.txt"), n.to_string()).unwrap();
        caso.arbol(cx) == ["a.py", "nuevo.txt"]
    })
    .await;
    fs::write(caso.ruta("a.py"), "otro\n").unwrap();
    hasta(cx, |cx| caso.texto(cx) == "otro\n").await;
    fs::remove_file(caso.ruta("nuevo.txt")).unwrap();
    hasta(cx, |cx| caso.arbol(cx) == ["a.py"]).await;
}

#[gpui_kit::test]
async fn al_reabrir_todo_sigue_en_su_sitio(cx: &mut TestAppContext) {
    let caso = abrir(&[("sub/a.py", "uno\ndos\n"), ("b.py", ""), ("c.py", "")], cx).await;
    for archivo in ["b.py", "sub/a.py", "c.py"] {
        caso.abrir_archivo(archivo, cx).await;
    }
    caso.teclas("ctrl-shift-d f6 down right", cx);
    let cerrar = caso.con(cx, |v, window, cx| v.cerrar(window, cx));
    assert!(cerrar.await);
    fs::remove_file(caso.ruta("c.py")).unwrap();
    let caso = reabrir(caso.carpeta, cx).await;
    assert_eq!(caso.pestañas(cx), [["b.py", "a.py"]], "c.py ya no existe");
    assert_eq!(caso.activo(cx).unwrap(), "a.py");
    let cursor = caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).cursor());
    assert_eq!(cursor, 5);
    hasta(cx, |cx| caso.arbol(cx) == ["sub", "a.py", "b.py"]).await;
}

#[gpui_kit::test]
async fn recupera_lo_escrito_tras_un_cierre_brusco(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "a\n"), ("b.py", "b\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir("perdido ", cx);
    caso.abrir_archivo("b.py", cx).await;
    caso.escribir("borrado ", cx);
    let sesiones = caso.carpeta.path().join("datos/sesiones");
    let respaldados = |_: &mut TestAppContext| {
        let carpeta = fs::read_dir(&sesiones).ok().and_then(|mut c| c.next());
        // La sesión y dos respaldos.
        carpeta.is_some_and(|c| fs::read_dir(c.unwrap().path()).unwrap().count() == 3)
    };
    hasta(cx, respaldados).await;
    fs::remove_file(caso.ruta("b.py")).unwrap();
    // Se abre otra vez sin haber cerrado la anterior, como tras un corte de luz.
    let caso = reabrir(caso.carpeta, cx).await;
    caso.abrir_archivo("a.py", cx).await;
    assert_eq!(caso.texto(cx), "perdido a\n");
    caso.abrir_archivo("b.py", cx).await;
    assert_eq!(caso.texto(cx), "borrado b\n");
    assert_eq!(caso.en_disco("a.py"), "a\n", "el archivo no se toca hasta guardar");
}

#[gpui_kit::test]
async fn busca_y_reemplaza_en_el_archivo(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "uno dos uno\nUNO\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let elegido = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).selected_range())
    };
    caso.teclas("ctrl-f", cx);
    caso.escribir("uno", cx);
    assert_eq!(elegido(cx), 0..3);
    caso.teclas("enter", cx);
    assert_eq!(elegido(cx), 8..11);
    caso.teclas("f3", cx);
    assert_eq!(elegido(cx), 12..15);
    caso.teclas("f3", cx);
    assert_eq!(elegido(cx), 0..3, "vuelve al principio");
    caso.teclas("shift-f3", cx);
    assert_eq!(elegido(cx), 12..15);
    caso.pulsar("mayusculas", cx);
    caso.teclas("ctrl-h tab", cx);
    caso.escribir("1", cx);
    caso.pulsar("reemplazar-todo", cx);
    assert_eq!(caso.texto(cx), "1 dos 1\nUNO\n");
    caso.teclas("escape", cx);
    caso.escribir("!", cx);
    assert!(caso.texto(cx).contains('!'), "el foco vuelve al editor");
}

#[gpui_kit::test]
async fn busca_y_reemplaza_en_el_proyecto(cx: &mut TestAppContext) {
    let archivos = [
        ("a.py", "x1 = 1\n"),
        ("sub/b.py", "x2 = x3\r\n"),
        (".venv/c.py", "x4\n"),
        ("salida/d.py", "x5\n"),
        (".gitignore", "salida/\n"),
    ];
    let caso = abrir(&archivos, cx).await;
    caso.abrir_archivo("a.py", cx).await;
    // Lo que no está guardado también cuenta.
    caso.escribir("x9 ", cx);
    caso.teclas("ctrl-shift-f", cx);
    caso.pulsar("regex", cx);
    caso.teclas("ctrl-shift-f", cx);
    caso.escribir(r"x(\d)", cx);
    let halladas = |cx: &TestAppContext| caso.lee(cx, |v, cx| v.busqueda.read(cx).cuenta(cx));
    hasta(cx, |cx| halladas(cx) == Some((2, 4))).await;
    caso.pulsar("ver-reemplazo", cx);
    caso.teclas("ctrl-shift-f tab", cx);
    caso.escribir("y$1", cx);
    hasta(cx, |cx| halladas(cx) == Some((2, 4))).await;
    caso.pulsar("reemplazar-en-proyecto", cx);
    assert_eq!(caso.en_disco("sub/b.py"), "x2 = x3\r\n", "antes pregunta");
    caso.pulsar(("opcion", 0usize), cx);
    hasta(cx, |_| caso.en_disco("sub/b.py") == "y2 = y3\r\n").await;
    hasta(cx, |cx| caso.texto(cx) == "y9 y1 = 1\n").await;
    assert_eq!(caso.en_disco("a.py"), "x1 = 1\n", "lo abierto queda sin guardar");
    assert_eq!((caso.en_disco(".venv/c.py"), caso.en_disco("salida/d.py")), {
        ("x4\n".into(), "x5\n".into())
    });
    hasta(cx, |cx| halladas(cx) == Some((0, 0))).await;
}

#[gpui_kit::test]
async fn la_paleta_abre_archivos_acciones_y_lineas(cx: &mut TestAppContext) {
    let caso = abrir(&[("src/modelos.py", "1\n2\n3\n"), ("otro.py", "")], cx).await;
    caso.teclas("ctrl-p", cx);
    caso.escribir("mode", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.paleta.as_ref().unwrap().0.read(cx).cuantos() == 1))
        .await;
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("modelos.py")).await;
    caso.teclas("ctrl-g", cx);
    caso.escribir("3", cx);
    caso.teclas("enter", cx);
    let cursor = caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).cursor());
    assert_eq!(cursor, 4);
    caso.teclas("ctrl-shift-p", cx);
    let acciones = caso.lee(cx, |v, cx| v.paleta.as_ref().unwrap().0.read(cx).cuantos());
    assert_eq!(acciones, COMANDOS.len(), "la paleta tiene todas las acciones");
    caso.escribir("ocultar el panel", cx);
    caso.teclas("enter", cx);
    assert!(caso.lee(cx, |v, _| v.lateral_oculto && v.paleta.is_none()));
    caso.teclas("ctrl-p escape", cx);
    assert!(caso.lee(cx, |v, _| v.paleta.is_none()));
}

#[gpui_kit::test]
async fn todas_las_acciones_responden_en_un_proyecto(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "")], cx).await;
    let ventana = cx.open_window(size(px(1100.), px(700.)), |window, cx| {
        let raiz = Some(caso.ruta(""));
        let ventana = cx.new(|cx| Ventana::nueva(servicios(caso.carpeta.path()), raiz, window, cx));
        Root::new(ventana, window, cx)
    });
    let ventana: AnyWindowHandle = ventana.into();
    let sin_respuesta = |cx: &mut TestAppContext| {
        cx.update_window(ventana, |_, window, cx| {
            window.render_frame(cx);
            let falta = COMANDOS.iter().filter(|c| !window.is_action_available(&*(c.accion)(), cx));
            falta.map(|c| c.id).collect::<Vec<_>>()
        })
        .unwrap()
    };
    hasta(cx, |cx| sin_respuesta(cx).is_empty()).await;
    let caso = Caso { ventana, ..caso };
    // Crear un archivo termina cuando su editor recibe el foco.
    let en_editor = async |veces: usize, cx: &mut TestAppContext| {
        let nombre = ["uno.py", "dos.py"][veces - 1];
        hasta(cx, |_| caso.ruta(nombre).exists()).await;
        hasta(cx, |cx| {
            cx.update_window(ventana, |_, window, cx| {
                window.render_frame(cx);
                window.context_stack().iter().any(|c| c.contains("Codigo"))
            })
            .unwrap()
        })
        .await;
    };
    // En un proyecto Ctrl+N crea un archivo; el asistente queda en el menú.
    caso.teclas("ctrl-n", cx);
    caso.escribir("uno.py", cx);
    caso.teclas("enter", cx);
    en_editor(1, cx).await;
    // Esc cierra el menú y devuelve el foco.
    caso.pulsar("editar", cx);
    caso.teclas("escape ctrl-n", cx);
    caso.escribir("dos.py", cx);
    caso.teclas("enter", cx);
    en_editor(2, cx).await;
    // Elegir algo del menú actúa sobre lo que tenía el foco.
    caso.escribir("x = 1", cx);
    caso.pulsar("editar", cx);
    caso.teclas("down down down down down down enter", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| caso.en_disco("dos.py") == "# x = 1").await;
}

#[gpui_kit::test]
async fn un_atajo_cambiado_funciona_sin_reiniciar(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "")], cx).await;
    cx.update(|cx| {
        Ajustes::cambiar(cx, |v| {
            v.atajos.insert("buscar_en_proyecto".into(), "f9".into());
            v.tamaño_fuente = 500.;
        });
        assert!((cx.global::<Ajustes>().valores.tamaño_fuente - 40.).abs() < f32::EPSILON);
    });
    caso.teclas("ctrl-shift-f", cx);
    assert!(caso.lee(cx, |v, _| v.lateral == Lateral::Archivos), "la anterior ya no vale");
    caso.teclas("f9", cx);
    assert!(caso.lee(cx, |v, _| v.lateral == Lateral::Busqueda));
    let enfocado = caso.con(cx, |v, window, cx| {
        let campo = v.busqueda.read(cx).campo.read(cx).buscar.clone();
        campo.focus_handle(cx).is_focused(window)
    });
    assert!(enfocado);
    let guardada = servicios(caso.carpeta.path()).configuracion;
    hasta(cx, |_| guardada.cargar().atajos.contains_key("buscar_en_proyecto")).await;
}

#[gpui_kit::test]
async fn pulsar_una_carpeta_la_deja_elegida(cx: &mut TestAppContext) {
    let caso = abrir(&[("uno/a.py", ""), ("z.py", "")], cx).await;
    caso.asentar(cx);
    let mut visual = gpui_kit::VisualTestContext::from_window(caso.ventana, cx);
    // Primera fila del árbol, bajo los botones del panel lateral.
    visual.simulate_click(gpui_kit::point(px(60.), px(45.)), gpui_kit::Modifiers::default());
    let elegida = caso.lee(cx, |v, cx| v.arbol.read(cx).elegido().map(|e| e.ruta));
    assert_eq!(elegida, Some(caso.ruta("uno")));
}
