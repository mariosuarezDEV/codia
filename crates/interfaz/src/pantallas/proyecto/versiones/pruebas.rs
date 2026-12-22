//! Uso de Git desde la interfaz, con repositorios de verdad y sin tocar los datos del usuario.

use std::{fs, process::Command, sync::Arc};

use codia_aplicacion::Versiones;
use codia_infraestructura::{Git, Lugares};
use gpui_kit::{
    TestAppContext,
    component::{WindowExt as _, diff::DiffConflictResolution},
};

use super::super::pruebas::{Caso, abrir_con, hasta};
use crate::{acciones::Volver, textos::t};

const IDENTIDAD: &str = "[user]\nname = Prueba\nemail = prueba@ejemplo.test\n";

/// Una orden de Git como la escribiría el usuario en una terminal.
fn a_mano(caso: &Caso, argumentos: &[&str]) -> String {
    let salida = Command::new("git")
        .current_dir(caso.ruta(""))
        .env("GIT_CONFIG_GLOBAL", caso.ruta("../configuracion"))
        .args(argumentos)
        .output()
        .unwrap();
    String::from_utf8(salida.stdout).unwrap().trim_end().to_owned()
}

async fn abrir(archivos: &[(&str, &str)], identidad: &str, cx: &mut TestAppContext) -> Caso {
    let caso = abrir_con(archivos, cx, |servicios| {
        let configuracion = servicios.rutas.datos.join("../configuracion");
        let comun = "[init]\ndefaultBranch = main\n[core]\nautocrlf = false\n";
        fs::write(&configuracion, format!("{comun}{identidad}")).unwrap();
        let git = Git::nuevo(Lugares::del_sistema()).con_configuracion(configuracion);
        servicios.versiones =
            Arc::new(Versiones::nuevas(Arc::new(git), servicios.archivos.clone()));
    })
    .await;
    caso.teclas("ctrl-shift-g", cx);
    caso
}

/// Abre un proyecto de confianza con una confirmación hecha.
async fn con_historial(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> Caso {
    let caso = abrir(archivos, IDENTIDAD, cx).await;
    for orden in [&["init", "-q"][..], &["add", "-A"], &["commit", "-qm", "Primera"]] {
        a_mano(&caso, orden);
    }
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.git.read(cx).repositorio().is_some())).await;
    caso
}

async fn en_calma(caso: &Caso, cx: &mut TestAppContext) {
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.git.read(cx).en_calma())).await;
    caso.asentar(cx);
}

fn filas(caso: &Caso, cx: &TestAppContext) -> String {
    caso.lee(cx, |v, cx| v.git.read(cx).textos().join(", "))
}

async fn hasta_filas(caso: &Caso, esperadas: &str, cx: &mut TestAppContext) {
    for _ in 0..400 {
        en_calma(caso, cx).await;
        if filas(caso, cx) == esperadas {
            return;
        }
    }
    assert_eq!(filas(caso, cx), esperadas);
}

async fn hasta_dialogo(caso: &Caso, cx: &mut TestAppContext) {
    hasta(cx, |cx| caso.con(cx, |_, window, cx| window.has_active_dialog(cx))).await;
    caso.asentar(cx);
}

fn escribir_mensaje(caso: &Caso, texto: &str, cx: &mut TestAppContext) {
    caso.con(cx, |v, window, cx| {
        let mensaje = v.git.read(cx).mensaje().clone();
        mensaje.update(cx, |m, cx| m.set_value(texto.to_owned(), window, cx));
    });
}

fn nota(caso: &Caso, cx: &TestAppContext) -> Option<String> {
    caso.lee(cx, |v, cx| v.git.read(cx).nota())
}

