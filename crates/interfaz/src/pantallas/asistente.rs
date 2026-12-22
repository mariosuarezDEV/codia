use std::path::PathBuf;

use codia_aplicacion::{
    Cancelacion, Etapa, FalloCreacion, FalloUv, MotivoFallo, Progreso, SolicitudProyecto,
};
use codia_dominio::{
    NombreProyecto, Plantilla, VersionPython, version_recomendada, versiones_habituales,
};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        progress::Progress,
        scroll::ScrollableElement as _,
        spinner::Spinner,
        v_flex,
    },
    prelude::*,
    *,
};

use super::EventoPantalla;
use crate::{
    entorno::Entorno,
    mensajes,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
    ventana::elegir_ruta,
};

/// Formulario para crear un proyecto y seguimiento de su creación.
pub struct Asistente {
    servicios: Servicios,
    entorno: Entity<Entorno>,
    nombre: Entity<InputState>,
    ubicacion: Entity<InputState>,
    version: Option<VersionPython>,
    ver_avanzadas: bool,
    plantillas: Vec<Plantilla>,
    rechazadas: Vec<String>,
    plantilla: usize,
    /// `None` mientras se comprueba la carpeta o si faltan datos.
    destino: Option<Result<(), MotivoFallo>>,
    creacion: Option<Creacion>,
    /// El fallo y la versión de Python que se había pedido.
    fallo: Option<(FalloCreacion, String)>,
    ver_salida: bool,
    cerrar_al_terminar: bool,
    _comprobacion: Task<()>,
    _entradas: [Subscription; 2],
    _entorno: Subscription,
}

struct Creacion {
    solicitud: SolicitudProyecto,
    etapa: Etapa,
    detalle: String,
    cancelacion: Cancelacion,
}

impl EventEmitter<EventoPantalla> for Asistente {}

impl Asistente {
    pub fn nuevo(
        servicios: Servicios,
        entorno: Entity<Entorno>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nombre =
            cx.new(|cx| InputState::new(window, cx).placeholder(t().asistente.nombre_ejemplo));
        let ubicacion = cx.new(|cx| InputState::new(window, cx));
        nombre.update(cx, |nombre, cx| nombre.focus(window, cx));
        let _entradas = [&nombre, &ubicacion].map(|entrada| {
            cx.subscribe_in(entrada, window, |este, _, evento, window, cx| match evento {
                InputEvent::Change => este.comprobar_destino(cx),
                InputEvent::PressEnter { .. } => este.crear(window, cx),
                _ => {}
            })
        });
        let mut asistente = Self {
            servicios,
            _entorno: cx.observe(&entorno, |este, _, cx| este.preseleccionar_version(cx)),
            entorno,
            nombre,
            ubicacion,
            version: None,
            ver_avanzadas: false,
            plantillas: vec![],
            rechazadas: vec![],
            plantilla: 0,
            destino: None,
            creacion: None,
            fallo: None,
            ver_salida: false,
            cerrar_al_terminar: false,
            _comprobacion: Task::ready(()),
            _entradas,
        };
        asistente.cargar_opciones(window, cx);
        asistente.preseleccionar_version(cx);
        asistente
    }

    pub fn creando(&self) -> bool {
        self.creacion.is_some()
    }

    /// Si hay una creación en marcha, la cancela y pide esperar a que se limpie.
    pub fn puede_cerrar(&mut self, cx: &mut Context<Self>) -> bool {
        self.cerrar_al_terminar = self.creando();
        self.cancelar(cx);
        !self.cerrar_al_terminar
    }

    fn cargar_opciones(&self, window: &mut Window, cx: &mut Context<Self>) {
        let servicios = self.servicios.clone();
        cx.spawn_in(window, async move |este, cx| {
            let (ubicacion, (plantillas, rechazadas)) = smol::unblock(move || {
                (servicios.ubicacion_inicial(), servicios.plantillas.cargar())
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                este.plantillas = plantillas;
                este.rechazadas = rechazadas
                    .iter()
                    .filter_map(|r| Some(r.ruta.file_name()?.to_string_lossy().into_owned()))
                    .collect();
                este.fijar_ubicacion(ubicacion, window, cx);
            });
        })
        .detach();
    }

