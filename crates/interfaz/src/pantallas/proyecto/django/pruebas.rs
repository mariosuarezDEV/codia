//! Panel de Django: primero con programas simulados y al final con Django y Celery de verdad.

use std::{
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use codia_aplicacion::{
    Cancelacion, Ejecutor, EstadoUv, FalloPrograma, Lanzador, Lanzamiento, SolicitudProyecto,
};
use codia_dominio::{NombreProyecto, version_recomendada};
use gpui_kit::{TestAppContext, component::WindowExt as _};

use super::super::{
    Lateral, VistaProyecto,
    codigo::pruebas::UvFalso,
    inferior::Seccion,
    pruebas::{Caso, abrir_con, hasta},
};
use crate::{servicios::Servicios, textos::t};

/// Hace lo mismo que `manage.py` con las órdenes que se usan aquí.
struct Manage(Arc<UvFalso>);

impl Ejecutor for Manage {
    fn ejecutar(&self, l: &Lanzamiento, _: &Cancelacion) -> Result<String, FalloPrograma> {
        let orden = self.0.hecho.lock().unwrap().last().cloned().unwrap();
        if orden.ends_with("help --commands") {
            return Ok("check\nmi_orden\nmigrate\n".into());
        }
        let (_, app) = orden.split_once("startapp ").expect("no se pide otra cosa");
        if app == "repetida" {
            return Err(FalloPrograma::Error("Traceback\nCommandError: ya existe\n".into()));
        }
        crear_app(&l.carpeta, app);
        Ok(String::new())
    }
}

fn crear_app(raiz: &Path, app: &str) {
    fs::create_dir(raiz.join(app)).unwrap();
    fs::write(raiz.join(app).join("models.py"), "").unwrap();
    let configuracion = format!("class C(AppConfig):\n    name = '{app}'\n");
    fs::write(raiz.join(app).join("apps.py"), configuracion).unwrap();
}

const AJUSTES: &str = "INSTALLED_APPS = [\n    'django.contrib.admin',\n]\n";
/// Los «programas de Python» son órdenes de PowerShell, y esto vale para los dos.
const MANAGE_PS: &str = "'DJANGO_SETTINGS_MODULE', 'core.settings'; Start-Sleep 60";
const PROYECTO: &str = "[project]\nname='p'\nversion='0'\n\
    dependencies=['django', 'djangorestframework', 'celery']\n";
const ARCHIVOS: &[(&str, &str)] = &[
    ("manage.py", MANAGE_PS),
    ("celery", "'listo'; Start-Sleep 60"),
    ("core/__init__.py", ""),
    ("core/settings.py", AJUSTES),
    ("pyproject.toml", PROYECTO),
    ("uv.lock", ""),
    (".venv/pyvenv.cfg", "version_info = 3.13.2\n"),
    (".venv/Lib/site-packages/django-6.0.dist-info/METADATA", ""),
    (".venv/Lib/site-packages/djangorestframework-3.16.dist-info/METADATA", ""),
    (".venv/Lib/site-packages/celery-5.6.dist-info/METADATA", ""),
];

async fn abrir(cx: &mut TestAppContext) -> (Caso, Arc<UvFalso>) {
    let uv = Arc::new(UvFalso::default());
    let copia = uv.clone();
    let caso = abrir_con(ARCHIVOS, cx, move |servicios| {
        servicios.lanzador = Arc::new(Lanzador::nuevo(copia.clone(), servicios.entorno.clone()));
        servicios.ejecutor = Arc::new(Manage(copia.clone()));
        servicios.uv = copia;
    })
    .await;
    confiar(&caso, cx).await;
    (caso, uv)
}

async fn confiar(caso: &Caso, cx: &mut TestAppContext) {
    caso.con(cx, |v, _, cx| {
        v.de_confianza = true;
        cx.notify();
    });
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.es_django(cx))).await;
    caso.teclas("ctrl-alt-j", cx);
    assert!(caso.lee(cx, |v, _| v.a_la_vista(Lateral::Django)));
}

fn filas(caso: &Caso, cx: &TestAppContext) -> Vec<String> {
    caso.lee(cx, |v, cx| v.django.read(cx).textos())
}

fn tiene(caso: &Caso, fila: &str, cx: &TestAppContext) -> bool {
    filas(caso, cx).iter().any(|f| f == fila)
}

async fn hasta_dialogo(caso: &Caso, cx: &mut TestAppContext) {
    hasta(cx, |cx| caso.con(cx, |_, window, cx| window.has_active_dialog(cx))).await;
    caso.asentar(cx);
}

fn en_marcha(caso: &Caso, cx: &TestAppContext) -> Vec<String> {
    caso.lee(cx, |v, cx| {
        let vivas = v.terminales.iter().filter(|p| p.vista.read(cx).en_marcha());
        vivas.map(|p| p.titulo.clone()).collect()
    })
}

