//! Pruebas y depuración con Python, pytest, Django y debugpy de verdad. Necesita internet.
//! Se lanza con `cargo test -- --ignored`.

use std::{
    fs,
    io::{Read as _, Write as _},
    net::TcpStream,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use codia_aplicacion::{
    Avance, AvisoDepuracion, AvisoTerminal, Cancelacion, Depuradores as _, Depurar, FalloDepurar,
    Lanzador, Lanzamiento, MotivoParada, OpcionesDepuracion, OrdenUv, Parada, PedidoPruebas,
    Probar, Relato, Respuesta, SesionDepuracion, TamañoTerminal, Terminal, Terminales as _,
};
use codia_dominio::{
    Ejecucion, GrupoDependencias, MarcoPruebas, Objetivo, PaletaTerminal, ParadaEnExcepciones,
    Punto, Resultado, Rgb, SucesoPruebas,
};
use codia_infraestructura::{
    AlmacenConfiguracion, Debugpy, EjecutorOculto, EntornoEnDisco, GuionEnPython, Lugares,
    TerminalesDeWindows, Uv,
};

const LIMITE: Duration = Duration::from_secs(60);

/// Se comparten entre todas para instalar debugpy una sola vez.
static HERRAMIENTAS: LazyLock<PathBuf> =
    LazyLock::new(|| Path::new(env!("CARGO_TARGET_TMPDIR")).join("herramientas"));
static INSTALANDO: Mutex<()> = Mutex::new(());

struct Caso {
    raiz: tempfile::TempDir,
    uv: Arc<Uv>,
    depuradores: Arc<Debugpy>,
    depurar: Depurar,
    probar: Probar,
}

fn esperar<T>(respuesta: Respuesta<T>) -> T {
    use std::{
        sync::mpsc::Sender,
        task::{Context, Poll, Wake, Waker},
    };
    struct Despertar(Mutex<Sender<()>>);
    impl Wake for Despertar {
        fn wake(self: Arc<Self>) {
            _ = self.0.lock().unwrap().send(());
        }
    }
    let (enviar, despierta) = mpsc::channel();
    let despertador = Waker::from(Arc::new(Despertar(Mutex::new(enviar))));
    let mut contexto = Context::from_waker(&despertador);
    let mut respuesta = respuesta;
    loop {
        if let Poll::Ready(valor) = respuesta.as_mut().poll(&mut contexto) {
            return valor.expect("el depurador contesta");
        }
        despierta.recv_timeout(LIMITE).expect("el depurador contesta a tiempo");
    }
}

fn caso(archivos: &[(&str, &str)], paquetes: &[&str]) -> Caso {
    let raiz = tempfile::tempdir().unwrap();
    for (nombre, texto) in archivos {
        let ruta = raiz.path().join(nombre);
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(ruta, texto).unwrap();
    }
    fs::write(
        raiz.path().join("pyproject.toml"),
        "[project]\nname = \"m\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n[tool.uv]\n",
    )
    .unwrap();
    let datos = AlmacenConfiguracion::nuevo(HERRAMIENTAS.join("c.json"));
    let uv = Arc::new(Uv::nuevo(datos, Lugares::del_sistema()));
    let lanzador = Arc::new(Lanzador::nuevo(uv.clone(), Arc::new(EntornoEnDisco)));
    let ejecutor = Arc::new(EjecutorOculto);
    let depuradores = Arc::new(Debugpy::nuevo(&HERRAMIENTAS));
    let caso = Caso {
        depurar: Depurar::nuevo(
            lanzador.clone(),
            uv.clone(),
            ejecutor.clone(),
            depuradores.clone(),
        ),
        probar: Probar::nuevo(
            lanzador.clone(),
            ejecutor,
            Arc::new(GuionEnPython::nuevo(&HERRAMIENTAS)),
        ),
        raiz,
        uv,
        depuradores,
    };
    if !paquetes.is_empty() {
        let orden = OrdenUv::Agregar {
            carpeta: caso.raiz.path().into(),
            dependencias: paquetes.iter().map(|p| (*p).to_owned()).collect(),
            grupo: GrupoDependencias::Principal,
        };
        use codia_aplicacion::GestorUv as _;
        let nunca = Cancelacion::default();
        caso.uv.ejecutar(&lanzador.uv().unwrap(), &orden, &|_| (), &nunca).unwrap();
    }
    caso
}

/// Un programa que se depura, con lo que va avisando.
struct Depurado {
    sesion: Arc<dyn SesionDepuracion>,
    avisos: mpsc::Receiver<AvisoDepuracion>,
    terminal: Arc<dyn Terminal>,
    fin: mpsc::Receiver<AvisoTerminal>,
}

fn abrir(lanzamiento: &Lanzamiento) -> (Arc<dyn Terminal>, mpsc::Receiver<AvisoTerminal>) {
    let (enviar, fin) = mpsc::channel();
    let paleta =
        PaletaTerminal { texto: Rgb(9, 9, 9), fondo: Rgb(0, 0, 0), basicos: [Rgb(1, 1, 1); 16] };
    let tamaño = TamañoTerminal { columnas: 120, filas: 40 };
    let avisar = Arc::new(move |aviso| _ = enviar.send(aviso));
    let terminales = TerminalesDeWindows::nuevas(Lugares::default());
    (terminales.abrir(lanzamiento, tamaño, paleta, avisar).unwrap(), fin)
}

fn codigo(fin: &mpsc::Receiver<AvisoTerminal>) -> u32 {
    loop {
        if let AvisoTerminal::Terminado(codigo) = fin.recv_timeout(LIMITE).expect("termina") {
            return codigo;
        }
    }
}

impl Caso {
    fn ruta(&self, nombre: &str) -> PathBuf {
        // Los nombres cortos de Windows confundirían las comparaciones.
        let raiz = fs::canonicalize(self.raiz.path()).unwrap();
        let raiz = raiz.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        PathBuf::from(raiz).join(nombre)
    }

    fn lanzar(&self, ejecucion: &Ejecucion, puntos: &[(&str, u32)], es_prueba: bool) -> Depurado {
        let mut opciones = OpcionesDepuracion { es_prueba, ..Default::default() };
        for (ruta, linea) in puntos {
            opciones.puntos.alternar(&self.ruta(ruta), *linea);
        }
        let nunca = Cancelacion::default();
        let raiz = self.ruta("");
        let preparar = || self.depurar.preparar(&raiz, ejecucion, &nunca);
        let preparado = {
            let _turno = INSTALANDO.lock();
            match preparar() {
                Err(FalloDepurar::Falta(python)) => {
                    self.depurar.instalar(&python, &|_| (), &nunca).unwrap();
                    preparar()
                }
                otro => otro,
            }
        };
        let (lanzamiento, puerto) = preparado.unwrap();
        let (terminal, fin) = abrir(&lanzamiento);
        let (enviar, avisos) = mpsc::channel();
        let avisar = Arc::new(move |aviso| _ = enviar.send(aviso));
        let sesion = self.depuradores.conectar(puerto, opciones, avisar);
        Depurado { sesion, avisos, terminal, fin }
    }

    fn descubrir(&self, marco: Option<MarcoPruebas>) -> Vec<(String, Option<u32>)> {
        let hallado =
            self.probar.descubrir(&self.ruta(""), marco, &Cancelacion::default()).unwrap();
        assert_eq!(hallado.ilegibles, []);
        hallado.pruebas.into_iter().map(|p| (p.id, p.linea)).collect()
    }
}

impl Depurado {
    fn hasta<T>(&self, mut buscar: impl FnMut(AvisoDepuracion) -> Option<T>) -> T {
        let inicio = Instant::now();
        while inicio.elapsed() < LIMITE {
            let aviso = self.avisos.recv_timeout(LIMITE).expect("sigue avisando");
            if let Some(valor) = buscar(aviso) {
                return valor;
            }
        }
        panic!("no llegó a tiempo: {}", self.pantalla());
    }

    fn parada(&self) -> Parada {
        self.hasta(|aviso| match aviso {
            AvisoDepuracion::Parado(parada) => Some(parada),
            AvisoDepuracion::Terminado | AvisoDepuracion::SinConexion => {
                panic!("terminó sin pararse: {}", self.pantalla())
            }
            _ => None,
        })
    }

    /// Función y línea de cada llamada donde está parado.
    fn pila(&self, parada: &Parada) -> Vec<(String, u32)> {
        let marcos = esperar(self.sesion.pila(parada.proceso, parada.hilo));
        marcos.into_iter().map(|m| (m.nombre, m.linea)).collect()
    }

    fn locales(&self, parada: &Parada) -> Vec<(String, String)> {
        let marcos = esperar(self.sesion.pila(parada.proceso, parada.hilo));
        let ambitos = esperar(self.sesion.ambitos(parada.proceso, marcos[0].id));
        let locales = ambitos.iter().find(|a| a.locales).unwrap();
        let variables = esperar(self.sesion.variables(parada.proceso, locales.referencia));
        variables.into_iter().map(|v| (v.nombre, v.valor)).collect()
    }

    fn avanzar(&self, parada: &Parada, como: Avance) {
        self.sesion.avanzar(parada.proceso, parada.hilo, como);
    }

    fn pantalla(&self) -> String {
        let filas = self.terminal.contenido().filas;
        let fila = |f: &Vec<codia_aplicacion::Trozo>| {
            f.iter().map(|t| t.texto.as_str()).collect::<String>()
        };
        filas.iter().map(fila).collect::<Vec<_>>().join("\n")
    }
}

fn ejecucion(objetivo: Objetivo, argumentos: &[&str]) -> Ejecucion {
    Ejecucion {
        objetivo,
        argumentos: argumentos.iter().map(|a| (*a).to_owned()).collect(),
        variables: vec![],
        archivo_variables: None,
    }
}

const GUION: &str = "\
import sys


def doble(n):
    r = n * 2
    return r


datos = {'a': [1, 2], 'ñ': 'sí'}
total = 0
for i in range(5):
    total += doble(i)
print(total, sys.argv[1:])
1 / (total - 20)
";

#[test]
#[ignore = "usa internet"]
fn depura_un_guion() {
    let caso = caso(&[("mi guion.py", GUION)], &[]);
    let guion = ejecucion(Objetivo::Archivo("mi guion.py".into()), &["con espacios"]);
    let d = caso.lanzar(&guion, &[("mi guion.py", 12)], false);
    let ruta = caso.ruta("mi guion.py");
    let confirmados = d.hasta(|a| match a {
        AvisoDepuracion::Puntos { confirmados, .. } => Some(confirmados),
        _ => None,
    });
    assert_eq!(confirmados, [(12, true)]);

    let parada = d.parada();
    assert_eq!(parada.motivo, MotivoParada::Punto);
    assert_eq!(d.pila(&parada), [("<module>".into(), 12)]);
    let locales = d.locales(&parada);
    assert!(locales.contains(&("i".into(), "0".into())), "{locales:?}");

    // Un valor compuesto se puede abrir y cambiar.
    let marco = esperar(d.sesion.pila(parada.proceso, parada.hilo))[0].id;
    let evaluar = |e: &str| esperar(d.sesion.evaluar(parada.proceso, marco, e));
    let lista = evaluar("datos['a']").unwrap();
    let partes = esperar(d.sesion.variables(parada.proceso, lista.referencia));
    let uno = partes.iter().find(|v| v.valor == "1").unwrap();
    assert_eq!(uno.tipo.as_deref(), Some("int"));
    assert_eq!(evaluar("no_existe").unwrap_err(), "NameError: name 'no_existe' is not defined");
    let ambitos = esperar(d.sesion.ambitos(parada.proceso, marco));
    let cambiada =
        esperar(d.sesion.cambiar(parada.proceso, ambitos[0].referencia, "total", "0 + 0"));
    assert_eq!(cambiada.unwrap().valor, "0");

    // Entrar, pasar de línea y salir.
    d.avanzar(&parada, Avance::Entrar);
    let parada = d.parada();
    assert_eq!(parada.motivo, MotivoParada::Paso);
    assert_eq!(d.pila(&parada), [("doble".into(), 5), ("<module>".into(), 12)]);
    d.avanzar(&parada, Avance::Siguiente);
    let parada = d.parada();
    assert_eq!(d.pila(&parada)[0], ("doble".into(), 6));
    d.avanzar(&parada, Avance::Salir);
    let parada = d.parada();
    assert_eq!(d.pila(&parada)[0].0, "<module>");

    // Los cambios valen sin volver a empezar: ahora solo se para en una condición.
    let condicion = Some("i == 3".into());
    d.sesion.poner_puntos(&ruta, &[Punto { linea: 12, activo: true, condicion }]);
    d.avanzar(&parada, Avance::Continuar);
    let parada = d.parada();
    assert!(d.locales(&parada).contains(&("i".into(), "3".into())));
    d.avanzar(&parada, Avance::Continuar);
    let parada = d.parada();
    assert_eq!(parada.motivo, MotivoParada::Excepcion);
    assert_eq!(parada.detalle.as_deref(), Some("ZeroDivisionError: division by zero"));
    assert_eq!(d.pila(&parada), [("<module>".into(), 14)]);
    d.avanzar(&parada, Avance::Continuar);
    d.hasta(|a| (a == AvisoDepuracion::Terminado).then_some(()));
    assert_eq!(codigo(&d.fin), 1);
    assert!(d.pantalla().contains("20 ['con espacios']"), "{}", d.pantalla());
}

#[test]
#[ignore = "usa internet"]
fn se_puede_pausar_y_cerrar_un_guion_que_no_acaba() {
    let bucle = "import time\nn = 0\nwhile True:\n    n += 1\n    time.sleep(0.01)\n";
    let caso = caso(&[("bucle.py", bucle)], &[]);
    let d = caso.lanzar(&ejecucion(Objetivo::Archivo("bucle.py".into()), &[]), &[], false);
    d.hasta(|a| (a == AvisoDepuracion::EnMarcha).then_some(()));
    thread::sleep(Duration::from_millis(500));
    d.sesion.pausar();
    let parada = d.parada();
    assert_eq!(parada.motivo, MotivoParada::Pausa);
    assert_eq!(d.pila(&parada)[0].0, "<module>");
    d.terminal.cerrar();
    d.hasta(|a| (a == AvisoDepuracion::Terminado).then_some(()));
    codigo(&d.fin);
}

#[test]
#[ignore = "usa internet"]
fn se_detiene_en_los_procesos_hijos() {
    let guion = "\
from concurrent.futures import ProcessPoolExecutor


def doble(n):
    return n * 2


if __name__ == '__main__':
    with ProcessPoolExecutor(1) as grupo:
        print('total', sum(grupo.map(doble, [21])))
";
    let caso = caso(&[("reparto.py", guion)], &[]);
    let programa = ejecucion(Objetivo::Archivo("reparto.py".into()), &[]);
    let d = caso.lanzar(&programa, &[("reparto.py", 5)], false);
    let en_el_hijo = d.parada();
    assert_eq!(d.pila(&en_el_hijo)[0], ("doble".into(), 5));
    assert!(d.locales(&en_el_hijo).contains(&("n".into(), "21".into())));
    d.avanzar(&en_el_hijo, Avance::Continuar);
    assert_eq!(codigo(&d.fin), 0);
    assert!(d.pantalla().contains("total 42"), "{}", d.pantalla());
}

#[test]
#[ignore = "usa internet"]
fn un_guion_con_sus_propias_dependencias() {
    let texto = "# /// script\n# dependencies = [\"idna\"]\n# ///\nimport idna\nv = idna.__version__\nprint('listo', bool(v))\n";
    let caso = caso(&[("suelto.py", texto)], &[]);
    let d = caso.lanzar(
        &ejecucion(Objetivo::Archivo("suelto.py".into()), &[]),
        &[("suelto.py", 6)],
        false,
    );
    let parada = d.parada();
    assert_eq!(d.pila(&parada), [("<module>".into(), 6)]);
    d.avanzar(&parada, Avance::Continuar);
    assert_eq!(codigo(&d.fin), 0, "{}", d.pantalla());
}

const CALCULO: &str = "def doble(n):\n    return n * 2\n";
const PRUEBAS: &str = "\
import unittest

from calculo import doble


def test_bien():
    assert doble(1) == 2


def test_mal():
    valor = doble(2)
    assert valor == 5


class Vieja(unittest.TestCase):
    def test_vieja(self):
        self.assertEqual(doble(3), 6)
";

/// Ejecuta en una terminal y devuelve el resultado de cada una y dónde falló.
fn ejecutar(caso: &Caso, pedido: &PedidoPruebas) -> Vec<(String, Resultado, Option<u32>)> {
    let (ejecucion, mut relato) = caso.probar.preparar(pedido).unwrap();
    let lanzador = Lanzador::nuevo(caso.uv.clone(), Arc::new(EntornoEnDisco));
    let (_terminal, fin) = abrir(&lanzador.preparar(&caso.ruta(""), &ejecucion).unwrap());
    codigo(&fin);
    resultados(&mut *relato)
}

fn resultados(relato: &mut dyn Relato) -> Vec<(String, Resultado, Option<u32>)> {
    let resultado = |suceso| match suceso {
        SucesoPruebas::Acaba { id, resultado, fallo, .. } => {
            Some((id, resultado, fallo.and_then(|f| f.lugar).map(|(_, linea)| linea)))
        }
        _ => None,
    };
    relato.nuevos().into_iter().filter_map(resultado).collect()
}

#[test]
#[ignore = "usa internet"]
fn pytest_descubre_ejecuta_y_depura_una_sola() {
    let caso = caso(&[("calculo.py", CALCULO), ("test_calculo.py", PRUEBAS)], &["pytest"]);
    let mal = "test_calculo.py::test_mal".to_owned();
    assert_eq!(
        caso.descubrir(None),
        [
            ("test_calculo.py::test_bien".into(), Some(6)),
            (mal.clone(), Some(10)),
            ("test_calculo.py::Vieja::test_vieja".into(), Some(16)),
        ]
    );
    let una = PedidoPruebas { pruebas: vec![mal.clone()], ..Default::default() };
    assert_eq!(ejecutar(&caso, &una), [(mal.clone(), Resultado::Mal, Some(12))]);
    assert_eq!(ejecutar(&caso, &PedidoPruebas::default()).len(), 3);

    let (ejecucion, mut relato) =
        caso.probar.preparar(&PedidoPruebas { depurar: true, ..una }).unwrap();
    let d = caso.lanzar(&ejecucion, &[("calculo.py", 2)], true);
    let parada = d.parada();
    assert_eq!(d.pila(&parada), [("doble".into(), 2), ("test_mal".into(), 11)]);
    d.avanzar(&parada, Avance::Continuar);
    // Se para donde falla, antes de que pytest lo capture.
    let parada = d.parada();
    assert_eq!(parada.motivo, MotivoParada::Excepcion);
    assert_eq!(d.pila(&parada)[0], ("test_mal".into(), 12));
    d.avanzar(&parada, Avance::Continuar);
    codigo(&d.fin);
    assert_eq!(resultados(&mut *relato), [(mal, Resultado::Mal, Some(12))]);
}

#[test]
#[ignore = "usa internet"]
fn unittest_descubre_ejecuta_y_depura_una_sola() {
    let pruebas = "import unittest\nfrom calculo import doble\n\n\nclass Uno(unittest.TestCase):\n    def test_a(self):\n        self.assertEqual(doble(2), 5)\n\n    def test_b(self):\n        pass\n";
    // La carpeta sin `__init__.py` es lo más habitual.
    let caso = caso(&[("calculo.py", CALCULO), ("tests/test_uno.py", pruebas)], &[]);
    let (a, b) = ("test_uno.Uno.test_a".to_owned(), "test_uno.Uno.test_b".to_owned());
    assert_eq!(caso.descubrir(None), [(a.clone(), Some(6)), (b.clone(), Some(9))]);
    let una = PedidoPruebas { pruebas: vec![a.clone()], ..Default::default() };
    assert_eq!(ejecutar(&caso, &una), [(a.clone(), Resultado::Mal, Some(7))]);
    assert_eq!(ejecutar(&caso, &PedidoPruebas::default()).len(), 2);
    let pedido = PedidoPruebas { depurar: true, ..una };
    let (ejecucion, _relato) = caso.probar.preparar(&pedido).unwrap();
    let d = caso.lanzar(&ejecucion, &[("calculo.py", 2)], true);
    assert_eq!(d.pila(&d.parada()), [("doble".into(), 2), ("test_a".into(), 7)]);
    d.terminal.cerrar();
    codigo(&d.fin);
}

fn pedir(puerto: u16) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let inicio = Instant::now();
        while inicio.elapsed() < LIMITE {
            if let Ok(mut canal) = TcpStream::connect(("127.0.0.1", puerto)) {
                canal.write_all(b"GET /?n=21 HTTP/1.0\r\nHost: localhost\r\n\r\n").unwrap();
                let mut texto = String::new();
                _ = canal.read_to_string(&mut texto);
                return texto;
            }
            thread::sleep(Duration::from_millis(100));
        }
        panic!("el servidor no arrancó")
    })
}

