//! Pruebas y depuración desde la interfaz, con un Python y un depurador fingidos.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use codia_aplicacion::{
    Ambito, Avance, AvisarDepuracion, AvisoDepuracion, Cancelacion, Depuradores, Depurar, Ejecutor,
    FalloDisco, FalloPrograma, GuionPruebas, Hilo, Lanzador, Lanzamiento, Marco, MotivoParada,
    OpcionesDepuracion, Parada, PedidoPruebas, Probar, Proceso, Relato, Respuesta,
    SesionDepuracion, Variable,
};
use codia_dominio::{
    Fallo, MarcoPruebas, ParadaEnExcepciones, Prueba, Punto, Resultado, SucesoPruebas,
};
use gpui_kit::{
    Modifiers, MouseButton, TestAppContext,
    component::{
        WindowExt as _,
        input::{GutterColumn, InputHitArea},
    },
    point, px,
};

use super::super::{
    Lateral,
    codigo::pruebas::UvFalso,
    pruebas::{Caso, abrir_con, hasta},
};

/// Lo que pasó y lo que tiene que pasar.
#[derive(Default)]
struct Mundo {
    hecho: Mutex<Vec<String>>,
    hay_debugpy: Mutex<bool>,
    avisar: Mutex<Option<AvisarDepuracion>>,
    opciones: Mutex<Option<OpcionesDepuracion>>,
    descubiertas: Mutex<Vec<SucesoPruebas>>,
    sucesos: Arc<Mutex<Vec<SucesoPruebas>>>,
    pila: Mutex<Vec<Marco>>,
}

struct Falso(Arc<Mundo>);

impl Falso {
    fn anotar(&self, que: impl Into<String>) {
        self.0.hecho.lock().unwrap().push(que.into());
    }
}

impl Ejecutor for Falso {
    fn ejecutar(&self, _: &Lanzamiento, _: &Cancelacion) -> Result<String, FalloPrograma> {
        Ok("cp-64\nC:/python.exe".into())
    }
}

struct Contado(Arc<Mutex<Vec<SucesoPruebas>>>);

impl Relato for Contado {
    fn nuevos(&mut self) -> Vec<SucesoPruebas> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl GuionPruebas for Falso {
    fn preparar(
        &self,
        pedido: &PedidoPruebas,
    ) -> Result<(Vec<String>, Box<dyn Relato>), FalloDisco> {
        let sucesos = if pedido.descubrir {
            self.anotar("descubrir");
            Arc::new(Mutex::new(self.0.descubiertas.lock().unwrap().clone()))
        } else {
            self.anotar(format!("probar {:?} {}", pedido.pruebas, pedido.depurar));
            self.0.sucesos.clone()
        };
        Ok((vec!["guion.py".into()], Box::new(Contado(sucesos))))
    }
}

impl Depuradores for Falso {
    fn ayudante(&self) -> Result<PathBuf, FalloDisco> {
        Ok("ayuda.py".into())
    }

    fn instalado(&self, _: &str) -> Option<PathBuf> {
        self.0.hay_debugpy.lock().unwrap().then(|| "debugpy".into())
    }

    fn preparar_carpeta(&self, etiqueta: &str) -> Result<PathBuf, FalloDisco> {
        Ok(etiqueta.into())
    }

    fn confirmar(&self, _: &str) -> Result<(), FalloDisco> {
        self.anotar("instalado");
        *self.0.hay_debugpy.lock().unwrap() = true;
        Ok(())
    }

    fn puerto_libre(&self) -> io::Result<u16> {
        Ok(1)
    }

    fn conectar(
        &self,
        _: u16,
        opciones: OpcionesDepuracion,
        avisar: AvisarDepuracion,
    ) -> Arc<dyn SesionDepuracion> {
        *self.0.opciones.lock().unwrap() = Some(opciones);
        *self.0.avisar.lock().unwrap() = Some(avisar);
        Arc::new(Falso(self.0.clone()))
    }
}

fn ya<T: Send + 'static>(valor: T) -> Respuesta<T> {
    Box::pin(async move { Some(valor) })
}