    /// Cuando uv responde, preselecciona una versión o actualiza la que ya estaba elegida.
    fn preseleccionar_version(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(lista)) = &self.entorno.read(cx).versiones {
            let elegida = self.version.as_ref().map(|v| &v.clave);
            self.version = lista
                .iter()
                .find(|v| Some(&v.clave) == elegida)
                .or_else(|| version_recomendada(lista).map(|i| &lista[i]))
                .cloned();
        }
        cx.notify();
    }

    fn fijar_ubicacion(&mut self, ruta: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let texto = ruta.to_string_lossy().into_owned();
        self.ubicacion.update(cx, |entrada, cx| entrada.set_value(texto, window, cx));
        self.comprobar_destino(cx);
    }

    fn examinar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let elegida = elegir_ruta(true, cx);
        cx.spawn_in(window, async move |este, cx| {
            if let Some(ruta) = elegida.await {
                _ = este.update_in(cx, |este, window, cx| este.fijar_ubicacion(ruta, window, cx));
            }
        })
        .detach();
    }

    fn nombre_escrito(&self, cx: &App) -> Result<NombreProyecto, codia_dominio::NombreInvalido> {
        NombreProyecto::nuevo(&self.nombre.read(cx).value())
    }

    /// Solo rutas completas: una relativa dependería de cómo se abrió Codia.
    fn ubicacion_escrita(&self, cx: &App) -> Option<PathBuf> {
        let ruta = PathBuf::from(self.ubicacion.read(cx).value().trim());
        ruta.is_absolute().then_some(ruta)
    }

    fn comprobar_destino(&mut self, cx: &mut Context<Self>) {
        self.destino = None;
        self.fallo = None;
        cx.notify();
        let (Ok(nombre), Some(ubicacion)) = (self.nombre_escrito(cx), self.ubicacion_escrita(cx))
        else {
            self._comprobacion = Task::ready(());
            return;
        };
        let (crear, carpeta) = (self.servicios.crear.clone(), ubicacion.join(nombre.carpeta()));
        // Reemplazar la tarea descarta la comprobación anterior.
        self._comprobacion = cx.spawn(async move |este, cx| {
            let destino = smol::unblock(move || crear.comprobar_destino(&carpeta)).await;
            _ = este.update(cx, |este, cx| {
                este.destino = Some(destino);
                cx.notify();
            });
        });
    }

    /// Los datos del formulario, si están completos y son válidos.
    fn solicitud(&self, cx: &App) -> Option<SolicitudProyecto> {
        if self.creando() || !matches!(self.destino, Some(Ok(()))) {
            return None;
        }
        Some(SolicitudProyecto {
            uv: self.entorno.read(cx).ruta_uv()?,
            ubicacion: self.ubicacion_escrita(cx)?,
            nombre: self.nombre_escrito(cx).ok()?,
            python: self.version.clone()?,
            plantilla: self.plantillas.get(self.plantilla)?.clone(),
        })
    }

    fn crear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(solicitud) = self.solicitud(cx) else { return };
        let cancelacion = Cancelacion::default();
        self.fallo = None;
        self.ver_salida = false;
        self.creacion = Some(Creacion {
            solicitud: solicitud.clone(),
            etapa: if solicitud.python.instalada {
                Etapa::CrearEstructura
            } else {
                Etapa::DescargarPython
            },
            detalle: String::new(),
            cancelacion: cancelacion.clone(),
        });
        cx.notify();

        let (enviar, avances) = smol::channel::unbounded();
        let servicios = self.servicios.clone();
        let trabajo = smol::unblock(move || {
            let avisar = |progreso| _ = enviar.try_send(progreso);
            let resultado = servicios.crear.ejecutar(&solicitud, &avisar, &cancelacion);
            if resultado.is_ok() {
                let ubicacion = solicitud.ubicacion;
                let guardado =
                    servicios.configuracion.cambiar(|c| c.ubicacion_proyectos = Some(ubicacion));
                if let Err(fallo) = guardado {
                    log::warn!(target: "codia", "{fallo}");
                }
            }
            resultado
        });
        cx.spawn_in(window, async move |este, cx| {
            // El canal se cierra cuando el trabajo termina.
            while let Ok(avance) = avances.recv().await {
                _ = este.update(cx, |este, cx| este.avanzar(avance, cx));
            }
            let resultado = trabajo.await;
            _ = este.update_in(cx, |este, window, cx| este.terminar(resultado, window, cx));
        })
        .detach();
    }

    fn avanzar(&mut self, avance: Progreso, cx: &mut Context<Self>) {
        let Some(creacion) = &mut self.creacion else { return };
        match avance {
            Progreso::Etapa(etapa) => {
                creacion.etapa = etapa;
                creacion.detalle.clear();
            }
            Progreso::Detalle(linea) => creacion.detalle = linea,
        }
        cx.notify();
    }

    fn terminar(
        &mut self,
        resultado: Result<PathBuf, FalloCreacion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(creacion) = self.creacion.take() else { return };
        let python = creacion.solicitud.python;
        if !python.instalada {
            // La versión pudo quedar instalada, incluso si después falló otro paso.
            self.entorno.update(cx, |entorno, cx| entorno.consultar_versiones(cx));
        }
        if self.cerrar_al_terminar {
            return window.remove_window();
        }
        match resultado {
            Ok(carpeta) => cx.emit(EventoPantalla::Creado(carpeta)),
            Err(fallo) => {
                log::warn!(target: "codia", "{:?}", fallo.etapa);
                self.fallo = Some((fallo, python.nombre()));
                self.nombre.update(cx, |nombre, cx| nombre.focus(window, cx));
            }
        }
        cx.notify();
    }

    fn cancelar(&mut self, cx: &mut Context<Self>) {
        if let Some(creacion) = &self.creacion {
            creacion.cancelacion.cancelar();
            cx.notify();
        }
    }

    // ----- Formulario -----

    fn formulario(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().asistente;
        v_flex()
            .gap_6()
            // Arriba, para que se vea sin desplazarse.
            .when_some(self.fallo.as_ref(), |este, (fallo, version)| {
                este.child(self.panel_fallo(fallo, version, cx))
            })
            .child(self.seccion_nombre(cx))
            .child(seccion(textos.python).child(self.opciones_python(cx)))
            .child(seccion(textos.tipo).child(self.opciones_tipo(cx)))
    }

    fn seccion_nombre(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().asistente;
        let nombre = self.nombre_escrito(cx);
        let ubicacion = self.ubicacion_escrita(cx);
        let nota_nombre = match &nombre {
            Ok(nombre) => nota(
                rellenar(textos.paquete, &[("paquete", nombre.paquete())]),
                tema::texto_suave(),
            ),
            Err(motivo) => {
                nota(mensajes::nombre_invalido(motivo).unwrap_or_default(), tema::peligro())
            }
        };
        let nota_ubicacion = match (&ubicacion, &nombre, &self.destino) {
            (None, ..) if self.ubicacion.read(cx).value().is_empty() => {
                nota(String::new(), tema::texto_suave())
            }
            (None, ..) => nota(t().destino.ubicacion_invalida.into(), tema::peligro()),
            (_, _, Some(Err(motivo))) => {
                let color = if *motivo == MotivoFallo::YaHayProyecto {
                    tema::aviso()
                } else {
                    tema::peligro()
                };
                nota(mensajes::motivo(motivo), color)
            }
            (Some(ubicacion), Ok(nombre), _) => {
                let ruta = ubicacion.join(nombre.carpeta());
                nota(
                    rellenar(textos.se_creara_en, &[("ruta", &ruta.to_string_lossy())]),
                    tema::texto_suave(),
                )
            }
            _ => nota(String::new(), tema::texto_suave()),
        };
        v_flex()
            .gap_4()
            .child(
                seccion(textos.nombre)
                    .child(
                        Input::new(&self.nombre).bg(tema::fondo_campo()).aria_label(textos.nombre),
                    )
                    .child(nota_nombre),
            )
            .child(
                seccion(textos.ubicacion)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Input::new(&self.ubicacion)
                                    .bg(tema::fondo_campo())
                                    .aria_label(textos.ubicacion)
                                    .flex_1(),
                            )
                            .child(
                                Button::new("examinar")
                                    .outline()
                                    .icon(IconName::FolderOpen)
                                    .label(textos.examinar)
                                    .on_click(cx.listener(|este, _, window, cx| {
                                        este.examinar(window, cx);
                                    })),
                            ),
                    )
                    .child(nota_ubicacion),
            )
    }

    fn opciones_python(&self, cx: &mut Context<Self>) -> AnyElement {
        let textos = &t().asistente;
        let versiones = match &self.entorno.read(cx).versiones {
            None => {
                return h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(tema::texto_suave())
                    .child(Spinner::new().small())
                    .child(textos.consultando)
                    .into_any_element();
            }
            Some(Err(fallo)) => {
                return h_flex()
                    .gap_3()
                    .child(nota(mensajes::uv(fallo).into(), tema::peligro()))
                    .child(
                        Button::new("reintentar-versiones")
                            .outline()
                            .small()
                            .label(t().fallo.reintentar)
                            .on_click(cx.listener(|este, _, _, cx| {
                                este.entorno.update(cx, |e, cx| e.consultar_versiones(cx));
                            })),
                    )
                    .into_any_element();
            }
            Some(Ok(lista)) if lista.is_empty() => {
                return nota(textos.sin_versiones.into(), tema::peligro()).into_any_element();
            }
            Some(Ok(lista)) => lista,
        };
        let habituales = versiones_habituales(versiones);
        let avanzadas: Vec<_> = versiones.iter().filter(|v| v.es_avanzada()).cloned().collect();
        let fila = |opciones: Vec<Button>| h_flex().flex_wrap().gap_2().children(opciones);
        v_flex()
            .gap_3()
            .child(fila(habituales.into_iter().map(|v| self.opcion_version(v, cx)).collect()))
            .child(
                h_flex().child(
                    Button::new("avanzadas")
                        .ghost()
                        .small()
                        .icon(if self.ver_avanzadas {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .label(if self.ver_avanzadas {
                            textos.ocultar_avanzadas
                        } else {
                            textos.avanzadas
                        })
                        .aria_expanded(self.ver_avanzadas)
                        .on_click(cx.listener(|este, _, _, cx| {
                            este.ver_avanzadas = !este.ver_avanzadas;
                            cx.notify();
                        })),
                ),
            )
            .when(self.ver_avanzadas, |este| {
                este.child(fila(
                    avanzadas.into_iter().map(|v| self.opcion_version(v, cx)).collect(),
                ))
            })
            .into_any_element()
    }

    fn opcion_version(&self, version: VersionPython, cx: &mut Context<Self>) -> Button {
        let textos = &t().asistente;
        let elegida = self.version.as_ref().is_some_and(|v| v.clave == version.clave);
        let estado = if version.instalada { textos.instalada } else { textos.descargable };
        let titulo = version.nombre();
        opcion(format!("python-{}", version.clave), elegida)
            .accessibility_label(format!("{titulo}, {estado}"))
            .child(
                v_flex().items_start().child(div().font_medium().child(titulo)).child(
                    div()
                        .text_xs()
                        .text_color(if version.instalada {
                            tema::exito()
                        } else {
                            tema::texto_suave()
                        })
                        .child(estado),
                ),
            )
            .on_click(cx.listener(move |este, _, _, cx| {
                este.version = Some(version.clone());
                cx.notify();
            }))
    }

    fn opciones_tipo(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let opciones = self.plantillas.iter().enumerate().map(|(i, plantilla)| {
            opcion(format!("tipo-{}", plantilla.id), i == self.plantilla)
                .accessibility_label(plantilla.nombre.clone())
                .w(px(374.))
                .child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .child(
                            Icon::empty()
                                .path(format!("icons/{}.svg", plantilla.icono))
                                .text_color(tema::acento()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .items_start()
                                .child(div().font_medium().child(plantilla.nombre.clone()))
                                .child(
                                    div()
                                        .w_full()
                                        .text_xs()
                                        .text_color(tema::texto_suave())
                                        .truncate()
                                        .child(plantilla.descripcion.clone()),
                                ),
                        ),
                )
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.plantilla = i;
                    cx.notify();
                }))
        });
        v_flex().gap_2().child(h_flex().flex_wrap().gap_2().children(opciones)).when(
            !self.rechazadas.is_empty(),
            |este| {
                let lista = self.rechazadas.join(", ");
                este.child(nota(
                    rellenar(t().asistente.plantillas_rechazadas, &[("lista", &lista)]),
                    tema::aviso(),
                ))
            },
        )
    }

    fn panel_fallo(&self, fallo: &FalloCreacion, version: &str, cx: &mut Context<Self>) -> Div {
        let textos = &t().fallo;
        let salida = match &fallo.motivo {
            MotivoFallo::Uv(FalloUv::Error { salida, .. }) if !salida.is_empty() => {
                Some(salida.clone())
            }
            _ => None,
        };
        tema::panel()
            .p_4()
            .flex()
            .gap_3()
            .child(Icon::new(IconName::TriangleAlert).mt_1().text_color(tema::aviso()))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(div().text_sm().child(mensajes::creacion(fallo, version)))
                    .when_some(salida, |este, salida| {
                        let copia = salida.clone();
                        este.child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("ver-salida")
                                        .outline()
                                        .small()
                                        .label(if self.ver_salida {
                                            textos.ocultar_salida
                                        } else {
                                            textos.ver_salida
                                        })
                                        .aria_expanded(self.ver_salida)
                                        .on_click(cx.listener(|este, _, _, cx| {
                                            este.ver_salida = !este.ver_salida;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("copiar")
                                        .ghost()
                                        .small()
                                        .icon(IconName::Copy)
                                        .label(textos.copiar)
                                        .on_click(move |_, _, cx| {
                                            let copia = ClipboardItem::new_string(copia.clone());
                                            cx.write_to_clipboard(copia);
                                        }),
                                ),
                        )
                        .when(self.ver_salida, |este| {
                            este.child(
                                div()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(tema::fondo_campo())
                                    .font_family("Consolas")
                                    .text_xs()
                                    .child(salida),
                            )
                        })
                    }),
            )
    }

    // ----- Creación en curso -----

    fn progreso(&self, creacion: &Creacion, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().creacion;
        let solicitud = &creacion.solicitud;
        let version = solicitud.python.nombre();
        let mut etapas = vec![Etapa::CrearEstructura];
        if !solicitud.python.instalada {
            etapas.insert(0, Etapa::DescargarPython);
        }
        if !solicitud.plantilla.dependencias.is_empty() {
            etapas.push(Etapa::InstalarDependencias);
        }
        etapas.push(Etapa::PrepararEntorno);
        let actual = etapas.iter().position(|e| *e == creacion.etapa).unwrap_or(0);
        let cancelando = creacion.cancelacion.cancelada();

        let pasos = etapas.into_iter().enumerate().map(|(i, etapa)| {
            let (icono, estado, color) = match i.cmp(&actual) {
                std::cmp::Ordering::Less => (
                    Icon::new(IconName::Check).text_color(tema::exito()).into_any_element(),
                    textos.hecho,
                    tema::texto_suave(),
                ),
                std::cmp::Ordering::Equal => {
                    (Spinner::new().into_any_element(), textos.en_curso, tema::acento())
                }
                std::cmp::Ordering::Greater => {
                    (div().size_4().into_any_element(), textos.pendiente, tema::texto_suave())
                }
            };
            h_flex()
                .gap_3()
                .child(icono)
                .child(div().flex_1().child(mensajes::etapa(etapa, &version)))
                .child(div().text_xs().text_color(color).child(estado))
        });
        tema::panel()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .children(pasos)
            // uv no informa de un porcentaje, y uno inventado sería engañoso.
            .child(Progress::new("progreso").loading(true))
            .child(
                div()
                    .h(px(18.))
                    .text_xs()
                    .text_color(tema::texto_suave())
                    .truncate()
                    .child(creacion.detalle.clone()),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("cancelar")
                        .outline()
                        .label(if cancelando { textos.cancelando } else { textos.cancelar })
                        .disabled(cancelando)
                        .on_click(cx.listener(|este, _, _, cx| este.cancelar(cx))),
                ),
            )
    }

    fn pie(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().asistente;
        let existente = match (&self.destino, self.ubicacion_escrita(cx), self.nombre_escrito(cx)) {
            (Some(Err(MotivoFallo::YaHayProyecto)), Some(ubicacion), Ok(nombre)) => {
                Some(ubicacion.join(nombre.carpeta()))
            }
            _ => None,
        };
        h_flex().justify_end().gap_3().map(|este| match existente {
            Some(carpeta) => este.child(
                Button::new("abrir-existente")
                    .primary()
                    .icon(IconName::FolderOpen)
                    .label(textos.abrir_existente)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(EventoPantalla::Abrir(carpeta.clone()));
                    })),
            ),
            None => este.child(
                Button::new("crear")
                    .primary()
                    .label(if self.fallo.is_some() { t().fallo.reintentar } else { textos.crear })
                    .disabled(self.solicitud(cx).is_none())
                    .on_click(cx.listener(|este, _, window, cx| este.crear(window, cx))),
            ),
        })
    }
}

