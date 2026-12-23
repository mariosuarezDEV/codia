//! Une el panel de Django con el proyecto: órdenes, aplicaciones, paquetes y Celery.

use std::path::{Path, PathBuf};

use codia_aplicacion::{
    Cancelacion, Edicion, FalloDepurar, FalloPrograma, INSTALADAS, MANAGE, ProyectoDjango,
};
use codia_dominio::{
    CELERY_AL_INICIAR, Ejecucion, Integracion, Objetivo, agregar_a, aplicacion_de_celery,
    es_identificador, lineas_nuevas, ordenes_de, separar_argumentos,
};
use gpui_kit::{
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
    *,
};

use super::{
    Destino, Lateral, VistaProyecto,
    codigo::aviso_con_accion,
    panel_django::{EventoDjango, PanelDjango, Servicio, paquetes_de},
    terminales::Clase,
};
use crate::{
    dialogos::{elegir, pedir_texto, proponer},
    mensajes,
    textos::{rellenar, t},
};

#[cfg(test)]
mod pruebas;

const DOCUMENTACION_CELERY: &str =
    "https://docs.celeryq.dev/en/stable/django/first-steps-with-django.html";
/// La primera opción de una propuesta siempre es aceptarla.
const ACEPTADO: usize = 0;
/// Con lo que Django explica que una orden no se puede hacer.
const EXPLICADO: &str = "CommandError:";

fn de_manage(argumentos: Vec<String>) -> Ejecucion {
    Ejecucion {
        objetivo: Objetivo::Archivo(MANAGE.into()),
        argumentos,
        variables: vec![],
        archivo_variables: None,
    }
}

/// Celery no admite Windows de forma oficial: con un solo proceso funciona bien.
fn de_servicio(paquete: &str, servicio: Servicio) -> Ejecucion {
    if servicio == Servicio::Servidor {
        return de_manage(vec![servicio.orden().into()]);
    }
    let mut argumentos = vec!["-A".into(), paquete.into(), servicio.orden().into()];
    if servicio == Servicio::Worker {
        argumentos.push("--pool=solo".into());
    }
    argumentos.push("--loglevel=info".into());
    Ejecucion { objetivo: Objetivo::Programa("celery".into()), ..de_manage(argumentos) }
}

fn con_signo(lineas: &[String]) -> String {
    lineas.iter().map(|l| format!("+ {l}")).collect::<Vec<_>>().join("\n")
}

impl VistaProyecto {
    pub fn es_django(&self, cx: &App) -> bool {
        self.django.read(cx).proyecto.is_some()
    }

    /// Le cuenta al panel qué paquetes hay y qué está funcionando.
    pub(super) fn poner_al_dia_django(&self, cx: &mut Context<Self>) {
        let paquetes = paquetes_de(&self.dependencias.read(cx).entorno.dependencias);
        let en_marcha = self
            .terminales
            .iter()
            .filter(|p| !p.clase.es_interprete() && p.vista.read(cx).en_marcha())
            .map(|p| p.titulo.clone())
            .collect();
        self.django.update(cx, |django, cx| django.poner(paquetes, en_marcha, cx));
    }

    /// Hace algo que necesita `manage.py`; si no lo hay, lo dice.
    fn con_django(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        hacer: impl FnOnce(&mut Self, ProyectoDjango, &mut Window, &mut Context<Self>) + 'static,
    ) {
        match self.django.read(cx).proyecto.clone() {
            Some(proyecto) => self.con_confianza(window, cx, |este, window, cx| {
                hacer(este, proyecto, window, cx);
            }),
            None => {
                window.push_notification(Notification::info(t().django.sin_manage), cx);
            }
        }
    }

