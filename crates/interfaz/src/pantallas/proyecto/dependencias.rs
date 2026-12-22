//! Panel de dependencias y todo lo que uv hace con el entorno del proyecto.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use codia_aplicacion::{
    Actualizar, Administrador, Cancelacion, EntornoProyecto, EstadoUv, FalloPython, FalloUv,
    MotivoFallo, OrdenUv,
};
use codia_dominio::{
    Dependencia, GrupoDependencias, RangoPython, VersionPython, es_requisito, normalizar_paquete,
    versiones_habituales,
};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariant, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        notification::Notification,
        v_flex,
    },
    prelude::*,
    *,
};

use super::progreso::{Fallo, Progreso};
use crate::{
    dialogos::{elegir, preguntar},
    mensajes,
    servicios::Servicios,
    tema,
    textos::{rellenar, t},
};

const REQUISITOS: &str = "requirements.txt";
pub enum EventoDependencias {
    /// El entorno o las dependencias ya no son los mismos.
    Cambiado,
    PedirConfianza,
    Salir,
}

impl From<FalloUv> for Fallo {
    fn from(fallo: FalloUv) -> Self {
        let texto = mensajes::uv(&fallo).to_owned();
        let salida = match fallo {
            FalloUv::Error { salida, .. } => salida,
            FalloUv::Cancelado => String::new(),
        };
        Self { texto, salida }
    }
}

impl From<MotivoFallo> for Fallo {
    fn from(fallo: MotivoFallo) -> Self {
        match fallo {
            MotivoFallo::Uv(fallo) => fallo.into(),
            otro => Self { texto: mensajes::motivo(&otro), salida: String::new() },
        }
    }
}

impl From<FalloPython> for Fallo {
    fn from(fallo: FalloPython) -> Self {
        match fallo {
            FalloPython::Uv(fallo) => fallo.into(),
            FalloPython::SinRestaurar { motivo, anterior } => {
                let Self { texto, salida } = (*motivo).into();
                let datos = [("ruta", &*anterior.to_string_lossy())];
                let aviso = rellenar(t().dependencias.sin_restaurar, &datos);
                Self { texto: format!("{texto} {aviso}"), salida }
            }
            FalloPython::EnUso => {
                Self { texto: t().dependencias.en_uso.into(), salida: String::new() }
            }
            FalloPython::Disco(fallo) => {
                Self { texto: mensajes::disco(&fallo), salida: String::new() }
            }
        }
    }
}

/// Lo que se hace con uv, su programa, a quién avisar y cómo saber si se canceló.
struct Trabajo<'a> {
    uv: &'a Path,
    avisar: &'a dyn Fn(&str),
    cancelacion: &'a Cancelacion,
}

pub struct Dependencias {
    servicios: Servicios,
    proyecto: PathBuf,
    pub entorno: EntornoProyecto,
    leido: bool,
    pub de_confianza: bool,
    /// Versión más reciente de cada paquete atrasado.
    nuevas: HashMap<String, String>,
    buscadas: bool,
    campo: Entity<InputState>,
    foco: FocusHandle,
    grupo: GrupoDependencias,
    progreso: Progreso,
    _campo: Subscription,
}

impl EventEmitter<EventoDependencias> for Dependencias {}

impl Focusable for Dependencias {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // El campo solo existe en los proyectos de uv.
        if self.leido && self.entorno.usa_uv() {
            self.campo.focus_handle(cx)
        } else {
            self.foco.clone()
        }
    }
}

/// Requisitos escritos en el campo. Se pueden separar con espacios si cada uno está completo.
fn separar(texto: &str) -> Option<Vec<String>> {
    let texto = texto.trim();
    let partes: Vec<_> = texto.split_whitespace().collect();
    if !partes.is_empty() && partes.iter().all(|p| es_requisito(p)) {
        return Some(partes.into_iter().map(str::to_owned).collect());
    }
    es_requisito(texto).then(|| vec![texto.to_owned()])
}

