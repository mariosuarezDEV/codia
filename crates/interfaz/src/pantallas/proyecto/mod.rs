mod arbol;
mod archivo;
mod ayudas;
mod barra;
mod busqueda_global;
mod claude;
mod codigo;
mod configuraciones;
mod consulta;
mod dependencias;
mod dibujo;
mod diferencias;
mod django;
mod ejecucion;
mod filas;
mod firma;
mod inferior;
mod lanzar;
mod lista;
mod margen;
mod paleta;
mod panel_depuracion;
mod panel_django;
mod panel_git;
mod panel_pruebas;
mod posiciones;
mod progreso;
#[cfg(test)]
mod pruebas;
mod python;
mod secretos;
mod terminal;
mod terminales;
mod variables;
mod versiones;

use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::Duration,
};

use codia_aplicacion::{
    ArchivoSesion, Arreglo, Cancelacion, Configuraciones, DatosDepuracion, Documento, Edicion,
    FalloAbrir, FalloFormato, FalloGuardar, PanelSesion, Respaldo, Sesion,
};
use codia_dominio::{Formato, Historial, Patron, Posicion, Tramo};
use gpui_kit::{
    component::{
        WindowExt as _, button::ButtonVariant, input::RopeExt as _, notification::Notification,
    },
    prelude::*,
    *,
};

use self::{
    arbol::{Arbol, EventoArbol, nombre, trasladada},
    archivo::{Almacen, Archivo, EventoArchivo},
    barra::BarraBusqueda,
    busqueda_global::{BusquedaGlobal, EventoBusqueda},
    dependencias::{Dependencias, EventoDependencias},
    diferencias::Diferencias,
    inferior::Seccion,
    lista::Lista,
    paleta::{EventoPaleta, Paleta},
    panel_depuracion::PanelDepuracion,
    panel_django::PanelDjango,
    panel_git::PanelGit,
    panel_pruebas::PanelPruebas,
    python::Python,
    terminales::PestañaTerminal,
    variables::Variables,
};
use super::EventoPantalla;
use crate::{
    ajustes::Ajustes,
    dialogos::preguntar,
    mensajes,
    servicios::Servicios,
    textos::{rellenar, t},
};

const ANCHO_LATERAL: f32 = 260.;
/// Cada cuánto se guarda la sesión, como mucho.
const PAUSA_SESION: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lateral {
    Archivos,
    Busqueda,
    Dependencias,
    Git,
    Pruebas,
    Depuracion,
    /// Solo se ofrece si hay `manage.py`.
    Django,
}

/// Qué enseñar de un archivo al abrirlo.
#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    Ninguno,
    Bytes(Range<usize>),
    /// Como lo indica el analizador, que no conoce los bytes.
    Tramo(Tramo),
    /// Además, muestra la explicación del problema.
    Problema(Range<usize>),
}

impl Destino {
    /// El principio de una línea, que empieza en 1.
    fn linea(linea: u32) -> Self {
        let inicio = Posicion { linea: linea.saturating_sub(1), columna: 0 };
        Self::Tramo(Tramo { inicio, fin: inicio })
    }
}

struct Pestaña {
    archivo: Entity<Archivo>,
    _suscripciones: [Subscription; 3],
}

#[derive(Default)]
struct Panel {
    pestañas: Vec<Pestaña>,
    activa: usize,
    desplazamiento: ScrollHandle,
}

/// Proyecto abierto: archivos, editor y búsqueda.
pub struct VistaProyecto {
    servicios: Servicios,
    almacen: Almacen,
    raiz: PathBuf,
    arbol: Entity<Arbol>,
    busqueda: Entity<BusquedaGlobal>,
    lateral: Lateral,
    lateral_oculto: bool,
    ancho_lateral: f32,
    /// Siempre hay al menos uno.
    paneles: Vec<Panel>,
    panel_activo: usize,
    barra: Entity<BarraBusqueda>,
    paleta: Option<(Entity<Paleta>, Subscription)>,
    dependencias: Entity<Dependencias>,
    git: Entity<PanelGit>,
    django: Entity<PanelDjango>,
    variables: Entity<Variables>,
    /// Archivos `.env` que Git guardaría, y si todavía no los sigue. De ellos ya se avisó.
    variables_en_git: Vec<(String, bool)>,
    /// Lo que cambió en un archivo. Mientras se ve, ocupa el lugar de los editores.
    diferencias: Option<(Entity<Diferencias>, Subscription)>,
    diferencias_divididas: bool,
    pruebas: Entity<PanelPruebas>,
    depuracion: Entity<PanelDepuracion>,
    depuracion_guardada: DatosDepuracion,
    configuraciones: Configuraciones,
    terminales: Vec<PestañaTerminal>,
    siguiente_terminal: usize,
    ultima_terminal: usize,
    de_confianza: bool,
    python: Entity<Python>,
    problemas: Entity<Lista>,
    referencias: Entity<Lista>,
    /// Lo que se ve en el panel de abajo, si está abierto.
    seccion: Option<Seccion>,
    alto_inferior: f32,
    historial: Historial<(PathBuf, usize)>,
    /// Último cambio de nombre, para deshacerlo en todos los archivos a la vez.
    renombrado: Vec<Edicion>,
    instalando: bool,
    avisado_sin_analisis: bool,
    avisado_sin_formateador: bool,
    foco: FocusHandle,
    /// Hasta entonces no se guarda la sesión, para no pisarla con una vacía.
    restaurada: bool,
    sesion_programada: bool,
    cerrando: bool,
    _vigilancia: Task<()>,
    _suscripciones: Vec<Subscription>,
}

impl EventEmitter<EventoPantalla> for VistaProyecto {}

