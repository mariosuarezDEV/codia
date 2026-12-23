//! Claude Code simulado: un guion de PowerShell que enseña lo que recibe.

use std::{
    ffi::OsString,
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use codia_aplicacion::{
    AvisarTerminal, Interprete, Lanzamiento, TamañoTerminal, Terminal, Terminales,
};
use codia_dominio::PaletaTerminal;
use gpui_kit::{Focusable as _, TestAppContext, component::WindowExt as _};

use super::super::{
    pruebas::{Caso, abrir_con, hasta},
    terminales::Clase,
};

/// Pide que lo pegado llegue marcado, como Claude, y muestra cada tecla por su número.
const GUION: &str = "\
[Console]::TreatControlCAsInput = $true
Write-Host -NoNewline ([char]27 + '[?2004h')
Write-Host listo
while ($true) {
  $t = [Console]::ReadKey($true)
  if ($t.KeyChar -eq 'q') { exit 0 }
  if ($t.KeyChar -eq 'x') { exit 7 }
  if ([int]$t.KeyChar -lt 32) { Write-Host -NoNewline ('<' + [int]$t.KeyChar + '>') }
  else { Write-Host -NoNewline $t.KeyChar }
}
";

struct ConClaude {
    reales: Arc<dyn Terminales>,
    guion: Option<PathBuf>,
    pedidos: Arc<Mutex<Vec<Lanzamiento>>>,
}

impl Terminales for ConClaude {
    fn interpretes(&self) -> Vec<Interprete> {
        self.reales.interpretes()
    }

    fn claude(&self) -> Option<PathBuf> {
        self.guion.clone()
    }

    fn abrir(
        &self,
        lanzamiento: &Lanzamiento,
        tamaño: TamañoTerminal,
        paleta: PaletaTerminal,
        avisar: AvisarTerminal,
    ) -> io::Result<Arc<dyn Terminal>> {
        self.pedidos.lock().unwrap().push(lanzamiento.clone());
        let mut real = lanzamiento.clone();
        real.programa = self.reales.interpretes().remove(0).ruta;
        real.argumentos = ["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]
            .map(OsString::from)
            .to_vec();
        real.argumentos.push(lanzamiento.programa.clone().into());
        self.reales.abrir(&real, tamaño, paleta, avisar)
    }
}

type Pedidos = Arc<Mutex<Vec<Lanzamiento>>>;

async fn abrir(instalado: bool, cx: &mut TestAppContext) -> (Caso, Pedidos, tempfile::TempDir) {
    let carpeta = tempfile::tempdir().unwrap();
    let guion = carpeta.path().join("claude.ps1");
    fs::write(&guion, GUION).unwrap();
    let pedidos = Pedidos::default();
    let copia = pedidos.clone();
    let archivos = [("mi app/a.py", "uno = 1\ndos = 2\ntres = 3\n")];
    let caso = abrir_con(&archivos, cx, move |servicios| {
        let reales = servicios.terminales.clone();
        let guion = instalado.then_some(guion);
        servicios.terminales = Arc::new(ConClaude { reales, guion, pedidos: copia });
    })
    .await;
    caso.con(cx, |v, _, cx| {
        v.de_confianza = true;
        cx.notify();
    });
    (caso, pedidos, carpeta)
}

async fn hasta_ver(caso: &Caso, buscado: &str, cx: &mut TestAppContext) {
    hasta(cx, |cx| {
        caso.asentar(cx);
        caso.lee(cx, |v, cx| {
            let claude = v.terminales.iter().find(|p| p.clase == Clase::Claude);
            // El ancho de la terminal puede partir el texto.
            claude.is_some_and(|p| p.vista.read(cx).texto().replace('\n', "").contains(buscado))
        })
    })
    .await;
}

fn en_claude(caso: &Caso, cx: &mut TestAppContext) -> bool {
    caso.con(cx, |v, w, cx| {
        let claude = v.terminal_visible().filter(|p| p.clase == Clase::Claude);
        claude.is_some_and(|p| p.vista.focus_handle(cx).is_focused(w))
    })
}

fn cuantas(caso: &Caso, cx: &TestAppContext) -> usize {
    caso.lee(cx, |v, _| v.terminales.len())
}

#[gpui_kit::test]
async fn un_atajo_lo_abre_y_vuelve_al_editor(cx: &mut TestAppContext) {
    let (caso, pedidos, _carpeta) = abrir(true, cx).await;
    caso.abrir_archivo("mi app/a.py", cx).await;
    // Dos veces seguidas no abren dos.
    caso.teclas("ctrl-alt-c", cx);
    caso.teclas("ctrl-alt-c", cx);
    hasta_ver(&caso, "listo", cx).await;
    caso.asentar(cx);
    assert_eq!(cuantas(&caso, cx), 1);
    assert!(en_claude(&caso, cx));
    let pedido = pedidos.lock().unwrap()[0].clone();
    assert_eq!(pedido.carpeta, caso.ruta(""));
    assert!(pedido.argumentos.is_empty(), "nunca se saltan sus permisos");
    assert!(caso.lee(cx, |v, cx| v.ejecucion_en_marcha(cx).is_none()), "detener no lo cierra");

    caso.teclas("ctrl-alt-c", cx);
    assert!(!en_claude(&caso, cx));
    caso.teclas("ctrl-alt-c", cx);
    assert!(en_claude(&caso, cx));
    // Mayús+Entrar no envía: llega como Ctrl+J.
    caso.teclas("a shift-enter b enter", cx);
    caso.escribir("fin", cx);
    hasta_ver(&caso, "<10>b<13>fin", cx).await;

    // Al salir de Claude desaparece su pestaña.
    caso.escribir("q", cx);
    hasta(cx, |cx| cuantas(&caso, cx) == 0).await;
}

#[gpui_kit::test]
async fn senala_las_lineas_elegidas_despues_de_guardar(cx: &mut TestAppContext) {
    let (caso, pedidos, _carpeta) = abrir(true, cx).await;
    caso.teclas("ctrl-alt-shift-l", cx);
    assert!(pedidos.lock().unwrap().is_empty(), "no hay nada que señalar");
    caso.abrir_archivo("mi app/a.py", cx).await;
    // La primera vez solo lo abre: podría estar preguntando algo.
    caso.teclas("ctrl-alt-shift-l", cx);
    hasta_ver(&caso, "listo", cx).await;
    caso.teclas("ctrl-alt-c", cx);
    caso.escribir("# ", cx);
    caso.teclas("home shift-down shift-down", cx);
    caso.teclas("ctrl-alt-shift-l", cx);
    hasta_ver(&caso, "@\"mi app/a.py#L1-2\"", cx).await;
    assert!(caso.en_disco("mi app/a.py").starts_with("# uno"), "Claude lee del disco");
    assert!(en_claude(&caso, cx));
    let texto = caso.lee(cx, |v, cx| v.terminal_visible().unwrap().vista.read(cx).texto());
    assert!(!texto.contains("<13>"), "no se envía solo: {texto}");

    // Lo que Claude cambie en el disco se ve en el editor.
    fs::write(caso.ruta("mi app/a.py"), "de_claude = 1\n").unwrap();
    hasta(cx, |cx| {
        caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).texto(cx).contains("de_claude"))
    })
    .await;
}