impl Dependencias {
    pub fn nuevas(
        servicios: Servicios,
        proyecto: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let campo = cx.new(|cx| InputState::new(window, cx).placeholder(t().dependencias.ejemplo));
        Self {
            _campo: cx.subscribe_in(&campo, window, |este, _, evento, window, cx| match evento {
                InputEvent::PressEnter { .. } => este.agregar(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            servicios,
            entorno: EntornoProyecto { raiz: proyecto.clone(), ..EntornoProyecto::default() },
            proyecto,
            leido: false,
            de_confianza: false,
            nuevas: HashMap::new(),
            buscadas: false,
            campo,
            foco: cx.focus_handle(),
            grupo: GrupoDependencias::Principal,
            progreso: Progreso::default(),
        }
    }

    pub fn ocupadas(&self) -> bool {
        self.progreso.ocupado()
    }

    /// Si un cambio en el disco puede afectar a lo que se muestra.
    pub fn afecta(&self, rutas: &[PathBuf]) -> bool {
        const ARCHIVOS: [&str; 5] =
            ["pyproject.toml", "uv.lock", REQUISITOS, ".python-version", "pyvenv.cfg"];
        rutas.iter().any(|ruta| {
            *ruta == self.proyecto
                || ruta.file_name().is_some_and(|n| ARCHIVOS.iter().any(|a| n == *a))
        })
    }

    fn progreso(&mut self) -> &mut Progreso {
        &mut self.progreso
    }

    /// Vuelve a leer los archivos del proyecto. No ejecuta nada.
    pub fn leer(&mut self, cx: &mut Context<Self>) {
        if self.ocupadas() {
            return;
        }
        let (lector, proyecto) = (self.servicios.entorno.clone(), self.proyecto.clone());
        cx.spawn(async move |este, cx| {
            let entorno = smol::unblock(move || lector.leer(&proyecto)).await;
            _ = este.update(cx, |este, cx| {
                if este.ocupadas() {
                    return;
                }
                este.usar(entorno, cx);
            });
        })
        .detach();
    }

    fn usar(&mut self, entorno: EntornoProyecto, cx: &mut Context<Self>) {
        let cambio = std::mem::replace(&mut self.leido, true) && entorno != self.entorno;
        self.entorno = entorno;
        // Lo que ya se actualizó deja de estar atrasado.
        let instaladas: HashMap<_, _> = self
            .entorno
            .dependencias
            .iter()
            .map(|d| (normalizar_paquete(&d.nombre), d.instalada.as_deref()))
            .collect();
        self.nuevas.retain(|paquete, nueva| {
            instaladas.get(paquete).is_some_and(|v| *v != Some(nueva.as_str()))
        });
        if cambio {
            cx.emit(EventoDependencias::Cambiado);
        }
        cx.notify();
    }

    // Operaciones -------------------------------------------------------------------------

    /// Hace un trabajo con uv sin detener la interfaz. Solo hay uno a la vez.
    fn operar<R: Send + 'static>(
        &mut self,
        titulo: String,
        cx: &mut Context<Self>,
        trabajo: impl FnOnce(&Servicios, &Path, Trabajo) -> Result<R, Fallo> + Send + 'static,
        despues: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        if self.ocupadas() {
            return;
        }
        if !self.de_confianza {
            return cx.emit(EventoDependencias::PedirConfianza);
        }
        let (cancelacion, enviar) = self.progreso.empezar(titulo, Self::progreso, cx);
        let (servicios, proyecto) = (self.servicios.clone(), self.proyecto.clone());
        cx.spawn(async move |este, cx| {
            let (resultado, entorno) = smol::unblock(move || {
                let avisar = |linea: &str| _ = enviar.try_send(linea.to_owned());
                let resultado = match servicios.uv.detectar() {
                    EstadoUv::Disponible { ruta, .. } => trabajo(
                        &servicios,
                        &proyecto,
                        Trabajo { uv: &ruta, avisar: &avisar, cancelacion: &cancelacion },
                    ),
                    _ => Err(Fallo { texto: t().uv.ausente.into(), salida: String::new() }),
                };
                (resultado, servicios.entorno.leer(&proyecto))
            })
            .await;
            _ = este.update(cx, |este, cx| {
                este.progreso.terminar(None);
                este.usar(entorno, cx);
                match resultado {
                    Ok(resultado) => despues(este, resultado, cx),
                    Err(fallo) => este.progreso.fallo = Some(fallo),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ordenar(
        &mut self,
        titulo: String,
        ordenes: Vec<OrdenUv>,
        cx: &mut Context<Self>,
        despues: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.operar(
            titulo,
            cx,
            move |servicios, _, trabajo| {
                for orden in ordenes {
                    if trabajo.cancelacion.cancelada() {
                        return Err(FalloUv::Cancelado.into());
                    }
                    let Trabajo { uv, avisar, cancelacion } = trabajo;
                    servicios.uv.ejecutar(uv, &orden, avisar, cancelacion)?;
                }
                Ok(())
            },
            |este, (), cx| despues(este, cx),
        );
    }

    fn agregar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = self.campo.read(cx).value().to_string();
        let Some(dependencias) = separar(&texto) else { return };
        let (campo, ventana) = (self.campo.clone(), window.window_handle());
        self.agregar_paquetes(dependencias, self.grupo.clone(), cx, move |cx| {
            // Solo se vacía si salió bien, para poder corregir lo escrito.
            _ = ventana.update(cx, |_, window, cx| {
                campo.update(cx, |campo, cx| campo.set_value("", window, cx));
            });
        });
    }

    pub fn agregar_paquetes(
        &mut self,
        dependencias: Vec<String>,
        grupo: GrupoDependencias,
        cx: &mut Context<Self>,
        despues: impl FnOnce(&mut Context<Self>) + 'static,
    ) {
        let titulo =
            rellenar(t().dependencias.agregando, &[("paquete", dependencias.join(", ").as_str())]);
        let orden = OrdenUv::Agregar { carpeta: self.proyecto.clone(), dependencias, grupo };
        self.ordenar(titulo, vec![orden], cx, |_, cx| despues(cx));
    }

    fn quitar(&mut self, d: &Dependencia, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().dependencias;
        let datos = [("paquete", d.nombre.as_str())];
        let respuesta = preguntar(
            rellenar(textos.quitar_titulo, &datos),
            textos.quitar_detalle.into(),
            vec![(textos.quitar, ButtonVariant::Danger)],
            window,
            cx,
        );
        let titulo = rellenar(textos.quitando, &datos);
        let orden = OrdenUv::Quitar {
            carpeta: self.proyecto.clone(),
            paquete: d.nombre.clone(),
            grupo: d.grupo.clone(),
        };
        cx.spawn(async move |este, cx| {
            if respuesta.await.is_some() {
                _ = este.update(cx, |este, cx| este.ordenar(titulo, vec![orden], cx, |_, _| ()));
            }
        })
        .detach();
    }

    /// Sube las versiones que permitan los requisitos escritos en el proyecto.
    fn actualizar(&mut self, paquete: Option<&Dependencia>, cx: &mut Context<Self>) {
        let textos = &t().dependencias;
        let titulo = match paquete {
            Some(d) => rellenar(textos.actualizando, &[("paquete", &d.nombre)]),
            None => textos.actualizando_todo.into(),
        };
        let que = paquete.map_or(Actualizar::Todo, |d| Actualizar::Paquete(d.nombre.clone()));
        let paquete = paquete.map(|d| d.nombre.clone());
        let ordenes = vec![
            OrdenUv::Bloquear { carpeta: self.proyecto.clone(), actualizar: Some(que) },
            OrdenUv::Sincronizar { carpeta: self.proyecto.clone() },
        ];
        self.ordenar(titulo, ordenes, cx, move |este, _| {
            este.progreso.nota = este.que_falta(paquete)
        });
    }

    /// Explica por qué un paquete sigue atrasado después de actualizarlo.
    fn que_falta(&self, paquete: Option<String>) -> Option<String> {
        let atrasado = |d: &&Dependencia| {
            self.nuevas.contains_key(&normalizar_paquete(&d.nombre))
                && paquete.as_ref().is_none_or(|p| *p == d.nombre)
        };
        let atrasados: Vec<_> =
            self.entorno.dependencias.iter().filter(atrasado).map(|d| &*d.requisito).collect();
        (!atrasados.is_empty())
            .then(|| rellenar(t().dependencias.sin_subir, &[("lista", &atrasados.join(", "))]))
    }

    fn buscar_nuevas(&mut self, cx: &mut Context<Self>) {
        let Some(entorno) = self.entorno.entorno.clone() else { return };
        self.operar(
            t().dependencias.buscando.into(),
            cx,
            move |servicios, _, Trabajo { uv, cancelacion, .. }| {
                Ok(servicios.uv.versiones_nuevas(uv, &entorno, cancelacion)?)
            },
            |este, nuevas, _| {
                este.buscadas = true;
                este.nuevas = nuevas
                    .into_iter()
                    .map(|n| (normalizar_paquete(&n.paquete), n.version))
                    .collect();
                if este.atrasadas() == 0 {
                    este.progreso.nota = Some(t().dependencias.al_dia.into());
                }
            },
        );
    }

    /// Dependencias propias atrasadas, sin contar las que traen otras.
    fn atrasadas(&self) -> usize {
        let lista = self.entorno.dependencias.iter();
        lista.filter(|d| self.nuevas.contains_key(&normalizar_paquete(&d.nombre))).count()
    }

    fn sincronizar(&mut self, cx: &mut Context<Self>) {
        let orden = OrdenUv::Sincronizar { carpeta: self.proyecto.clone() };
        self.ordenar(t().dependencias.preparando.into(), vec![orden], cx, |_, _| ());
    }

    // Proyectos sin uv --------------------------------------------------------------------

    /// Instala `requirements.txt`. Pide permiso si para eso hay que crear un entorno.
    fn instalar_requisitos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().dependencias;
        let carpeta = self.proyecto.clone();
        let nuevo = self.entorno.entorno.is_none();
        let entorno = self.entorno.entorno.clone().unwrap_or_else(|| carpeta.join(".venv"));
        let mut ordenes = vec![];
        if nuevo {
            ordenes.push(OrdenUv::CrearEntorno {
                carpeta: carpeta.clone(),
                python: self.entorno.fijada.clone(),
            });
        }
        let detalle = if nuevo { textos.instalar_crea } else { textos.instalar_usa };
        let detalle = rellenar(detalle, &[("ruta", &entorno.to_string_lossy())]);
        ordenes.push(OrdenUv::InstalarRequisitos { carpeta, entorno, archivo: REQUISITOS.into() });
        let respuesta = preguntar(
            textos.instalar_titulo.into(),
            detalle,
            vec![(textos.instalar, ButtonVariant::Primary)],
            window,
            cx,
        );
        cx.spawn(async move |este, cx| {
            if respuesta.await.is_some() {
                _ = este.update(cx, |este, cx| {
                    este.ordenar(t().dependencias.instalando.into(), ordenes, cx, |_, _| ());
                });
            }
        })
        .detach();
    }

    fn adoptar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().dependencias;
        let detalle = match self.servicios.adoptar.faltan(&self.proyecto) {
            Ok(faltan) if faltan.is_empty() => textos.adoptar_nada.into(),
            Ok(faltan) => rellenar(textos.adoptar_detalle, &[("lista", &faltan.join(", "))]),
            Err(fallo) => {
                self.progreso.fallo = Some(MotivoFallo::Disco(fallo).into());
                return cx.notify();
            }
        };
        let respuesta = preguntar(
            textos.adoptar_titulo.into(),
            detalle,
            vec![(textos.adoptar, ButtonVariant::Primary)],
            window,
            cx,
        );
        cx.spawn(async move |este, cx| {
            if respuesta.await.is_none() {
                return;
            }
            _ = este.update(cx, |este, cx| {
                let entorno = este.entorno.clone();
                este.operar(
                    t().dependencias.adoptando.into(),
                    cx,
                    move |servicios, proyecto, trabajo| {
                        let Trabajo { uv, avisar, cancelacion } = trabajo;
                        Ok(servicios.adoptar.ejecutar(
                            uv,
                            proyecto,
                            &entorno,
                            avisar,
                            cancelacion,
                        )?)
                    },
                    |_, (), _| (),
                );
            });
        })
        .detach();
    }

    // Versión de Python -------------------------------------------------------------------

    /// Pregunta qué versión usar y, tras confirmarlo, vuelve a crear el entorno.
    pub fn cambiar_python(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().dependencias;
        if self.ocupadas() || window.has_active_dialog(cx) {
            return;
        }
        if !self.entorno.usa_uv() {
            return window.push_notification(Notification::info(textos.python_sin_uv), cx);
        }
        let (uv, rango) = (self.servicios.uv.clone(), self.entorno.admite.clone());
        let consulta = smol::unblock(move || {
            let EstadoUv::Disponible { ruta, .. } = uv.detectar() else {
                return Err(t().uv.ausente);
            };
            uv.versiones_python(&ruta).map_err(|fallo| mensajes::uv(&fallo))
        });
        cx.spawn_in(window, async move |este, cx| {
            let versiones = match consulta.await {
                Ok(versiones) => versiones,
                Err(texto) => {
                    _ = cx.update(|window, cx| {
                        window.push_notification(Notification::error(texto), cx);
                    });
                    return;
                }
            };
            let versiones = ofrecidas(versiones, rango.as_deref());
            let pregunta = este.update_in(cx, |este, window, cx| {
                let en_uso = en_uso(&versiones, &este.entorno);
                let detalle = match &rango {
                    Some(rango) => rellenar(textos.python_rango, &[("rango", rango)]),
                    None => String::new(),
                };
                let opciones = versiones
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let nota = if en_uso == Some(i) {
                            textos.python_actual
                        } else if v.instalada {
                            t().asistente.instalada
                        } else {
                            t().asistente.descargable
                        };
                        (rellenar(t().proyecto.python, &[("version", &v.nombre())]), nota)
                    })
                    .collect();
                elegir(textos.python_titulo.into(), detalle, opciones, window, cx)
            });
            let Ok(pregunta) = pregunta else { return };
            let Some(version) = pregunta.await.and_then(|i| versiones.into_iter().nth(i)) else {
                return;
            };
            let confirmada = este.update_in(cx, |este, window, cx| {
                let entorno = este.entorno.raiz.join(".venv");
                let nombre = version.nombre();
                let datos = [("version", &*nombre), ("ruta", &entorno.to_string_lossy())];
                preguntar(
                    rellenar(textos.python_confirmar, &datos),
                    rellenar(textos.python_detalle, &datos),
                    vec![(textos.python_cambiar, ButtonVariant::Primary)],
                    window,
                    cx,
                )
            });
            let Ok(confirmada) = confirmada else { return };
            let confirmada = confirmada.await.is_some();
            _ = este.update(cx, |este, cx| {
                // Con dos diálogos seguidos, el segundo no sabe a dónde devolver el teclado.
                cx.emit(EventoDependencias::Salir);
                if confirmada {
                    este.recrear(version, cx);
                }
            });
        })
        .detach();
    }

    fn recrear(&mut self, version: VersionPython, cx: &mut Context<Self>) {
        let raiz = self.entorno.raiz.clone();
        let titulo = rellenar(t().dependencias.python_cambiando, &[("version", &version.version)]);
        self.operar(
            titulo,
            cx,
            move |servicios, _, Trabajo { uv, avisar, cancelacion }| {
                Ok(servicios.cambiar_python.ejecutar(uv, &raiz, &version, avisar, cancelacion)?)
            },
            |este, (), _| {
                let version = este.entorno.version.clone().unwrap_or_default();
                este.progreso.nota =
                    Some(rellenar(t().dependencias.python_listo, &[("version", &version)]));
            },
        );
    }

    // Dibujo ------------------------------------------------------------------------------

    fn grupos(&self) -> Vec<GrupoDependencias> {
        let mut grupos = vec![
            GrupoDependencias::Principal,
            GrupoDependencias::Desarrollo(GrupoDependencias::HABITUAL.into()),
        ];
        for d in &self.entorno.dependencias {
            if !grupos.contains(&d.grupo) {
                grupos.push(d.grupo.clone());
            }
        }
        grupos
    }

    fn para_agregar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().dependencias;
        let texto = self.campo.read(cx).value().to_string();
        let valido = separar(&texto).is_some();
        let (este, elegido, grupos) = (cx.entity(), self.grupo.clone(), self.grupos());
        v_flex()
            .gap_2()
            .child(Input::new(&self.campo).small().aria_label(textos.agregar_campo))
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(
                        Button::new("grupo")
                            .ghost()
                            .small()
                            .label(nombre_de_grupo(&self.grupo))
                            .dropdown_caret(true)
                            .tooltip(textos.grupo)
                            .dropdown_menu(move |menu, _, _| {
                                grupos.iter().fold(menu, |menu, grupo| {
                                    let (este, suyo) = (este.clone(), grupo.clone());
                                    menu.item(
                                        PopupMenuItem::new(nombre_de_grupo(grupo))
                                            .checked(*grupo == elegido)
                                            .on_click(move |_, _, cx| {
                                                este.update(cx, |este, cx| {
                                                    este.grupo = suyo.clone();
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                })
                            }),
                    )
                    .child(
                        Button::new("agregar-dependencia")
                            .primary()
                            .small()
                            .label(textos.agregar)
                            .disabled(!valido || self.ocupadas())
                            .on_click(cx.listener(|este, _, window, cx| este.agregar(window, cx))),
                    ),
            )
    }

    fn fila(&self, i: usize, con_uv: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().dependencias;
        let d = &self.entorno.dependencias[i];
        let nueva = self.nuevas.get(&normalizar_paquete(&d.nombre)).cloned();
        let datos = [("paquete", d.nombre.as_str()), ("version", nueva.as_deref().unwrap_or(""))];
        let (subir, quitar) =
            (rellenar(textos.actualizar_a, &datos), rellenar(textos.quitar_paquete, &datos));
        let (para_subir, para_quitar) = (d.clone(), d.clone());
        h_flex()
            .id(("dependencia", i))
            .min_h(px(30.))
            .pl_2()
            .pr_1()
            .gap_1()
            .rounded_md()
            .hover(|este| este.bg(tema::fondo()))
            .tooltip({
                let requisito = SharedString::from(d.requisito.clone());
                move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(requisito.clone()).build(window, cx)
                }
            })
            .child(div().flex_1().min_w_0().truncate().text_sm().child(d.nombre.clone()))
            .child(match &d.instalada {
                Some(version) => {
                    div().text_xs().text_color(tema::texto_suave()).child(version.clone())
                }
                None => div().text_xs().text_color(tema::aviso()).child(textos.sin_instalar),
            })
            .when(con_uv && nueva.is_some(), |este| {
                este.child(
                    Button::new(("subir", i))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::CircleArrowUp).text_color(tema::exito()))
                        .label(nueva.unwrap_or_default())
                        .tooltip(subir)
                        .disabled(self.ocupadas())
                        .on_click(cx.listener(move |este, _, _, cx| {
                            este.actualizar(Some(&para_subir), cx);
                        })),
                )
            })
            .when(con_uv, |este| {
                este.child(
                    Button::new(("quitar", i))
                        .ghost()
                        .xsmall()
                        .icon(IconName::X)
                        .tooltip(quitar)
                        .disabled(self.ocupadas())
                        .on_click(cx.listener(move |este, _, window, cx| {
                            este.quitar(&para_quitar, window, cx);
                        })),
                )
            })
    }

    fn lista(&self, con_uv: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut lista = v_flex().gap_px();
        for grupo in self.grupos() {
            let suyas: Vec<_> = self
                .entorno
                .dependencias
                .iter()
                .enumerate()
                .filter(|(_, d)| d.grupo == grupo)
                .map(|(i, _)| i)
                .collect();
            if suyas.is_empty() {
                continue;
            }
            lista = lista
                .child(
                    div()
                        .pt_2()
                        .px_2()
                        .text_xs()
                        .font_semibold()
                        .text_color(tema::texto_suave())
                        .child(nombre_de_grupo(&grupo)),
                )
                .children(suyas.into_iter().map(|i| self.fila(i, con_uv, cx)));
        }
        lista
    }

    /// Qué se puede hacer en un proyecto que uv no administra.
    fn sin_uv(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().dependencias;
        let texto = match self.entorno.administrador {
            Administrador::Otro => textos.de_otra_herramienta,
            _ if self.entorno.entorno.is_some() => textos.sin_uv_con_entorno,
            _ => textos.sin_uv,
        };
        let de_otra = self.entorno.administrador == Administrador::Otro;
        v_flex()
            .gap_2()
            .child(div().text_sm().text_color(tema::texto_suave()).child(texto))
            .when(self.entorno.tiene_requirements, |este| {
                este.child(
                    Button::new("instalar-requisitos")
                        .outline()
                        .small()
                        .label(textos.instalar_requisitos)
                        .disabled(self.ocupadas())
                        .on_click(cx.listener(|este, _, window, cx| {
                            este.instalar_requisitos(window, cx);
                        })),
                )
            })
            .when(!de_otra, |este| {
                este.child(
                    Button::new("adoptar-uv")
                        .outline()
                        .small()
                        .label(textos.pasar_a_uv)
                        .disabled(self.ocupadas())
                        .on_click(cx.listener(|este, _, window, cx| este.adoptar(window, cx))),
                )
            })
    }

    fn con_versiones(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().dependencias;
        let boton = |id: &'static str, texto: &'static str| {
            Button::new(id).ghost().small().label(texto).disabled(self.ocupadas())
        };
        h_flex()
            .flex_wrap()
            .gap_1()
            .map(|este| {
                if self.entorno.entorno.is_none() {
                    return este.child(
                        boton("preparar-entorno", textos.preparar)
                            .on_click(cx.listener(|este, _, _, cx| este.sincronizar(cx))),
                    );
                }
                este.child(
                    boton("buscar-versiones", textos.buscar_nuevas)
                        .icon(IconName::RefreshCw)
                        .on_click(cx.listener(|este, _, _, cx| este.buscar_nuevas(cx))),
                )
            })
            .when(self.buscadas && self.atrasadas() > 0, |este| {
                este.child(
                    boton("actualizar-todo", textos.actualizar_todo)
                        .selected(true)
                        .on_click(cx.listener(|este, _, _, cx| este.actualizar(None, cx))),
                )
            })
    }
}

/// Si es esa versión. uv puede anotar solo la serie en el entorno: 3.15 vale por 3.15.3.
fn es_version(version: &str, anotada: &str) -> bool {
    version.strip_prefix(anotada).is_some_and(|resto| resto.is_empty() || resto.starts_with('.'))
}

/// Cuál es la del entorno. Una variante solo se distingue por lo que fija `.python-version`.
fn en_uso(versiones: &[VersionPython], entorno: &EntornoProyecto) -> Option<usize> {
    let fijada = entorno.fijada.as_deref();
    let exacta = versiones.iter().position(|v| v.es_avanzada() && fijada == Some(&*v.clave));
    exacta.or_else(|| {
        let anotada = entorno.version.as_deref()?;
        versiones.iter().position(|v| !v.es_avanzada() && es_version(&v.version, anotada))
    })
}

/// Versiones que admite el proyecto: una por serie y, al final, las que casi nadie necesita.
fn ofrecidas(versiones: Vec<VersionPython>, rango: Option<&str>) -> Vec<VersionPython> {
    let rango = rango.and_then(RangoPython::leer);
    let admitidas =
        versiones.into_iter().filter(|v| rango.as_ref().is_none_or(|r| r.admite(v.numeros)));
    let (avanzadas, normales): (Vec<_>, Vec<_>) = admitidas.partition(VersionPython::es_avanzada);
    let mut ofrecidas = versiones_habituales(&normales);
    ofrecidas.extend(avanzadas);
    ofrecidas
}

fn nombre_de_grupo(grupo: &GrupoDependencias) -> String {
    let textos = &t().dependencias;
    match grupo {
        GrupoDependencias::Principal => textos.principales.into(),
        GrupoDependencias::Desarrollo(nombre) if nombre == GrupoDependencias::HABITUAL => {
            textos.de_desarrollo.into()
        }
        GrupoDependencias::Desarrollo(nombre) => rellenar(textos.de_grupo, &[("nombre", nombre)]),
        GrupoDependencias::Extra(nombre) => rellenar(textos.de_extra, &[("nombre", nombre)]),
    }
}

impl Render for Dependencias {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().dependencias;
        let con_uv = self.entorno.usa_uv();
        let vacio = self.entorno.dependencias.is_empty();
        v_flex()
            .id("dependencias")
            .track_focus(&self.foco)
            .size_full()
            .overflow_y_scroll()
            .px_2()
            .pb_2()
            .gap_3()
            .on_action(cx.listener(|_, _: &crate::acciones::Volver, _, cx| {
                cx.emit(EventoDependencias::Salir);
            }))
            .child(div().text_sm().font_semibold().child(textos.titulo))
            .when_some(self.entorno.ilegible.clone(), |este, detalle| {
                let texto = rellenar(textos.ilegible, &[("detalle", &detalle)]);
                este.child(div().text_sm().text_color(tema::aviso()).child(texto))
            })
            .when(self.leido && con_uv, |este| este.child(self.para_agregar(cx)))
            .when(self.leido && !con_uv && self.entorno.ilegible.is_none(), |este| {
                este.child(self.sin_uv(cx))
            })
            .children(self.progreso.dibujar(Self::progreso, cx))
            .when(!vacio, |este| este.child(self.lista(con_uv, cx)))
            .when(self.leido && con_uv && vacio, |este| {
                este.child(div().text_sm().text_color(tema::texto_suave()).child(textos.ninguna))
            })
            .when(self.leido && con_uv, |este| este.child(self.con_versiones(cx)))
    }
}

#[cfg(test)]
mod pruebas_de_separar {
    use super::{es_version, separar};

    #[test]
    fn reconoce_la_version_en_uso() {
        assert!(es_version("3.15.3", "3.15.3") && es_version("3.15.3", "3.15"));
        assert!(!es_version("3.15.3", "3.1") && !es_version("3.15.3", "3.15.30"));
    }

    #[test]
    fn separa_varios_paquetes_sin_partir_uno_con_espacios() {
        let lista = |texto| separar(texto).map(|l| l.join("|"));
        assert_eq!(lista("httpx"), Some("httpx".into()));
        assert_eq!(
            lista(" django  celery[redis]>=5,<6 "),
            Some("django|celery[redis]>=5,<6".into())
        );
        assert_eq!(lista("django >= 5"), Some("django >= 5".into()));
        assert_eq!(lista("--index-url x"), None);
        assert_eq!(lista("  "), None);
    }
}

#[cfg(test)]
mod pruebas;
