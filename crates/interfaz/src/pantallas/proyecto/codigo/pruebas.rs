//! Ayudas de Python con un analizador simulado que comprueba lo que se le comunica.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use codia_aplicacion::{
    AnalizadorPython, Arreglo, AvisoPython, CambiosArchivo, Cancelacion, ClaseSimbolo, Correccion,
    Descripcion, EstadoUv, FalloFormato, FalloUv, Firma, Formateador, GestorUv, Gravedad,
    Lanzamiento, Lugar, ModoEjecucion, OrdenUv, Problema, Propuesta, Respuesta, SesionPython,
    VersionNueva,
};
use codia_dominio::{CambioTexto, Ejecucion, Posicion, Tramo, VersionPython, aplicar_cambios};
use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};

use super::super::{
    inferior::Seccion,
    pruebas::{Caso, abrir_con, hasta},
    python::Estado,
};
use crate::ajustes::Ajustes;

#[derive(Default)]
struct Datos {
    /// Texto de cada archivo según los cambios recibidos.
    textos: HashMap<PathBuf, String>,
    propuestas: Vec<Propuesta>,
    firma: Option<Firma>,
    lugares: Vec<Lugar>,
    cambios: Vec<CambiosArchivo>,
    correcciones: Vec<Correccion>,
    sesiones: usize,
    discos: Vec<PathBuf>,
}

type Avisar = Arc<dyn Fn(AvisoPython) + Send + Sync>;

#[derive(Clone, Default)]
struct Falso {
    datos: Arc<Mutex<Datos>>,
    avisar: Arc<Mutex<Option<Avisar>>>,
}

impl Falso {
    fn poner(&self, cambio: impl FnOnce(&mut Datos)) {
        cambio(&mut self.datos.lock().unwrap());
    }

    fn texto(&self, ruta: &Path) -> Option<String> {
        self.datos.lock().unwrap().textos.get(ruta).cloned()
    }

    fn avisar(&self, aviso: AvisoPython) {
        let avisar = self.avisar.lock().unwrap().clone().unwrap();
        avisar(aviso);
    }

    fn contestar<T: Send + 'static>(&self, valor: impl FnOnce(&Datos) -> T) -> Respuesta<T> {
        let valor = valor(&self.datos.lock().unwrap());
        Box::pin(async move { Some(valor) })
    }
}

impl AnalizadorPython for Falso {
    fn iniciar(
        &self,
        _: &Path,
        avisar: Box<dyn Fn(AvisoPython) + Send + Sync>,
    ) -> Arc<dyn SesionPython> {
        self.poner(|d| d.sesiones += 1);
        *self.avisar.lock().unwrap() = Some(avisar.into());
        Arc::new(self.clone())
    }
}

impl SesionPython for Falso {
    fn abrir(&self, ruta: &Path, texto: String) {
        self.poner(|d| _ = d.textos.insert(ruta.into(), texto));
    }

    fn cambiar(&self, ruta: &Path, cambios: Vec<CambioTexto>) {
        self.poner(|d| {
            let Some(texto) = d.textos.get_mut(ruta) else { return };
            for cambio in cambios {
                *texto = aplicar_cambios(texto, &[cambio]).unwrap();
            }
        });
    }

    fn cerrar(&self, ruta: &Path) {
        self.poner(|d| _ = d.textos.remove(ruta));
    }

    fn disco_cambiado(&self, rutas: &[PathBuf]) {
        self.poner(|d| d.discos.extend_from_slice(rutas));
    }

    fn completar(&self, _: &Path, _: Posicion) -> Respuesta<Vec<Propuesta>> {
        self.contestar(|d| d.propuestas.clone())
    }

    fn describir(&self, _: &Path, _: Posicion) -> Respuesta<Descripcion> {
        self.contestar(|_| Descripcion { texto: "**doc**".into(), tramo: None })
    }

    fn firma(&self, _: &Path, _: Posicion) -> Respuesta<Firma> {
        let firma = self.datos.lock().unwrap().firma.clone();
        Box::pin(async move { firma })
    }