impl Focusable for VistaProyecto {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl VistaProyecto {
    pub fn nueva(
        servicios: Servicios,
        raiz: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let almacen = Almacen {
            proyecto: raiz.as_path().into(),
            documentos: servicios.documentos.clone(),
            sesiones: servicios.sesiones.clone(),
        };
        let arbol = cx.new(|cx| {
            Arbol::nuevo(servicios.archivos.clone(), servicios.gestion.clone(), raiz.clone(), cx)
        });
        let este = cx.weak_entity();
        let sin_guardar = std::rc::Rc::new(move |cx: &App| {
            este.upgrade().map_or(vec![], |este| {
                este.read(cx)
                    .archivos()
                    .map(|a| a.read(cx))
                    .filter(|a| a.sucio)
                    .map(|a| (a.ruta().to_owned(), a.texto(cx)))
                    .collect()
            })
        });
        let busqueda = cx.new(|cx| {
            let buscador = servicios.buscador.clone();
            BusquedaGlobal::nueva(buscador, raiz.clone(), sin_guardar, window, cx)
        });
        let barra = cx.new(|cx| BarraBusqueda::nueva(window, cx));
        let variables = cx.new(|_| {
            let (archivos, documentos) = (servicios.archivos.clone(), servicios.documentos.clone());
            Variables::nuevas(archivos, documentos, raiz.clone())
        });
        let python = cx
            .new(|cx| Python::nuevo(servicios.python.clone(), raiz.clone(), variables.clone(), cx));
        let django = cx.new(|cx| PanelDjango::nuevo(servicios.clone(), raiz.clone(), cx));
        let [problemas, referencias] =
            [(); 2].map(|()| cx.new(|cx| Lista::nueva(raiz.clone(), cx)));
        let dependencias =
            cx.new(|cx| Dependencias::nuevas(servicios.clone(), raiz.clone(), window, cx));
        let pruebas = cx.new(|cx| PanelPruebas::nuevo(servicios.clone(), raiz.clone(), cx));
        let depuracion = cx.new(|cx| PanelDepuracion::nuevo(servicios.clone(), cx));
        let git = cx.new(|cx| PanelGit::nuevo(servicios.clone(), raiz.clone(), window, cx));
        let foco = cx.focus_handle();
        foco.focus(window, cx);
        let mut vista = Self {
            _suscripciones: vec![
                cx.subscribe_in(&arbol, window, Self::al_usar_arbol),
                cx.subscribe_in(&busqueda, window, Self::al_usar_busqueda),
                cx.observe(&barra, |_, _, cx| cx.notify()),
                cx.subscribe_in(&python, window, Self::al_usar_python),
                cx.subscribe_in(&dependencias, window, Self::al_usar_dependencias),
                cx.observe(&dependencias, |este, _, cx| {
                    este.poner_al_dia_django(cx);
                    cx.notify();
                }),
                cx.subscribe_in(&django, window, Self::al_usar_django),
                // Con él aparecen su pestaña y su menú.
                cx.observe(&django, |_, _, cx| cx.notify()),
                cx.subscribe_in(&git, window, Self::al_usar_git),
                cx.subscribe_in(&pruebas, window, Self::al_usar_pruebas),
                cx.subscribe_in(&depuracion, window, Self::al_usar_depuracion),
                cx.observe(&depuracion, |este, _, cx| {
                    este.ceder_teclado(cx);
                    cx.notify();
                }),
                cx.observe(&python, |este, _, cx| {
                    este.actualizar_problemas(cx);
                    cx.notify();
                }),
                cx.subscribe_in(&problemas, window, Self::al_usar_lista),
                cx.subscribe_in(&referencias, window, Self::al_usar_lista),
                cx.observe_global::<Ajustes>(|_, cx| cx.notify()),
                // Lo que tenía el teclado dejó de existir: sin esto no funcionaría ningún atajo.
                cx.on_focus_lost(window, |este, window, cx| {
                    if !window.has_active_dialog(cx) {
                        este.enfocar(window, cx);
                    }
                }),
                // Por si Windows no avisó de algún cambio.
                cx.observe_window_activation(window, |este, window, cx| {
                    if window.is_window_active() {
                        let raiz = este.raiz.clone();
                        este.al_cambiar_disco(&[raiz], window, cx);
                    }
                }),
            ],
            servicios,
            almacen,
            raiz,
            arbol,
            busqueda,
            lateral: Lateral::Archivos,
            lateral_oculto: false,
            ancho_lateral: ANCHO_LATERAL,
            paneles: vec![Panel::default()],
            panel_activo: 0,
            barra,
            paleta: None,
            dependencias,
            git,
            django,
            variables,
            variables_en_git: vec![],
            diferencias: None,
            diferencias_divididas: false,
            pruebas,
            depuracion,
            depuracion_guardada: DatosDepuracion::default(),
            configuraciones: Configuraciones::default(),
            terminales: vec![],
            siguiente_terminal: 0,
            ultima_terminal: 0,
            de_confianza: false,
            python,
            problemas,
            referencias,
            seccion: None,
            alto_inferior: inferior::ALTO,
            historial: Historial::default(),
            renombrado: vec![],
            instalando: false,
            avisado_sin_analisis: false,
            avisado_sin_formateador: false,
            foco,
            restaurada: false,
            sesion_programada: false,
            cerrando: false,
            _vigilancia: Task::ready(()),
        };
        vista.vigilar(window, cx);
        vista.restaurar(window, cx);
        vista
    }

    fn archivos(&self) -> impl Iterator<Item = &Entity<Archivo>> {
        self.paneles.iter().flat_map(|p| p.pestañas.iter().map(|x| &x.archivo))
    }

