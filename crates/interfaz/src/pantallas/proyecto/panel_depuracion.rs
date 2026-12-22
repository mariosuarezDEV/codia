//! Lo que se está depurando: dónde se paró, qué vale cada variable y dónde pararse.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use codia_aplicacion::{
    Ambito, Avance, AvisoDepuracion, Cancelacion, DatosDepuracion, Hilo, Marco, MotivoParada,
    OpcionesDepuracion, Parada, Proceso, SesionDepuracion, Variable,
};
use codia_dominio::{CambioTexto, ParadaEnExcepciones, Punto, Puntos};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        spinner::Spinner,
        tooltip::Tooltip,
        v_flex,
    },
    prelude::*,
    *,
};

use super::{
    arbol::{nombre, trasladada},
    filas::{FILA, Filas, suave},
};
use crate::{
    acciones::{self as a, Volver},
    dialogos::pedir_texto,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
};

/// Un paso suele tardar menos: borrar lo anterior antes haría parpadear el panel.
const PACIENCIA: Duration = Duration::from_millis(300);
/// Para que lo que cambia a la vez que se abre un nodo no pida lo mismo sin fin.
const NIVELES: usize = 12;

pub enum EventoDepuracion {
    /// Hay que enseñar una línea, que empieza en 1.
    Ir(PathBuf, u32),
    /// El programa se detuvo.
    Parado,
    /// No se pudo hablar con el programa.
    SinConexion,
    Condicion(PathBuf, u32),
    /// Hay algo que guardar.
    Cambiado,
    Detener,
    Salir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Parte {
    Variables,
    Inspecciones,
    Pila,
    Puntos,
}

/// Un valor que se puede ver por dentro.
#[derive(Clone)]
struct Nodo {
    /// Dónde está, para que siga abierto en la próxima parada.
    camino: String,
    nivel: usize,
    nombre: String,
    valor: Result<String, String>,
    tipo: Option<String>,
    referencia: i64,
    /// En qué valor está, si se puede cambiar.
    contenedor: Option<i64>,
    /// Si es una expresión del usuario, cuál.
    inspeccion: Option<usize>,
}

enum Fila {
    Parte(Parte),
    Nodo(Nodo),
    Hilo(usize),
    Marco(usize),
    Punto(PathBuf, u32),
    Nota(&'static str),
}

struct Activa {
    sesion: Arc<dyn SesionDepuracion>,
    terminal: usize,
    paradas: BTreeMap<Proceso, Parada>,
    _avisos: Task<()>,
}

/// Lo que se ve de una parada.
struct Vista {
    parada: Parada,
    hilos: Vec<Hilo>,
    pila: Vec<Marco>,
    marco: usize,
    ambitos: Vec<Ambito>,
    /// Lo que contiene cada valor que se abrió.
    hijos: HashMap<i64, Vec<Variable>>,
    pedidos: HashSet<i64>,
    calculadas: Vec<Option<Result<Variable, String>>>,
}

pub struct PanelDepuracion {
    servicios: Servicios,
    puntos: Puntos,
    excepciones: ParadaEnExcepciones,
    bibliotecas: bool,
    inspecciones: Vec<String>,
    /// Líneas donde el programa dice que no se puede parar.
    imposibles: HashSet<(PathBuf, u32)>,
    pub preparando: Option<Cancelacion>,
    activa: Option<Activa>,
    vista: Option<Vista>,
    /// Cambia con cada parada: lo que llegue de una anterior ya no vale.
    turno: u64,
    abiertos: HashSet<String>,
    cerradas: HashSet<Parte>,
    filas: Vec<Fila>,
    recorrido: Filas,
}

impl EventEmitter<EventoDepuracion> for PanelDepuracion {}

impl Focusable for PanelDepuracion {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.recorrido.foco.clone()
    }
}

impl PanelDepuracion {
    pub fn nuevo(servicios: Servicios, cx: &mut Context<Self>) -> Self {
        let mut este = Self {
            servicios,
            puntos: Puntos::default(),
            excepciones: ParadaEnExcepciones::default(),
            bibliotecas: false,
            inspecciones: vec![],
            imposibles: HashSet::new(),
            preparando: None,
            activa: None,
            vista: None,
            turno: 0,
            abiertos: HashSet::new(),
            cerradas: HashSet::new(),
            filas: vec![],
            recorrido: Filas::nuevas(cx),
        };
        este.ordenar(cx);
        este
    }

    pub fn restaurar(&mut self, datos: DatosDepuracion, cx: &mut Context<Self>) {
        self.puntos = datos.puntos;
        self.excepciones = datos.excepciones;
        self.bibliotecas = datos.bibliotecas;
        self.inspecciones = datos.inspecciones;
        self.ordenar(cx);
    }

    /// Lo que se recuerda del proyecto. El marco de pruebas lo sabe otro panel.
    pub fn datos(&self) -> DatosDepuracion {
        DatosDepuracion {
            puntos: self.puntos.clone(),
            excepciones: self.excepciones,
            bibliotecas: self.bibliotecas,
            inspecciones: self.inspecciones.clone(),
            marco: None,
        }
    }

    // Sesión ------------------------------------------------------------------------------

    /// Terminal del programa que se depura.
    pub fn terminal(&self) -> Option<usize> {
        self.activa.as_ref().map(|a| a.terminal)
    }