fn variable(nombre: &str, valor: &str, referencia: i64) -> Variable {
    Variable { nombre: nombre.into(), valor: valor.into(), tipo: None, referencia }
}

impl SesionDepuracion for Falso {
    fn poner_puntos(&self, _: &Path, puntos: &[Punto]) {
        let lineas: Vec<_> = puntos.iter().map(|p| p.linea).collect();
        self.anotar(format!("puntos {lineas:?}"));
    }

    fn parar_en_excepciones(&self, cuando: ParadaEnExcepciones) {
        self.anotar(format!("{cuando:?}"));
    }

    fn hilos(&self, _: Proceso) -> Respuesta<Vec<Hilo>> {
        ya(vec![Hilo { id: 1, nombre: "MainThread".into() }])
    }

    fn pila(&self, _: Proceso, _: i64) -> Respuesta<Vec<Marco>> {
        ya(self.0.pila.lock().unwrap().clone())
    }

    fn ambitos(&self, _: Proceso, _: i64) -> Respuesta<Vec<Ambito>> {
        ya(vec![
            Ambito { locales: true, referencia: 10 },
            Ambito { locales: false, referencia: 11 },
        ])
    }

    fn variables(&self, _: Proceso, referencia: i64) -> Respuesta<Vec<Variable>> {
        self.anotar(format!("variables {referencia}"));
        ya(match referencia {
            10 => vec![variable("n", "1", 0), variable("lista", "[5]", 12)],
            12 => vec![variable("0", "5", 0)],
            _ => vec![],
        })
    }

    fn evaluar(&self, _: Proceso, _: i64, expresion: &str) -> Respuesta<Result<Variable, String>> {
        ya(Ok(variable(expresion, "42", 0)))
    }

    fn cambiar(
        &self,
        _: Proceso,
        contenedor: i64,
        nombre: &str,
        valor: &str,
    ) -> Respuesta<Result<Variable, String>> {
        self.anotar(format!("cambiar {contenedor} {nombre}={valor}"));
        ya(Ok(variable(nombre, valor, 0)))
    }

    fn avanzar(&self, _: Proceso, _: i64, como: Avance) {
        self.anotar(format!("{como:?}"));
    }

    fn pausar(&self) {
        self.anotar("pausar");
    }
}