#[gpui_kit::test]
async fn empieza_a_usar_git_y_pide_la_identidad(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", "a = 1\n")], "[user]\nuseConfigOnly = true\n", cx).await;
    assert!(caso.lee(cx, |v, cx| v.git.read(cx).repositorio().is_none()), "falta la confianza");
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    en_calma(&caso, cx).await;
    caso.pulsar("iniciar-git", cx);
    hasta_filas(&caso, "Cambios 1, a.py", cx).await;

    caso.pulsar("confirmar", cx);
    hasta(cx, |cx| nota(&caso, cx).as_deref() == Some(t().git.falta_mensaje)).await;
    escribir_mensaje(&caso, "Primera ñ", cx);
    caso.pulsar("confirmar", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("Ana", cx);
    caso.teclas("enter", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("ana@ejemplo.test", cx);
    caso.teclas("enter", cx);
    hasta_filas(&caso, "", cx).await;
    assert_eq!(a_mano(&caso, &["log", "--format=%s de %an"]), "Primera ñ de Ana");
    assert_eq!(nota(&caso, cx).as_deref(), Some(t().git.confirmado));
}

#[gpui_kit::test]
async fn prepara_ve_descarta_y_confirma(cx: &mut TestAppContext) {
    let caso = con_historial(&[("a.py", "a = 1\n"), ("b.py", "b = 1\n")], cx).await;
    // Un cambio hecho por otro programa aparece solo.
    fs::write(caso.ruta("a.py"), "a = 2\n").unwrap();
    fs::write(caso.ruta("b.py"), "b = 2\n").unwrap();
    hasta_filas(&caso, "Cambios 2, a.py, b.py", cx).await;

    caso.teclas("down enter", cx);
    hasta(cx, |cx| {
        caso.lee(cx, |v, cx| {
            let Some((vista, _)) = &v.diferencias else { return false };
            let archivos = vista.read(cx).visor().read(cx).files();
            archivos.first().is_some_and(|a| (a.additions(), a.deletions()) == (1, 1))
        })
    })
    .await;
    caso.teclas("space", cx);
    hasta_filas(&caso, "Preparados 1, a.py, Cambios 1, b.py", cx).await;
    assert!(caso.lee(cx, |v, _| v.diferencias.is_none()), "ya no está pendiente");

    caso.teclas("end delete", cx);
    hasta_dialogo(&caso, cx).await;
    assert_eq!(caso.en_disco("b.py"), "b = 2\n", "primero pregunta");
    caso.teclas("enter", cx);
    hasta_filas(&caso, "Preparados 1, a.py", cx).await;
    assert_eq!(caso.en_disco("b.py"), "b = 1\n");

    // Lo que está abierto sin guardar se guarda antes de confirmar.
    caso.abrir_archivo("b.py", cx).await;
    caso.escribir("#", cx);
    escribir_mensaje(&caso, "Segunda", cx);
    caso.teclas("ctrl-alt-k", cx);
    hasta_filas(&caso, "Cambios 1, b.py", cx).await;
    assert_eq!(a_mano(&caso, &["show", "--format=%s", "--name-only"]), "Segunda\n\na.py");
    assert_eq!(caso.en_disco("b.py"), "#b = 1\n");

    // Cambiar la última trae su mensaje.
    caso.pulsar("enmendar", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.git.read(cx).mensaje().read(cx).value() == "Segunda"))
        .await;
    escribir_mensaje(&caso, "Segunda, mejor", cx);
    caso.pulsar("confirmar", cx);
    hasta(cx, |_| a_mano(&caso, &["log", "-1", "--format=%s"]) == "Segunda, mejor").await;
    en_calma(&caso, cx).await;
    assert_eq!(a_mano(&caso, &["rev-list", "--count", "HEAD"]), "2");
}

#[gpui_kit::test]
async fn cuenta_con_lo_que_se_acaba_de_escribir(cx: &mut TestAppContext) {
    let caso = con_historial(&[("a.py", "a = 1\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir("#", cx);
    caso.teclas("ctrl-alt-v", cx);
    hasta(cx, |cx| caso.lee(cx, |v, _| v.diferencias.is_some())).await;
    caso.asentar(cx);
    caso.con(cx, |_, window, cx| window.dispatch_action(Box::new(Volver), cx));
    caso.asentar(cx);
    assert!(caso.lee(cx, |v, _| v.diferencias.is_none()));

    escribir_mensaje(&caso, "Segunda", cx);
    a_mano(&caso, &["checkout", "-q", "a.py"]);
    hasta(cx, |cx| caso.texto(cx) == "a = 1\n").await;
    hasta_filas(&caso, "", cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir("x", cx);
    caso.teclas("ctrl-alt-k", cx);
    hasta(cx, |_| a_mano(&caso, &["log", "-1", "--format=%s"]) == "Segunda").await;
}

#[gpui_kit::test]
async fn cambia_de_rama_y_recarga_lo_abierto(cx: &mut TestAppContext) {
    let caso = con_historial(&[("a.py", "a = 1\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-alt-shift-b", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("mala rama", cx);
    caso.teclas("enter", cx);
    assert!(caso.con(cx, |_, window, cx| window.has_active_dialog(cx)), "ese nombre no vale");
    caso.teclas("ctrl-a", cx);
    caso.escribir("otra", cx);
    caso.teclas("enter", cx);
    let rama = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| v.git.read(cx).repositorio().and_then(|(_, e)| e.rama.clone()))
    };
    hasta(cx, |cx| rama(cx).as_deref() == Some("otra")).await;
    fs::write(caso.ruta("a.py"), "a = 2\n").unwrap();
    a_mano(&caso, &["commit", "-qam", "En otra"]);
    hasta(cx, |cx| caso.texto(cx) == "a = 2\n").await;
    hasta_filas(&caso, "", cx).await;

    caso.teclas("ctrl-alt-b", cx);
    hasta_dialogo(&caso, cx).await;
    // Primero está «crear», después las ramas de la más reciente a la más antigua.
    caso.pulsar(("elegir", 2_usize), cx);
    hasta(cx, |cx| rama(cx).as_deref() == Some("main")).await;
    hasta(cx, |cx| caso.texto(cx) == "a = 1\n").await;
}

#[gpui_kit::test]
async fn resuelve_un_conflicto_al_recibir(cx: &mut TestAppContext) {
    let caso = con_historial(&[("a.py", "a = 1\nb = 1\n")], cx).await;
    let servidor = caso.ruta("../servidor.git");
    let servidor = servidor.to_string_lossy();
    a_mano(&caso, &["init", "-q", "--bare", &servidor]);
    caso.teclas("ctrl-alt-s", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("https://ana:clave@ejemplo.test/r", cx);
    caso.teclas("enter", cx);
    assert!(caso.con(cx, |_, window, cx| window.has_active_dialog(cx)), "lleva una contraseña");
    caso.teclas("ctrl-a", cx);
    caso.escribir(&servidor, cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| nota(&caso, cx).as_deref() == Some(t().git.enviado)).await;

    // Otra persona cambia la misma línea y lo envía antes.
    a_mano(&caso, &["clone", "-q", &servidor, "../otra"]);
    fs::write(caso.ruta("../otra/a.py"), "a = 'suya'\nb = 1\n").unwrap();
    a_mano(&caso, &["-C", "../otra", "commit", "-qam", "Suya"]);
    a_mano(&caso, &["-C", "../otra", "push", "-q"]);
    fs::write(caso.ruta("a.py"), "a = 'mia'\nb = 1\n").unwrap();
    a_mano(&caso, &["commit", "-qam", "Mía"]);
    hasta(cx, |cx| {
        caso.lee(cx, |v, cx| v.git.read(cx).repositorio().is_some_and(|(_, e)| e.delante == 1))
    })
    .await;
    en_calma(&caso, cx).await;
    let fallo = |cx: &TestAppContext| caso.lee(cx, |v, cx| v.git.read(cx).fallo());
    caso.teclas("ctrl-alt-s", cx);
    hasta(cx, |cx| fallo(cx).as_deref() == Some(t().git.rechazado)).await;
    a_mano(&caso, &["config", "pull.ff", "only"]);
    caso.teclas("ctrl-alt-l", cx);
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |cx| fallo(cx).as_deref() == Some(t().git.con_conflictos)).await;
    hasta_filas(&caso, "Conflictos 1, a.py", cx).await;

    caso.con(cx, |v, window, cx| v.ver_git(window, cx));
    caso.teclas("down enter", cx);
    let visor = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| {
            let vista = v.diferencias.as_ref()?.0.read(cx);
            (!vista.visor().read(cx).files().is_empty()).then(|| vista.visor().clone())
        })
    };
    hasta(cx, |cx| visor(cx).is_some()).await;
    let conflicto = visor(cx).unwrap();
    cx.update(|cx| {
        conflicto.update(cx, |visor, cx| {
            visor.resolve_conflict("a.py", 0, Some(DiffConflictResolution::Incoming), cx);
        });
    });
    caso.con(cx, |_, _, cx| cx.notify());
    caso.asentar(cx);
    caso.pulsar("usar-resuelto", cx);
    hasta(cx, |_| caso.en_disco("a.py") == "a = 'suya'\nb = 1\n").await;
    en_calma(&caso, cx).await;
    caso.pulsar("continuar-git", cx);
    hasta(cx, |_| a_mano(&caso, &["rev-list", "--count", "HEAD"]) == "4").await;
    en_calma(&caso, cx).await;
    caso.teclas("ctrl-alt-s", cx);
    hasta(cx, |cx| nota(&caso, cx).as_deref() == Some(t().git.enviado)).await;
    assert_eq!(a_mano(&caso, &["status", "-sb"]), "## main...origin/main");
}