#[gpui_kit::test]
async fn crea_una_app_y_la_agrega_solo_si_se_acepta(cx: &mut TestAppContext) {
    let (caso, uv) = abrir(cx).await;
    caso.teclas("ctrl-alt-shift-a", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("mi blog", cx);
    caso.teclas("enter", cx);
    assert!(uv.hecho.lock().unwrap().is_empty(), "no es un nombre de Python");
    caso.teclas("ctrl-a", cx);
    caso.escribir("blog", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| tiene(&caso, "blog no", cx)).await;
    hasta_dialogo(&caso, cx).await;
    assert_eq!(caso.en_disco("core/settings.py"), AJUSTES, "todavía no se aceptó");
    caso.teclas("escape", cx);
    assert_eq!(caso.en_disco("core/settings.py"), AJUSTES);

    // Desde el panel, y esta vez se acepta.
    caso.con(cx, |v, w, cx| v.agregar_app("blog", w, cx).detach());
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |cx| tiene(&caso, "blog sí", cx)).await;
    let ajustes = caso.en_disco("core/settings.py");
    assert!(ajustes.contains("'django.contrib.admin',\n") && ajustes.contains("blog"), "{ajustes}");
}

#[gpui_kit::test]
async fn enseña_y_aplica_lo_que_falta_de_un_paquete(cx: &mut TestAppContext) {
    let (caso, _) = abrir(cx).await;
    hasta(cx, |cx| tiene(&caso, "djangorestframework falta", cx)).await;
    assert!(tiene(&caso, "django", cx));
    caso.abrir_archivo("core/settings.py", cx).await;
    caso.escribir("# mío\n", cx);
    let suya = |i: &&codia_dominio::Integracion| i.paquete == "djangorestframework";
    let drf = codia_dominio::INTEGRACIONES.iter().find(suya).unwrap();
    caso.con(cx, |v, w, cx| v.configurar(drf, w, cx));
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    // Con cambios sin guardar, se cambia el editor y guardar sigue en manos del usuario.
    hasta(cx, |cx| caso.texto(cx).contains("rest_framework")).await;
    assert_eq!(caso.en_disco("core/settings.py"), AJUSTES);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |cx| tiene(&caso, "djangorestframework", cx)).await;
}

#[gpui_kit::test]
async fn otra_orden_incluye_las_del_proyecto(cx: &mut TestAppContext) {
    let (caso, uv) = abrir(cx).await;
    caso.teclas("ctrl-alt-shift-o", cx);
    hasta_dialogo(&caso, cx).await;
    caso.pulsar(("elegir", 1usize), cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("--nombre \"dos palabras\"", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| en_marcha(&caso, cx) == ["mi_orden"]).await;
    let hecho = uv.hecho.lock().unwrap().last().cloned().unwrap();
    assert!(hecho.ends_with("mi_orden --nombre dos palabras"), "{hecho}");
}

#[gpui_kit::test]
async fn servidor_worker_y_beat_van_cada_uno_en_su_pestaña(cx: &mut TestAppContext) {
    let (caso, uv) = abrir(cx).await;
    hasta(cx, |cx| tiene(&caso, "worker", cx)).await;
    caso.teclas("ctrl-alt-shift-i", cx);
    // Falta `celery.py`: se enseña y no se escribe nada hasta aceptarlo.
    hasta_dialogo(&caso, cx).await;
    assert!(!caso.ruta("core/celery.py").exists());
    caso.teclas("enter", cx);
    hasta(cx, |cx| {
        let mut titulos = en_marcha(&caso, cx);
        titulos.sort();
        titulos == ["beat", "runserver", "worker"]
    })
    .await;
    assert!(caso.en_disco("core/celery.py").contains("core.settings"));
    assert!(caso.en_disco("core/__init__.py").contains("celery_app"));
    let hecho = uv.hecho.lock().unwrap().join("\n");
    assert!(hecho.contains("-A core worker --pool=solo"), "{hecho}");
    assert!(hecho.contains("-A core beat"), "{hecho}");

    // Detener uno no toca a los demás.
    hasta(cx, |cx| tiene(&caso, t().django.detener_todo, cx)).await;
    caso.con(cx, |v, _, cx| {
        v.detener_titulo("worker", cx);
        v.detener_titulo("worker", cx);
    });
    hasta(cx, |cx| !en_marcha(&caso, cx).contains(&"worker".into())).await;
    assert_eq!(en_marcha(&caso, cx).len(), 2);
    caso.con(cx, |v, _, cx| {
        v.detener_todo(cx);
        v.detener_todo(cx);
    });
    hasta(cx, |cx| en_marcha(&caso, cx).is_empty()).await;
    hasta(cx, |cx| tiene(&caso, t().django.iniciar_todo, cx)).await;
}

#[gpui_kit::test]
async fn un_proyecto_sin_manage_no_enseña_nada_de_django(cx: &mut TestAppContext) {
    let caso = abrir_con(&[("a.py", "")], cx, |_| ()).await;
    caso.teclas("ctrl-alt-shift-r", cx);
    assert!(!caso.lee(cx, |v, cx| v.es_django(cx)));
    assert!(caso.lee(cx, |v, _| v.terminales.is_empty()));
    // Aparece en cuanto se crea el archivo.
    fs::write(caso.ruta("manage.py"), "").unwrap();
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.es_django(cx))).await;
}