async fn abrir(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> (Caso, Arc<Mundo>) {
    let mundo = Arc::new(Mundo::default());
    let copia = mundo.clone();
    let caso = abrir_con(archivos, cx, move |servicios| {
        let uv = Arc::new(UvFalso::default());
        let lanzador = Arc::new(Lanzador::nuevo(uv.clone(), servicios.entorno.clone()));
        let falso = Arc::new(Falso(copia));
        servicios.depurar =
            Arc::new(Depurar::nuevo(lanzador.clone(), uv.clone(), falso.clone(), falso.clone()));
        servicios.probar = Arc::new(Probar::nuevo(lanzador.clone(), falso.clone(), falso.clone()));
        servicios.depuradores = falso;
        servicios.lanzador = lanzador;
        servicios.uv = uv;
    })
    .await;
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    (caso, mundo)
}

impl Mundo {
    fn hizo(&self, que: &str) -> bool {
        self.hecho.lock().unwrap().iter().any(|h| h == que)
    }

    fn avisa(&self, aviso: AvisoDepuracion) {
        let avisar = self.avisar.lock().unwrap().clone();
        avisar.expect("ya se conectó")(aviso);
    }

    fn para(&self, ruta: PathBuf, linea: u32) {
        *self.pila.lock().unwrap() = vec![
            Marco { id: 7, nombre: "doble".into(), ruta: Some(ruta.clone()), linea },
            Marco { id: 8, nombre: "<module>".into(), ruta: Some(ruta), linea: 1 },
        ];
        self.avisa(AvisoDepuracion::Parado(Parada {
            proceso: 0,
            hilo: 1,
            motivo: MotivoParada::Punto,
            detalle: None,
        }));
    }
}

fn filas(caso: &Caso, cx: &TestAppContext) -> Vec<String> {
    caso.lee(cx, |v, cx| v.depuracion.read(cx).textos())
}

fn linea_actual(caso: &Caso, cx: &TestAppContext) -> Option<u32> {
    caso.lee(cx, |v, cx| v.depuracion.read(cx).linea_actual(&caso.ruta("a.py")))
}

const CODIGO: &str = "a = 1\nb = 2\nc = 3\n";
/// El «Python» de estas pruebas es PowerShell y ejecuta este archivo.
const ESPERA: (&str, &str) = ("python", "'listo'; Start-Sleep 60");

#[gpui_kit::test]
async fn depurar_instala_se_para_y_avanza(cx: &mut TestAppContext) {
    let (caso, mundo) = abrir(&[("a.py", CODIGO), ESPERA], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("down f9 f5", cx);
    // La primera vez pide permiso para descargar el depurador.
    hasta(cx, |cx| caso.con(cx, |_, w, cx| w.has_active_dialog(cx))).await;
    assert!(!mundo.hizo("instalado"));
    caso.asentar(cx);
    caso.teclas("enter", cx);
    hasta(cx, |_| mundo.avisar.lock().unwrap().is_some()).await;
    assert!(mundo.hizo("instalado"));
    let puntos = mundo.opciones.lock().unwrap().clone().unwrap().puntos;
    assert!(puntos.en(&caso.ruta("a.py"), 2).is_some());

    mundo.para(caso.ruta("a.py"), 2);
    hasta(cx, |cx| linea_actual(&caso, cx) == Some(2)).await;
    hasta(cx, |cx| filas(&caso, cx).contains(&"  lista [5]".into())).await;
    assert!(filas(&caso, cx).contains(&"  doble a.py:2".into()), "{:?}", filas(&caso, cx));
    assert!(caso.lee(cx, |v, _| v.a_la_vista(Lateral::Depuracion)));

    // Lo abierto sigue abierto en la parada siguiente.
    caso.con(cx, |v, _, cx| v.depuracion.update(cx, |d, cx| d.abrir_nodo("l/lista", None, cx)));
    hasta(cx, |cx| filas(&caso, cx).contains(&"    0 5".into())).await;
    caso.teclas("f10", cx);
    assert!(mundo.hizo("Siguiente"));
    assert_eq!(linea_actual(&caso, cx), None, "ya no está parado");
    caso.teclas("f10", cx);
    let pasos = mundo.hecho.lock().unwrap().iter().filter(|h| *h == "Siguiente").count();
    assert_eq!(pasos, 1, "sin estar parado no hay a dónde avanzar");
    mundo.para(caso.ruta("a.py"), 3);
    hasta(cx, |cx| filas(&caso, cx).contains(&"    0 5".into())).await;
    assert_eq!(linea_actual(&caso, cx), Some(3));
    caso.teclas("f11 shift-f11", cx);
    assert!(mundo.hizo("Entrar") && !mundo.hizo("Salir"));

    // Sin otra parada, el panel deja de enseñar valores viejos.
    hasta(cx, |cx| !filas(&caso, cx).contains(&"  n 1".into())).await;
    caso.teclas("ctrl-alt-f8", cx);
    assert!(mundo.hizo("pausar"));
    mundo.para(caso.ruta("a.py"), 1);
    hasta(cx, |cx| linea_actual(&caso, cx) == Some(1)).await;
    // Parado no atiende Ctrl+C: detener lo cierra directamente.
    caso.teclas("shift-f5", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.depuracion.read(cx).terminal().is_none())).await;
    assert!(caso.lee(cx, |v, cx| v.ejecucion_en_marcha(cx).is_none()));
}

#[gpui_kit::test]
async fn los_puntos_siguen_a_su_linea_y_se_recuerdan(cx: &mut TestAppContext) {
    let (caso, mundo) = abrir(&[("a.py", CODIGO), ESPERA], cx).await;
    *mundo.hay_debugpy.lock().unwrap() = true;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("down f9 f5", cx);
    hasta(cx, |_| mundo.avisar.lock().unwrap().is_some()).await;
    let lineas = |cx: &TestAppContext| {
        let ruta = caso.ruta("a.py");
        caso.lee(cx, |v, cx| {
            v.depuracion.read(cx).puntos_de(&ruta).map(|(p, _)| p.linea).collect::<Vec<_>>()
        })
    };
    // Con el programa en marcha el teclado está en su terminal.
    caso.con(cx, |v, w, cx| v.enfocar(w, cx));
    caso.teclas("ctrl-home enter", cx);
    assert_eq!(lineas(cx), [3]);
    assert!(!mundo.hizo("puntos [3]"), "hasta guardar, el programa tiene el código de antes");
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| mundo.hizo("puntos [3]")).await;

    // Con el ratón en el margen se quita y se pone.
    let pulsar = |fila: usize, boton, cx: &mut TestAppContext| {
        let editor = caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.clone());
        let fila = editor.read_with(cx, |e, _| e.row_bounds(fila)).unwrap();
        // Los iconos van a la izquierda de los números.
        let sitio = (1..200)
            .map(|x| point(fila.left() + px(x as f32), fila.center().y))
            .find(|sitio| {
                let hallado = editor.read_with(cx, |e, _| e.hit_test(*sitio));
                hallado.is_some_and(|h| {
                    matches!(h.area, InputHitArea::Gutter { column: Some(GutterColumn::Icons), .. })
                })
            })
            .expect("hay una columna para los iconos");
        let mut ventana = gpui_kit::VisualTestContext::from_window(caso.ventana, cx);
        ventana.simulate_mouse_down(sitio, boton, Modifiers::default());
        ventana.simulate_mouse_up(sitio, boton, Modifiers::default());
        ventana.run_until_parked();
    };
    pulsar(2, MouseButton::Left, cx);
    assert_eq!(lineas(cx), Vec::<u32>::new());
    pulsar(2, MouseButton::Left, cx);
    assert_eq!(lineas(cx), [3]);
    // El derecho pide la condición.
    pulsar(2, MouseButton::Right, cx);
    assert!(caso.con(cx, |_, w, cx| w.has_active_dialog(cx)));
    caso.asentar(cx);
    caso.escribir("n > 3", cx);
    caso.teclas("enter", cx);
    let ruta = caso.ruta("a.py");
    let condicion = caso.lee(cx, |v, cx| v.depuracion.read(cx).condicion(&ruta, 3));
    assert_eq!(condicion.as_deref(), Some("n > 3"));

    // Un punto donde no se puede parar se distingue.
    mundo.avisa(AvisoDepuracion::Puntos { ruta: ruta.clone(), confirmados: vec![(3, false)] });
    cx.run_until_parked();
    assert!(caso.lee(cx, |v, cx| v.depuracion.read(cx).puntos_de(&ruta).all(|(_, vale)| !vale)));

    let guardados = || caso.lee(cx, |v, _| v.servicios.depuracion.clone());
    let guardados = guardados();
    let raiz = caso.ruta("");
    hasta(cx, |_| {
        let datos = guardados.cargar_depuracion(&raiz.components().collect::<PathBuf>());
        datos.puntos.en(&ruta, 3).is_some_and(|p| p.condicion.is_some())
    })
    .await;
    // Al cambiar el nombre del archivo, los puntos van con él.
    caso.con(cx, |v, _, cx| {
        let nueva = v.raiz.join("b.py");
        v.depuracion.update(cx, |d, cx| d.trasladar(&ruta, &nueva, cx));
        assert_eq!(v.depuracion.read(cx).puntos_de(&nueva).count(), 1);
    });
}

