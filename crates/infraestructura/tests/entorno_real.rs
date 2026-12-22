//! Dependencias, ejecución y cambio de Python con el uv instalado. Necesita internet.
//! Se lanza con `cargo test -- --ignored`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, mpsc},
    time::Duration,
};

use codia_aplicacion::{
    Actualizar, Administrador, AdoptarUv, AvisoTerminal, CambiarPython, Cancelacion,
    EntornoProyecto, EstadoUv, GestorUv as _, LectorEntorno as _, OrdenUv, TamañoTerminal,
    Terminales as _,
};
use codia_dominio::{Ejecucion, GrupoDependencias, Objetivo, PaletaTerminal, Rgb};
use codia_infraestructura::{
    AlmacenConfiguracion, Disco, EntornoEnDisco, Lugares, TerminalesDeWindows, Uv,
};

struct Caso {
    raiz: tempfile::TempDir,
    uv: Arc<Uv>,
    ruta: PathBuf,
}

fn caso() -> Caso {
    let raiz = tempfile::tempdir().unwrap();
    let configuracion = AlmacenConfiguracion::nuevo(raiz.path().join("c.toml"));
    let uv = Arc::new(Uv::nuevo(configuracion, Lugares::del_sistema()));
    let EstadoUv::Disponible { ruta, .. } = uv.detectar() else { panic!("falta uv") };
    Caso { raiz, uv, ruta }
}

impl Caso {
    fn carpeta(&self, nombre: &str) -> PathBuf {
        let carpeta = self.raiz.path().join(nombre);
        fs::create_dir_all(&carpeta).unwrap();
        carpeta
    }

    fn ordenar(&self, orden: OrdenUv) {
        self.uv.ejecutar(&self.ruta, &orden, &|_| (), &Cancelacion::default()).unwrap();
    }

    /// Lo mismo, pero como lo haría el usuario en una terminal.
    fn a_mano(&self, carpeta: &Path, argumentos: &str) {
        let salida = Command::new(&self.ruta)
            .args(argumentos.split(' '))
            .current_dir(carpeta)
            .env_remove("VIRTUAL_ENV")
            .output()
            .unwrap();
        assert!(salida.status.success(), "{}", String::from_utf8_lossy(&salida.stderr));
    }

    fn ejecutar(&self, carpeta: &Path, ejecucion: &Ejecucion) -> (String, u32) {
        let modo = EntornoEnDisco.leer(carpeta).modo();
        let lanzamiento = self.uv.preparar_ejecucion(&self.ruta, carpeta, &modo, ejecucion);
        let (enviar, avisos) = mpsc::channel();
        let paleta = PaletaTerminal {
            texto: Rgb(255, 255, 255),
            fondo: Rgb(0, 0, 0),
            basicos: [Rgb(9, 9, 9); 16],
        };
        let terminal = TerminalesDeWindows::nuevas(Lugares::default())
            .abrir(
                &lanzamiento,
                TamañoTerminal { columnas: 120, filas: 30 },
                paleta,
                Arc::new(move |aviso| _ = enviar.send(aviso)),
            )
            .unwrap();
        loop {
            if let AvisoTerminal::Terminado(codigo) =
                avisos.recv_timeout(Duration::from_secs(120)).unwrap()
            {
                let filas = terminal.contenido().filas;
                let texto = filas.iter().flatten().map(|t| t.texto.as_str()).collect();
                return (texto, codigo);
            }
        }
    }
}

fn archivo(nombre: &str) -> Ejecucion {
    Ejecucion {
        objetivo: Objetivo::Archivo(nombre.into()),
        argumentos: vec!["--opción".into(), "con espacios \"y comillas\"".into()],
        variables: vec![("SALUDO".into(), "¡hola!".into())],
        archivo_variables: None,
    }
}

const MUESTRA: &str = "import idna, os, sys\nprint(idna.__version__, sys.argv[1:], os.environ['SALUDO'], sys.stdout.isatty())\nsys.exit(4)\n";