    pub(super) fn ver_django(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Django, cx);
        self.django.focus_handle(cx).focus(window, cx);
    }

    pub(super) fn al_usar_django(
        &mut self,
        _: &Entity<PanelDjango>,
        evento: &EventoDjango,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoDjango::Orden { orden, depurar } => self.ordenar(orden, *depurar, window, cx),
            EventoDjango::OtraOrden => self.otra_orden(window, cx),
            EventoDjango::NuevaApp => self.nueva_app(window, cx),
            EventoDjango::Abrir(ruta) => self.abrir(ruta.clone(), Destino::Ninguno, window, cx),
            EventoDjango::Agregar(app) => self.agregar_app(app, window, cx).detach(),
            EventoDjango::Configurar(integracion) => self.configurar(integracion, window, cx),
            EventoDjango::Iniciar(servicio) => {
                self.iniciar_celery(vec![*servicio], window, cx);
            }
            EventoDjango::IniciarTodo => self.iniciar_todo(window, cx),
            EventoDjango::DetenerTodo => self.detener_todo(cx),
            EventoDjango::Detener(titulo) => self.detener_titulo(titulo, cx),
            EventoDjango::Salir => self.enfocar(window, cx),
        }
    }

    // Órdenes -----------------------------------------------------------------------------

    pub(super) fn ordenar(
        &mut self,
        orden: &str,
        depurar: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (titulo, ejecucion) = (orden.to_owned(), de_manage(vec![orden.to_owned()]));
        let clase = if depurar { Clase::Depuracion } else { Clase::Programa };
        self.con_django(window, cx, move |este, _, window, cx| {
            este.poner_en_marcha(titulo, clase(ejecucion), window, cx);
        });
    }

    /// Ejecuta `manage.py` sin terminal y espera su respuesta.
    fn preguntar_a_manage(
        &self,
        argumentos: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<String, String>> {
        let (servicios, raiz) = (self.servicios.clone(), self.raiz.clone());
        cx.background_spawn(smol::unblock(move || {
            let lanzamiento = servicios
                .lanzador
                .preparar(&raiz, &de_manage(argumentos))
                .map_err(|fallo| mensajes::depurar(&FalloDepurar::from(fallo)))?;
            let salida = servicios.ejecutor.ejecutar(&lanzamiento, &Cancelacion::default());
            salida.map_err(|fallo| {
                let FalloPrograma::Error(salida) = fallo else { return String::new() };
                // Lo demás podría citar algún ajuste, y ahí hay contraseñas.
                let explicado = salida.lines().find_map(|l| l.trim().strip_prefix(EXPLICADO));
                explicado.map_or(t().django.fallo.to_owned(), |l| l.trim().to_owned())
            })
        }))
    }

    /// Ofrece todo lo que `manage.py` sabe hacer, incluido lo que agregue el proyecto.
    pub(super) fn otra_orden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.con_django(window, cx, |este, _, window, cx| {
            let textos = &t().django;
            let ayuda = este.preguntar_a_manage(vec!["help".into(), "--commands".into()], cx);
            cx.spawn_in(window, async move |este, cx| {
                let mut ordenes = match ayuda.await {
                    Ok(salida) => ordenes_de(&salida),
                    Err(texto) => {
                        _ = cx.update(|window, cx| {
                            window.push_notification(Notification::error(texto), cx);
                        });
                        return;
                    }
                };
                let opciones = ordenes.iter().map(|o| (o.clone(), "")).collect();
                let (titulo, detalle) =
                    (t().acciones.otra_orden.into(), textos.otra_detalle.into());
                let elegida = cx.update(|w, cx| elegir(titulo, detalle, opciones, w, cx));
                let Ok(elegida) = elegida else { return };
                let Some(i) = elegida.await else { return };
                let orden = ordenes.swap_remove(i);
                let titulo = rellenar(textos.argumentos, &[("orden", &orden)]);
                let validar = |texto: &str| match separar_argumentos(texto) {
                    Ok(_) => None,
                    Err(_) => Some(t().django.comillas),
                };
                let escritos = cx.update(|w, cx| {
                    pedir_texto(titulo, String::new(), validar, t().acciones.ejecutar, w, cx)
                });
                let Ok(escritos) = escritos else { return };
                let Some(Ok(escritos)) = escritos.await.map(|e| separar_argumentos(&e)) else {
                    return;
                };
                let argumentos = [vec![orden.clone()], escritos].concat();
                _ = este.update_in(cx, |este, window, cx| {
                    let clase = Clase::Programa(de_manage(argumentos));
                    este.poner_en_marcha(orden, clase, window, cx);
                });
            })
            .detach();
        });
    }

    // Aplicaciones ------------------------------------------------------------------------

    pub(super) fn nueva_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.con_django(window, cx, |este, _, window, cx| {
            let textos = &t().django;
            let nombre = pedir_texto(
                textos.nombre_app.into(),
                String::new(),
                |texto| (!es_identificador(texto)).then_some(t().nombre_invalido.identificador),
                textos.crear,
                window,
                cx,
            );
            let raiz = este.raiz.clone();
            cx.spawn_in(window, async move |este, cx| {
                let Some(app) = nombre.await else { return };
                let argumentos = vec!["startapp".into(), app.clone()];
                let creada = este.update(cx, |este, cx| este.preguntar_a_manage(argumentos, cx));
                let Ok(creada) = creada else { return };
                let creada = creada.await;
                let leido = este.update(cx, |este, cx| este.django.update(cx, |d, cx| d.leer(cx)));
                if let Ok(leido) = leido {
                    leido.await;
                }
                if let Err(texto) = creada {
                    _ = cx.update(|window, cx| {
                        window.push_notification(Notification::error(texto).autohide(false), cx);
                    });
                    return;
                }
                let agregada = este.update_in(cx, |este, w, cx| este.agregar_app(&app, w, cx));
                if let Ok(agregada) = agregada {
                    agregada.await;
                }
                // Después de responder: abrir un archivo le quitaría el teclado a la pregunta.
                _ = este.update_in(cx, |este, window, cx| {
                    este.abrir(raiz.join(app).join("models.py"), Destino::Ninguno, window, cx);
                });
            })
            .detach();
        });
    }

    /// Enseña cómo quedaría `INSTALLED_APPS` y la cambia si se acepta.
    fn agregar_app(
        &mut self,
        app: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<usize>> {
        let elemento = format!("\"{app}\"");
        let titulo = rellenar(t().django.agregar_titulo, &[("nombre", app)]);
        let calcular = move |ajustes: &str| agregar_a(ajustes, INSTALADAS, &elemento, false);
        self.proponer_ajustes(titulo, calcular, vec![], window, cx)
    }

    /// Calcula unos ajustes nuevos, enseña qué cambia y los escribe solo si se acepta. Devuelve
    /// la opción elegida: `ACEPTADO` cuando ya están escritos.
    fn proponer_ajustes(
        &mut self,
        titulo: String,
        calcular: impl FnOnce(&str) -> Option<String> + 'static,
        mas_opciones: Vec<(&'static str, ButtonVariant)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<usize>> {
        let textos = &t().django;
        let ruta = self.django.read(cx).proyecto.as_ref().and_then(|p| p.ajustes.clone());
        let Some(ruta) = ruta else {
            window.push_notification(Notification::warning(textos.sin_ajustes), cx);
            return Task::ready(None);
        };
        let actual = self.leer_texto(&ruta, cx);
        let relativa =
            ruta.strip_prefix(&self.raiz).unwrap_or(&ruta).to_string_lossy().into_owned();
        cx.spawn_in(window, async move |este, cx| {
            let antes = actual.await.unwrap_or_default();
            let Some(despues) = calcular(&antes) else {
                _ = cx.update(|window, cx| {
                    window.push_notification(Notification::warning(textos.sin_sitio), cx);
                });
                return None;
            };
            let cambio = con_signo(&lineas_nuevas(&antes, &despues));
            let detalle = rellenar(textos.cambio, &[("ruta", &relativa)]);
            let mut opciones = vec![(textos.agregar, ButtonVariant::Primary)];
            opciones.extend(mas_opciones);
            let respuesta =
                cx.update(|w, cx| proponer(titulo, detalle, cambio, opciones, w, cx)).ok()?;
            let elegida = respuesta.await?;
            if elegida == ACEPTADO {
                let edicion = Edicion { ruta, antes, despues, cambios: 1 };
                let hecho =
                    este.update_in(cx, |este, w, cx| este.aplicar(vec![edicion], w, cx)).ok()?;
                if !hecho.await {
                    return None;
                }
                _ = este.update(cx, |este, cx| este.django.update(cx, |d, cx| d.releer(cx)));
            }
            Some(elegida)
        })
    }

    // Paquetes ----------------------------------------------------------------------------

    /// Ofrece lo que la documentación de un paquete dice que hay que poner en los ajustes.
    fn configurar(
        &mut self,
        integracion: &'static Integracion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let proyecto = self.django.read(cx).proyecto.as_ref();
        if proyecto.is_some_and(|p| p.configurados.contains(&integracion.paquete)) {
            return cx.open_url(integracion.documentacion);
        }
        let textos = &t().django;
        let titulo = rellenar(textos.configurar_titulo, &[("nombre", integracion.paquete)]);
        let opciones = vec![(textos.documentacion, ButtonVariant::Secondary)];
        let calcular = |ajustes: &str| integracion.aplicar(ajustes);
        let elegida = self.proponer_ajustes(titulo, calcular, opciones, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let Some(elegida) = elegida.await else { return };
            _ = este.update_in(cx, |_, window, cx| {
                if elegida != ACEPTADO {
                    cx.open_url(integracion.documentacion);
                } else if !integracion.rutas.is_empty() {
                    // Dónde va cada ruta lo decide quien hace el proyecto.
                    let aviso = aviso_con_accion(
                        Notification::info(textos.faltan_rutas).autohide(false),
                        textos.copiar_rutas,
                        |_, _, cx| {
                            let rutas = ClipboardItem::new_string(integracion.rutas.into());
                            cx.write_to_clipboard(rutas);
                        },
                        cx,
                    );
                    window.push_notification(aviso, cx);
                }
            });
        })
        .detach();
    }

    // Celery ------------------------------------------------------------------------------

    pub(super) fn iniciar_todo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Van juntos: si hay que preguntar algo, la terminal del servidor taparía la pregunta.
        self.iniciar_celery(Servicio::TODOS.into(), window, cx);
    }

    pub(super) fn iniciar_celery(
        &mut self,
        servicios: Vec<Servicio>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.con_django(window, cx, |este, proyecto, window, cx| {
            let textos = &t().django;
            if !este.django.read(cx).con_celery() {
                return window.push_notification(Notification::info(textos.sin_celery), cx);
            }
            let Some(modulo) = proyecto.modulo.clone() else {
                return window.push_notification(Notification::warning(textos.sin_ajustes), cx);
            };
            if proyecto.con_celery {
                return este.poner_servicios(&modulo, &servicios, window, cx);
            }
            este.ofrecer_celery(modulo, servicios, window, cx);
        });
    }

    fn poner_servicios(
        &mut self,
        modulo: &str,
        servicios: &[Servicio],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paquete = modulo.split('.').next().unwrap_or(modulo);
        for servicio in servicios {
            let clase = Clase::Programa(de_servicio(paquete, *servicio));
            self.poner_en_marcha(servicio.orden().into(), clase, window, cx);
        }
    }

    /// El proyecto se creó sin nada de Celery: enseña lo que pide su documentación.
    fn ofrecer_celery(
        &mut self,
        modulo: String,
        servicios: Vec<Servicio>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().django;
        let paquete = modulo.split('.').next().unwrap_or(&modulo).to_owned();
        let carpeta = self.raiz.join(&paquete);
        let (aplicacion, inicio) = (carpeta.join("celery.py"), carpeta.join("__init__.py"));
        let codigo = aplicacion_de_celery(&modulo);
        let muestra = format!(
            "# {paquete}/celery.py\n{codigo}\n# {paquete}/__init__.py\n{CELERY_AL_INICIAR}"
        );
        let opciones = vec![
            (textos.crear, ButtonVariant::Primary),
            (textos.documentacion, ButtonVariant::Secondary),
        ];
        let respuesta = proponer(
            textos.celery_titulo.into(),
            textos.celery_detalle.into(),
            muestra,
            opciones,
            window,
            cx,
        );
        let actual = self.leer_texto(&inicio, cx);
        cx.spawn_in(window, async move |este, cx| {
            match respuesta.await {
                Some(0) => {}
                Some(_) => {
                    _ = cx.update(|_, cx| cx.open_url(DOCUMENTACION_CELERY));
                    return;
                }
                None => return,
            }
            let antes = actual.await.unwrap_or_default();
            let separador = if antes.trim().is_empty() { "" } else { "\n" };
            let despues = format!("{CELERY_AL_INICIAR}{separador}{antes}");
            let nuevo =
                |ruta: PathBuf, antes, despues| Edicion { ruta, antes, despues, cambios: 1 };
            let ediciones = vec![
                nuevo(aplicacion.clone(), String::new(), codigo),
                nuevo(inicio, antes, despues),
            ];
            let hecho = este.update_in(cx, |este, w, cx| este.aplicar(ediciones, w, cx));
            let Ok(hecho) = hecho else { return };
            if hecho.await {
                _ = este.update_in(cx, |este, window, cx| {
                    este.django.update(cx, |d, cx| d.releer(cx));
                    este.abrir(aplicacion, Destino::Ninguno, window, cx);
                    este.poner_servicios(&modulo, &servicios, window, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn detener_titulo(&mut self, titulo: &str, cx: &mut Context<Self>) {
        let vista = self
            .terminales
            .iter()
            .find(|p| p.titulo == titulo && p.vista.read(cx).en_marcha())
            .map(|p| p.vista.clone());
        if let Some(vista) = vista {
            vista.update(
                cx,
                |vista, cx| {
                    if vista.teclado_cedido { vista.cerrar() } else { vista.detener(cx) }
                },
            );
        }
    }

    fn detener_todo(&mut self, cx: &mut Context<Self>) {
        for servicio in Servicio::TODOS {
            self.detener_titulo(servicio.orden(), cx);
        }
    }

    /// Texto de un archivo: el del editor si está abierto o, si no, el del disco.
    pub(super) fn leer_texto(&self, ruta: &Path, cx: &mut Context<Self>) -> Task<Option<String>> {
        if let Some((panel, i)) = self.lugar(ruta, cx) {
            let texto = self.paneles[panel].pestañas[i].archivo.read(cx).texto(cx);
            return Task::ready(Some(texto));
        }
        let (documentos, ruta) = (self.servicios.documentos.clone(), ruta.to_owned());
        cx.background_spawn(smol::unblock(move || {
            documentos.abrir(&ruta).ok().map(|d| d.guardado.to_string())
        }))
    }
}