#[gpui_kit::test]
async fn el_panel_vigila_y_cambia_valores_con_el_teclado(cx: &mut TestAppContext) {
    let (caso, mundo) = abrir(&[("a.py", CODIGO), ESPERA], cx).await;
    *mundo.hay_debugpy.lock().unwrap() = true;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("f9 f5", cx);
    hasta(cx, |_| mundo.avisar.lock().unwrap().is_some()).await;
    mundo.para(caso.ruta("a.py"), 1);
    hasta(cx, |cx| filas(&caso, cx).contains(&"  n 1".into())).await;

    caso.teclas("ctrl-alt-d home down f2", cx);
    caso.asentar(cx);
    caso.escribir("99", cx);
    caso.teclas("enter", cx);
    hasta(cx, |_| mundo.hizo("cambiar 10 n=99")).await;

    caso.con(cx, |v, w, cx| v.depuracion.update(cx, |d, cx| d.inspeccionar(None, w, cx)));
    caso.asentar(cx);
    caso.escribir("n + 1", cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| filas(&caso, cx).contains(&"  n + 1 42".into())).await;

    // Otra llamada de la pila enseña su línea; Supr quita un punto.
    caso.teclas("ctrl-alt-d end delete", cx);
    assert!(filas(&caso, cx).last().unwrap().contains("F9"), "ya no hay puntos");
    // Un proceso que se recarga termina sin que acabe la depuración.
    mundo.avisa(AvisoDepuracion::ProcesoTerminado(0));
    cx.run_until_parked();
    assert!(caso.lee(cx, |v, cx| v.depuracion.read(cx).terminal().is_some()));
    mundo.avisa(AvisoDepuracion::SinConexion);
    cx.run_until_parked();
    assert!(caso.lee(cx, |v, cx| v.depuracion.read(cx).terminal().is_none()));
}