    fn activo(&self) -> Option<&Entity<Archivo>> {
        let panel = &self.paneles[self.panel_activo];
        panel.pestañas.get(panel.activa).map(|p| &p.archivo)
    }

    fn lugar(&self, ruta: &Path, cx: &App) -> Option<(usize, usize)> {
        self.paneles.iter().enumerate().find_map(|(i, panel)| {
            let j = panel.pestañas.iter().position(|p| p.archivo.read(cx).ruta() == ruta)?;
            Some((i, j))
        })
    }

    fn avisar(&self, texto: String, cx: &mut Context<Self>) {
        cx.emit(EventoPantalla::Aviso(texto));
    }

    // Vigilancia del disco ----------------------------------------------------------------

    fn vigilar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (vigilante, raiz) = (self.servicios.vigilante.clone(), self.raiz.clone());
        self._vigilancia = cx.spawn_in(window, async move |este, cx| {
            let (enviar, recibir) = smol::channel::unbounded();
            let vigilancia = smol::unblock(move || {
                vigilante.vigilar(&raiz, Box::new(move |rutas| _ = enviar.try_send(rutas)))
            })
            .await;
            // Mientras viva `_vigilancia` se siguen recibiendo avisos.
            let _vigilancia = match vigilancia {
                Ok(vigilancia) => vigilancia,
                Err(fallo) => {
                    let texto =
                        rellenar(t().proyecto.sin_vigilancia, &[("detalle", &fallo.detalle)]);
                    _ = este.update(cx, |este, cx| este.avisar(texto, cx));
                    return;
                }
            };
            while let Ok(rutas) = recibir.recv().await {
                let seguir = este.update_in(cx, |este, window, cx| {
                    este.al_cambiar_disco(&rutas, window, cx);
                    este.python.read(cx).disco_cambiado(rutas);
                });
                if seguir.is_err() {
                    return;
                }
            }
        });
    }

    fn al_cambiar_disco(&mut self, rutas: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        self.git.update(cx, |git, cx| git.leer(cx));
        // Lo que Git guarda para sí no interesa a nadie más.
        let propios: Vec<_> =
            rutas.iter().filter(|r| !r.iter().any(|parte| parte == ".git")).cloned().collect();
        if propios.is_empty() {
            return;
        }
        let rutas = propios.as_slice();
        self.arbol.update(cx, |arbol, cx| arbol.actualizar(rutas, cx));
        self.dependencias.update(cx, |dependencias, cx| {
            if dependencias.afecta(rutas) {
                dependencias.leer(cx);
            }
        });
        self.variables.update(cx, |variables, cx| {
            if variables.afectan(rutas) {
                variables.leer(cx);
            }
        });
        // Una carpeta nueva o borrada llega sin decir qué tenía dentro.
        if rutas.iter().any(|r| r.extension().is_none_or(|e| e == "py")) {
            self.django.update(cx, |django, cx| django.releer(cx));
        }
        if rutas.iter().any(|r| r.extension().is_some_and(|e| e == "py")) {
            let a_la_vista = self.a_la_vista(Lateral::Pruebas);
            self.pruebas.update(cx, |p, cx| p.caducar(a_la_vista, cx));
        }
        if self.a_la_vista(Lateral::Busqueda) {
            self.busqueda.update(cx, |busqueda, cx| busqueda.buscar(cx));
        }
        for archivo in self.archivos().cloned().collect::<Vec<_>>() {
            archivo.update(cx, |archivo, cx| {
                if rutas.iter().any(|r| archivo.ruta().starts_with(r)) {
                    archivo.comprobar_disco(window, cx);
                }
            });
        }
    }

    // Abrir y cerrar ----------------------------------------------------------------------

    /// Abre un archivo y recuerda de dónde se viene.
    fn abrir(&mut self, ruta: PathBuf, destino: Destino, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(actual) = self.sitio_actual(cx)
            && (actual.0 != ruta || destino != Destino::Ninguno)
        {
            self.historial.salir_de(actual);
        }
        self.mostrar(ruta, destino, w, cx);
    }

    fn mostrar(&mut self, ruta: PathBuf, destino: Destino, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((panel, pestaña)) = self.lugar(&ruta, cx) {
            return self.activar(panel, pestaña, destino, w, cx);
        }
        let documentos = self.servicios.documentos.clone();
        cx.spawn_in(w, async move |este, cx| {
            let documento = {
                let ruta = ruta.clone();
                smol::unblock(move || documentos.abrir(&ruta)).await
            };
            _ = este.update_in(cx, |este, window, cx| match documento {
                Ok(documento) => {
                    // Dos clics seguidos no deben abrirlo dos veces.
                    let (panel, pestaña) = este.lugar(&ruta, cx).unwrap_or_else(|| {
                        let panel = este.panel_activo;
                        (panel, este.agregar(panel, documento, window, cx))
                    });
                    este.activar(panel, pestaña, destino, window, cx);
                }
                Err(fallo) => este.no_se_abrio(&ruta, &fallo, window, cx),
            });
        })
        .detach();
    }

    fn no_se_abrio(
        &self,
        ruta: &Path,
        fallo: &FalloAbrir,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ruta = ruta.to_owned();
        let aviso =
            Notification::warning(mensajes::abrir(fallo, &nombre(&ruta))).action(move |_, _, _| {
                let ruta = ruta.clone();
                gpui_kit::component::button::Button::new("abrir-fuera")
                    .label(t().archivo.abrir_con_windows)
                    .on_click(move |_, _, cx| cx.open_with_system(&ruta))
            });
        window.push_notification(aviso, cx);
    }

