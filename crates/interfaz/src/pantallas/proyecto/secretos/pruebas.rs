//! Variables de entorno, su muestra, Git y 1Password, con un administrador simulado.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use codia_aplicacion::{
    CampoSecreto, Cancelacion, FalloSecretos, GestorSecretos, Lanzamiento, NombreSecreto,
};
use gpui_kit::{TestAppContext, component::WindowExt as _};

use super::super::pruebas::{Caso, abrir_con, hasta};

struct Boveda;

fn nombre(id: &str, nombre: &str) -> NombreSecreto {
    NombreSecreto { id: id.into(), nombre: nombre.into() }
}

impl GestorSecretos for Boveda {
    fn programa(&self) -> Option<PathBuf> {
        Some("op.exe".into())
    }

    fn bovedas(&self, _: &Cancelacion) -> Result<Vec<NombreSecreto>, FalloSecretos> {
        Ok(vec![nombre("b1", "Personal"), nombre("b2", "Trabajo")])
    }

    fn elementos(&self, b: &str, _: &Cancelacion) -> Result<Vec<NombreSecreto>, FalloSecretos> {
        assert_eq!(b, "b2");
        Ok(vec![nombre("e1", "Base")])
    }

    fn campos(
        &self,
        b: &str,
        e: &str,
        _: &Cancelacion,
    ) -> Result<Vec<CampoSecreto>, FalloSecretos> {
        let referencia = format!("op://{b}/{e}/clave");
        Ok(vec![CampoSecreto { nombre: "clave".into(), referencia }])
    }

    fn envolver(&self, _: &Path, lanzamiento: Lanzamiento, _: &str) -> Lanzamiento {
        lanzamiento
    }
}

async fn abrir(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> Caso {
    let caso = abrir_con(archivos, cx, |servicios| servicios.secretos = Arc::new(Boveda)).await;
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.variables.read(cx).hay_archivos)).await;
    caso
}

fn avisos(caso: &Caso, cx: &TestAppContext) -> usize {
    caso.lee(cx, |v, cx| v.python.read(cx).cuentas().1)
}

fn menu_abierto(caso: &Caso, cx: &TestAppContext) -> bool {
    caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).completion_menu_state().open)
}

async fn hasta_dialogo(caso: &Caso, cx: &mut TestAppContext) {
    hasta(cx, |cx| caso.con(cx, |_, window, cx| window.has_active_dialog(cx))).await;
    caso.asentar(cx);
}

const CODIGO: &str = "import os\na = os.environ[\"FALTA\"]\nb = os.getenv(\"X\", \"y\")\n";

#[gpui_kit::test]
async fn sugiere_revisa_y_encuentra_las_variables(cx: &mut TestAppContext) {
    let env = "# nota\nCLAVE=abc\nSEGUNDA=op://b/e/c\n";
    let caso = abrir(&[("a.py", CODIGO), (".env", env)], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    // La que tiene un valor de reserva no hace falta en el `.env`.
    hasta(cx, |cx| avisos(&caso, cx) == 1).await;

    // Al abrir las comillas ya se ven los nombres, y al elegir solo se escribe el nombre.
    caso.teclas("ctrl-end", cx);
    caso.escribir("c = os.getenv(", cx);
    caso.escribir("\"", cx);
    hasta(cx, |cx| menu_abierto(&caso, cx)).await;
    caso.escribir("cla", cx);
    caso.asentar(cx);
    assert!(menu_abierto(&caso, cx), "da igual escribir en minúsculas");
    caso.teclas("tab", cx);
    assert!(caso.texto(cx).ends_with("c = os.getenv(\"CLAVE\")"), "{:?}", caso.texto(cx));
    caso.teclas("escape", cx);

    // F12 va a su línea.
    caso.teclas("left left left f12", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some(".env")).await;
    let cursor = caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).cursor(cx));
    assert_eq!(cursor, env.find("CLAVE").unwrap());

    // Al agregar la que falta, el aviso se va solo.
    caso.escribir("FALTA=1\n", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |cx| avisos(&caso, cx) == 0).await;
}

#[gpui_kit::test]
async fn sin_archivos_de_variables_no_molesta(cx: &mut TestAppContext) {
    let caso = abrir_con(&[("a.py", CODIGO)], cx, |_| ()).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir(" ", cx);
    for _ in 0..5 {
        caso.asentar(cx);
    }
    assert_eq!(avisos(&caso, cx), 0);
}

#[gpui_kit::test]
async fn la_muestra_lleva_los_nombres_y_ningun_valor(cx: &mut TestAppContext) {
    let archivos =
        [(".env", "CLAVE=secreto1\nDOS=op://b/e/c\n"), (".env.local", "TRES=secreto2\n")];
    let caso = abrir(&archivos, cx).await;
    caso.teclas("ctrl-alt-shift-e", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some(".env.example")).await;
    let muestra = caso.en_disco(".env.example");
    for nombre in ["CLAVE=", "DOS=", "TRES="] {
        assert!(muestra.contains(nombre), "{muestra}");
    }
    assert!(!muestra.contains("secreto") && !muestra.contains("op://"), "{muestra}");
}

/// Elige en la lista que esté a la vista.
async fn elegir(caso: &Caso, n: usize, cx: &mut TestAppContext) {
    hasta_dialogo(caso, cx).await;
    caso.pulsar(("elegir", n), cx);
}

/// Trabajo > Base > clave.
async fn elegir_secreto(caso: &Caso, cx: &mut TestAppContext) {
    caso.teclas("ctrl-alt-shift-p", cx);
    for n in [1, 0, 0] {
        elegir(caso, n, cx).await;
    }
    hasta_dialogo(caso, cx).await;
}

const LINEA: &str = "\"op://b2/e1/clave\"";