#[gpui_kit::test]
async fn retoma_conversaciones_y_deja_ver_los_fallos(cx: &mut TestAppContext) {
    let (caso, pedidos, _carpeta) = abrir(true, cx).await;
    let ultimo = |n: usize| pedidos.lock().unwrap().get(n).map(|p| p.argumentos.clone());
    caso.teclas("ctrl-alt-shift-h", cx);
    hasta_ver(&caso, "listo", cx).await;
    assert_eq!(ultimo(0), Some(vec!["--continue".into()]));
    // Con uno abierto no se abre otro.
    caso.teclas("ctrl-alt-shift-j", cx);
    caso.asentar(cx);
    assert_eq!(ultimo(1), None);
    caso.escribir("x", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.claude_en_marcha(cx).is_none())).await;
    assert_eq!(cuantas(&caso, cx), 1, "terminó mal: se puede leer por qué");
    caso.teclas("ctrl-alt-shift-j", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.claude_en_marcha(cx).is_some())).await;
    assert_eq!(ultimo(1), Some(vec!["--resume".into()]));
    assert_eq!(cuantas(&caso, cx), 1, "ocupa el sitio de la que falló");
}

#[gpui_kit::test]
async fn sin_instalar_ensena_la_orden_y_sin_confianza_no_abre(cx: &mut TestAppContext) {
    let (caso, pedidos, _carpeta) = abrir(false, cx).await;
    caso.teclas("ctrl-alt-c", cx);
    hasta(cx, |cx| caso.con(cx, |_, w, cx| w.has_active_dialog(cx))).await;
    caso.teclas("enter", cx);
    caso.asentar(cx);
    let copiado = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copiado.as_deref(), Some(crate::textos::t().claude.orden_instalar));

    let (caso, otros, _carpeta) = abrir(true, cx).await;
    caso.con(cx, |v, _, _| v.de_confianza = false);
    caso.teclas("ctrl-alt-c", cx);
    caso.teclas("escape", cx);
    caso.asentar(cx);
    assert!(pedidos.lock().unwrap().is_empty() && otros.lock().unwrap().is_empty());
}