const AJUSTES: &str = "\
SECRET_KEY = 'x'
DEBUG = True
ALLOWED_HOSTS = ['*']
ROOT_URLCONF = 'web.urls'
INSTALLED_APPS = ['django.contrib.contenttypes', 'django.contrib.auth']
DATABASES = {'default': {'ENGINE': 'django.db.backends.sqlite3', 'NAME': 'db.sqlite3'}}
";
const URLS: &str = "\
from django.http import HttpResponse
from django.urls import path


def inicio(peticion):
    n = int(peticion.GET.get('n', 1))
    doble = n * 2
    return HttpResponse(f'doble: {doble}')


urlpatterns = [path('', inicio)]
";
const MANAGE: &str = "\
import os
import sys

if __name__ == '__main__':
    os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'web.settings')
    from django.core.management import execute_from_command_line

    execute_from_command_line(sys.argv)
";
const PRUEBAS_WEB: &str = "\
from django.contrib.auth.models import User
from django.test import TestCase


class Usuarios(TestCase):
    def test_crea(self):
        User.objects.create(username='ana')
        self.assertEqual(User.objects.count(), 2)
";

/// Django abre otro proceso para recargarse y atiende cada petición en un hilo.
#[test]
#[ignore = "usa internet"]
fn django_se_depura_y_se_prueba() {
    let archivos = [
        ("manage.py", MANAGE),
        ("web/__init__.py", ""),
        ("web/settings.py", AJUSTES),
        ("web/urls.py", URLS),
        ("web/tests.py", PRUEBAS_WEB),
    ];
    let caso = caso(&archivos, &["django"]);
    let prueba = "web.tests.Usuarios.test_crea".to_owned();
    assert_eq!(caso.descubrir(None), [(prueba.clone(), Some(6))]);
    assert_eq!(
        ejecutar(&caso, &PedidoPruebas::default()),
        [(prueba, Resultado::Mal, Some(8))],
        "con su base de datos de pruebas"
    );

    let puerto = caso.depuradores.puerto_libre().unwrap();
    let servidor =
        ejecucion(Objetivo::Archivo("manage.py".into()), &["runserver", &puerto.to_string()]);
    let d = caso.lanzar(&servidor, &[("web/urls.py", 7)], false);
    let (primera, segunda) = (pedir(puerto), pedir(puerto));
    let parada = d.parada();
    assert_eq!(d.pila(&parada), [("inicio".into(), 7)]);
    assert!(d.locales(&parada).contains(&("n".into(), "21".into())));
    let hilos = esperar(d.sesion.hilos(parada.proceso));
    assert!(hilos.len() >= 3, "{hilos:?}");
    // La segunda petición se para también, en otro hilo.
    d.avanzar(&parada, Avance::Continuar);
    let otra = d.parada();
    assert_ne!(otra.hilo, parada.hilo);
    d.sesion.poner_puntos(&caso.ruta("web/urls.py"), &[]);
    d.avanzar(&otra, Avance::Continuar);
    for respuesta in [primera, segunda] {
        assert!(respuesta.join().unwrap().contains("doble: 42"));
    }
    // Al guardar se recarga y los puntos siguen valiendo en el proceso nuevo.
    d.sesion.parar_en_excepciones(ParadaEnExcepciones::NoControladas);
    let punto = Punto { linea: 8, activo: true, condicion: None };
    d.sesion.poner_puntos(&caso.ruta("web/urls.py"), &[punto]);
    fs::write(caso.ruta("web/urls.py"), format!("{URLS}\n")).unwrap();
    d.hasta(|a| matches!(a, AvisoDepuracion::ProcesoTerminado(_)).then_some(()));
    d.hasta(|a| (a == AvisoDepuracion::EnMarcha).then_some(()));
    let tercera = pedir(puerto);
    let parada = d.parada();
    assert_eq!(d.pila(&parada), [("inicio".into(), 8)]);
    d.avanzar(&parada, Avance::Continuar);
    assert!(tercera.join().unwrap().contains("doble: 42"));
    d.terminal.cerrar();
    d.hasta(|a| (a == AvisoDepuracion::Terminado).then_some(()));
    codigo(&d.fin);
}