    fn definiciones(&self, _: &Path, _: Posicion) -> Respuesta<Vec<Lugar>> {
        self.contestar(|d| d.lugares.iter().take(1).cloned().collect())
    }

    fn referencias(&self, _: &Path, _: Posicion) -> Respuesta<Vec<Lugar>> {
        self.contestar(|d| d.lugares.clone())
    }

    fn renombrar(&self, _: &Path, _: Posicion, nuevo: &str) -> Respuesta<Vec<CambiosArchivo>> {
        let nuevo = nuevo.to_owned();
        self.contestar(|d| {
            let mut cambios = d.cambios.clone();
            cambios.iter_mut().flat_map(|c| &mut c.cambios).for_each(|c| c.nuevo = nuevo.clone());
            cambios
        })
    }

    fn correcciones(&self, _: &Path, _: Tramo) -> Respuesta<Vec<Correccion>> {
        self.contestar(|d| d.correcciones.clone())
    }
}

/// Anota lo que se instala.
type Efecto = dyn Fn(&OrdenUv) -> Result<(), FalloUv> + Send + Sync;

/// Anota lo que se le pide. Los programas que «ejecuta» son órdenes de PowerShell.
#[derive(Default)]
pub struct UvFalso {
    pub hecho: Mutex<Vec<String>>,
    pub pythons: Vec<VersionPython>,
    pub nuevas: Vec<VersionNueva>,
    /// Lo que cambia en el disco con cada orden.
    pub efecto: Option<Box<Efecto>>,
}

impl GestorUv for UvFalso {
    fn detectar(&self) -> EstadoUv {
        EstadoUv::Disponible { ruta: "uv.exe".into(), version: "1".into() }
    }

    fn elegir(&self, _: PathBuf) -> EstadoUv {
        self.detectar()
    }

    fn versiones_python(&self, _: &Path) -> Result<Vec<VersionPython>, FalloUv> {
        Ok(self.pythons.clone())
    }

    fn versiones_nuevas(
        &self,
        _: &Path,
        _: &Path,
        _: &Cancelacion,
    ) -> Result<Vec<VersionNueva>, FalloUv> {
        Ok(self.nuevas.clone())
    }

    fn entorno_de_guion(
        &self,
        _: &Path,
        _: &Path,
        _: &Path,
        _: &Cancelacion,
    ) -> Result<Option<PathBuf>, FalloUv> {
        Ok(None)
    }

    fn preparar_ejecucion(
        &self,
        _: &Path,
        proyecto: &Path,
        modo: &ModoEjecucion,
        ejecucion: &Ejecucion,
    ) -> Lanzamiento {
        self.hecho.lock().unwrap().push(format!("{modo:?} {}", ejecucion.argumentos.join(" ")));
        let sistema = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let orden = fs::read_to_string(proyecto.join(ejecucion.objetivo.texto())).unwrap();
        Lanzamiento {
            programa: sistema.join(r"WindowsPowerShell\v1.0\powershell.exe"),
            argumentos: ["-NoLogo", "-NoProfile", "-Command", &orden].map(Into::into).into(),
            carpeta: proyecto.into(),
            variables: ejecucion.variables.clone(),
            rutas: vec![],
            con_descendientes: true,
        }
    }

    fn ejecutar(
        &self,
        _: &Path,
        orden: &OrdenUv,
        _: &dyn Fn(&str),
        _: &Cancelacion,
    ) -> Result<(), FalloUv> {
        self.hecho.lock().unwrap().push(match orden {
            OrdenUv::InstalarHerramienta { nombre } => nombre.clone(),
            otra => format!("{otra:?}"),
        });
        self.efecto.as_ref().map_or(Ok(()), |efecto| efecto(orden))
    }
}

/// Quita los espacios de alrededor de cada línea. Falla si encuentra `error`.
struct FormatoFalso;

