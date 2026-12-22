//! Panel de dependencias sobre proyectos reales, con un uv simulado que cambia los archivos.

use std::{fs, path::Path, sync::Arc};

use codia_aplicacion::{AdoptarUv, CambiarPython, CausaUv, FalloUv, OrdenUv, VersionNueva};
use codia_dominio::VersionPython;
use codia_infraestructura::Disco;
use gpui_kit::{
    AppContext as _, TestAppContext, component::WindowExt as _, test::TestWindowExt as _,
};

use super::super::{
    codigo::pruebas::UvFalso,
    pruebas::{Caso, abrir_con, hasta},
};

const PROYECTO: &str =
    "[project]\nname='p'\nrequires-python='>=3.12'\ndependencies=['idna==3.10']\n";
const DE_UV: &[(&str, &str)] = &[
    ("pyproject.toml", PROYECTO),
    ("uv.lock", ""),
    (".venv/pyvenv.cfg", "version_info = 3.13.2\n"),
    (".venv/Lib/site-packages/idna-3.10.dist-info/METADATA", ""),
];

async fn abrir(
    archivos: &[(&str, &str)],
    uv: UvFalso,
    cx: &mut TestAppContext,
) -> (Caso, Arc<UvFalso>) {
    let uv = Arc::new(uv);
    let copia = uv.clone();
    let caso = abrir_con(archivos, cx, move |servicios| {
        // También los casos de uso: ninguna prueba debe llamar al uv de verdad.
        servicios.adoptar = Arc::new(AdoptarUv::nuevo(copia.clone(), Arc::new(Disco)));
        servicios.cambiar_python = Arc::new(CambiarPython::nuevo(copia.clone(), Arc::new(Disco)));
        servicios.uv = copia;
    })
    .await;
    caso.con(cx, |v, _, cx| {
        v.de_confianza = true;
        v.dependencias.update(cx, |d, _| d.de_confianza = true);
    });
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.dependencias.read(cx).leido)).await;
    caso.teclas("ctrl-shift-x", cx);
    (caso, uv)
}

fn nombres(caso: &Caso, cx: &TestAppContext) -> Vec<String> {
    caso.lee(cx, |v, cx| {
        let lista = &v.dependencias.read(cx).entorno.dependencias;
        lista.iter().map(|d| d.nombre.clone()).collect()
    })
}

async fn terminar(caso: &Caso, cx: &mut TestAppContext) {
    hasta(cx, |cx| caso.lee(cx, |v, cx| !v.dependencias.read(cx).ocupadas())).await;
    caso.asentar(cx);
}

fn existe(caso: &Caso, id: &'static str, cx: &mut TestAppContext) -> bool {
    cx.update_window(caso.ventana, |_, window, _| window.try_find(id).is_some()).unwrap()
}

#[gpui_kit::test]
async fn agrega_y_quita_con_el_teclado(cx: &mut TestAppContext) {
    let efecto = |orden: &OrdenUv| {
        let (carpeta, lista) = match orden {
            OrdenUv::Agregar { carpeta, dependencias, .. } => {
                if dependencias[0] == "no-existe" {
                    let salida = "no encontrado".into();
                    return Err(FalloUv::Error { causa: CausaUv::Desconocida, salida });
                }
                (carpeta, "['idna==3.10', 'h11']")
            }
            OrdenUv::Quitar { carpeta, .. } => (carpeta, "['h11']"),
            otra => panic!("{otra:?}"),
        };
        fs::write(carpeta.join("pyproject.toml"), PROYECTO.replace("['idna==3.10']", lista))
            .unwrap();
        Ok(())
    };
    let uv = UvFalso { efecto: Some(Box::new(efecto)), ..Default::default() };
    let (caso, uv) = abrir(DE_UV, uv, cx).await;
    assert_eq!(nombres(&caso, cx), ["idna"]);

    caso.escribir("no-existe", cx);
    caso.teclas("enter", cx);
    terminar(&caso, cx).await;
    assert!(existe(&caso, "ver-salida", cx), "se puede leer qué dijo uv");
    let campo = |cx: &mut TestAppContext| {
        caso.lee(cx, |v, cx| v.dependencias.read(cx).campo.read(cx).value().to_string())
    };
    assert_eq!(campo(cx), "no-existe", "se conserva para corregirlo");

    caso.teclas("ctrl-a", cx);
    caso.escribir("h11", cx);
    caso.teclas("enter", cx);
    terminar(&caso, cx).await;
    assert_eq!(nombres(&caso, cx), ["idna", "h11"]);
    assert_eq!(campo(cx), "");

    caso.pulsar(("quitar", 0_usize), cx);
    assert_eq!(nombres(&caso, cx).len(), 2, "primero pregunta");
    caso.teclas("enter", cx);
    terminar(&caso, cx).await;
    assert_eq!(nombres(&caso, cx), ["h11"]);
    assert_eq!(uv.hecho.lock().unwrap().len(), 3);
}

