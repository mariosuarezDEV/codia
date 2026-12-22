//! Panel con los cambios del proyecto según Git.

use std::{collections::VecDeque, path::PathBuf, time::Duration};

use codia_aplicacion::{
    Cancelacion, CausaGit, FalloGit, HalladoGit, OrdenGit, Repositorio, Union, Versiones,
};
use codia_dominio::{
    CambioGit, ClaseCambio, EstadoGit, OperacionGit, es_nombre_de_rama, lleva_contraseña,
    quedan_marcas,
};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        input::{InputEvent, Textarea, TextareaState},
        tooltip::Tooltip,
        v_flex,
    },
    prelude::*,
    *,
};

use super::{
    filas::{FILA, Filas, suave},
    progreso::{Fallo, Progreso},
};
use crate::{
    acciones::{CambiarRama, ConsultarServidor, EnviarCambios, RecibirCambios, Volver},
    dialogos::{elegir, pedir_texto, preguntar},
    mensajes,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
};

const DESCARGA: &str = "https://git-scm.com/downloads/win";
/// Los cambios suelen llegar varios seguidos: se leen una sola vez.
const PAUSA: Duration = Duration::from_millis(150);
/// Archivos que se nombran al pedir permiso para descartarlos.
const NOMBRADOS: usize = 10;

pub enum EventoGit {
    /// Se volvió a leer el repositorio.
    Leido,
    Ver(CambioGit, Grupo),
    Abrir(PathBuf),
    /// Hay que guardar los archivos abiertos antes de hacerlo.
    Pedir(Pedido),
    PedirConfianza,
    Salir,
}

/// Lo que solo se hace con todo guardado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pedido {
    Confirmar,
    Recibir,
    /// Cambia los archivos por los de otra rama u otro momento.
    Mover(OrdenGit),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grupo {
    Conflictos,
    Preparados,
    Pendientes,
}

impl Grupo {
    pub fn nombre(self) -> &'static str {
        let textos = &t().git;
        match self {
            Self::Conflictos => textos.conflictos,
            Self::Preparados => textos.preparados,
            Self::Pendientes => textos.pendientes,
        }
    }

    fn cambios(self, estado: &EstadoGit) -> Vec<CambioGit> {
        match self {
            Self::Conflictos => estado.conflictos().cloned().collect(),
            Self::Preparados => estado.preparados().cloned().collect(),
            Self::Pendientes => estado.pendientes().cloned().collect(),
        }
    }
}

enum Fila {
    Grupo(Grupo, usize),
    Cambio(Grupo, CambioGit),
}

/// Nombre de un archivo y su carpeta, de una ruta de Git.
pub fn separar_ruta(ruta: &str) -> (&str, &str) {
    let ruta = ruta.trim_end_matches('/');
    ruta.rsplit_once('/').map_or((ruta, ""), |(carpeta, nombre)| (nombre, carpeta))
}

/// Letra, color y explicación de un cambio.
fn aspecto(clase: ClaseCambio) -> (&'static str, Hsla, &'static str) {
    let textos = &t().git;
    match clase {
        ClaseCambio::Modificado => (textos.letra_modificado, tema::aviso(), textos.modificado),
        ClaseCambio::Agregado => (textos.letra_agregado, tema::exito(), textos.agregado),
        ClaseCambio::Eliminado => (textos.letra_eliminado, tema::peligro(), textos.eliminado),
        ClaseCambio::Renombrado => (textos.letra_renombrado, tema::acento(), textos.renombrado),
        ClaseCambio::Copiado => (textos.letra_copiado, tema::acento(), textos.copiado),
        ClaseCambio::Tipo => (textos.letra_tipo, tema::aviso(), textos.tipo),
        ClaseCambio::SinSeguir => (textos.letra_nuevo, tema::exito(), textos.nuevo),
    }
}

fn nombre_de(operacion: OperacionGit) -> &'static str {
    let textos = &t().git;
    match operacion {
        OperacionGit::Fusion => textos.fusion,
        OperacionGit::CambioDeBase => textos.cambio_de_base,
        OperacionGit::Seleccion => textos.seleccion,
        OperacionGit::Reversion => textos.reversion,
    }
}

impl From<FalloGit> for Fallo {
    fn from(fallo: FalloGit) -> Self {
        let texto = mensajes::git(&fallo);
        let salida = match fallo {
            FalloGit::Error { salida, .. } => salida,
            _ => String::new(),
        };
        Self { texto, salida }
    }
}

/// Dónde se trabaja, cómo está, a quién avisar y cómo saber si se canceló.
struct Trabajo<'a> {
    repositorio: &'a Repositorio,
    estado: &'a EstadoGit,
    avisar: &'a dyn Fn(&str),
    cancelacion: &'a Cancelacion,
}

impl Trabajo<'_> {
    fn ejecutar(&self, versiones: &Versiones, orden: &OrdenGit) -> Result<(), FalloGit> {
        versiones.git.ejecutar(self.repositorio, orden, self.avisar, self.cancelacion)
    }
}

pub struct PanelGit {
    servicios: Servicios,
    raiz: PathBuf,
    de_confianza: bool,
    hallado: Option<HalladoGit>,
    /// Por qué no se pudo leer el repositorio.
    ilegible: Option<Fallo>,
    leyendo: bool,
    /// Algo cambió mientras se leía.
    repetir: bool,
    mensaje: Entity<TextareaState>,
    enmendar: bool,
    /// Mensaje que se cargó al enmendar, para quitarlo si el usuario se arrepiente sin tocarlo.
    anterior: String,
    progreso: Progreso,
    /// Órdenes breves que esperan a que termine la anterior.
    cola: VecDeque<OrdenGit>,
    filas: Vec<Fila>,
    recorrido: Filas,
    /// Avisa de los cambios de Git cuando sus datos están fuera del proyecto.
    vigilancia: Option<(PathBuf, Task<()>)>,
    _mensaje: Subscription,
}

impl EventEmitter<EventoGit> for PanelGit {}

impl Focusable for PanelGit {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.recorrido.foco.clone()
    }
}