impl Formateador for FormatoFalso {
    fn arreglar(
        &self,
        _: &Path,
        _: &Path,
        texto: String,
        _: &[Arreglo],
    ) -> Result<String, FalloFormato> {
        if texto.contains("error") {
            return Err(FalloFormato::Sintaxis(String::new()));
        }
        Ok(texto.lines().map(|l| format!("{}\n", l.trim())).collect())
    }
}

fn tramo(linea: u32, inicio: u32, fin: u32) -> Tramo {
    let p = |columna| Posicion { linea, columna };
    Tramo { inicio: p(inicio), fin: p(fin) }
}

fn cambio(tramo: Tramo, nuevo: &str) -> CambioTexto {
    CambioTexto { tramo, nuevo: nuevo.into() }
}

fn propuesta(texto: &str) -> Propuesta {
    Propuesta {
        texto: texto.into(),
        clase: ClaseSimbolo::Clase,
        importa_de: None,
        documentacion: None,
        cambio: None,
        adicionales: vec![],
        obsoleta: false,
    }
}

fn problema(tramo: Tramo, gravedad: Gravedad, mensaje: &str) -> Problema {
    Problema {
        tramo,
        gravedad,
        mensaje: mensaje.into(),
        codigo: None,
        sin_uso: false,
        obsoleto: false,
    }
}

/// Proyecto de confianza con el análisis funcionando.
async fn preparar(archivos: &[(&str, &str)], cx: &mut TestAppContext) -> (Caso, Falso) {
    let falso = Falso::default();
    let copia = falso.clone();
    let caso = abrir_con(archivos, cx, move |servicios| {
        servicios.python = Arc::new(copia.clone());
        servicios.formateador = Arc::new(FormatoFalso);
    })
    .await;
    assert_eq!(falso.datos.lock().unwrap().sesiones, 0, "sin confianza no se ejecuta nada");
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    falso.avisar(AvisoPython::Listo);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.python.read(cx).estado()) == Estado::Activo).await;
    (caso, falso)
}

fn menu_abierto(caso: &Caso, cx: &TestAppContext) -> bool {
    caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).editor.read(cx).completion_menu_state().open)
}