#[test]
#[ignore = "usa internet"]
fn un_programa_instalado_se_depura() {
    let app = "from flask import Flask\n\napp = Flask(__name__)\n\n\n@app.get('/')\ndef inicio():\n    return 'doble: 42'\n";
    let caso = caso(&[("tienda.py", app)], &["flask"]);
    let puerto = caso.depuradores.puerto_libre().unwrap().to_string();
    let argumentos = ["--app", "tienda", "run", "--debug", "--port", &puerto];
    let servidor = ejecucion(Objetivo::Programa("flask".into()), &argumentos);
    let d = caso.lanzar(&servidor, &[("tienda.py", 8)], false);
    let respuesta = pedir(puerto.parse().unwrap());
    let parada = d.parada();
    assert_eq!(d.pila(&parada), [("inicio".into(), 8)]);
    d.avanzar(&parada, Avance::Continuar);
    assert!(respuesta.join().unwrap().contains("doble: 42"));
    d.terminal.cerrar();
    codigo(&d.fin);

    let ajeno = ejecucion(Objetivo::Programa("where".into()), &["x"]);
    let d = caso.lanzar(&ajeno, &[], false);
    d.hasta(|a| (a == AvisoDepuracion::Terminado).then_some(()));
    assert_eq!(codigo(&d.fin), 1);
    assert!(d.pantalla().contains("«where» no es un programa de Python"), "{}", d.pantalla());
}