impl PanelGit {
    pub fn nuevo(
        servicios: Servicios,
        raiz: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mensaje = cx.new(|cx| {
            TextareaState::new(window, cx).auto_grow(2, 8).placeholder(t().git.mensaje_ejemplo)
        });
        Self {
            _mensaje: cx.subscribe(&mensaje, |_, _, evento, cx| match evento {
                InputEvent::PressEnter { secondary: true, .. } => {
                    cx.emit(EventoGit::Pedir(Pedido::Confirmar));
                }
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            servicios,
            raiz,
            de_confianza: false,
            hallado: None,
            ilegible: None,
            leyendo: false,
            repetir: false,
            mensaje,
            enmendar: false,
            anterior: String::new(),
            progreso: Progreso::default(),
            cola: VecDeque::new(),
            filas: vec![],
            recorrido: Filas::nuevas(cx),
            vigilancia: None,
        }
    }

    pub fn repositorio(&self) -> Option<(&Repositorio, &EstadoGit)> {
        match &self.hallado {
            Some(HalladoGit::Hallado(repositorio, estado)) => Some((repositorio, estado)),
            _ => None,
        }
    }

    fn progreso(&mut self) -> &mut Progreso {
        &mut self.progreso
    }

    // Leer --------------------------------------------------------------------------------

    /// La configuración de un repositorio puede ejecutar programas: sin confianza no se usa Git.
    pub fn confiar(&mut self, confiar: bool, cx: &mut Context<Self>) {
        self.de_confianza = confiar;
        if confiar {
            self.leer(cx);
        } else {
            self.vigilancia = None;
            self.usar(None, cx);
        }
    }

    pub fn leer(&mut self, cx: &mut Context<Self>) {
        // Al terminar una operación se lee siempre.
        if !self.de_confianza || self.progreso.ocupado() {
            return;
        }
        if self.leyendo {
            self.repetir = true;
            return;
        }
        self.leyendo = true;
        let (git, raiz) = (self.servicios.versiones.git.clone(), self.raiz.clone());
        cx.spawn(async move |este, cx| {
            loop {
                let (git, raiz) = (git.clone(), raiz.clone());
                let hallado = smol::unblock(move || git.leer(&raiz)).await;
                let repetir = este.update(cx, |este, cx| {
                    este.leyendo = std::mem::take(&mut este.repetir);
                    este.al_leer(hallado, cx);
                    este.leyendo
                });
                if !repetir.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(PAUSA).await;
            }
        })
        .detach();
    }

    /// Lee el repositorio y avisa al terminar, para decidir con lo que hay justo ahora.
    pub fn releer(&self, cx: &mut Context<Self>) -> Task<()> {
        let (git, raiz) = (self.servicios.versiones.git.clone(), self.raiz.clone());
        cx.spawn(async move |este, cx| {
            let hallado = smol::unblock(move || git.leer(&raiz)).await;
            _ = este.update(cx, |este, cx| este.al_leer(hallado, cx));
        })
    }

    fn al_leer(&mut self, hallado: Result<HalladoGit, FalloGit>, cx: &mut Context<Self>) {
        // Se pudo quitar la confianza, o empezar una operación que leerá al terminar.
        if !self.de_confianza || self.progreso.ocupado() {
            return;
        }
        match hallado {
            Ok(hallado) => self.usar(Some(hallado), cx),
            Err(fallo) => {
                self.usar(None, cx);
                self.ilegible = Some(fallo.into());
            }
        }
    }

    fn usar(&mut self, hallado: Option<HalladoGit>, cx: &mut Context<Self>) {
        self.ilegible = None;
        if self.hallado != hallado {
            self.hallado = hallado;
            self.ordenar(cx);
            self.vigilar(cx);
        }
        cx.emit(EventoGit::Leido);
        cx.notify();
    }

    fn ordenar(&mut self, cx: &mut Context<Self>) {
        self.filas.clear();
        if let Some(HalladoGit::Hallado(_, estado)) = &self.hallado {
            for grupo in [Grupo::Conflictos, Grupo::Preparados, Grupo::Pendientes] {
                let cambios = grupo.cambios(estado);
                if !cambios.is_empty() {
                    self.filas.push(Fila::Grupo(grupo, cambios.len()));
                    self.filas.extend(cambios.into_iter().map(|c| Fila::Cambio(grupo, c)));
                }
            }
        }
        self.recorrido.ajustar(self.filas.len());
        cx.notify();
    }

    /// Lo que hay dentro del proyecto ya se vigila; esto es para un repositorio que lo contiene.
    fn vigilar(&mut self, cx: &mut Context<Self>) {
        let interna = self.repositorio().map(|(r, _)| r.interna.clone());
        let interna = interna.filter(|i| !i.starts_with(&self.raiz));
        if self.vigilancia.as_ref().map(|(ruta, _)| ruta) == interna.as_ref() {
            return;
        }
        self.vigilancia = interna.map(|interna| {
            let (vigilante, carpeta) = (self.servicios.vigilante.clone(), interna.clone());
            let tarea = cx.spawn(async move |este, cx| {
                let (enviar, recibir) = smol::channel::unbounded();
                let avisar = Box::new(move |_| _ = enviar.try_send(()));
                // Sin avisos, el estado se lee igual al volver a la ventana.
                let Ok(_vigilancia) =
                    smol::unblock(move || vigilante.vigilar(&carpeta, avisar)).await
                else {
                    return;
                };
                while recibir.recv().await.is_ok() {
                    if este.update(cx, |este, cx| este.leer(cx)).is_err() {
                        return;
                    }
                }
            });
            (interna, tarea)
        });
    }

    // Operaciones -------------------------------------------------------------------------

    /// Hace un trabajo con Git sin detener la interfaz y vuelve a leer el repositorio.
    /// `despues` recibe el resultado y devuelve lo que haya que explicar.
    fn operar(
        &mut self,
        titulo: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        trabajo: impl FnOnce(&Versiones, Trabajo) -> Result<(), FalloGit> + Send + 'static,
        despues: impl FnOnce(
            &mut Self,
            Result<(), FalloGit>,
            &mut Window,
            &mut Context<Self>,
        ) -> Result<(), FalloGit>
        + 'static,
    ) {
        let Some((repositorio, estado)) = self.repositorio() else { return };
        if self.progreso.ocupado() {
            return;
        }
        let (repositorio, estado) = (repositorio.clone(), estado.clone());
        let (cancelacion, enviar) = self.progreso.empezar(titulo.to_owned(), Self::progreso, cx);
        let (versiones, raiz) = (self.servicios.versiones.clone(), self.raiz.clone());
        cx.spawn_in(window, async move |este, cx| {
            let (resultado, hallado) = smol::unblock(move || {
                let avisar = |linea: &str| _ = enviar.try_send(linea.to_owned());
                let resultado = trabajo(
                    &versiones,
                    Trabajo {
                        repositorio: &repositorio,
                        estado: &estado,
                        avisar: &avisar,
                        cancelacion: &cancelacion,
                    },
                );
                (resultado, versiones.git.leer(&raiz))
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                este.progreso.terminar(None);
                este.al_leer(hallado, cx);
                if let Err(fallo) = despues(este, resultado, window, cx) {
                    este.cola.clear();
                    este.progreso.fallo = Some(fallo.into());
                }
                cx.notify();
                if let Some(orden) = este.cola.pop_front() {
                    este.ordenar_breve(orden, window, cx);
                }
            });
        })
        .detach();
    }

    /// Como `operar`, cuando basta con explicar el fallo.
    fn mandar(
        &mut self,
        titulo: &str,
        orden: OrdenGit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trabajo =
            move |versiones: &Versiones, trabajo: Trabajo| trabajo.ejecutar(versiones, &orden);
        self.operar(titulo, window, cx, trabajo, |_, resultado, _, _| resultado);
    }

    /// Preparar varios archivos seguidos no pierde ningún clic: se hacen por turnos.
    fn ordenar_breve(&mut self, orden: OrdenGit, window: &mut Window, cx: &mut Context<Self>) {
        if self.progreso.ocupado() {
            self.cola.push_back(orden);
        } else {
            self.mandar(t().git.preparando, orden, window, cx);
        }
    }

    pub fn iniciar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (git, raiz) = (self.servicios.versiones.git.clone(), self.raiz.clone());
        cx.spawn_in(window, async move |este, cx| {
            let iniciado = smol::unblock(move || git.iniciar(&raiz)).await;
            _ = este.update(cx, |este, cx| {
                este.progreso.fallo = iniciado.err().map(Fallo::from);
                este.leer(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn alternar(
        &mut self,
        cambio: &CambioGit,
        grupo: Grupo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match grupo {
            Grupo::Preparados => {
                self.ordenar_breve(OrdenGit::NoPreparar(cambio.rutas()), window, cx);
            }
            Grupo::Pendientes => {
                // El nombre anterior ya no existe: solo hay que preparar el de ahora.
                self.ordenar_breve(OrdenGit::Preparar(vec![cambio.ruta.clone()]), window, cx);
            }
            Grupo::Conflictos => self.dar_por_resuelto(cambio.clone(), window, cx),
        }
    }

    /// Preparar un archivo con marcas las confirmaría dentro del código.
    fn dar_por_resuelto(&mut self, cambio: CambioGit, window: &mut Window, cx: &mut Context<Self>) {
        let Some((repositorio, _)) = self.repositorio() else { return };
        let (ruta, documentos) =
            (repositorio.en_disco(&cambio.ruta), self.servicios.documentos.clone());
        cx.spawn_in(window, async move |este, cx| {
            let con_marcas = smol::unblock(move || {
                documentos.abrir(&ruta).is_ok_and(|d| quedan_marcas(&d.guardado))
            })
            .await;
            if con_marcas {
                let textos = &t().git;
                let titulo = rellenar(textos.marcas_titulo, &[("nombre", &cambio.ruta)]);
                let opciones = vec![(textos.dar_por_resuelto, ButtonVariant::Danger)];
                let Ok(respuesta) = cx.update(|window, cx| {
                    preguntar(titulo, textos.marcas_detalle.into(), opciones, window, cx)
                }) else {
                    return;
                };
                if respuesta.await.is_none() {
                    return;
                }
            }
            _ = este.update_in(cx, |este, window, cx| {
                este.ordenar_breve(OrdenGit::Preparar(vec![cambio.ruta]), window, cx);
            });
        })
        .detach();
    }

    /// Escribe el archivo sin marcas y lo da por resuelto.
    pub fn resolver(
        &mut self,
        cambio: CambioGit,
        texto: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let documentos = self.servicios.documentos.clone();
        self.operar(
            t().git.preparando,
            window,
            cx,
            move |versiones, trabajo| {
                let ruta = trabajo.repositorio.en_disco(&cambio.ruta);
                let guardado =
                    documentos.abrir(&ruta).map_err(|fallo| mensajes::abrir(&fallo, &cambio.ruta));
                let guardado = guardado.and_then(|documento| {
                    let guardado = documentos.guardar(&documento, &texto, false);
                    guardado.map_err(|fallo| mensajes::guardar(&fallo, &cambio.ruta))
                });
                guardado
                    .map_err(|salida| FalloGit::Error { causa: CausaGit::Desconocida, salida })?;
                trabajo.ejecutar(versiones, &OrdenGit::Preparar(vec![cambio.ruta]))
            },
            |_, resultado, _, _| resultado,
        );
    }

    fn todo(&mut self, grupo: Grupo, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, estado)) = self.repositorio() else { return };
        let cambios = grupo.cambios(estado);
        let orden = match grupo {
            Grupo::Preparados => {
                OrdenGit::NoPreparar(cambios.iter().flat_map(CambioGit::rutas).collect())
            }
            // Sin los conflictos: esos se preparan de uno en uno.
            _ => OrdenGit::Preparar(cambios.into_iter().map(|c| c.ruta).collect()),
        };
        self.ordenar_breve(orden, window, cx);
    }

    /// Pregunta antes de quitar cambios: es lo único que podría perder trabajo.
    fn descartar(&mut self, cambios: Vec<CambioGit>, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        let titulo = match cambios.as_slice() {
            [] => return,
            [uno] => rellenar(textos.descartar_titulo, &[("nombre", separar_ruta(&uno.ruta).0)]),
            varios => rellenar(textos.descartar_varios, &[("n", &varios.len().to_string())]),
        };
        let mut detalle = textos.descartar_detalle.to_owned();
        if cambios.len() > 1 {
            let nombres: Vec<_> = cambios.iter().take(NOMBRADOS).map(|c| c.ruta.as_str()).collect();
            let mas = if cambios.len() > NOMBRADOS { "…" } else { "" };
            detalle = format!("{}{mas}\n\n{detalle}", nombres.join("\n"));
        }
        let opciones = vec![(textos.descartar, ButtonVariant::Danger)];
        let respuesta = preguntar(titulo, detalle, opciones, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            if respuesta.await.is_none() {
                return;
            }
            _ = este.update_in(cx, |este, window, cx| {
                este.operar(
                    t().git.descartando,
                    window,
                    cx,
                    move |versiones, Trabajo { repositorio, cancelacion, .. }| {
                        versiones.descartar(repositorio, &cambios, cancelacion)
                    },
                    |_, resultado, _, _| resultado,
                );
            });
        })
        .detach();
    }

    // Confirmar ---------------------------------------------------------------------------

    /// Cambiar la última confirmación empieza por su mensaje.
    fn usar_enmienda(&mut self, enmendar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.enmendar = enmendar;
        let escrito = self.mensaje.read(cx).value().to_string();
        if !enmendar {
            if escrito == self.anterior {
                self.mensaje.update(cx, |m, cx| m.set_value("", window, cx));
            }
            return cx.notify();
        }
        cx.notify();
        let Some((repositorio, _)) = self.repositorio() else { return };
        let (git, repositorio) = (self.servicios.versiones.git.clone(), repositorio.clone());
        cx.spawn_in(window, async move |este, cx| {
            let Ok(ultimo) = smol::unblock(move || git.ultimo_mensaje(&repositorio)).await else {
                return;
            };
            _ = este.update_in(cx, |este, window, cx| {
                if este.enmendar && este.mensaje.read(cx).value().trim().is_empty() {
                    este.anterior.clone_from(&ultimo);
                    este.mensaje.update(cx, |m, cx| m.set_value(ultimo, window, cx));
                }
            });
        })
        .detach();
    }

    fn confirmar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        let mensaje = self.mensaje.read(cx).value().trim().to_owned();
        let enmendar = self.enmendar;
        let Some((repositorio, estado)) = self.repositorio() else { return };
        let falta = if estado.conflictos().next().is_some() {
            Some(textos.antes_resuelve)
        } else if !enmendar && estado.cambios.is_empty() {
            Some(textos.nada_que_confirmar)
        } else if mensaje.is_empty() {
            self.mensaje.focus_handle(cx).focus(window, cx);
            Some(textos.falta_mensaje)
        } else {
            None
        };
        // Lo que ya está en el servidor también lo tienen otras personas.
        let compartida = enmendar && estado.remota.is_some() && estado.delante == 0;
        let (git, repositorio) = (self.servicios.versiones.git.clone(), repositorio.clone());
        if falta.is_some() {
            self.progreso.fallo = None;
            self.progreso.nota = falta.map(str::to_owned);
            return cx.notify();
        }
        cx.spawn_in(window, async move |este, cx| {
            if compartida {
                let opciones = vec![(textos.cambiar_igual, ButtonVariant::Danger)];
                let Ok(respuesta) = cx.update(|window, cx| {
                    let (titulo, detalle) = (textos.compartida_titulo, textos.compartida_detalle);
                    preguntar(titulo.into(), detalle.into(), opciones, window, cx)
                }) else {
                    return;
                };
                if respuesta.await.is_none() {
                    return;
                }
            }
            let identidad = if smol::unblock(move || git.hay_identidad(&repositorio)).await {
                None
            } else {
                let Some(identidad) = pedir_identidad(cx).await else { return };
                Some(identidad)
            };
            _ = este.update_in(cx, |este, window, cx| {
                este.enviar_confirmacion(mensaje, enmendar, identidad, window, cx);
            });
        })
        .detach();
    }

    fn enviar_confirmacion(
        &mut self,
        mensaje: String,
        enmendar: bool,
        identidad: Option<OrdenGit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.operar(
            t().git.confirmando,
            window,
            cx,
            move |versiones, trabajo| {
                if let Some(identidad) = identidad {
                    trabajo.ejecutar(versiones, &identidad)?;
                }
                let Trabajo { repositorio, estado, avisar, cancelacion } = trabajo;
                versiones.confirmar(repositorio, estado, mensaje, enmendar, avisar, cancelacion)
            },
            |este, resultado, window, cx| {
                resultado?;
                este.enmendar = false;
                este.anterior.clear();
                este.mensaje.update(cx, |m, cx| m.set_value("", window, cx));
                este.progreso.nota = Some(t().git.confirmado.into());
                Ok(())
            },
        );
    }

    // Servidor ----------------------------------------------------------------------------

    pub fn consultar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, estado)) = self.repositorio() else { return };
        if estado.remotos.is_empty() {
            self.progreso.nota = Some(t().git.sin_servidor.into());
            return cx.notify();
        }
        self.mandar(t().git.consultando, OrdenGit::Consultar, window, cx);
    }