fn prueba(caso: &Caso, nombre: &str, clases: &[&str], linea: u32) -> SucesoPruebas {
    SucesoPruebas::Descubierta(Prueba {
        id: nombre.into(),
        nombre: nombre.into(),
        clases: clases.iter().map(|c| (*c).to_owned()).collect(),
        archivo: caso.ruta("a.py"),
        linea: Some(linea),
    })
}

fn acaba(id: &str, fallo: Option<Fallo>) -> SucesoPruebas {
    let resultado = if fallo.is_some() { Resultado::Mal } else { Resultado::Bien };
    SucesoPruebas::Acaba { id: id.into(), resultado, segundos: 0.5, fallo }
}

fn estados(caso: &Caso, cx: &TestAppContext) -> Vec<String> {
    caso.lee(cx, |v, cx| v.pruebas.read(cx).textos())
}

fn en_calma(caso: &Caso, cx: &TestAppContext) -> bool {
    caso.lee(cx, |v, cx| v.pruebas.read(cx).en_calma())
}

#[gpui_kit::test]
async fn ejecuta_una_prueba_y_el_fallo_lleva_a_su_linea(cx: &mut TestAppContext) {
    let (caso, mundo) = abrir(&[("a.py", CODIGO), ("python", "'fin'")], cx).await;
    *mundo.descubiertas.lock().unwrap() = vec![
        SucesoPruebas::Marco {
            elegido: MarcoPruebas::Pytest,
            disponibles: vec![MarcoPruebas::Pytest, MarcoPruebas::Unittest],
        },
        prueba(&caso, "test_uno", &[], 1),
        prueba(&caso, "test_dos", &["Clase"], 2),
        SucesoPruebas::Fin,
    ];
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("ctrl-shift-u", cx);
    hasta(cx, |cx| estados(&caso, cx).len() == 4).await;
    assert_eq!(
        estados(&caso, cx),
        [
            "a.py sin_ejecutar",
            "  test_uno sin_ejecutar",
            "  Clase sin_ejecutar",
            "    test_dos sin_ejecutar"
        ]
    );

    // La del cursor, que está en la línea 2.
    let lugar = Some((caso.ruta("a.py"), 3));
    *mundo.sucesos.lock().unwrap() = vec![
        SucesoPruebas::Empieza("test_dos".into()),
        acaba("test_dos", Some(Fallo { mensaje: "\nassert 1 == 2".into(), lugar })),
        SucesoPruebas::Fin,
    ];
    caso.con(cx, |v, w, cx| v.enfocar(w, cx));
    caso.teclas("down ctrl-alt-u", cx);
    hasta(cx, |_| mundo.hizo("probar [\"test_dos\"] false")).await;
    hasta(cx, |cx| estados(&caso, cx).contains(&"      assert 1 == 2".into())).await;
    assert_eq!(estados(&caso, cx)[0], "a.py mal");

    // Con Intro en el fallo se va a la línea donde ocurrió.
    caso.teclas("ctrl-shift-u end enter", cx);
    let linea = || {
        caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).cursor_position().line)
    };
    assert_eq!(linea(), 2);

    hasta(cx, |cx| en_calma(&caso, cx)).await;
    // Repetir solo las que fallaron, y depurar una con Mayús+Espacio.
    *mundo.sucesos.lock().unwrap() = vec![acaba("test_dos", None), SucesoPruebas::Fin];
    caso.teclas("ctrl-alt-i", cx);
    hasta(cx, |cx| estados(&caso, cx)[0] == "a.py bien").await;
    *mundo.hay_debugpy.lock().unwrap() = true;
    caso.teclas("ctrl-shift-u home down shift-space", cx);
    hasta(cx, |_| mundo.hizo("probar [\"test_uno\"] true")).await;
    hasta(cx, |_| mundo.opciones.lock().unwrap().as_ref().is_some_and(|o| o.es_prueba)).await;
}