#[gpui_kit::test]
async fn el_analizador_conoce_siempre_el_texto(cx: &mut TestAppContext) {
    let (caso, falso) = preparar(&[("a.py", "ñ = '😀'\nx = 1\n"), ("b.txt", "")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let ruta = caso.ruta("a.py");
    let igual = |cx: &mut TestAppContext| {
        assert_eq!(falso.texto(&ruta).unwrap(), caso.texto(cx));
    };
    igual(cx);
    caso.escribir("é😀", cx);
    igual(cx);
    for teclas in [
        "end",
        "enter",
        "ctrl-alt-down",
        "a",
        "backspace",
        "tab",
        "shift-tab",
        "ctrl-shift-c",
        "escape",
        "ctrl-z",
        "ctrl-z",
        "ctrl-y",
        "ctrl-a",
        "ctrl-shift-c",
        "ctrl-z",
        "ctrl-a",
        "delete",
        "ctrl-z",
    ] {
        caso.teclas(teclas, cx);
        igual(cx);
    }
    // Otro programa lo cambia.
    caso.teclas("ctrl-s", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| !v.activo().unwrap().read(cx).sucio)).await;
    fs::write(&ruta, "nuevo = '😀'\r\n").unwrap();
    hasta(cx, |cx| caso.texto(cx) == "nuevo = '😀'\n").await;
    igual(cx);
    hasta(cx, |_| falso.datos.lock().unwrap().discos.contains(&ruta)).await;

    // Al reiniciarse se le vuelve a contar todo.
    falso.poner(|d| d.textos.clear());
    falso.avisar(AvisoPython::Reiniciando);
    caso.escribir("mientras ", cx);
    falso.avisar(AvisoPython::Listo);
    hasta(cx, |_| falso.texto(&ruta).is_some()).await;
    igual(cx);

    // Lo que no es Python no se le enseña, salvo que pase a serlo.
    caso.abrir_archivo("b.txt", cx).await;
    assert_eq!(falso.texto(&caso.ruta("b.txt")), None);
    caso.con(cx, |v, _, cx| {
        let ruta = v.raiz.join("b.py");
        v.activo().unwrap().clone().update(cx, |a, cx| a.cambiar_ruta(ruta, cx));
    });
    assert!(falso.texto(&caso.ruta("b.py")).is_some());
    caso.teclas("ctrl-w", cx);
    hasta(cx, |_| falso.texto(&caso.ruta("b.py")).is_none()).await;
}

#[gpui_kit::test]
async fn completa_e_importa_en_un_solo_paso(cx: &mut TestAppContext) {
    let (caso, falso) = preparar(&[("a.py", "x = 1\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let importacion = cambio(tramo(0, 0, 0), "from pathlib import Path\n\n");
    let path = Propuesta {
        importa_de: Some("pathlib".into()),
        adicionales: vec![importacion],
        ..propuesta("Path")
    };
    falso.poner(|d| d.propuestas = vec![propuesta("mi_path"), path]);
    caso.teclas("ctrl-end", cx);
    caso.escribir("Pa", cx);
    hasta(cx, |cx| menu_abierto(&caso, cx)).await;
    caso.teclas("tab", cx);
    assert_eq!(caso.texto(cx), "from pathlib import Path\n\nx = 1\nPath");
    caso.teclas("ctrl-z", cx);
    assert!(!caso.texto(cx).contains("pathlib"), "se deshace todo a la vez");

    // Sin propuestas, Tab sigue sangrando.
    falso.poner(|d| d.propuestas = vec![]);
    caso.teclas("ctrl-end tab", cx);
    assert!(caso.texto(cx).ends_with("    "), "{:?}", caso.texto(cx));

    // La palabra ya completa no estorba a Intro.
    falso.poner(|d| d.propuestas = vec![propuesta("pass"), propuesta("passwd")]);
    caso.escribir("pass", cx);
    caso.asentar(cx);
    assert!(!menu_abierto(&caso, cx));
    caso.teclas("ctrl-space", cx);
    hasta(cx, |cx| menu_abierto(&caso, cx)).await;
    caso.teclas("escape", cx);
    assert!(!menu_abierto(&caso, cx));
    // Un número no se completa.
    caso.escribir(" 1", cx);
    caso.asentar(cx);
    assert!(!menu_abierto(&caso, cx));
    // `import ` ya sugiere módulos.
    caso.teclas("enter", cx);
    caso.escribir("import", cx);
    caso.asentar(cx);
    caso.teclas("escape", cx);
    caso.escribir(" ", cx);
    hasta(cx, |cx| menu_abierto(&caso, cx)).await;
}

#[gpui_kit::test]
async fn muestra_y_sigue_los_problemas(cx: &mut TestAppContext) {
    let archivos = [("a.py", "uno\ndos\n"), ("b.py", "tres\n"), ("c/d.py", "")];
    let (caso, falso) = preparar(&archivos, cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.abrir_archivo("b.py", cx).await;
    let problemas = |nombre: &str, problemas| {
        falso.avisar(AvisoPython::Problemas { ruta: caso.ruta(nombre), problemas });
    };
    problemas(
        "a.py",
        vec![
            problema(tramo(1, 0, 3), Gravedad::Aviso, "dos mal"),
            problema(tramo(0, 0, 3), Gravedad::Error, "uno mal\ndetalle"),
            problema(tramo(0, 0, 1), Gravedad::Pista, "sobra"),
        ],
    );
    problemas("b.py", vec![problema(tramo(0, 0, 4), Gravedad::Error, "tres mal")]);
    let cuentas = |cx: &TestAppContext| caso.lee(cx, |v, cx| v.python.read(cx).cuentas());
    hasta(cx, |cx| cuentas(cx) == (2, 1)).await;

    let sitio = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| v.sitio_actual(cx).map(|(r, i)| (super::nombre(&r), i))).unwrap()
    };
    caso.teclas("ctrl-end f8", cx);
    hasta(cx, |cx| sitio(cx).0 == "a.py").await;
    assert_eq!(caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).seleccionado(cx)).unwrap(), "uno");
    caso.teclas("shift-f8", cx);
    hasta(cx, |cx| sitio(cx).0 == "b.py").await;
    caso.teclas("f8 left", cx);
    hasta(cx, |cx| sitio(cx) == ("a.py".into(), 0)).await;

    // El problema se mueve con su texto hasta que haya un análisis nuevo.
    caso.escribir("# nota\n", cx);
    let grupos = caso.lee(cx, |v, cx| v.python.read(cx).problemas());
    let lineas: Vec<_> = grupos[0].hallazgos.iter().map(|h| h.linea.numero).collect();
    assert_eq!((lineas, grupos[0].hallazgos[0].linea.texto.as_str()), (vec![1, 2], "uno mal"));

    // El panel se maneja con el teclado.
    caso.teclas("ctrl-shift-m down down down down enter", cx);
    hasta(cx, |cx| sitio(cx).0 == "b.py").await;
    assert_eq!(caso.lee(cx, |v, _| v.seccion), Some(Seccion::Problemas));
    problemas("b.py", vec![]);
    problemas("a.py", vec![]);
    hasta(cx, |cx| cuentas(cx) == (0, 0)).await;
    assert_eq!(caso.lee(cx, |v, cx| v.problemas.read(cx).total()), 0);
    caso.teclas("ctrl-shift-m", cx);
    assert_eq!(caso.lee(cx, |v, _| v.seccion), None);
}

#[gpui_kit::test]
async fn va_a_la_definicion_y_vuelve(cx: &mut TestAppContext) {
    let archivos = [("a.py", "from b import ñu\nñu()\n"), ("b.py", "\n'😀'; ñu = 1\n")];
    let (caso, falso) = preparar(&archivos, cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let lugar = |nombre: &str, tramo| Lugar { ruta: caso.ruta(nombre), tramo };
    let definicion = lugar("b.py", tramo(1, 6, 8));
    falso.poner(|d| d.lugares = vec![definicion.clone(), lugar("a.py", tramo(1, 0, 2))]);
    let elegido =
        |cx: &TestAppContext| caso.lee(cx, |v, cx| v.activo().unwrap().read(cx).seleccionado(cx));
    caso.teclas("down f12", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("b.py")).await;
    assert_eq!(elegido(cx).as_deref(), Some("ñu"));
    // En la propia definición enseña dónde se usa.
    caso.teclas("f12", cx);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.referencias.read(cx).total()) == 2).await;
    caso.asentar(cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("a.py")).await;
    caso.teclas("alt-left", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("b.py")).await;
    caso.teclas("alt-left", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("a.py")).await;
    caso.teclas("alt-right alt-right", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("a.py")).await;

    // El código de las bibliotecas se abre sin poder cambiarlo.
    let biblioteca = caso.ruta(".venv/Lib/site-packages/lib.py");
    fs::create_dir_all(biblioteca.parent().unwrap()).unwrap();
    fs::write(&biblioteca, "def f(): ...\n").unwrap();
    falso.poner(|d| d.lugares = vec![Lugar { ruta: biblioteca.clone(), tramo: tramo(0, 4, 5) }]);
    caso.teclas("f12", cx);
    hasta(cx, |cx| caso.activo(cx).as_deref() == Some("lib.py")).await;
    caso.escribir("x", cx);
    caso.teclas("ctrl-shift-c shift-alt-f", cx);
    assert_eq!(caso.texto(cx), "def f(): ...\n");
}