fn nombres(carpeta: &Path) -> Vec<(String, bool)> {
    let entorno: EntornoProyecto = EntornoEnDisco.leer(carpeta);
    entorno.dependencias.into_iter().map(|d| (d.nombre, d.instalada.is_some())).collect()
}

#[test]
#[ignore = "usa internet"]
fn el_resultado_es_el_mismo_que_con_uv_en_la_terminal() {
    let caso = caso();
    let (codia, terminal) = (caso.carpeta("codia/muestra"), caso.carpeta("terminal/muestra"));
    for carpeta in [&codia, &terminal] {
        caso.a_mano(carpeta, "init --bare --name muestra");
    }
    let agregar = |que: &str, grupo| OrdenUv::Agregar {
        carpeta: codia.clone(),
        dependencias: vec![que.into()],
        grupo,
    };
    caso.ordenar(agregar("idna==3.10", GrupoDependencias::Principal));
    caso.ordenar(agregar("iniconfig", GrupoDependencias::Desarrollo("dev".into())));
    caso.ordenar(agregar("colorama", GrupoDependencias::Extra("color".into())));
    caso.ordenar(OrdenUv::Quitar {
        carpeta: codia.clone(),
        paquete: "iniconfig".into(),
        grupo: GrupoDependencias::Desarrollo("dev".into()),
    });
    for orden in [
        "add idna==3.10",
        "add --dev iniconfig",
        "add --optional color colorama",
        "remove --dev iniconfig",
    ] {
        caso.a_mano(&terminal, orden);
    }
    for nombre in ["pyproject.toml", "uv.lock"] {
        let leer = |carpeta: &Path| fs::read_to_string(carpeta.join(nombre)).unwrap();
        assert_eq!(leer(&codia), leer(&terminal), "{nombre}");
    }
    assert_eq!(nombres(&codia)[0], ("idna".into(), true));
    let entorno = EntornoEnDisco.leer(&codia).entorno.unwrap();
    let nuevas = caso.uv.versiones_nuevas(&caso.ruta, &entorno, &Cancelacion::default()).unwrap();
    assert!(nuevas.iter().any(|n| n.paquete == "idna"), "{nuevas:?}");

    fs::write(codia.join("año 1.py"), MUESTRA).unwrap();
    let (texto, codigo) = caso.ejecutar(&codia, &archivo("año 1.py"));
    assert_eq!(codigo, 4, "{texto}");
    let esperado = r#"3.10 ['--opción', 'con espacios "y comillas"'] ¡hola! True"#;
    assert!(texto.contains(esperado), "{texto}");

    // Al cambiar de Python se vuelve a crear el entorno con todo lo declarado.
    let marca = codia.join(".venv/marca.txt");
    fs::write(&marca, "").unwrap();
    let versiones = caso.uv.versiones_python(&caso.ruta).unwrap();
    let instalada = versiones.iter().find(|v| v.instalada).unwrap();
    CambiarPython::nuevo(caso.uv.clone(), Arc::new(Disco))
        .ejecutar(&caso.ruta, &codia, instalada, &|_| (), &Cancelacion::default())
        .unwrap();
    let despues = EntornoEnDisco.leer(&codia);
    assert!(!marca.exists(), "es otro entorno");
    // uv puede anotar solo la serie.
    assert!(instalada.version.starts_with(&despues.version.unwrap()));
    assert_eq!(nombres(&codia)[0], ("idna".into(), true));
    let restos =
        fs::read_dir(&codia).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok());
    assert!(restos.into_iter().all(|n| !n.starts_with(".venv.")));
}