    /// Está parado y se puede avanzar.
    pub fn parado(&self) -> bool {
        self.actual().is_some()
    }

    fn actual(&self) -> Option<&Parada> {
        let (activa, vista) = (self.activa.as_ref()?, self.vista.as_ref()?);
        activa.paradas.get(&vista.parada.proceso).filter(|p| **p == vista.parada)
    }

    /// Empieza a depurar el programa que ya está en una terminal.
    pub fn conectar(
        &mut self,
        terminal: usize,
        puerto: u16,
        es_prueba: bool,
        cx: &mut Context<Self>,
    ) {
        self.soltar(cx);
        let opciones = OpcionesDepuracion {
            puntos: self.puntos.clone(),
            excepciones: self.excepciones,
            bibliotecas: self.bibliotecas,
            es_prueba,
        };
        let (enviar, avisos) = smol::channel::unbounded();
        let avisar = Arc::new(move |aviso| _ = enviar.try_send(aviso));
        self.activa = Some(Activa {
            sesion: self.servicios.depuradores.conectar(puerto, opciones, avisar),
            terminal,
            paradas: BTreeMap::new(),
            _avisos: cx.spawn(async move |este, cx| {
                while let Ok(aviso) = avisos.recv().await {
                    if este.update(cx, |este, cx| este.al_avisar(aviso, cx)).is_err() {
                        return;
                    }
                }
            }),
        });
        self.ordenar(cx);
    }

    /// El programa de una terminal terminó o se cerró.
    pub fn terminar(&mut self, terminal: usize, cx: &mut Context<Self>) {
        if self.terminal() == Some(terminal) {
            self.soltar(cx);
        }
    }

    fn soltar(&mut self, cx: &mut Context<Self>) {
        self.activa = None;
        self.imposibles.clear();
        self.olvidar_vista(cx);
    }

    fn olvidar_vista(&mut self, cx: &mut Context<Self>) {
        self.turno += 1;
        self.vista = None;
        self.ordenar(cx);
    }

    fn al_avisar(&mut self, aviso: AvisoDepuracion, cx: &mut Context<Self>) {
        let Some(activa) = &mut self.activa else { return };
        match aviso {
            AvisoDepuracion::EnMarcha => {}
            AvisoDepuracion::Puntos { ruta, confirmados } => {
                for (linea, vale) in confirmados {
                    if vale {
                        self.imposibles.remove(&(ruta.clone(), linea));
                    } else {
                        self.imposibles.insert((ruta.clone(), linea));
                    }
                }
            }
            AvisoDepuracion::Parado(parada) => {
                activa.paradas.insert(parada.proceso, parada.clone());
                // Si ya se está mirando otra, no se cambia sin permiso.
                if self.actual().is_none() {
                    self.mostrar(parada, None, cx);
                }
            }
            AvisoDepuracion::Sigue(proceso) | AvisoDepuracion::ProcesoTerminado(proceso) => {
                activa.paradas.remove(&proceso);
                self.al_seguir(cx);
            }
            AvisoDepuracion::Terminado => self.soltar(cx),
            AvisoDepuracion::SinConexion => {
                self.soltar(cx);
                cx.emit(EventoDepuracion::SinConexion);
            }
        }
        cx.notify();
    }