#[gpui_kit::test]
async fn renombra_en_todo_el_proyecto_y_lo_deshace(cx: &mut TestAppContext) {
    let archivos = [("a.py", "suma = 1\nprint(suma)\n"), ("b.py", "from a import suma\r\n")];
    let (caso, falso) = preparar(&archivos, cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let archivo = |nombre: &str, tramos: &[Tramo]| CambiosArchivo {
        ruta: caso.ruta(nombre),
        cambios: tramos.iter().map(|t| cambio(*t, "")).collect(),
    };
    let en_b = archivo("b.py", &[tramo(0, 14, 18)]);
    falso.poner(|d| {
        d.cambios = vec![archivo("a.py", &[tramo(0, 0, 4), tramo(1, 6, 10)]), en_b.clone()];
    });
    caso.teclas("down end left left f2", cx);
    caso.asentar(cx);
    caso.escribir("2mal", cx);
    caso.teclas("enter", cx);
    assert_eq!(caso.en_disco("b.py"), "from a import suma\r\n");
    caso.teclas("ctrl-a", cx);
    caso.escribir("total", cx);
    caso.teclas("enter", cx);
    // Antes de tocar nada pregunta.
    hasta(cx, |cx| {
        caso.asentar(cx);
        cx.update_window(caso.ventana, |_, w, cx| {
            let hay = w.try_find(("opcion", 0usize)).is_some();
            if hay {
                w.click(("opcion", 0usize), cx);
            }
            hay
        })
        .unwrap()
    })
    .await;
    caso.asentar(cx);
    hasta(cx, |_| caso.en_disco("b.py") == "from a import total\r\n").await;
    assert_eq!(caso.texto(cx), "total = 1\nprint(total)\n");
    assert_eq!(caso.en_disco("a.py"), "suma = 1\nprint(suma)\n", "lo abierto queda sin guardar");
    hasta(cx, |cx| caso.lee(cx, |v, _| !v.renombrado.is_empty())).await;
    caso.teclas("ctrl-alt-z", cx);
    hasta(cx, |_| caso.en_disco("b.py") == "from a import suma\r\n").await;
    assert_eq!(caso.texto(cx), "suma = 1\nprint(suma)\n");

    // Si el código ya no es el que se analizó, no se cambia nada.
    fs::write(caso.ruta("b.py"), "# otra cosa distinta\n").unwrap();
    caso.con(cx, |v, _, cx| {
        let cambios = vec![archivo("a.py", &[tramo(0, 0, 4)]), en_b.clone()];
        v.preparar(cambios, Some("suma".into()), cx)
    })
    .await
    .unwrap_err();
}

#[gpui_kit::test]
async fn corrige_y_enseña_los_parametros(cx: &mut TestAppContext) {
    let (caso, falso) = preparar(&[("a.py", "Path\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let correccion = Correccion {
        titulo: "from pathlib import Path".into(),
        silencia: false,
        archivos: vec![CambiosArchivo {
            ruta: caso.ruta("a.py"),
            cambios: vec![cambio(tramo(0, 0, 0), "from pathlib import Path\n\n")],
        }],
    };
    falso.poner(|d| d.correcciones = vec![correccion]);
    caso.teclas("ctrl-.", cx);
    let ofrece = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| {
            v.activo().unwrap().read(cx).editor.read(cx).code_action_menu_state().open
        })
    };
    hasta(cx, |cx| ofrece(cx)).await;
    caso.asentar(cx);
    caso.teclas("enter", cx);
    hasta(cx, |cx| caso.texto(cx) == "from pathlib import Path\n\nPath\n").await;

    let firma = Firma { texto: "(a, b)".into(), parametro: Some(1..2), documentacion: None };
    falso.poner(|d| d.firma = Some(firma));
    let visible = |cx: &TestAppContext| {
        caso.lee(cx, |v, cx| v.python.read(cx).firma(v.activo().unwrap().entity_id()).is_some())
    };
    caso.teclas("ctrl-end", cx);
    caso.escribir("f", cx);
    assert!(!visible(cx));
    caso.escribir("(", cx);
    hasta(cx, |cx| visible(cx)).await;
    caso.teclas("escape", cx);
    assert!(!visible(cx), "Esc la cierra");
    caso.teclas("ctrl-shift-space", cx);
    hasta(cx, |cx| visible(cx)).await;
    // Al salir de la llamada desaparece sola.
    falso.poner(|d| d.firma = None);
    caso.teclas("home", cx);
    hasta(cx, |cx| !visible(cx)).await;
}

#[gpui_kit::test]
async fn da_formato_al_pedirlo_y_al_guardar(cx: &mut TestAppContext) {
    let (caso, _falso) = preparar(&[("a.py", "  x = 1\ny = 2\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    caso.teclas("down", cx);
    caso.teclas("shift-alt-f", cx);
    hasta(cx, |cx| caso.texto(cx) == "x = 1\ny = 2\n").await;
    caso.escribir("z", cx);
    assert_eq!(caso.texto(cx), "x = 1\nzy = 2\n", "el cursor no se mueve de sitio");
    caso.teclas("ctrl-z ctrl-z", cx);
    assert_eq!(caso.texto(cx), "  x = 1\ny = 2\n");

    cx.update(|cx| Ajustes::cambiar(cx, |v| v.formato_al_guardar = true));
    caso.escribir(" ", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| caso.en_disco("a.py") == "x = 1\ny = 2\n").await;
    // Con el código a medias se guarda igual.
    hasta(cx, |cx| caso.lee(cx, |v, cx| !v.activo().unwrap().read(cx).sucio)).await;
    caso.escribir(" error", cx);
    caso.teclas("ctrl-s", cx);
    hasta(cx, |_| caso.en_disco("a.py").contains(" error")).await;
}

#[gpui_kit::test]
async fn dejar_de_confiar_apaga_el_analisis(cx: &mut TestAppContext) {
    let (caso, falso) = preparar(&[("a.py", "x\n")], cx).await;
    caso.abrir_archivo("a.py", cx).await;
    let ruta = caso.ruta("a.py");
    let problemas = vec![problema(tramo(0, 0, 1), Gravedad::Error, "mal")];
    falso.avisar(AvisoPython::Problemas { ruta, problemas });
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.python.read(cx).cuentas().0) == 1).await;
    caso.con(cx, |v, _, cx| v.cambiar_confianza(false, cx));
    assert_eq!(caso.lee(cx, |v, cx| v.python.read(cx).cuentas().0), 0);
    caso.teclas("f12 f2 shift-f12 f8 ctrl-.", cx);
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    assert_eq!(falso.datos.lock().unwrap().sesiones, 2);
    falso.avisar(AvisoPython::Ausente);
    hasta(cx, |cx| caso.lee(cx, |v, cx| v.python.read(cx).estado()) == Estado::Ausente).await;
}

#[gpui_kit::test]
async fn instala_el_analizador_que_falta(cx: &mut TestAppContext) {
    let (falso, uv) = (Falso::default(), Arc::new(UvFalso::default()));
    let (copia, copia_uv) = (falso.clone(), uv.clone());
    let caso = abrir_con(&[("a.py", "x\n")], cx, move |servicios| {
        servicios.python = Arc::new(copia);
        servicios.uv = copia_uv;
    })
    .await;
    caso.con(cx, |v, _, cx| v.cambiar_confianza(true, cx));
    falso.avisar(AvisoPython::Ausente);
    let mut pulsado = false;
    hasta(cx, |cx| {
        caso.asentar(cx);
        pulsado = pulsado
            || cx
                .update_window(caso.ventana, |_, w, cx| {
                    let hay = w.try_find("accion").is_some();
                    if hay {
                        w.click("accion", cx);
                    }
                    hay
                })
                .unwrap();
        pulsado
    })
    .await;
    // Al terminar se analiza sin tener que volver a abrir el proyecto.
    hasta(cx, |_| falso.datos.lock().unwrap().sesiones == 2).await;
    assert_eq!(*uv.hecho.lock().unwrap(), ["basedpyright"]);
}