/// Crea en la carpeta del caso un proyecto Backend como lo haría el asistente.
fn crear_backend(servicios: &Servicios, uv: &Path) {
    let ubicacion = servicios.rutas.datos.parent().unwrap().to_owned();
    fs::remove_dir(ubicacion.join("p")).unwrap();
    let versiones = servicios.uv.versiones_python(uv).unwrap();
    let python = versiones[version_recomendada(&versiones).unwrap()].clone();
    let plantilla = servicios.plantillas.cargar().0.into_iter().find(|p| p.id == "backend");
    let solicitud = SolicitudProyecto {
        uv: uv.into(),
        ubicacion,
        nombre: NombreProyecto::nuevo("p").unwrap(),
        python,
        plantilla: plantilla.unwrap(),
    };
    servicios.crear.ejecutar(&solicitud, &|_| (), &Cancelacion::default()).unwrap();
}

/// Pone delante la terminal con ese título y espera a que diga algo.
async fn hasta_ver(caso: &Caso, titulo: &str, buscado: &str, cx: &mut TestAppContext) {
    let suya = |v: &VistaProyecto| v.terminales.iter().find(|p| p.titulo == titulo).map(|p| p.id);
    hasta(cx, |cx| caso.lee(cx, |v, _| suya(v).is_some())).await;
    caso.con(cx, |v, window, cx| {
        let id = suya(v).unwrap();
        v.mostrar_seccion(Seccion::Terminal(id), window, cx);
    });
    // La primera vez, Python compila los paquetes y el antivirus los revisa.
    let inicio = Instant::now();
    loop {
        caso.asentar(cx);
        let texto = caso.lee(cx, |v, cx| v.terminal_visible().unwrap().vista.read(cx).texto());
        if texto.contains(buscado) {
            return;
        }
        assert!(inicio.elapsed() < Duration::from_secs(60), "{titulo}: {}", texto.trim());
        smol::Timer::after(Duration::from_millis(50)).await;
    }
}

/// Necesita uv y los paquetes; sin ellos se omite.
#[gpui_kit::test]
async fn con_django_y_celery_de_verdad(cx: &mut TestAppContext) {
    let mut hay_uv = false;
    let caso = abrir_con(&[], cx, |servicios| {
        if let EstadoUv::Disponible { ruta, .. } = servicios.uv.detectar() {
            crear_backend(servicios, &ruta);
            hay_uv = true;
        }
    })
    .await;
    if !hay_uv {
        return eprintln!("Prueba omitida: falta uv");
    }
    confiar(&caso, cx).await;

    // Una aplicación nueva, creada por Django y agregada a los ajustes.
    caso.teclas("ctrl-alt-shift-a", cx);
    hasta_dialogo(&caso, cx).await;
    caso.escribir("blog", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| tiene(&caso, "blog no", cx)).await;
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    hasta(cx, |cx| tiene(&caso, "blog sí", cx)).await;

    // Todos los paquetes instalados que piden algo en los ajustes.
    let faltan: Vec<_> = codia_dominio::INTEGRACIONES
        .iter()
        .filter(|i| tiene(&caso, &format!("{} falta", i.paquete), cx))
        .collect();
    assert!(faltan.len() >= 4, "{:?}", filas(&caso, cx));
    for integracion in faltan {
        caso.con(cx, |v, w, cx| v.configurar(integracion, w, cx));
        hasta_dialogo(&caso, cx).await;
        caso.teclas("enter", cx);
        hasta(cx, |cx| tiene(&caso, integracion.paquete, cx)).await;
    }
    caso.teclas("ctrl-alt-shift-c", cx);
    hasta_ver(&caso, "check", "no issues", cx).await;

    // Los tres procesos arrancan sin Redis, y se detienen con Ctrl+C.
    caso.teclas("ctrl-alt-shift-i", cx);
    hasta_dialogo(&caso, cx).await;
    caso.teclas("enter", cx);
    // Cada terminal se pone delante al abrirse.
    hasta(cx, |cx| en_marcha(&caso, cx).len() == 3).await;
    for (titulo, señal) in
        [("runserver", "http://127.0.0.1"), ("worker", "Trying again"), ("beat", "beat: Starting")]
    {
        hasta_ver(&caso, titulo, señal, cx).await;
    }
    assert_eq!(en_marcha(&caso, cx).len(), 3);
    caso.con(cx, |v, _, cx| v.detener_todo(cx));
    hasta(cx, |cx| en_marcha(&caso, cx).is_empty()).await;
}