    fn recibir(&mut self, union: Option<Union>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, estado)) = self.repositorio() else { return };
        if estado.remota.is_none() {
            self.progreso.nota = Some(t().git.sin_remota.into());
            return cx.notify();
        }
        let orden = OrdenGit::Recibir(union);
        self.operar(
            t().git.recibiendo,
            window,
            cx,
            move |versiones, trabajo| trabajo.ejecutar(versiones, &orden),
            |este, resultado, window, cx| {
                if let Err(FalloGit::Error { causa: CausaGit::Divergente, .. }) = resultado {
                    este.elegir_union(window, cx);
                    return Ok(());
                }
                resultado?;
                este.progreso.nota = Some(t().git.recibido.into());
                Ok(())
            },
        );
    }

    /// Las dos ramas avanzaron y la configuración de Git no dice cómo juntarlas.
    fn elegir_union(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        let opciones = vec![
            (textos.unir_fusion, ButtonVariant::Primary),
            (textos.unir_base, ButtonVariant::Secondary),
        ];
        let (titulo, detalle) = (textos.unir_titulo.into(), textos.unir_detalle.into());
        let respuesta = preguntar(titulo, detalle, opciones, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let union = match respuesta.await {
                Some(0) => Union::Fusion,
                Some(_) => Union::CambioDeBase,
                None => return,
            };
            _ = este.update_in(cx, |este, window, cx| este.recibir(Some(union), window, cx));
        })
        .detach();
    }

    pub fn enviar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        let Some((_, estado)) = self.repositorio() else { return };
        let nota = if estado.rama.is_none() {
            Some(textos.sin_rama)
        } else if estado.confirmacion.is_none() {
            Some(textos.sin_confirmaciones)
        } else {
            None
        };
        let sin_servidor = estado.remotos.is_empty();
        if nota.is_some() {
            self.progreso.nota = nota.map(str::to_owned);
            return cx.notify();
        }
        if !sin_servidor {
            return self.mandar_al_servidor(None, window, cx);
        }
        let validar = |texto: &str| {
            if texto.is_empty() || texto.starts_with('-') || texto.contains(char::is_whitespace) {
                Some(t().git.direccion_invalida)
            } else {
                lleva_contraseña(texto).then_some(t().git.direccion_con_clave)
            }
        };
        let (titulo, aceptar) = (textos.direccion_titulo.into(), textos.enviar);
        let respuesta = pedir_texto(titulo, String::new(), validar, aceptar, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let Some(direccion) = respuesta.await else { return };
            _ = este.update_in(cx, |este, window, cx| {
                este.mandar_al_servidor(Some(direccion), window, cx);
            });
        })
        .detach();
    }

    fn mandar_al_servidor(
        &mut self,
        direccion: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.operar(
            t().git.enviando,
            window,
            cx,
            move |versiones, trabajo| {
                let mut estado = trabajo.estado.clone();
                if let Some(direccion) = direccion {
                    trabajo.ejecutar(versiones, &OrdenGit::AgregarRemoto(direccion))?;
                    estado.remotos.push("origin".into());
                }
                let Trabajo { repositorio, avisar, cancelacion, .. } = trabajo;
                versiones.enviar(repositorio, &estado, avisar, cancelacion)
            },
            |este, resultado, _, _| {
                resultado?;
                este.progreso.nota = Some(t().git.enviado.into());
                Ok(())
            },
        );
    }

    // Ramas -------------------------------------------------------------------------------

    pub fn cambiar_rama(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((repositorio, _)) = self.repositorio() else { return };
        if self.progreso.ocupado() || window.has_active_dialog(cx) {
            return;
        }
        let (git, repositorio) = (self.servicios.versiones.git.clone(), repositorio.clone());
        cx.spawn_in(window, async move |este, cx| {
            let ramas = match smol::unblock(move || git.ramas(&repositorio)).await {
                Ok(ramas) => ramas,
                Err(fallo) => {
                    _ = este.update(cx, |este, cx| {
                        este.progreso.fallo = Some(fallo.into());
                        cx.notify();
                    });
                    return;
                }
            };
            let locales: Vec<_> =
                ramas.iter().filter(|r| !r.remota).map(|r| r.nombre.clone()).collect();
            // Una rama del servidor que ya se tiene aquí aparece una sola vez.
            let repetida = |nombre: &str| {
                nombre.split_once('/').is_some_and(|(_, corto)| locales.iter().any(|l| l == corto))
            };
            let ofrecidas: Vec<_> =
                ramas.into_iter().filter(|r| !r.remota || !repetida(&r.nombre)).collect();
            let textos = &t().git;
            let opciones = std::iter::once((textos.rama_nueva.to_owned(), ""))
                .chain(ofrecidas.iter().map(|rama| {
                    let nota = match (rama.actual, rama.remota) {
                        (true, _) => textos.rama_actual,
                        (_, true) => textos.rama_del_servidor,
                        _ => "",
                    };
                    (rama.nombre.clone(), nota)
                }))
                .collect();
            let Ok(respuesta) = cx.update(|window, cx| {
                let (titulo, detalle) = (textos.rama_titulo.into(), textos.rama_detalle.into());
                elegir(titulo, detalle, opciones, window, cx)
            }) else {
                return;
            };
            let Some(elegida) = respuesta.await else { return };
            _ = este.update_in(cx, |este, window, cx| {
                let Some(rama) = elegida.checked_sub(1).map(|i| &ofrecidas[i]) else {
                    // Con dos diálogos seguidos, el segundo no sabe a dónde devolver el teclado.
                    cx.emit(EventoGit::Salir);
                    return este.crear_rama(window, cx);
                };
                if rama.actual {
                    return;
                }
                let nombre = rama.nombre.clone();
                let orden = if rama.remota {
                    OrdenGit::SeguirRama(nombre)
                } else {
                    OrdenGit::CambiarRama(nombre)
                };
                cx.emit(EventoGit::Pedir(Pedido::Mover(orden)));
            });
        })
        .detach();
    }

    pub fn crear_rama(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.repositorio().is_none() {
            return;
        }
        let textos = &t().git;
        let validar =
            |texto: &str| (!es_nombre_de_rama(texto)).then_some(t().git.nombre_de_rama_invalido);
        let respuesta = pedir_texto(
            textos.crear_rama_titulo.into(),
            String::new(),
            validar,
            textos.crear_rama,
            window,
            cx,
        );
        cx.spawn_in(window, async move |este, cx| {
            let Some(nombre) = respuesta.await else { return };
            _ = este.update_in(cx, |este, window, cx| {
                let titulo = rellenar(t().git.cambiando_rama, &[("rama", &nombre)]);
                este.mandar(&titulo, OrdenGit::CrearRama(nombre), window, cx);
            });
        })
        .detach();
    }

    fn abandonar(&mut self, operacion: OperacionGit, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        let datos = [("operacion", nombre_de(operacion))];
        let respuesta = preguntar(
            rellenar(textos.abandonar_titulo, &datos),
            textos.abandonar_detalle.into(),
            vec![(textos.abandonar, ButtonVariant::Danger)],
            window,
            cx,
        );
        cx.spawn(async move |este, cx| {
            if respuesta.await.is_some() {
                _ = este.update(cx, |_, cx| {
                    let orden = OrdenGit::Abandonar(operacion);
                    cx.emit(EventoGit::Pedir(Pedido::Mover(orden)));
                });
            }
        })
        .detach();
    }

    /// Hace lo que se pidió, ya con todo guardado.
    pub fn hacer(&mut self, pedido: Pedido, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().git;
        match pedido {
            Pedido::Confirmar => self.confirmar(window, cx),
            Pedido::Recibir => self.recibir(None, window, cx),
            Pedido::Mover(orden) => {
                let titulo = match &orden {
                    OrdenGit::CambiarRama(rama) | OrdenGit::SeguirRama(rama) => {
                        rellenar(textos.cambiando_rama, &[("rama", rama)])
                    }
                    OrdenGit::Abandonar(_) => textos.abandonando.into(),
                    _ => textos.continuando.into(),
                };
                self.mandar(&titulo, orden, window, cx);
            }
        }
    }

    // Lista -------------------------------------------------------------------------------

    fn ver(&mut self, n: usize, cx: &mut Context<Self>) {
        self.recorrido.elegida = n;
        if let Some(Fila::Cambio(grupo, cambio)) = self.filas.get(n) {
            cx.emit(EventoGit::Ver(cambio.clone(), *grupo));
        }
        cx.notify();
    }

    /// Muestra el cambio que está `paso` filas más allá del elegido, sin contar los títulos.
    pub fn ver_otro(&mut self, paso: isize, cx: &mut Context<Self>) {
        let mut n = self.recorrido.elegida;
        while let Some(otra) = n.checked_add_signed(paso).filter(|n| *n < self.filas.len()) {
            n = otra;
            if let Fila::Cambio(..) = self.filas[n] {
                self.recorrido.elegir(n);
                return self.ver(n, cx);
            }
        }
    }

    /// El cambio de un archivo. Lo pendiente interesa más que lo ya preparado.
    pub fn cambio_de(&self, ruta: &std::path::Path) -> Option<(CambioGit, Grupo)> {
        let (repositorio, estado) = self.repositorio()?;
        [Grupo::Conflictos, Grupo::Pendientes, Grupo::Preparados].into_iter().find_map(|grupo| {
            let mut suyos = grupo.cambios(estado).into_iter();
            suyos.find(|c| repositorio.en_disco(&c.ruta) == ruta).map(|c| (c, grupo))
        })
    }

    fn al_pulsar(&mut self, evento: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.recorrido.elegida;
        let elegida = match self.filas.get(n) {
            Some(Fila::Cambio(grupo, cambio)) => Some((*grupo, cambio.clone())),
            _ => None,
        };
        match (evento.keystroke.key.as_str(), elegida) {
            (tecla, _) if self.recorrido.mover(tecla, self.filas.len()) => {}
            ("enter", _) => self.ver(n, cx),
            ("space", Some((grupo, cambio))) => self.alternar(&cambio, grupo, window, cx),
            ("space", None) => {
                if let Some(Fila::Grupo(grupo, _)) = self.filas.get(n)
                    && *grupo != Grupo::Conflictos
                {
                    self.todo(*grupo, window, cx);
                }
            }
            ("delete", Some((Grupo::Pendientes, cambio))) => {
                self.descartar(vec![cambio], window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    // Dibujo ------------------------------------------------------------------------------

    fn fila(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().git;
        let boton = |id: &'static str, icono, texto: String| {
            Button::new((id, n))
                .ghost()
                .xsmall()
                .icon(Icon::new(icono))
                .accessibility_label(texto.clone())
                .tooltip(texto)
        };
        let a_la_vista = n == self.recorrido.elegida;
        let botones = move || {
            h_flex()
                .flex_none()
                .when(!a_la_vista, |b| b.invisible().group_hover(FILA, |b| b.visible()))
        };
        match &self.filas[n] {
            Fila::Grupo(grupo, cuantos) => {
                let grupo = *grupo;
                self.recorrido
                    .fila(n, 0, window)
                    .child(div().text_xs().font_semibold().child(grupo.nombre()))
                    .child(suave(cuantos.to_string()).flex_1())
                    .when(grupo == Grupo::Pendientes, |fila| {
                        let texto = textos.descartar_todo.to_owned();
                        fila.child(botones().child(
                            boton("descartar-todo", IconName::Undo2, texto).on_click(cx.listener(
                                |este, _, window, cx| {
                                    let cambios = este
                                        .repositorio()
                                        .map(|(_, e)| Grupo::Pendientes.cambios(e))
                                        .unwrap_or_default();
                                    este.descartar(cambios, window, cx);
                                },
                            )),
                        ))
                    })
                    .when(grupo != Grupo::Conflictos, |fila| {
                        let (icono, texto) = if grupo == Grupo::Preparados {
                            (IconName::Minus, textos.no_preparar_todo)
                        } else {
                            (IconName::Plus, textos.preparar_todo)
                        };
                        fila.child(boton("preparar-todo", icono, texto.into()).on_click(
                            cx.listener(move |este, _, window, cx| este.todo(grupo, window, cx)),
                        ))
                    })
                    .on_click(cx.listener(move |este, _, _, cx| {
                        este.recorrido.elegida = n;
                        cx.notify();
                    }))
                    .into_any_element()
            }
            Fila::Cambio(grupo, cambio) => {
                let (grupo, suyo) = (*grupo, cambio.clone());
                let (letra, color, explicacion) = match grupo {
                    Grupo::Conflictos => {
                        (textos.letra_conflicto, tema::peligro(), textos.en_conflicto)
                    }
                    Grupo::Preparados => aspecto(cambio.preparado.unwrap_or(ClaseCambio::Tipo)),
                    Grupo::Pendientes => aspecto(cambio.pendiente.unwrap_or(ClaseCambio::Tipo)),
                };
                let (archivo, carpeta) = separar_ruta(&cambio.ruta);
                let con_nombre = |texto| rellenar(texto, &[("nombre", archivo)]);
                let completa = SharedString::from(match &cambio.anterior {
                    Some(anterior) => format!("{anterior} → {}", cambio.ruta),
                    None => cambio.ruta.clone(),
                });
                let (icono, texto) = match grupo {
                    Grupo::Conflictos => (IconName::Check, textos.resolver_uno),
                    Grupo::Preparados => (IconName::Minus, textos.no_preparar_uno),
                    Grupo::Pendientes => (IconName::Plus, textos.preparar_uno),
                };
                let borrado =
                    [cambio.preparado, cambio.pendiente].contains(&Some(ClaseCambio::Eliminado));
                let (para_abrir, para_descartar) = (cambio.ruta.clone(), cambio.clone());
                self.recorrido
                    .fila(n, 0, window)
                    .aria_label(format!("{}, {explicacion}", cambio.ruta))
                    .child(
                        div()
                            .id(("clase", n))
                            .flex_none()
                            .w(px(14.))
                            .text_center()
                            .text_xs()
                            .font_semibold()
                            .text_color(color)
                            .tooltip(move |window, cx| Tooltip::new(explicacion).build(window, cx))
                            .child(letra),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w_full()
                            .truncate()
                            .when(borrado, |d| d.line_through())
                            .child(archivo.to_owned()),
                    )
                    .child(suave(carpeta.to_owned()).flex_1().min_w_0().truncate())
                    .tooltip(move |window, cx| Tooltip::new(completa.clone()).build(window, cx))
                    .child(
                        botones()
                            .when(!borrado && !cambio.submodulo, |b| {
                                let texto = con_nombre(textos.abrir_uno);
                                b.child(boton("abrir", IconName::FilePen, texto).on_click(
                                    cx.listener(move |este, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Some((repositorio, _)) = este.repositorio() {
                                            let ruta = repositorio.en_disco(&para_abrir);
                                            cx.emit(EventoGit::Abrir(ruta));
                                        }
                                    }),
                                ))
                            })
                            .when(grupo == Grupo::Pendientes && !cambio.submodulo, |b| {
                                let texto = con_nombre(textos.descartar_uno);
                                b.child(boton("descartar", IconName::Undo2, texto).on_click(
                                    cx.listener(move |este, _, window, cx| {
                                        cx.stop_propagation();
                                        este.descartar(vec![para_descartar.clone()], window, cx);
                                    }),
                                ))
                            }),
                    )
                    .child(boton("preparar", icono, con_nombre(texto)).on_click(cx.listener(
                        move |este, _, window, cx| {
                            cx.stop_propagation();
                            este.alternar(&suyo, grupo, window, cx);
                        },
                    )))
                    .on_click(cx.listener(move |este, _, window, cx| {
                        este.recorrido.foco.focus(window, cx);
                        este.ver(n, cx);
                    }))
                    .into_any_element()
            }
        }
    }

    /// Rama y servidor.
    fn herramientas(&self, estado: &EstadoGit, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().git;
        let ocupado = self.progreso.ocupado();
        let boton =
            |id: &'static str, icono, n: usize, texto: &'static str, accion: &dyn Action| {
                Button::new(id)
                    .ghost()
                    .small()
                    .icon(Icon::new(icono))
                    .when(n > 0, |b| b.label(n.to_string()))
                    .tooltip_with_action(texto, accion, None)
                    .accessibility_label(texto)
                    .disabled(ocupado)
            };
        h_flex()
            .gap_1()
            .child(
                h_flex().flex_1().min_w_0().child(
                    Button::new("rama")
                        .ghost()
                        .small()
                        .max_w_full()
                        .icon(IconName::GitBranch)
                        .label(nombre_de_rama(estado))
                        .tooltip_with_action(t().acciones.cambiar_rama, &CambiarRama, None)
                        .on_click(cx.listener(|este, _, window, cx| este.cambiar_rama(window, cx))),
                ),
            )
            .child(
                boton(
                    "recibir",
                    IconName::ArrowDownToLine,
                    estado.detras,
                    textos.recibir,
                    &RecibirCambios,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoGit::Pedir(Pedido::Recibir)))),
            )
            .child(
                boton(
                    "enviar",
                    IconName::ArrowUpFromLine,
                    estado.delante,
                    if estado.remota.is_some() { textos.enviar } else { textos.publicar },
                    &EnviarCambios,
                )
                .on_click(cx.listener(|este, _, window, cx| este.enviar(window, cx))),
            )
            .child(
                boton("consultar", IconName::RefreshCw, 0, textos.consultar, &ConsultarServidor)
                    .on_click(cx.listener(|este, _, window, cx| este.consultar(window, cx))),
            )
    }

    fn para_confirmar(
        &self,
        estado: &EstadoGit,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let textos = &t().git;
        let texto = if self.enmendar {
            textos.confirmar_enmienda
        } else if estado.preparados().next().is_some() {
            textos.confirmar
        } else {
            textos.confirmar_todo
        };
        v_flex()
            .gap_2()
            .child(Textarea::new(&self.mensaje).small().aria_label(textos.mensaje))
            .child(
                Button::new("confirmar")
                    .primary()
                    .small()
                    .w_full()
                    .label(texto)
                    .disabled(self.progreso.ocupado())
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(EventoGit::Pedir(Pedido::Confirmar));
                    })),
            )
            .when(estado.confirmacion.is_some(), |este| {
                este.child(
                    Checkbox::new("enmendar")
                        .small()
                        .label(textos.enmendar)
                        .checked(self.enmendar)
                        .on_click(cx.listener(|este, enmendar: &bool, window, cx| {
                            este.usar_enmienda(*enmendar, window, cx);
                        })),
                )
            })
    }

    /// Una fusión o algo parecido que quedó a medias.
    fn a_medias(
        &self,
        operacion: OperacionGit,
        estado: &EstadoGit,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let textos = &t().git;
        let faltan = estado.conflictos().count();
        let datos = [("operacion", nombre_de(operacion)), ("n", &*faltan.to_string())];
        let texto = if faltan > 0 { textos.a_medias } else { textos.lista_para_seguir };
        let ocupado = self.progreso.ocupado();
        v_flex()
            .gap_2()
            .p_2()
            .rounded_lg()
            .bg(tema::fondo())
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(Icon::new(IconName::GitMerge).small().text_color(tema::aviso()))
                    .child(div().flex_1().min_w_0().text_sm().child(rellenar(texto, &datos))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("continuar-git")
                            .primary()
                            .small()
                            .label(textos.continuar)
                            .disabled(faltan > 0 || ocupado)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let orden = OrdenGit::Continuar(operacion);
                                cx.emit(EventoGit::Pedir(Pedido::Mover(orden)));
                            })),
                    )
                    .child(
                        Button::new("abandonar-git")
                            .ghost()
                            .small()
                            .label(textos.abandonar)
                            .disabled(ocupado)
                            .on_click(cx.listener(move |este, _, window, cx| {
                                este.abandonar(operacion, window, cx);
                            })),
                    ),
            )
    }

    /// Qué hacer cuando no hay un repositorio que enseñar.
    fn sin_repositorio(&self, cx: &mut Context<Self>) -> Div {
        let textos = &t().git;
        let explicado = |texto: &'static str| {
            v_flex().gap_2().child(div().text_sm().text_color(tema::texto_suave()).child(texto))
        };
        let boton = |id: &'static str, texto| Button::new(id).outline().small().label(texto);
        if !self.de_confianza {
            return explicado(textos.sin_confianza).child(
                boton("confiar-git", t().codigo.decidir)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(EventoGit::PedirConfianza))),
            );
        }
        let comprobar = boton("volver-a-comprobar", t().uv.volver_a_comprobar)
            .on_click(cx.listener(|este, _, _, cx| este.leer(cx)));
        if let Some(fallo) = &self.ilegible {
            return v_flex()
                .gap_2()
                .child(div().text_sm().text_color(tema::aviso()).child(fallo.texto.clone()))
                .child(suave(fallo.salida.clone()).w_full().whitespace_normal())
                .child(comprobar);
        }
        match self.hallado {
            Some(HalladoGit::SinGit) => explicado(textos.sin_git)
                .child(
                    boton("descargar-git", textos.descargar)
                        .on_click(|_, _, cx| cx.open_url(DESCARGA)),
                )
                .child(comprobar),
            Some(HalladoGit::SinRepositorio) => explicado(textos.sin_repositorio).child(
                boton("iniciar-git", textos.iniciar)
                    .on_click(cx.listener(|este, _, window, cx| este.iniciar(window, cx))),
            ),
            _ => explicado(textos.leyendo),
        }
    }
}