#[test]
#[ignore = "usa internet"]
fn actualizar_deja_lo_mismo_que_uv_en_la_terminal() {
    let caso = caso();
    let (codia, terminal) = (caso.carpeta("codia/muestra"), caso.carpeta("terminal/muestra"));
    for carpeta in [&codia, &terminal] {
        caso.a_mano(carpeta, "init --bare --name muestra");
        caso.a_mano(carpeta, "add idna==3.10 iniconfig==2.0.0");
        // Lo bloqueado sigue siendo lo antiguo, pero el proyecto ya admite más.
        let proyecto = carpeta.join("pyproject.toml");
        let texto = fs::read_to_string(&proyecto).unwrap().replace("==", ">=");
        fs::write(&proyecto, texto).unwrap();
        caso.a_mano(carpeta, "lock");
    }
    let version = |carpeta: &Path, nombre: &str| {
        let entorno = EntornoEnDisco.leer(carpeta);
        entorno.dependencias.into_iter().find(|d| d.nombre == nombre).unwrap().instalada.unwrap()
    };
    let bloqueo = |carpeta: &Path| fs::read_to_string(carpeta.join("uv.lock")).unwrap();
    for (que, a_mano) in [
        (Actualizar::Paquete("idna".into()), "lock --upgrade-package idna"),
        (Actualizar::Todo, "lock --upgrade"),
    ] {
        let todo = que == Actualizar::Todo;
        caso.ordenar(OrdenUv::Bloquear { carpeta: codia.clone(), actualizar: Some(que) });
        caso.ordenar(OrdenUv::Sincronizar { carpeta: codia.clone() });
        caso.a_mano(&terminal, a_mano);
        assert_eq!(bloqueo(&codia), bloqueo(&terminal), "{a_mano}");
        assert_ne!(version(&codia, "idna"), "3.10");
        assert_eq!(version(&codia, "iniconfig") != "2.0.0", todo, "{a_mano}");
    }
}

#[test]
#[ignore = "usa internet"]
fn un_proyecto_sin_uv_se_ejecuta_sin_cambiar_nada() {
    let caso = caso();
    let carpeta = caso.carpeta("viejo");
    fs::write(carpeta.join("requirements.txt"), "idna==3.10\n").unwrap();
    fs::write(carpeta.join("a.py"), MUESTRA).unwrap();
    caso.a_mano(&carpeta, "venv venv");
    caso.a_mano(&carpeta, "pip install --python venv -r requirements.txt");
    let foto = || {
        let mut rutas: Vec<_> =
            fs::read_dir(&carpeta).unwrap().map(|e| e.unwrap().path()).collect();
        rutas.sort();
        rutas
    };
    let antes = foto();
    let (texto, codigo) = caso.ejecutar(&carpeta, &archivo("a.py"));
    assert_eq!(codigo, 4, "{texto}");
    assert!(texto.contains("3.10 ["), "usa los paquetes de su entorno: {texto}");
    assert_eq!(foto(), antes);

    let entorno = EntornoEnDisco.leer(&carpeta);
    assert_eq!(entorno.administrador, Administrador::Ninguno);
    AdoptarUv::nuevo(caso.uv.clone(), Arc::new(Disco))
        .ejecutar(&caso.ruta, &carpeta, &entorno, &|_| (), &Cancelacion::default())
        .unwrap();
    let despues = EntornoEnDisco.leer(&carpeta);
    assert!(despues.usa_uv());
    assert_eq!(nombres(&carpeta), [("idna".to_owned(), true)]);
    assert_eq!(caso.ejecutar(&carpeta, &archivo("a.py")).1, 4);
}

#[test]
#[ignore = "mide velocidad: solo tiene sentido con --release"]
fn velocidad_de_una_salida_enorme() {
    let caso = caso();
    let carpeta = caso.carpeta("mucho");
    let programa = "import time\ni = time.perf_counter()\nfor n in range(100_000):\n    print(f'\\x1b[3{n % 7 + 1}mlínea {n}\\x1b[0m con algo de texto para llenar la pantalla')\nprint(f'{time.perf_counter() - i:.2f} segundos')\n";
    fs::write(carpeta.join("a.py"), programa).unwrap();
    let (texto, codigo) = caso.ejecutar(&carpeta, &archivo("a.py"));
    assert_eq!(codigo, 0);
    println!("100 000 líneas: {}", texto.split("pantalla").last().unwrap().trim());
}