#[gpui_kit::test]
async fn busca_versiones_nuevas_y_explica_lo_que_no_sube(cx: &mut TestAppContext) {
    let nuevas = vec![
        VersionNueva { paquete: "idna".into(), version: "3.22".into() },
        VersionNueva { paquete: "ajeno".into(), version: "1".into() },
    ];
    let (caso, uv) = abrir(DE_UV, UvFalso { nuevas, ..Default::default() }, cx).await;
    caso.pulsar("buscar-versiones", cx);
    terminar(&caso, cx).await;
    caso.pulsar(("subir", 0_usize), cx);
    terminar(&caso, cx).await;
    let nota = caso.lee(cx, |v, cx| v.dependencias.read(cx).progreso.nota.clone()).unwrap();
    assert!(nota.contains("idna==3.10"), "{nota}");
    let hecho = uv.hecho.lock().unwrap().join("\n");
    assert!(hecho.contains("Paquete(\"idna\")") && hecho.contains("Sincronizar"), "{hecho}");
}

#[gpui_kit::test]
async fn un_proyecto_sin_uv_no_cambia_sin_permiso(cx: &mut TestAppContext) {
    let archivos = [("requirements.txt", "idna\n"), ("a.py", "x")];
    let (caso, uv) = abrir(&archivos, UvFalso::default(), cx).await;
    assert_eq!(nombres(&caso, cx), ["idna"]);
    assert!(!existe(&caso, "agregar-dependencia", cx));
    let abierta = |cx: &mut TestAppContext| caso.lee(cx, |v, _| v.paleta.is_some());
    caso.teclas("ctrl-p", cx);
    assert!(abierta(cx), "los atajos funcionan aunque no haya un campo");
    caso.teclas("escape", cx);
    for boton in ["instalar-requisitos", "adoptar-uv"] {
        caso.pulsar(boton, cx);
        caso.teclas("escape", cx);
    }
    assert!(uv.hecho.lock().unwrap().is_empty());
    assert_eq!(fs::read_dir(caso.ruta("")).unwrap().count(), 2, "todo sigue igual");

    caso.pulsar("instalar-requisitos", cx);
    caso.teclas("enter", cx);
    terminar(&caso, cx).await;
    let hecho = uv.hecho.lock().unwrap().join("\n");
    assert!(hecho.contains("CrearEntorno") && hecho.contains("InstalarRequisitos"), "{hecho}");
}

#[gpui_kit::test]
async fn cambia_de_python_solo_tras_confirmar(cx: &mut TestAppContext) {
    let version = |n: u32| VersionPython {
        clave: format!("cpython-3.{n}"),
        version: format!("3.{n}.1"),
        numeros: (3, n, 1),
        implementacion: "cpython".into(),
        variante: "default".into(),
        instalada: true,
    };
    let efecto = |orden: &OrdenUv| {
        if let OrdenUv::CrearEntorno { carpeta, .. } = orden {
            let entorno = carpeta.join(".venv");
            fs::create_dir(&entorno).unwrap();
            fs::write(entorno.join("pyvenv.cfg"), "version_info = 3.15.1").unwrap();
        }
        Ok(())
    };
    let libre = VersionPython {
        clave: "cpython-3.16+freethreaded".into(),
        variante: "freethreaded".into(),
        ..version(16)
    };
    // La que casi nadie necesita nunca es la primera, que es la que tiene el teclado.
    let pythons = vec![libre, version(15), version(11)];
    let uv = UvFalso { pythons, efecto: Some(Box::new(efecto)), ..Default::default() };
    let (caso, uv) = abrir(DE_UV, uv, cx).await;
    let pedir = async |cx: &mut TestAppContext| {
        caso.teclas("ctrl-alt-p", cx);
        hasta(cx, |cx| caso.con(cx, |_, window, cx| window.has_active_dialog(cx))).await;
        caso.asentar(cx);
    };
    pedir(cx).await;
    let hay = |i: usize, cx: &mut TestAppContext| {
        cx.update_window(caso.ventana, |_, w, _| w.try_find(("elegir", i)).is_some()).unwrap()
    };
    assert!(hay(1, cx) && !hay(2, cx), "3.11 no cumple requires-python");
    caso.pulsar(("elegir", 0_usize), cx);
    caso.teclas("escape", cx);
    assert!(uv.hecho.lock().unwrap().is_empty(), "sin confirmar no se toca");

    pedir(cx).await;
    caso.pulsar(("elegir", 0_usize), cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| {
        caso.lee(cx, |v, cx| v.dependencias.read(cx).entorno.version.as_deref() == Some("3.15.1"))
    })
    .await;
    assert!(!Path::new(&caso.ruta(".venv.anterior")).exists());
}