/// Lo que se lee en lugar de la rama si no se está en ninguna.
pub fn nombre_de_rama(estado: &EstadoGit) -> String {
    match (&estado.rama, &estado.confirmacion) {
        (Some(rama), _) => rama.clone(),
        (None, Some(confirmacion)) => {
            let corta = confirmacion.get(..7).unwrap_or(confirmacion);
            rellenar(t().git.suelta, &[("confirmacion", corta)])
        }
        (None, None) => String::new(),
    }
}

/// Git necesita saber a nombre de quién confirmar, y todavía no lo sabe.
async fn pedir_identidad(cx: &mut AsyncWindowContext) -> Option<OrdenGit> {
    let textos = &t().git;
    let validar_nombre = |texto: &str| {
        (texto.is_empty() || texto.contains(['<', '>'])).then_some(t().git.nombre_invalido)
    };
    let validar_correo = |texto: &str| {
        let partes = texto.split_once('@').filter(|(a, b)| !a.is_empty() && !b.is_empty());
        (partes.is_none() || texto.contains(['<', '>', ' '])).then_some(t().git.correo_invalido)
    };
    let nombre = cx.update(|window, cx| {
        let (titulo, aceptar) = (textos.identidad_nombre.into(), textos.siguiente_paso);
        pedir_texto(titulo, String::new(), validar_nombre, aceptar, window, cx)
    });
    let nombre = nombre.ok()?.await?;
    let correo = cx.update(|window, cx| {
        let (titulo, aceptar) = (textos.identidad_correo.into(), textos.confirmar);
        pedir_texto(titulo, String::new(), validar_correo, aceptar, window, cx)
    });
    let correo = correo.ok()?.await?;
    Some(OrdenGit::Identificar { nombre, correo })
}