    /// Agrega una pestaña detrás de la activa y devuelve su posición.
    fn agregar(
        &mut self,
        panel: usize,
        documento: Documento,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let ajeno = self.es_ajeno(&documento.ruta);
        let archivo =
            cx.new(|cx| Archivo::nuevo(self.almacen.clone(), documento, ajeno, window, cx));
        self.python.update(cx, |python, cx| python.conectar(&archivo, cx));
        self.poner_margen(&archivo, cx);
        let editor = archivo.read(cx).editor.clone();
        let pestaña = Pestaña {
            _suscripciones: [
                cx.subscribe(&archivo, |este, _, evento, cx| match evento {
                    EventoArchivo::Editado => {}
                    EventoArchivo::Fallo(fallo) => este.avisar(mensajes::disco(fallo), cx),
                }),
                cx.observe(&archivo, |_, _, cx| cx.notify()),
                // La posición del cursor aparece en la barra de estado.
                cx.observe(&editor, |este, _, cx| {
                    este.programar_sesion(cx);
                    cx.notify();
                }),
            ],
            archivo,
        };
        let panel = &mut self.paneles[panel];
        let i = (panel.activa + 1).min(panel.pestañas.len());
        panel.pestañas.insert(i, pestaña);
        i
    }

    /// Muestra una pestaña y, si se pide, selecciona `destino` dentro de ella.
    fn activar(
        &mut self,
        panel: usize,
        pestaña: usize,
        destino: Destino,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cerrar_diferencias(window, cx);
        self.panel_activo = panel;
        self.paneles[panel].activa = pestaña;
        if let Some(archivo) = self.activo().cloned() {
            archivo.update(cx, |archivo, cx| {
                // El archivo pudo cambiar desde que se buscó.
                let Some(rango) = codigo::resolver(&archivo.texto(cx), &destino) else { return };
                let inicio = rango.start;
                archivo.mostrar(rango, window, cx);
                if let Destino::Problema(_) = destino {
                    archivo.explicar_problema(inicio, cx);
                }
            });
        }
        self.enfocar(window, cx);
        self.al_cambiar_activo(window, cx);
    }

    /// El editor activo o, si no hay, el proyecto.
    pub fn foco_de_trabajo(&self, cx: &App) -> FocusHandle {
        self.activo().map_or_else(|| self.foco.clone(), |a| a.read(cx).editor.focus_handle(cx))
    }

    /// Lleva el foco al editor activo o, si no hay, al proyecto.
    fn enfocar(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.foco_de_trabajo(cx).focus(window, cx);
    }