#[gpui_kit::test]
async fn crea_la_variable_y_el_env_eligiendo_nombres(cx: &mut TestAppContext) {
    let secretos = |s: &mut crate::servicios::Servicios| s.secretos = Arc::new(Boveda);
    let caso = abrir_con(&[], cx, secretos).await;
    elegir_secreto(&caso, cx).await;
    assert!(!caso.ruta(".env").exists(), "falta aceptar el nombre");
    // El nombre propuesto sale del elemento y del campo.
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some(".env")).await;
    assert_eq!(caso.en_disco(".env"), format!("BASE_CLAVE={LINEA}\n"));

    // Otra, con el nombre escrito a mano y a partir del botón del archivo.
    caso.pulsar(("onepassword", 0usize), cx);
    for n in [1, 0, 0] {
        elegir(&caso, n, cx).await;
    }
    hasta_dialogo(&caso, cx).await;
    caso.escribir("mal nombre", cx);
    caso.teclas("enter", cx);
    assert!(caso.con(cx, |_, w, cx| w.has_active_dialog(cx)), "no vale como nombre");
    caso.teclas("ctrl-a", cx);
    caso.escribir("OTRA", cx);
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.en_disco(".env").ends_with(&format!("\nOTRA={LINEA}\n"))).await;
}

#[gpui_kit::test]
async fn reemplazar_un_valor_pide_confirmacion(cx: &mut TestAppContext) {
    let env = "UNO=1\nCLAVE=viejo\nVACIA=\n";
    let caso = abrir(&[(".env", env)], cx).await;
    caso.abrir_archivo(".env", cx).await;
    elegir_secreto(&caso, cx).await;
    caso.escribir("CLAVE", cx);
    caso.teclas("enter", cx);
    hasta_dialogo(&caso, cx).await;
    caso.teclas("escape", cx);
    caso.asentar(cx);
    assert_eq!(caso.en_disco(".env"), env);
    elegir_secreto(&caso, cx).await;
    caso.escribir("CLAVE", cx);
    caso.teclas("enter", cx);
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.en_disco(".env") == format!("UNO=1\nCLAVE={LINEA}\nVACIA=\n")).await;
    // La que está vacía se rellena sin preguntar y su nombre ya viene propuesto.
    caso.asentar(cx);
    caso.teclas("ctrl-end up", cx);
    elegir_secreto(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.en_disco(".env").ends_with(&format!("VACIA={LINEA}\n"))).await;
}

#[gpui_kit::test]
async fn desde_el_codigo_crea_la_que_falta(cx: &mut TestAppContext) {
    let caso = abrir(&[("a.py", CODIGO), (".env", "UNO=1\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    hasta(cx, |cx| avisos(&caso, cx) == 1).await;
    caso.teclas("down end left left left", cx);
    elegir_secreto(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.en_disco(".env") == format!("UNO=1\nFALTA={LINEA}\n")).await;
    hasta(cx, |cx| avisos(&caso, cx) == 0).await;
    assert_eq!(caso.activo(cx).as_deref(), Some("a.py"));
}

#[gpui_kit::test]
async fn se_puede_volver_a_la_boveda(cx: &mut TestAppContext) {
    let caso = abrir(&[(".env", "UNO=1\n")], cx).await;
    caso.teclas("ctrl-alt-shift-p", cx);
    elegir(&caso, 1, cx).await;
    elegir(&caso, 0, cx).await;
    // Del campo a los elementos y de ahí a las bóvedas.
    for _ in 0..2 {
        hasta_dialogo(&caso, cx).await;
        caso.pulsar("volver", cx);
    }
    for n in [1, 0, 0] {
        elegir(&caso, n, cx).await;
    }
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |_| caso.en_disco(".env").contains("BASE_CLAVE=")).await;
}

#[gpui_kit::test]
async fn las_ordenes_quedan_escritas_sin_ejecutarse(cx: &mut TestAppContext) {
    let caso = abrir(&[(".env", "UNO=1\n")], cx).await;
    caso.con(cx, |v, _, cx| {
        v.de_confianza = true;
        cx.notify();
    });
    for _ in 0..2 {
        caso.teclas("ctrl-alt-shift-k", cx);
        elegir(&caso, 1, cx).await;
        hasta(cx, |cx| {
            caso.asentar(cx);
            let texto = |v: &super::VistaProyecto, cx: &gpui_kit::App| {
                v.terminal_visible().map(|p| p.vista.read(cx).texto())
            };
            caso.lee(cx, texto).is_some_and(|t| t.contains("op vault list"))
        })
        .await;
    }
    assert_eq!(caso.lee(cx, |v, _| v.terminales.len()), 1, "usa la terminal que ya hay");
}

#[gpui_kit::test]
async fn avisa_si_git_va_a_guardar_un_env(cx: &mut TestAppContext) {
    let caso = abrir(&[(".env", "CLAVE=1\n"), (".env.example", "CLAVE=\n")], cx).await;
    let git = Command::new("git").current_dir(caso.ruta("")).args(["init", "-q"]).status();
    assert!(git.unwrap().success());
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    // La muestra no es un peligro.
    let peligros = |cx: &TestAppContext| caso.lee(cx, |v, _| v.variables_en_git.clone());
    hasta(cx, |cx| peligros(cx) == [(".env".to_owned(), true)]).await;
    caso.con(cx, |v, window, cx| v.ignorar(vec![".env".into()], window, cx));
    hasta(cx, |_| caso.ruta(".gitignore").exists()).await;
    hasta(cx, |_| caso.en_disco(".gitignore") == ".env\n").await;
    hasta(cx, |cx| peligros(cx).is_empty()).await;
    assert_eq!(fs::read_to_string(caso.ruta(".env")).unwrap(), "CLAVE=1\n");
}