#[gpui_kit::test]
async fn las_pruebas_se_buscan_otra_vez_al_guardar(cx: &mut TestAppContext) {
    let (caso, mundo) = abrir(&[("a.py", CODIGO), ESPERA], cx).await;
    *mundo.descubiertas.lock().unwrap() = vec![SucesoPruebas::Fin];
    let veces = || mundo.hecho.lock().unwrap().iter().filter(|h| *h == "descubrir").count();
    caso.abrir_archivo("a.py", cx).await;
    caso.escribir("x", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| caso.en_disco("a.py").starts_with('x')).await;
    assert_eq!(veces(), 0, "sin mirarlas no se ejecuta nada");
    caso.teclas("ctrl-shift-u", cx);
    hasta(cx, |_| veces() == 1).await;
    // Nada de pytest: se ofrece.
    hasta(cx, |cx| en_calma(&caso, cx)).await;
    caso.con(cx, |v, w, cx| v.enfocar(w, cx));
    caso.escribir("y", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| veces() >= 2).await;

    // Con algo en marcha, cerrar la terminal deja las pruebas sin ejecutar.
    *mundo.descubiertas.lock().unwrap() = vec![prueba(&caso, "t", &[], 1), SucesoPruebas::Fin];
    caso.con(cx, |v, _, cx| v.pruebas.update(cx, |p, cx| p.descubrir(cx)).detach());
    hasta(cx, |cx| estados(&caso, cx).len() == 2).await;
    caso.teclas("ctrl-shift-y", cx);
    hasta(cx, |cx| estados(&caso, cx)[0] == "a.py en_marcha").await;
    caso.teclas("ctrl-alt-w", cx);
    hasta(cx, |cx| estados(&caso, cx)[0] == "a.py sin_ejecutar").await;
}