    fn al_cambiar_activo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let activo = self.activo().cloned();
        if let Some(archivo) = &activo {
            let ruta = archivo.read(cx).ruta().to_owned();
            self.arbol.update(cx, |arbol, cx| arbol.revelar(&ruta, cx));
        }
        for panel in &self.paneles {
            panel.desplazamiento.scroll_to_item(panel.activa);
        }
        self.barra.update(cx, |barra, cx| barra.usar(activo, window, cx));
        self.avisar_sin_analisis(window, cx);
        self.programar_sesion(cx);
        cx.notify();
    }

    fn quitar(&mut self, archivo: &Entity<Archivo>, window: &mut Window, cx: &mut Context<Self>) {
        for panel in &mut self.paneles {
            if let Some(i) = panel.pestañas.iter().position(|p| &p.archivo == archivo) {
                panel.pestañas.remove(i);
                if panel.activa > i || panel.activa == panel.pestañas.len() {
                    panel.activa = panel.activa.saturating_sub(1);
                }
            }
        }
        self.quitar_paneles_vacios();
        self.enfocar(window, cx);
        self.al_cambiar_activo(window, cx);
    }

    fn quitar_paneles_vacios(&mut self) {
        let anterior = self.panel_activo;
        let mut i = 0;
        while i < self.paneles.len() && self.paneles.len() > 1 {
            if self.paneles[i].pestañas.is_empty() {
                self.paneles.remove(i);
                if i < anterior {
                    self.panel_activo = self.panel_activo.saturating_sub(1);
                }
            } else {
                i += 1;
            }
        }
        self.panel_activo = self.panel_activo.min(self.paneles.len() - 1);
    }

    fn cerrar_archivo(
        &mut self,
        archivo: Entity<Archivo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let guardado = self.asegurar(vec![archivo.clone()], window, cx);
        cx.spawn_in(window, async move |este, cx| {
            if guardado.await {
                _ = este.update_in(cx, |este, window, cx| {
                    archivo.update(cx, |a, cx| a.olvidar_respaldo(cx));
                    // La tarea pertenece al archivo: hay que dejarla terminar al soltarlo.
                    archivo.update(cx, |a, _| a.respaldos_terminados()).detach();
                    este.quitar(&archivo, window, cx);
                });
            }
        })
        .detach();
    }

    /// Pregunta qué hacer con los cambios sin guardar. `true` si se puede cerrar.
    fn asegurar(
        &self,
        archivos: Vec<Entity<Archivo>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let sucios: Vec<_> = archivos.into_iter().filter(|a| a.read(cx).sucio).collect();
        let textos = &t().archivo;
        let titulo = match sucios.as_slice() {
            [] => return Task::ready(true),
            [uno] => rellenar(textos.guardar_titulo, &[("nombre", &uno.read(cx).nombre())]),
            varios => rellenar(textos.guardar_varios, &[("n", &varios.len().to_string())]),
        };
        let opciones = vec![
            (textos.guardar, ButtonVariant::Primary),
            (textos.no_guardar, ButtonVariant::Danger),
        ];
        let respuesta = preguntar(titulo, textos.guardar_detalle.into(), opciones, window, cx);
        cx.spawn_in(window, async move |este, cx| match respuesta.await {
            Some(0) => {
                let mut bien = true;
                for archivo in sucios {
                    let Ok(guardar) =
                        este.update_in(cx, |este, window, cx| este.guardar(&archivo, window, cx))
                    else {
                        return false;
                    };
                    bien &= guardar.await;
                }
                bien
            }
            Some(_) => true,
            None => false,
        })
    }

    /// Prepara el cierre del proyecto. `false` si el usuario prefiere seguir.
    pub fn cerrar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        if std::mem::replace(&mut self.cerrando, true) {
            return Task::ready(false);
        }
        let archivos: Vec<_> = self.archivos().cloned().collect();
        let programas = self.permite_cerrar_programas(window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let mut seguir = programas.await;
            if seguir {
                let archivos = archivos.clone();
                let asegurados =
                    este.update_in(cx, |este, window, cx| este.asegurar(archivos, window, cx));
                seguir = match asegurados {
                    Ok(asegurados) => asegurados.await,
                    Err(_) => return false,
                };
            }
            let pendientes = este.update(cx, |este, cx| {
                este.cerrando = seguir;
                if !seguir {
                    return None;
                }
                let respaldos: Vec<_> = archivos
                    .iter()
                    .map(|a| {
                        a.update(cx, |a, cx| {
                            a.olvidar_respaldo(cx);
                            a.respaldos_terminados()
                        })
                    })
                    .collect();
                Some((respaldos, este.guardar_sesion(cx)))
            });
            if let Ok(Some((respaldos, sesion))) = pendientes {
                for respaldo in respaldos {
                    respaldo.await;
                }
                sesion.await;
            }
            seguir
        })
    }

    // Guardar -----------------------------------------------------------------------------

    /// Guarda e informa si no se pudo. Un conflicto se muestra dentro del propio archivo.
    fn guardar(
        &mut self,
        archivo: &Entity<Archivo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let con_formato = cx.global::<Ajustes>().valores.formato_al_guardar && {
            let datos = archivo.read(cx);
            datos.sucio && datos.conflicto.is_none() && datos.documento.lenguaje().es_python()
        };
        let formato = con_formato.then(|| {
            self.arreglar(archivo, vec![Arreglo::Importaciones, Arreglo::Formato], window, cx)
        });
        let archivo = archivo.clone();
        cx.spawn_in(window, async move |este, cx| {
            // Un error de sintaxis a medio escribir no debe impedir guardar ni molestar.
            if let Some(formato) = formato
                && let Some(fallo @ (FalloFormato::Ausente | FalloFormato::Otro(_))) = formato.await
            {
                _ = este.update_in(cx, |este, window, cx| {
                    if !std::mem::replace(&mut este.avisado_sin_formateador, true) {
                        este.avisar_formato(&fallo, window, cx);
                    }
                });
            }
            let guardado = archivo.update(cx, |a, cx| a.guardar(cx));
            let Err(fallo) = guardado.await else {
                _ = este.update(cx, |este, cx| {
                    let ruta = archivo.read(cx).ruta().to_owned();
                    este.depuracion.update(cx, |d, _| d.al_guardar(&ruta));
                });
                return true;
            };
            _ = este.update_in(cx, |este, window, cx| {
                if let FalloGuardar::Conflicto(_) = fallo
                    && let Some((panel, i)) = este.lugar(archivo.read(cx).ruta(), cx)
                {
                    return este.activar(panel, i, Destino::Ninguno, window, cx);
                }
                let texto = mensajes::guardar(&fallo, &archivo.read(cx).nombre());
                window.push_notification(Notification::error(texto).autohide(false), cx);
            });
            false
        })
    }

    fn guardar_activo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(archivo) = self.activo().cloned() {
            self.guardar(&archivo, window, cx).detach();
        }
    }

    fn guardar_todo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for archivo in self.archivos().cloned().collect::<Vec<_>>() {
            self.guardar(&archivo, window, cx).detach();
        }
    }

    // Paneles -----------------------------------------------------------------------------

    /// Lleva la pestaña activa al otro panel, que se crea si hace falta.
    fn dividir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origen = self.panel_activo;
        let unico = self.paneles.len() == 1;
        let panel = &mut self.paneles[origen];
        if panel.pestañas.is_empty() || (panel.pestañas.len() == 1 && unico) {
            return;
        }
        let pestaña = panel.pestañas.remove(panel.activa);
        panel.activa = panel.activa.min(panel.pestañas.len().saturating_sub(1));
        let destino = if unico {
            self.paneles.push(Panel::default());
            1
        } else {
            (origen + 1) % self.paneles.len()
        };
        let panel = &mut self.paneles[destino];
        panel.pestañas.push(pestaña);
        panel.activa = panel.pestañas.len() - 1;
        self.panel_activo = destino;
        self.quitar_paneles_vacios();
        self.enfocar(window, cx);
        self.al_cambiar_activo(window, cx);
    }

    fn otro_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = (self.panel_activo + 1) % self.paneles.len();
        self.activar(panel, self.paneles[panel].activa, Destino::Ninguno, window, cx);
    }

    fn cambiar_pestaña(&mut self, paso: isize, window: &mut Window, cx: &mut Context<Self>) {
        let panel = &self.paneles[self.panel_activo];
        let n = panel.pestañas.len() as isize;
        if n > 1 {
            let i = (panel.activa as isize + paso).rem_euclid(n) as usize;
            self.activar(self.panel_activo, i, Destino::Ninguno, window, cx);
        }
    }

    // Árbol -------------------------------------------------------------------------------

    fn al_usar_arbol(
        &mut self,
        _: &Entity<Arbol>,
        evento: &EventoArbol,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoArbol::Abrir(ruta) => self.abrir(ruta.clone(), Destino::Ninguno, window, cx),
            EventoArbol::Eliminar(ruta) => self.eliminar(ruta.clone(), window, cx),
            EventoArbol::Movido { de, a } => {
                for archivo in self.archivos().cloned().collect::<Vec<_>>() {
                    archivo.update(cx, |archivo, cx| {
                        if let Some(nueva) = trasladada(archivo.ruta(), de, a) {
                            archivo.cambiar_ruta(nueva, cx);
                            // El aviso del nombre anterior pudo marcarlo como borrado.
                            archivo.comprobar_disco(window, cx);
                        }
                    });
                }
                self.depuracion.update(cx, |d, cx| d.trasladar(de, a, cx));
                self.programar_sesion(cx);
            }
            EventoArbol::Aviso(texto) => self.avisar(texto.clone(), cx),
            EventoArbol::Carpetas => self.programar_sesion(cx),
        }
    }

    fn eliminar(&mut self, ruta: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().arbol;
        let afectados: Vec<_> =
            self.archivos().filter(|a| a.read(cx).ruta().starts_with(&ruta)).cloned().collect();
        let mut detalle = textos.eliminar_detalle.to_owned();
        if afectados.iter().any(|a| a.read(cx).sucio) {
            detalle = format!("{} {detalle}", textos.eliminar_abiertos);
        }
        let titulo = rellenar(textos.eliminar_titulo, &[("nombre", &nombre(&ruta))]);
        let opciones = vec![(t().acciones.eliminar, ButtonVariant::Danger)];
        let respuesta = preguntar(titulo, detalle, opciones, window, cx);
        let gestion = self.servicios.gestion.clone();
        cx.spawn_in(window, async move |este, cx| {
            if respuesta.await.is_none() {
                return;
            }
            let borrada = ruta.clone();
            let resultado = smol::unblock(move || gestion.eliminar(&borrada)).await;
            _ = este.update_in(cx, |este, window, cx| {
                match resultado {
                    Ok(()) => {
                        for archivo in afectados {
                            archivo.update(cx, |a, cx| {
                                a.olvidar_respaldo(cx);
                                a.respaldos_terminados().detach();
                            });
                            este.quitar(&archivo, window, cx);
                        }
                    }
                    Err(fallo) => {
                        if let Some(texto) = mensajes::operacion(&fallo) {
                            este.avisar(texto, cx);
                        }
                    }
                }
                este.arbol.update(cx, |arbol, cx| arbol.actualizar(&[ruta], cx));
            });
        })
        .detach();
    }

    // Búsqueda en el proyecto -------------------------------------------------------------

    fn al_usar_busqueda(
        &mut self,
        _: &Entity<BusquedaGlobal>,
        evento: &EventoBusqueda,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoBusqueda::Abrir { ruta, rango } => {
                self.abrir(ruta.clone(), Destino::Bytes(rango.clone()), window, cx);
            }
            EventoBusqueda::Reemplazar { patron, nuevo, rutas, cambios } => {
                self.reemplazar(patron, nuevo.clone(), rutas.clone(), *cambios, window, cx);
            }
        }
    }

    fn reemplazar(
        &mut self,
        patron: &Patron,
        nuevo: String,
        rutas: Vec<PathBuf>,
        cambios: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().busqueda;
        let titulo = rellenar(textos.reemplazar_titulo, &[("n", &cambios.to_string())]);
        let detalle =
            rellenar(textos.reemplazar_detalle, &[("archivos", &rutas.len().to_string())]);
        let opciones = vec![(textos.todos, ButtonVariant::Primary)];
        let respuesta = preguntar(titulo, detalle, opciones, window, cx);
        let (patron, documentos) = (patron.clone(), self.servicios.documentos.clone());
        cx.spawn_in(window, async move |este, cx| {
            if respuesta.await.is_none() {
                return;
            }
            let abiertos = este.update_in(cx, |este, window, cx| {
                let mut hechos = 0;
                let mut cerrados = vec![];
                for ruta in rutas {
                    let Some((panel, i)) = este.lugar(&ruta, cx) else {
                        cerrados.push(ruta);
                        continue;
                    };
                    let archivo = este.paneles[panel].pestañas[i].archivo.clone();
                    hechos +=
                        archivo.update(cx, |a, cx| a.reemplazar_todo(&patron, &nuevo, window, cx));
                }
                (hechos, cerrados)
            });
            let Ok((hechos, cerrados)) = abiertos else { return };
            let (hechos, fallidos) = smol::unblock(move || {
                let mut fallidos = vec![];
                let total = cerrados.iter().fold(hechos, |total, ruta| {
                    match documentos.reemplazar(ruta, &patron, &nuevo) {
                        Ok(n) => total + n,
                        Err(fallo) => {
                            log::warn!("Reemplazo en {}: {fallo}", ruta.display());
                            fallidos.push(nombre(ruta));
                            total
                        }
                    }
                });
                (total, fallidos)
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                let (n, lista) = (hechos.to_string(), fallidos.join(", "));
                let aviso = if fallidos.is_empty() {
                    Notification::success(rellenar(textos.reemplazados, &[("n", &n)]))
                } else {
                    let datos = [("n", n.as_str()), ("lista", &lista)];
                    Notification::warning(rellenar(textos.con_fallos, &datos)).autohide(false)
                };
                window.push_notification(aviso, cx);
                este.busqueda.update(cx, |b, cx| b.buscar(cx));
            });
        })
        .detach();
    }

    fn a_la_vista(&self, lateral: Lateral) -> bool {
        self.lateral == lateral && !self.lateral_oculto
    }

    fn ver_lateral(&mut self, lateral: Lateral, cx: &mut Context<Self>) {
        self.lateral = lateral;
        self.lateral_oculto = false;
        cx.notify();
    }

    fn buscar_en_proyecto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Busqueda, cx);
        let elegido = self.activo().and_then(|a| a.read(cx).seleccionado(cx));
        let campo = self.busqueda.read(cx).campo.clone();
        campo.update(cx, |campo, cx| campo.enfocar(elegido, window, cx));
        cx.notify();
    }

    // Paleta ------------------------------------------------------------------------------

    fn abrir_paleta(&mut self, inicio: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let raiz = self.raiz.clone();
        let paleta = cx.new(|cx| Paleta::nueva(inicio, raiz.clone(), window, cx));
        let suscripcion = cx.subscribe_in(&paleta, window, |este, _, evento, window, cx| {
            este.paleta = None;
            este.enfocar(window, cx);
            cx.notify();
            match evento {
                EventoPaleta::Abrir(ruta) => {
                    este.abrir(ruta.clone(), Destino::Ninguno, window, cx);
                }
                EventoPaleta::Accion(accion) => window.dispatch_action(accion.boxed_clone(), cx),
                EventoPaleta::Linea(n) => {
                    if let Some(archivo) = este.activo().cloned() {
                        archivo.update(cx, |a, cx| a.ir_a(*n, window, cx));
                    }
                }
                EventoPaleta::Cerrar => {}
            }
        });
        let (buscador, destino) = (self.servicios.buscador.clone(), paleta.downgrade());
        cx.spawn(async move |_, cx| {
            let archivos =
                smol::unblock(move || buscador.archivos(&raiz, &Cancelacion::default())).await;
            _ = destino.update(cx, |paleta, cx| paleta.poner_archivos(archivos, cx));
        })
        .detach();
        self.paleta = Some((paleta, suscripcion));
        cx.notify();
    }

    fn cerrar_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta = None;
        self.enfocar(window, cx);
        cx.notify();
    }

    // Confianza ---------------------------------------------------------------------------

    fn al_usar_dependencias(
        &mut self,
        _: &Entity<Dependencias>,
        evento: &EventoDependencias,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            // El analizador trabaja con el Python y los paquetes del entorno.
            EventoDependencias::Cambiado if self.de_confianza => {
                self.python.update(cx, |python, cx| python.iniciar(cx));
            }
            EventoDependencias::Cambiado => {}
            EventoDependencias::PedirConfianza => self.preguntar_confianza(window, cx).detach(),
            EventoDependencias::Salir => self.enfocar(window, cx),
        }
    }

    /// Pregunta y devuelve si el proyecto quedó como de confianza.
    fn preguntar_confianza(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let textos = &t().proyecto;
        let opciones = vec![
            (textos.confiar, ButtonVariant::Primary),
            (textos.no_confiar, ButtonVariant::Secondary),
        ];
        let (titulo, detalle) = (textos.confiar_titulo.into(), textos.confiar_detalle.into());
        let respuesta = preguntar(titulo, detalle, opciones, window, cx);
        let (confianza, raiz) = (self.servicios.confianza.clone(), self.raiz.clone());
        cx.spawn(async move |este, cx| {
            let Some(opcion) = respuesta.await else { return false };
            let confiar = opcion == 0;
            let resultado = smol::unblock(move || confianza.cambiar(&raiz, confiar)).await;
            let cambiada = resultado.is_ok();
            _ = este.update(cx, |este, cx| {
                match resultado {
                    Ok(()) => este.cambiar_confianza(confiar, cx),
                    Err(fallo) => este.avisar(mensajes::disco(&fallo), cx),
                }
                cx.notify();
            });
            confiar && cambiada
        })
    }

    // Sesión ------------------------------------------------------------------------------

    fn restaurar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (servicios, raiz) = (self.servicios.clone(), self.raiz.clone());
        cx.spawn_in(window, async move |este, cx| {
            let (sesion, documentos, respaldos, configuraciones, depuracion, de_confianza) =
                smol::unblock(move || {
                    let sesion = servicios.sesiones.cargar(&raiz);
                    // Lo que ya no se puede abrir se omite sin molestar.
                    let documentos: Vec<Vec<_>> = sesion
                        .paneles
                        .iter()
                        .map(|p| {
                            let abrir =
                                |a: &ArchivoSesion| servicios.documentos.abrir(&a.ruta).ok();
                            p.archivos.iter().map(abrir).collect()
                        })
                        .collect();
                    let respaldos: Vec<_> = servicios
                        .sesiones
                        .respaldos(&raiz)
                        .into_iter()
                        .map(|respaldo| {
                            let documento = servicios.documentos.abrir(&respaldo.ruta).ok();
                            (respaldo, documento)
                        })
                        .collect();
                    let configuraciones = servicios.configuraciones.configuraciones(&raiz);
                    let depuracion = servicios.depuracion.cargar_depuracion(&raiz);
                    let de_confianza = servicios.confianza.es_de_confianza(&raiz);
                    (sesion, documentos, respaldos, configuraciones, depuracion, de_confianza)
                })
                .await;
            _ = este.update_in(cx, |este, window, cx| {
                este.configuraciones = configuraciones;
                este.pruebas.update(cx, |p, _| p.marco = depuracion.marco);
                este.depuracion_guardada = depuracion.clone();
                este.depuracion.update(cx, |d, cx| d.restaurar(depuracion, cx));
                este.dependencias.update(cx, |d, cx| d.leer(cx));
                este.variables.update(cx, |v, cx| v.leer(cx));
                este.django.update(cx, |d, cx| d.releer(cx));
                este.cambiar_confianza(de_confianza, cx);
                este.aplicar_sesion(sesion, documentos, window, cx);
                este.recuperar(respaldos, window, cx);
                este.restaurada = true;
                este.avisar_sin_analisis(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn aplicar_sesion(
        &mut self,
        sesion: Sesion,
        documentos: Vec<Vec<Option<Documento>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.lateral_oculto = sesion.lateral_oculto;
        self.ancho_lateral =
            sesion.ancho_lateral.filter(|a| (150. ..=800.).contains(a)).unwrap_or(ANCHO_LATERAL);
        self.arbol.update(cx, |arbol, cx| arbol.restaurar(sesion.carpetas_abiertas, cx));
        // Si el usuario ya abrió algo mientras se leía la sesión, manda lo suyo.
        if self.archivos().next().is_some() {
            return;
        }
        self.paneles.clear();
        for (panel, documentos) in sesion.paneles.into_iter().zip(documentos) {
            self.paneles.push(Panel::default());
            let n = self.paneles.len() - 1;
            let mut activa = 0;
            for (i, (archivo, documento)) in panel.archivos.into_iter().zip(documentos).enumerate()
            {
                let Some(documento) = documento else { continue };
                if self.lugar(&documento.ruta, cx).is_some() {
                    continue;
                }
                let j = self.agregar(n, documento, window, cx);
                self.paneles[n].activa = j;
                let entidad = self.paneles[n].pestañas[j].archivo.clone();
                entidad.update(cx, |a, cx| a.restaurar(&archivo, cx));
                if i == panel.activo {
                    activa = j;
                }
            }
            self.paneles[n].activa = activa;
        }
        if self.paneles.is_empty() {
            self.paneles.push(Panel::default());
        }
        self.panel_activo = sesion.panel_activo.min(self.paneles.len() - 1);
        self.quitar_paneles_vacios();
        if self.activo().is_some() {
            self.enfocar(window, cx);
        }
        self.al_cambiar_activo(window, cx);
    }

    /// Recupera lo que quedó sin guardar en un cierre inesperado.
    fn recuperar(
        &mut self,
        respaldos: Vec<(Respaldo, Option<Documento>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut recuperados = false;
        for (respaldo, documento) in respaldos {
            let (panel, i) = self.lugar(&respaldo.ruta, cx).unwrap_or_else(|| {
                // El archivo ya no está: se conserva el texto para volver a guardarlo.
                let documento = documento.unwrap_or_else(|| Documento {
                    ruta: respaldo.ruta.clone(),
                    formato: Formato::default(),
                    guardado: "".into(),
                    huella: None,
                });
                (self.panel_activo, self.agregar(self.panel_activo, documento, window, cx))
            });
            let archivo = self.paneles[panel].pestañas[i].archivo.clone();
            archivo.update(cx, |a, cx| a.recuperar(&respaldo, window, cx));
            recuperados |= archivo.read(cx).sucio;
        }
        if recuperados {
            self.al_cambiar_activo(window, cx);
            window
                .push_notification(Notification::info(t().proyecto.recuperado).autohide(false), cx);
        }
    }

    fn sesion(&self, cx: &App) -> Sesion {
        Sesion {
            paneles: self
                .paneles
                .iter()
                .map(|p| PanelSesion {
                    archivos: p.pestañas.iter().map(|x| x.archivo.read(cx).sesion(cx)).collect(),
                    activo: p.activa,
                })
                .collect(),
            panel_activo: self.panel_activo,
            carpetas_abiertas: self.arbol.read(cx).carpetas_abiertas(),
            lateral_oculto: self.lateral_oculto,
            ancho_lateral: Some(self.ancho_lateral),
        }
    }

    fn datos_de_depuracion(&self, cx: &App) -> DatosDepuracion {
        DatosDepuracion { marco: self.pruebas.read(cx).marco, ..self.depuracion.read(cx).datos() }
    }

    fn guardar_sesion(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if !self.restaurada {
            return Task::ready(());
        }
        let (almacen, sesion) = (self.almacen.clone(), self.sesion(cx));
        // La sesión cambia con cada movimiento del cursor; esto, casi nunca.
        let depuracion = self.datos_de_depuracion(cx);
        let depuracion = (depuracion != self.depuracion_guardada).then(|| {
            self.depuracion_guardada = depuracion.clone();
            (self.servicios.depuracion.clone(), depuracion)
        });
        cx.background_spawn(smol::unblock(move || {
            let proyecto = &almacen.proyecto;
            let de_depuracion =
                depuracion.map_or(Ok(()), |(a, datos)| a.guardar_depuracion(proyecto, &datos));
            for guardada in [almacen.sesiones.guardar(proyecto, &sesion), de_depuracion] {
                if let Err(fallo) = guardada {
                    log::warn!(target: "codia", "Sesión sin guardar: {fallo}");
                }
            }
        }))
    }

    fn programar_sesion(&mut self, cx: &mut Context<Self>) {
        if !self.restaurada || self.sesion_programada || self.cerrando {
            return;
        }
        self.sesion_programada = true;
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(PAUSA_SESION).await;
            let guardar = este.update(cx, |este, cx| {
                este.sesion_programada = false;
                if este.cerrando { Task::ready(()) } else { este.guardar_sesion(cx) }
            });
            if let Ok(guardar) = guardar {
                guardar.await;
            }
        })
        .detach();
    }

    /// Línea y columna del cursor, empezando en 1, y cuántos caracteres hay seleccionados.
    fn posicion(archivo: &Archivo, cx: &App) -> (usize, usize, usize) {
        let editor = archivo.editor.read(cx);
        let texto = editor.text();
        let linea = editor.cursor_position().line as usize;
        let inicio = texto.line_start_offset(linea);
        let contar = |rango: Range<usize>| texto.slice(rango).chars().count();
        let columna = contar(inicio..editor.cursor().max(inicio));
        let elegidos = editor.selections().into_iter().map(|(r, _)| contar(r)).sum();
        (linea + 1, columna + 1, elegidos)
    }
}