fn seccion(titulo: &'static str) -> Div {
    v_flex().gap_2().child(div().text_sm().font_semibold().child(titulo))
}

/// Conserva su altura aunque esté vacía, para que el formulario no salte al escribir.
fn nota(texto: String, color: Hsla) -> Div {
    div().min_h(px(18.)).text_xs().text_color(color).child(texto)
}

/// Botón que se comporta como una opción única dentro de un grupo.
fn opcion(id: String, elegida: bool) -> Button {
    Button::new(SharedString::from(id))
        .outline()
        .role(Role::RadioButton)
        .aria_selected(elegida)
        .selected(elegida)
        .h_auto()
        .px_4()
        .py_2()
        .justify_start()
        .bg(if elegida { tema::fondo_encima() } else { transparent_black() })
        .when(elegida, |boton| boton.border_color(tema::acento()))
}

impl Render for Asistente {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().asistente;
        let titulo = match &self.creacion {
            Some(creacion) => {
                let nombre = creacion.solicitud.nombre.carpeta();
                rellenar(t().creacion.titulo, &[("nombre", nombre)])
            }
            None => textos.titulo.into(),
        };
        let contenido = match &self.creacion {
            Some(creacion) => self.progreso(creacion, cx).into_any_element(),
            None => self.formulario(cx).into_any_element(),
        };
        let creando = self.creando();
        v_flex()
            .size_full()
            .items_center()
            .child(
                h_flex()
                    .w_full()
                    .max_w(px(820.))
                    .px_8()
                    .pt_6()
                    .pb_4()
                    .gap_3()
                    .when(!creando, |este| {
                        este.child(
                            Button::new("volver")
                                .ghost()
                                .icon(IconName::ArrowLeft)
                                .tooltip(textos.volver)
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(EventoPantalla::Inicio);
                                })),
                        )
                    })
                    .child(div().text_2xl().font_semibold().child(titulo)),
            )
            .child(
                div().flex_1().min_h_0().w_full().overflow_y_scrollbar().child(
                    h_flex()
                        .w_full()
                        .justify_center()
                        .child(div().w_full().max_w(px(820.)).px_8().pb_6().child(contenido)),
                ),
            )
            .when(!creando, |este| {
                este.child(
                    div().w_full().max_w(px(820.)).px_8().child(
                        div()
                            .py_4()
                            .border_t_1()
                            .border_color(tema::fondo_encima())
                            .child(self.pie(cx)),
                    ),
                )
            })
    }
}