impl Render for PanelGit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = self.repositorio().map(|(_, estado)| estado.clone());
        let base = v_flex()
            .id("git")
            .key_context("Git")
            .on_action(cx.listener(|_, _: &Volver, _, cx| cx.emit(EventoGit::Salir)))
            .size_full()
            .px_2()
            .pb_2()
            .gap_2()
            .child(div().text_sm().font_semibold().child(t().git.titulo));
        let progreso = self.progreso.dibujar(Self::progreso, cx);
        let Some(estado) = estado else {
            return base
                .track_focus(&self.recorrido.foco)
                .child(self.sin_repositorio(cx))
                .children(progreso);
        };
        let limpio = estado.cambios.is_empty();
        base.child(self.herramientas(&estado, cx))
            .map(|este| match estado.operacion {
                Some(operacion) => este.child(self.a_medias(operacion, &estado, cx)),
                None => este.child(self.para_confirmar(&estado, cx)),
            })
            .children(progreso)
            .child(
                div()
                    .id("cambios-git")
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.recorrido.foco)
                    .on_key_down(cx.listener(Self::al_pulsar))
                    .when(limpio, |este| {
                        este.child(suave(t().git.limpio).w_full().whitespace_normal())
                    })
                    .child(self.recorrido.lista(self.filas.len(), cx, Self::fila)),
            )
    }
}

#[cfg(test)]
impl PanelGit {
    pub fn en_calma(&self) -> bool {
        !self.leyendo && !self.progreso.ocupado() && self.cola.is_empty()
    }

    /// Lo que se lee en cada fila.
    pub fn textos(&self) -> Vec<String> {
        let texto = |fila: &Fila| match fila {
            Fila::Grupo(grupo, n) => format!("{} {n}", grupo.nombre()),
            Fila::Cambio(_, cambio) => cambio.ruta.clone(),
        };
        self.filas.iter().map(texto).collect()
    }

    pub fn nota(&self) -> Option<String> {
        self.progreso.nota.clone()
    }

    pub fn fallo(&self) -> Option<String> {
        self.progreso.fallo.as_ref().map(|f| f.texto.clone())
    }

    pub fn mensaje(&self) -> &Entity<TextareaState> {
        &self.mensaje
    }
}