    /// Lo que se veía dejó de estar parado. Si hay otra parada, se enseña.
    fn al_seguir(&mut self, cx: &mut Context<Self>) {
        if self.actual().is_some() {
            return;
        }
        if let Some(otra) = self.activa.as_ref().and_then(|a| a.paradas.values().next().cloned()) {
            return self.mostrar(otra, None, cx);
        }
        let turno = self.turno;
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(PACIENCIA).await;
            _ = este.update(cx, |este, cx| {
                if este.turno == turno && este.actual().is_none() {
                    este.olvidar_vista(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn avanzar(&mut self, como: Avance, cx: &mut Context<Self>) {
        let Some(parada) = self.actual().cloned() else { return };
        let Some(activa) = &mut self.activa else { return };
        activa.paradas.remove(&parada.proceso);
        activa.sesion.avanzar(parada.proceso, parada.hilo, como);
        self.al_seguir(cx);
    }

    pub fn pausar(&self) {
        if let Some(activa) = &self.activa {
            activa.sesion.pausar();
        }
    }

    // Parada ------------------------------------------------------------------------------

    /// Lee la pila de una parada y enseña dónde está. Sin `hilo`, el que se detuvo.
    fn mostrar(&mut self, parada: Parada, hilo: Option<i64>, cx: &mut Context<Self>) {
        let Some(activa) = &mut self.activa else { return };
        self.turno += 1;
        let turno = self.turno;
        let nueva = hilo.is_none();
        let parada = Parada { hilo: hilo.unwrap_or(parada.hilo), ..parada };
        activa.paradas.insert(parada.proceso, parada.clone());
        let hilos = activa.sesion.hilos(parada.proceso);
        let pila = activa.sesion.pila(parada.proceso, parada.hilo);
        cx.spawn(async move |este, cx| {
            let (hilos, pila) = (hilos.await.unwrap_or_default(), pila.await.unwrap_or_default());
            _ = este.update(cx, |este, cx| {
                if este.turno != turno {
                    return;
                }
                este.vista = Some(Vista {
                    parada,
                    hilos,
                    pila,
                    marco: 0,
                    ambitos: vec![],
                    hijos: HashMap::new(),
                    pedidos: HashSet::new(),
                    calculadas: vec![],
                });
                este.elegir_marco(0, cx);
                if nueva {
                    cx.emit(EventoDepuracion::Parado);
                }
            });
        })
        .detach();
    }

    fn elegir_marco(&mut self, i: usize, cx: &mut Context<Self>) {
        let (Some(activa), Some(vista)) = (&self.activa, &mut self.vista) else { return };
        vista.marco = i;
        vista.ambitos.clear();
        let Some(marco) = vista.pila.get(i).cloned() else { return self.ordenar(cx) };
        let (turno, ambitos) = (self.turno, activa.sesion.ambitos(vista.parada.proceso, marco.id));
        cx.spawn(async move |este, cx| {
            let ambitos = ambitos.await.unwrap_or_default();
            _ = este.update(cx, |este, cx| {
                if let Some(vista) = este.vista.as_mut().filter(|v| v.marco == i)
                    && este.turno == turno
                {
                    vista.ambitos = ambitos;
                    este.ordenar(cx);
                }
            });
        })
        .detach();
        self.calcular(cx);
        self.ordenar(cx);
        if let Some(ruta) = marco.ruta {
            cx.emit(EventoDepuracion::Ir(ruta, marco.linea));
        }
    }

    /// Calcula las expresiones del usuario en la llamada elegida.
    fn calcular(&mut self, cx: &mut Context<Self>) {
        let (Some(activa), Some(vista)) = (&self.activa, &mut self.vista) else { return };
        vista.calculadas = vec![None; self.inspecciones.len()];
        let Some(marco) = vista.pila.get(vista.marco) else { return };
        let (turno, n) = (self.turno, vista.marco);
        for (i, expresion) in self.inspecciones.iter().enumerate() {
            let valor = activa.sesion.evaluar(vista.parada.proceso, marco.id, expresion);
            let expresion = expresion.clone();
            cx.spawn(async move |este, cx| {
                let valor = valor.await;
                _ = este.update(cx, |este, cx| {
                    let vigente =
                        este.turno == turno && este.inspecciones.get(i) == Some(&expresion);
                    if let Some(vista) = este.vista.as_mut().filter(|v| vigente && v.marco == n) {
                        if let Some(sitio) = vista.calculadas.get_mut(i) {
                            *sitio = valor;
                        }
                        este.ordenar(cx);
                    }
                });
            })
            .detach();
        }
    }

    /// Pide lo que contiene un valor abierto. Una sola vez en cada parada.
    fn pedir(&mut self, referencias: Vec<i64>, cx: &mut Context<Self>) {
        let (Some(activa), Some(vista)) = (&self.activa, &mut self.vista) else { return };
        let turno = self.turno;
        for referencia in referencias {
            if !vista.pedidos.insert(referencia) {
                continue;
            }
            let hijos = activa.sesion.variables(vista.parada.proceso, referencia);
            cx.spawn(async move |este, cx| {
                let hijos = hijos.await.unwrap_or_default();
                _ = este.update(cx, |este, cx| {
                    if let Some(vista) = este.vista.as_mut().filter(|_| este.turno == turno) {
                        vista.hijos.insert(referencia, hijos);
                        este.ordenar(cx);
                    }
                });
            })
            .detach();
        }
    }

    // Puntos ------------------------------------------------------------------------------

    fn al_cambiar_puntos(&mut self, ruta: &Path, cx: &mut Context<Self>) {
        self.imposibles.retain(|(r, _)| r != ruta);
        if let Some(activa) = &self.activa {
            activa.sesion.poner_puntos(ruta, self.puntos.de(ruta));
        }
        cx.emit(EventoDepuracion::Cambiado);
        self.ordenar(cx);
    }

    pub fn alternar(&mut self, ruta: &Path, linea: u32, cx: &mut Context<Self>) {
        self.puntos.alternar(ruta, linea);
        self.al_cambiar_puntos(ruta, cx);
    }

    pub fn condicion(&self, ruta: &Path, linea: u32) -> Option<String> {
        self.puntos.en(ruta, linea)?.condicion.clone()
    }

    /// Pone un punto que solo detiene si se cumple algo. Con un texto vacío, siempre.
    pub fn condicionar(&mut self, ruta: &Path, linea: u32, texto: &str, cx: &mut Context<Self>) {
        let condicion = Some(texto.trim().to_owned()).filter(|c| !c.is_empty());
        self.puntos.poner(ruta, Punto { linea, activo: true, condicion });
        self.al_cambiar_puntos(ruta, cx);
    }

    fn activar(&mut self, ruta: &Path, linea: u32, cx: &mut Context<Self>) {
        if let Some(mut punto) = self.puntos.en(ruta, linea).cloned() {
            punto.activo = !punto.activo;
            self.puntos.poner(ruta, punto);
            self.al_cambiar_puntos(ruta, cx);
        }
    }

    fn quitar(&mut self, ruta: &Path, linea: u32, cx: &mut Context<Self>) {
        self.puntos.quitar(ruta, linea);
        self.al_cambiar_puntos(ruta, cx);
    }

    fn quitar_todos(&mut self, cx: &mut Context<Self>) {
        for ruta in self.puntos.vaciar() {
            self.al_cambiar_puntos(&ruta, cx);
        }
    }

    /// Los puntos siguen a su línea. El programa se entera al guardar, que es cuando cambia.
    pub fn al_editar(&mut self, ruta: &Path, cambios: &[CambioTexto], cx: &mut Context<Self>) {
        let mut movidos = false;
        for cambio in cambios {
            movidos |= self.puntos.editar(ruta, cambio);
        }
        if movidos {
            cx.emit(EventoDepuracion::Cambiado);
            self.ordenar(cx);
        }
    }

    pub fn al_guardar(&mut self, ruta: &Path) {
        if let Some(activa) = &self.activa {
            activa.sesion.poner_puntos(ruta, self.puntos.de(ruta));
        }
    }

    /// Un archivo o una carpeta cambió de sitio.
    pub fn trasladar(&mut self, de: &Path, a: &Path, cx: &mut Context<Self>) {
        let movidas: Vec<_> = self
            .puntos
            .archivos()
            .filter_map(|(ruta, _)| Some((ruta.clone(), trasladada(ruta, de, a)?)))
            .collect();
        for (antes, ahora) in movidas {
            self.puntos.mover(&antes, &ahora);
            self.al_cambiar_puntos(&ahora, cx);
        }
    }

    /// Puntos de un archivo y si se puede parar en ellos.
    pub fn puntos_de<'a>(&'a self, ruta: &'a Path) -> impl Iterator<Item = (&'a Punto, bool)> {
        self.puntos.de(ruta).iter().map(move |punto| {
            let imposible = self.imposibles.iter().any(|(r, l)| *l == punto.linea && r == ruta);
            (punto, !imposible)
        })
    }

    /// Línea de un archivo por la que va el programa.
    pub fn linea_actual(&self, ruta: &Path) -> Option<u32> {
        self.actual()?;
        let vista = self.vista.as_ref()?;
        let marco = vista.pila.get(vista.marco)?;
        (marco.ruta.as_deref() == Some(ruta)).then_some(marco.linea)
    }

    // Opciones ----------------------------------------------------------------------------

    fn parar_en(&mut self, cuando: ParadaEnExcepciones, cx: &mut Context<Self>) {
        self.excepciones = cuando;
        if let Some(activa) = &self.activa {
            activa.sesion.parar_en_excepciones(cuando);
        }
        cx.emit(EventoDepuracion::Cambiado);
        cx.notify();
    }

    /// Escribe una expresión nueva o cambia una que ya hay.
    pub fn inspeccionar(&self, i: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().depuracion;
        let inicial = i.and_then(|i| self.inspecciones.get(i)).cloned().unwrap_or_default();
        let validar = |texto: &str| texto.is_empty().then(|| t().depuracion.falta_expresion);
        let (titulo, aceptar) = (textos.expresion.to_owned(), t().ajustes.listo);
        let texto = pedir_texto(titulo, inicial, validar, aceptar, window, cx);
        cx.spawn(async move |este, cx| {
            let Some(texto) = texto.await else { return };
            _ = este.update(cx, |este, cx| {
                match i.and_then(|i| este.inspecciones.get_mut(i)) {
                    Some(actual) => *actual = texto,
                    None => este.inspecciones.push(texto),
                }
                este.al_cambiar_inspecciones(cx);
            });
        })
        .detach();
    }

    fn al_cambiar_inspecciones(&mut self, cx: &mut Context<Self>) {
        self.cerradas.remove(&Parte::Inspecciones);
        self.calcular(cx);
        self.ordenar(cx);
        cx.emit(EventoDepuracion::Cambiado);
    }

    /// Da otro valor a una variable del programa.
    fn cambiar_valor(&self, nodo: &Nodo, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(contenedor), Ok(valor)) = (nodo.contenedor, nodo.valor.clone()) else { return };
        let textos = &t().depuracion;
        let validar = |texto: &str| texto.is_empty().then(|| t().depuracion.falta_expresion);
        let titulo = rellenar(textos.valor_nuevo, &[("nombre", &nodo.nombre)]);
        let aceptar = t().ajustes.listo;
        let texto = pedir_texto(titulo, valor, validar, aceptar, window, cx);
        let (turno, nombre) = (self.turno, nodo.nombre.clone());
        cx.spawn_in(window, async move |este, cx| {
            let Some(texto) = texto.await else { return };
            let cambiada = este.update(cx, |este, _| {
                let (activa, vista) = (este.activa.as_ref()?, este.vista.as_ref()?);
                // Si el programa siguió, esa variable ya no es la misma.
                (este.turno == turno).then(|| {
                    activa.sesion.cambiar(vista.parada.proceso, contenedor, &nombre, &texto)
                })
            });
            let Ok(Some(cambiada)) = cambiada else { return };
            let cambiada = cambiada.await;
            _ = este.update_in(cx, |este, window, cx| {
                if let Some(Err(motivo)) = cambiada {
                    use gpui_kit::component::{WindowExt as _, notification::Notification};
                    window.push_notification(Notification::warning(motivo), cx);
                }
                este.releer(cx);
            });
        })
        .detach();
    }

    /// Vuelve a leer los valores sin cambiar de sitio.
    fn releer(&mut self, cx: &mut Context<Self>) {
        if let Some(vista) = &mut self.vista {
            vista.hijos.clear();
            vista.pedidos.clear();
        }
        self.calcular(cx);
        self.ordenar(cx);
    }

    // Filas -------------------------------------------------------------------------------

    fn ordenar(&mut self, cx: &mut Context<Self>) {
        let mut filas = vec![];
        let mut faltan = vec![];
        for parte in [Parte::Variables, Parte::Inspecciones, Parte::Pila, Parte::Puntos] {
            // Sin nada parado no hay variables ni pila que enseñar.
            if self.vista.is_none() && matches!(parte, Parte::Variables | Parte::Pila) {
                continue;
            }
            filas.push(Fila::Parte(parte));
            if self.cerradas.contains(&parte) {
                continue;
            }
            match parte {
                Parte::Variables => self.filas_de_variables(&mut filas, &mut faltan),
                Parte::Inspecciones => self.filas_de_inspecciones(&mut filas, &mut faltan),
                Parte::Pila => {
                    let Some(vista) = &self.vista else { continue };
                    for (i, hilo) in vista.hilos.iter().enumerate() {
                        let elegido = hilo.id == vista.parada.hilo;
                        // Con un solo hilo, nombrarlo no dice nada.
                        if vista.hilos.len() > 1 {
                            filas.push(Fila::Hilo(i));
                        }
                        if elegido {
                            filas.extend((0..vista.pila.len()).map(Fila::Marco));
                        }
                    }
                }
                Parte::Puntos => {
                    filas.extend(self.puntos.iter().map(|(r, p)| Fila::Punto(r.into(), p.linea)));
                    if self.puntos.archivos().next().is_none() {
                        filas.push(Fila::Nota(t().depuracion.sin_puntos));
                    }
                }
            }
        }
        self.filas = filas;
        self.recorrido.ajustar(self.filas.len());
        self.pedir(faltan, cx);
        cx.notify();
    }

    fn filas_de_variables(&self, filas: &mut Vec<Fila>, faltan: &mut Vec<i64>) {
        let Some(vista) = &self.vista else { return };
        for ambito in &vista.ambitos {
            let referencia = ambito.referencia;
            if ambito.locales {
                self.contenido(referencia, "l", 1, filas, faltan);
                continue;
            }
            self.agregar(
                Nodo {
                    camino: "g".into(),
                    nivel: 1,
                    nombre: t().depuracion.globales.into(),
                    valor: Ok(String::new()),
                    tipo: None,
                    referencia,
                    contenedor: None,
                    inspeccion: None,
                },
                filas,
                faltan,
            );
        }
    }

    fn filas_de_inspecciones(&self, filas: &mut Vec<Fila>, faltan: &mut Vec<i64>) {
        for (i, expresion) in self.inspecciones.iter().enumerate() {
            let calculada =
                self.vista.as_ref().and_then(|v| v.calculadas.get(i)).and_then(Option::as_ref);
            let (valor, tipo, referencia) = match calculada {
                Some(Ok(v)) => (Ok(v.valor.clone()), v.tipo.clone(), v.referencia),
                Some(Err(motivo)) => (Err(motivo.clone()), None, 0),
                None => (Ok(String::new()), None, 0),
            };
            let nodo = Nodo {
                camino: format!("i/{expresion}"),
                nivel: 1,
                nombre: expresion.clone(),
                valor,
                tipo,
                referencia,
                contenedor: None,
                inspeccion: Some(i),
            };
            self.agregar(nodo, filas, faltan);
        }
        if self.inspecciones.is_empty() {
            filas.push(Fila::Nota(t().depuracion.sin_inspecciones));
        }
    }

    fn agregar(&self, nodo: Nodo, filas: &mut Vec<Fila>, faltan: &mut Vec<i64>) {
        let abierto = nodo.referencia > 0 && self.abiertos.contains(&nodo.camino);
        let (camino, nivel, referencia) = (nodo.camino.clone(), nodo.nivel, nodo.referencia);
        filas.push(Fila::Nodo(nodo));
        if abierto && nivel < NIVELES {
            self.contenido(referencia, &camino, nivel + 1, filas, faltan);
        }
    }

    fn contenido(
        &self,
        referencia: i64,
        camino: &str,
        nivel: usize,
        filas: &mut Vec<Fila>,
        faltan: &mut Vec<i64>,
    ) {
        let Some(hijos) = self.vista.as_ref().and_then(|v| v.hijos.get(&referencia)) else {
            return faltan.push(referencia);
        };
        for hijo in hijos {
            let nodo = Nodo {
                camino: format!("{camino}/{}", hijo.nombre),
                nivel,
                nombre: hijo.nombre.clone(),
                valor: Ok(hijo.valor.clone()),
                tipo: hijo.tipo.clone(),
                referencia: hijo.referencia,
                contenedor: Some(referencia),
                inspeccion: None,
            };
            self.agregar(nodo, filas, faltan);
        }
    }

    pub fn abrir_nodo(&mut self, camino: &str, abrir: Option<bool>, cx: &mut Context<Self>) {
        if abrir.unwrap_or(!self.abiertos.contains(camino)) {
            self.abiertos.insert(camino.to_owned());
        } else {
            self.abiertos.remove(camino);
        }
        self.ordenar(cx);
    }

    fn abrir_parte(&mut self, parte: Parte, abrir: Option<bool>, cx: &mut Context<Self>) {
        if abrir.unwrap_or(self.cerradas.contains(&parte)) {
            self.cerradas.remove(&parte);
        } else {
            self.cerradas.insert(parte);
        }
        self.ordenar(cx);
    }

    fn usar(&mut self, n: usize, cx: &mut Context<Self>) {
        self.recorrido.elegida = n;
        cx.notify();
        match self.filas.get(n) {
            Some(Fila::Parte(parte)) => self.abrir_parte(*parte, None, cx),
            Some(Fila::Nodo(nodo)) if nodo.referencia > 0 => {
                self.abrir_nodo(&nodo.camino.clone(), None, cx);
            }
            Some(Fila::Marco(i)) => self.elegir_marco(*i, cx),
            Some(Fila::Hilo(i)) => {
                let elegido = self.vista.as_ref().map(|v| (v.parada.clone(), v.hilos[*i].id));
                if let Some((parada, hilo)) = elegido.filter(|_| self.parado()) {
                    self.mostrar(parada, Some(hilo), cx);
                }
            }
            Some(Fila::Punto(ruta, linea)) => {
                cx.emit(EventoDepuracion::Ir(ruta.clone(), *linea));
            }
            _ => {}
        }
    }

    /// Doble clic o F2: cambia lo que sea esa fila.
    fn editar(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.filas.get(n) {
            Some(Fila::Nodo(Nodo { inspeccion: Some(i), .. })) => {
                self.inspeccionar(Some(*i), window, cx);
            }
            Some(Fila::Nodo(nodo)) if self.parado() => self.cambiar_valor(nodo, window, cx),
            Some(Fila::Punto(ruta, linea)) => {
                cx.emit(EventoDepuracion::Condicion(ruta.clone(), *linea));
            }
            _ => {}
        }
    }

    fn eliminar(&mut self, n: usize, cx: &mut Context<Self>) {
        match self.filas.get(n) {
            Some(Fila::Nodo(Nodo { inspeccion: Some(i), .. })) => {
                self.inspecciones.remove(*i);
                self.al_cambiar_inspecciones(cx);
            }
            Some(Fila::Punto(ruta, linea)) => {
                let (ruta, linea) = (ruta.clone(), *linea);
                self.quitar(&ruta, linea, cx);
            }
            _ => {}
        }
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.recorrido.elegida;
        match evento.keystroke.key.as_str() {
            tecla if self.recorrido.mover(tecla, self.filas.len()) => {}
            tecla @ ("left" | "right") => match self.filas.get(n) {
                Some(Fila::Parte(parte)) => self.abrir_parte(*parte, Some(tecla == "right"), cx),
                Some(Fila::Nodo(nodo)) if nodo.referencia > 0 => {
                    self.abrir_nodo(&nodo.camino.clone(), Some(tecla == "right"), cx);
                }
                _ => {}
            },
            "enter" => self.usar(n, cx),
            "f2" => self.editar(n, window, cx),
            "delete" => self.eliminar(n, cx),
            "space" => {
                if let Some(Fila::Punto(ruta, linea)) = self.filas.get(n) {
                    let (ruta, linea) = (ruta.clone(), *linea);
                    self.activar(&ruta, linea, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    // Dibujo ------------------------------------------------------------------------------

    fn fila(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().depuracion;
        let nivel = match &self.filas[n] {
            Fila::Parte(_) => 0,
            Fila::Nodo(nodo) => nodo.nivel,
            Fila::Marco(_) if self.vista.as_ref().is_some_and(|v| v.hilos.len() > 1) => 2,
            _ => 1,
        };
        let base = self.recorrido.fila(n, nivel, window).on_click(cx.listener(
            move |este, evento: &ClickEvent, window, cx| {
                if evento.click_count() == 2 {
                    este.editar(n, window, cx);
                } else {
                    este.usar(n, cx);
                }
            },
        ));
        let boton = |id: &'static str, icono, texto: &'static str| {
            Button::new((id, n)).ghost().xsmall().icon(icono).tooltip(texto)
        };
        let al_pasar = |boton: Button| {
            div()
                .flex_none()
                .when(n != self.recorrido.elegida, |b| {
                    b.invisible().group_hover(FILA, |b| b.visible())
                })
                .child(boton)
        };
        let quitar = |texto| {
            al_pasar(boton("quitar-fila", IconName::X, texto).on_click(cx.listener(
                move |este, _, _, cx| {
                    cx.stop_propagation();
                    este.eliminar(n, cx);
                },
            )))
        };
        let flecha = |abierta: bool| {
            let icono = if abierta { IconName::ChevronDown } else { IconName::ChevronRight };
            Icon::new(icono).small().text_color(tema::texto_suave())
        };
        match &self.filas[n] {
            Fila::Parte(parte) => {
                let parte = *parte;
                let titulo = match parte {
                    Parte::Variables => textos.variables,
                    Parte::Inspecciones => textos.inspecciones,
                    Parte::Pila => textos.pila,
                    Parte::Puntos => textos.puntos,
                };
                base.child(flecha(!self.cerradas.contains(&parte)))
                    .child(div().flex_1().text_xs().font_semibold().child(titulo))
                    .when(parte == Parte::Inspecciones, |este| {
                        este.child(
                            boton("agregar-inspeccion", IconName::Plus, textos.expresion).on_click(
                                cx.listener(|este, _, window, cx| {
                                    cx.stop_propagation();
                                    este.inspeccionar(None, window, cx);
                                }),
                            ),
                        )
                    })
                    .when(
                        parte == Parte::Puntos && self.puntos.archivos().next().is_some(),
                        |este| {
                            este.child(
                                boton("quitar-puntos", IconName::Trash, textos.quitar_puntos)
                                    .on_click(cx.listener(|este, _, _, cx| {
                                        cx.stop_propagation();
                                        este.quitar_todos(cx);
                                    })),
                            )
                        },
                    )
                    .into_any_element()
            }
            Fila::Nota(texto) => base
                .cursor_default()
                .child(suave(*texto).flex_1().min_w_0().truncate())
                .into_any_element(),
            Fila::Nodo(nodo) => {
                let (valor, color) = match &nodo.valor {
                    Ok(valor) => (valor, tema::acento()),
                    Err(motivo) => (motivo, tema::aviso()),
                };
                let completo = nodo.tipo.as_ref().map_or_else(
                    || valor.clone(),
                    |tipo| {
                        rellenar(textos.valor_y_tipo, &[("tipo", tipo.as_str()), ("valor", valor)])
                    },
                );
                let completo = SharedString::from(completo);
                base.child(if nodo.referencia > 0 {
                    flecha(self.abiertos.contains(&nodo.camino)).into_any_element()
                } else {
                    div().w(px(14.)).flex_none().into_any_element()
                })
                .child(div().flex_none().max_w(relative(0.6)).truncate().child(nodo.nombre.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(color)
                        // Un valor de varias líneas se saldría de la suya.
                        .child(valor.replace(['\n', '\r'], " ")),
                )
                .when(!completo.is_empty(), |este| {
                    este.tooltip(move |window, cx| Tooltip::new(completo.clone()).build(window, cx))
                })
                .when(nodo.inspeccion.is_some(), |este| este.child(quitar(textos.quitar)))
                .into_any_element()
            }
            Fila::Hilo(i) => {
                let Some(vista) = &self.vista else { return base.into_any_element() };
                let hilo = &vista.hilos[*i];
                base.child(flecha(hilo.id == vista.parada.hilo))
                    .child(div().flex_1().min_w_0().truncate().child(hilo.nombre.clone()))
                    .into_any_element()
            }
            Fila::Marco(i) => {
                let Some(vista) = &self.vista else { return base.into_any_element() };
                let marco = &vista.pila[*i];
                let archivo = marco.ruta.as_deref().map(nombre).unwrap_or_default();
                let lugar = format!("{archivo}:{}", marco.linea);
                base.child(Icon::new(IconName::ArrowRight).xsmall().text_color(
                    if *i == vista.marco { tema::aviso() } else { transparent_black() },
                ))
                .child(div().flex_1().min_w_0().truncate().child(marco.nombre.clone()))
                .child(suave(lugar))
                .into_any_element()
            }
            Fila::Punto(ruta, linea) => {
                let Some(punto) = self.puntos.en(ruta, *linea) else {
                    return base.into_any_element();
                };
                let vale = !self.imposibles.contains(&(ruta.clone(), *linea));
                let (icono, color) = aspecto_de_punto(punto, vale);
                let (suyo, linea) = (ruta.clone(), *linea);
                base.child(
                    Button::new(("activar-punto", n))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(icono).text_color(color))
                        .tooltip(if !vale {
                            textos.imposible
                        } else if punto.activo {
                            textos.desactivar
                        } else {
                            textos.activar
                        })
                        .on_click(cx.listener(move |este, _, _, cx| {
                            cx.stop_propagation();
                            este.activar(&suyo, linea, cx);
                        })),
                )
                .child(div().flex_none().child(format!("{}:{linea}", nombre(ruta))))
                .child(
                    suave(punto.condicion.clone().unwrap_or_default())
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(quitar(textos.quitar))
                .into_any_element()
            }
        }
    }

    fn controles(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().acciones;
        let accion = |id: &'static str, icono, color, texto, accion: Box<dyn Action>| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icono).text_color(color))
                .tooltip_with_action(texto, &*accion, None)
                .accessibility_label(texto)
                .on_click(move |_, window, cx| window.dispatch_action(accion.boxed_clone(), cx))
        };
        let parado = self.parado();
        let normal = tema::texto();
        h_flex()
            .gap_1()
            .map(|este| {
                if parado {
                    este.child(accion(
                        "continuar",
                        IconName::StepForward,
                        tema::exito(),
                        t().depuracion.continuar,
                        Box::new(a::Depurar),
                    ))
                    .child(accion(
                        "siguiente-linea",
                        IconName::RedoDot,
                        normal,
                        textos.siguiente_linea,
                        Box::new(a::SiguienteLinea),
                    ))
                    .child(accion(
                        "entrar",
                        IconName::ArrowDownToDot,
                        normal,
                        textos.entrar,
                        Box::new(a::Entrar),
                    ))
                    .child(accion(
                        "salir",
                        IconName::ArrowUpFromDot,
                        normal,
                        textos.salir,
                        Box::new(a::Salir),
                    ))
                } else {
                    este.child(accion(
                        "pausar",
                        IconName::Pause,
                        normal,
                        textos.pausar,
                        Box::new(a::Pausar),
                    ))
                }
            })
            .child(
                Button::new("detener-depuracion")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Square).text_color(tema::peligro()))
                    .tooltip_with_action(textos.detener, &a::Detener, None)
                    .accessibility_label(textos.detener)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoDepuracion::Detener))),
            )
    }

    fn opciones(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().depuracion;
        let este = cx.entity();
        let (excepciones, bibliotecas) = (self.excepciones, self.bibliotecas);
        Button::new("opciones-depuracion")
            .ghost()
            .xsmall()
            .icon(IconName::Settings2)
            .tooltip(textos.opciones)
            .accessibility_label(textos.opciones)
            .dropdown_menu(move |menu, _, _| {
                let cuando = [
                    (ParadaEnExcepciones::NoControladas, textos.no_controladas),
                    (ParadaEnExcepciones::Todas, textos.todas_las_excepciones),
                    (ParadaEnExcepciones::Nunca, textos.nunca_en_excepciones),
                ];
                let menu = cuando.into_iter().fold(menu, |menu, (valor, texto)| {
                    let este = este.clone();
                    menu.item(PopupMenuItem::new(texto).checked(valor == excepciones).on_click(
                        move |_, _, cx| este.update(cx, |este, cx| este.parar_en(valor, cx)),
                    ))
                });
                let este = este.clone();
                menu.separator().item(
                    PopupMenuItem::new(textos.bibliotecas).checked(bibliotecas).on_click(
                        move |_, _, cx| {
                            este.update(cx, |este, cx| {
                                // Vale desde la próxima vez que se depure.
                                este.bibliotecas = !este.bibliotecas;
                                cx.emit(EventoDepuracion::Cambiado);
                            });
                        },
                    ),
                )
            })
    }

    fn estado(&self) -> impl IntoElement + use<> {
        let textos = &t().depuracion;
        let base = h_flex().items_start().gap_2().text_sm();
        let texto = |texto: String, color| {
            div().flex_1().min_w_0().text_color(color).child(texto).into_any_element()
        };
        if self.preparando.is_some() {
            return base
                .child(Spinner::new().small())
                .child(texto(textos.preparando.into(), tema::texto_suave()));
        }
        if self.activa.is_none() {
            return base.child(texto(textos.sin_sesion.into(), tema::texto_suave()));
        }
        let Some(parada) = self.actual() else {
            return base.child(texto(textos.en_marcha.into(), tema::exito()));
        };
        let motivo = match parada.motivo {
            MotivoParada::Punto => textos.en_punto,
            MotivoParada::Paso => textos.en_paso,
            MotivoParada::Pausa => textos.en_pausa,
            MotivoParada::Excepcion => {
                return base.child(texto(
                    parada.detalle.clone().unwrap_or_else(|| textos.en_excepcion.into()),
                    tema::peligro(),
                ));
            }
        };
        base.child(texto(motivo.into(), tema::aviso()))
    }
}

/// Icono y color de un punto. `vale` es si el programa se puede parar ahí.
pub fn aspecto_de_punto(punto: &Punto, vale: bool) -> (IconName, Hsla) {
    let color = if vale && punto.activo { tema::punto() } else { tema::texto_suave() };
    let icono = match (punto.activo, &punto.condicion) {
        (false, _) => IconName::CircleSlash,
        (true, Some(_)) => IconName::CircleQuestionMark,
        (true, None) => IconName::CircleDot,
    };
    (icono, color)
}

impl Render for PanelDepuracion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let activa = self.activa.is_some() || self.preparando.is_some();
        v_flex()
            .id("depuracion")
            .key_context("Depuracion")
            .track_focus(&self.recorrido.foco)
            .on_key_down(cx.listener(Self::al_pulsar))
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoDepuracion::Salir)))
            .size_full()
            .px_2()
            .pb_2()
            .gap_2()
            .child(
                h_flex()
                    .child(div().flex_1().text_sm().font_semibold().child(t().depuracion.titulo))
                    .child(self.opciones(cx)),
            )
            .when(activa, |este| este.child(self.controles(cx)))
            .child(self.estado())
            .child(div().flex_1().min_h_0().child(self.recorrido.lista(
                self.filas.len(),
                cx,
                Self::fila,
            )))
    }
}

#[cfg(test)]
impl PanelDepuracion {
    /// Lo que se lee en cada fila, con su nivel.
    pub fn textos(&self) -> Vec<String> {
        let marco = |i: usize| {
            let marco = &self.vista.as_ref().unwrap().pila[i];
            let archivo = marco.ruta.as_deref().map(nombre).unwrap_or_default();
            format!("  {} {archivo}:{}", marco.nombre, marco.linea)
        };
        let texto = |fila: &Fila| match fila {
            Fila::Parte(parte) => format!("{parte:?}"),
            Fila::Nodo(n) => {
                let (Ok(valor) | Err(valor)) = &n.valor;
                format!("{}{} {valor}", "  ".repeat(n.nivel), n.nombre)
            }
            Fila::Hilo(i) => format!("  hilo {i}"),
            Fila::Marco(i) => marco(*i),
            Fila::Punto(ruta, linea) => format!("  {}:{linea}", nombre(ruta)),
            Fila::Nota(texto) => (*texto).into(),
        };
        self.filas.iter().map(texto).collect()
    }
}
