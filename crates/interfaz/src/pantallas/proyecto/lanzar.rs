//! Poner en marcha programas, pruebas y depuraciones, que acaban todos en una terminal.

use std::path::Path;

use codia_aplicacion::{
    Avance, Cancelacion, FalloDepurar, FalloPruebas, Lanzamiento, PedidoPruebas, PythonDepurable,
    Relato,
};
use codia_dominio::GrupoDependencias;
use gpui_kit::{
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
    prelude::*,
    *,
};

use super::{
    Destino, Lateral, VistaProyecto, panel_depuracion::EventoDepuracion,
    panel_depuracion::PanelDepuracion, panel_pruebas::EventoPruebas, panel_pruebas::PanelPruebas,
    terminales::Clase,
};
use crate::{
    dialogos::preguntar,
    mensajes,
    servicios::Servicios,
    textos::{rellenar, t},
};

/// Un programa listo para abrirse y lo que hay que atender mientras funciona.
struct Preparado {
    lanzamiento: Lanzamiento,
    relato: Option<Box<dyn Relato>>,
    /// Dónde va a esperar al depurador.
    puerto: Option<u16>,
}

fn preparar(
    servicios: &Servicios,
    raiz: &Path,
    clase: &Clase,
    cancelacion: &Cancelacion,
) -> Result<Preparado, FalloDepurar> {
    let (ejecucion, relato) = match clase {
        Clase::Programa(ejecucion) | Clase::Depuracion(ejecucion) => (ejecucion.clone(), None),
        Clase::Pruebas(pedido) => {
            let (ejecucion, relato) =
                servicios.probar.preparar(pedido).map_err(|fallo| match fallo {
                    FalloPruebas::Disco(fallo) => FalloDepurar::Disco(fallo),
                    otro => FalloDepurar::Otro(otro.to_string()),
                })?;
            (ejecucion, Some(relato))
        }
        Clase::Interprete => return Err(FalloDepurar::NoEsPython),
    };
    if clase.se_depura() {
        let (lanzamiento, puerto) = servicios.depurar.preparar(raiz, &ejecucion, cancelacion)?;
        return Ok(Preparado { lanzamiento, relato, puerto: Some(puerto) });
    }
    let lanzamiento = servicios.lanzador.preparar(raiz, &ejecucion).ok_or(FalloDepurar::SinUv)?;
    Ok(Preparado { lanzamiento, relato, puerto: None })
}

impl VistaProyecto {
    /// Guarda lo pendiente y abre un programa en su terminal.
    pub(super) fn poner_en_marcha(
        &mut self,
        titulo: String,
        clase: Clase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.con_confianza(window, cx, move |este, window, cx| {
            let libre = if clase.se_depura() {
                este.dejar_de_depurar(&titulo, window, cx)
            } else {
                Task::ready(true)
            };
            cx.spawn_in(window, async move |este, cx| {
                if !libre.await {
                    return;
                }
                let guardados = este.update_in(cx, |este, w, cx| este.guardar_sucios(w, cx));
                // Con algo sin guardar se ejecutaría otra cosa que la que se ve.
                let Ok(guardados) = guardados else { return };
                if guardados.await {
                    _ = este.update_in(cx, |este, window, cx| {
                        este.preparar_y_abrir(titulo, clase, window, cx);
                    });
                }
            })
            .detach();
        });
    }

    fn preparar_y_abrir(
        &mut self,
        titulo: String,
        clase: Clase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cancelacion = Cancelacion::default();
        if clase.se_depura() {
            self.ver_lateral(Lateral::Depuracion, cx);
            self.depuracion.update(cx, |d, cx| {
                if let Some(anterior) = d.preparando.replace(cancelacion.clone()) {
                    anterior.cancelar();
                }
                cx.notify();
            });
        }
        let (servicios, raiz) = (self.servicios.clone(), self.raiz.clone());
        cx.spawn_in(window, async move |este, cx| {
            let nuestra = cancelacion.clone();
            let (preparado, clase) =
                smol::unblock(move || (preparar(&servicios, &raiz, &clase, &cancelacion), clase))
                    .await;
            _ = este.update_in(cx, |este, window, cx| {
                if nuestra.cancelada() {
                    return;
                }
                if clase.se_depura() {
                    este.depuracion.update(cx, |d, cx| {
                        d.preparando = None;
                        cx.notify();
                    });
                }
                let Preparado { lanzamiento, relato, puerto } = match preparado {
                    Ok(preparado) => preparado,
                    Err(FalloDepurar::Cancelado) => return,
                    Err(FalloDepurar::Falta(python)) => {
                        return este.ofrecer_depurador(python, titulo, clase, window, cx);
                    }
                    Err(fallo) => {
                        let texto = mensajes::depurar(&fallo);
                        let aviso = Notification::error(texto).autohide(false);
                        return window.push_notification(aviso, cx);
                    }
                };
                let pedido = match &clase {
                    Clase::Pruebas(pedido) => pedido.pruebas.clone(),
                    _ => vec![],
                };
                let es_prueba = relato.is_some();
                este.lanzar(titulo, clase, lanzamiento, window, cx, move |este, id, cx| {
                    if let Some(relato) = relato {
                        este.pruebas.update(cx, |p, cx| p.seguir(id, &pedido, relato, cx));
                    }
                    if let Some(puerto) = puerto {
                        este.depuracion.update(cx, |d, cx| d.conectar(id, puerto, es_prueba, cx));
                    }
                });
            });
        })
        .detach();
    }

    /// Solo se depura un programa a la vez. `false` si se prefiere seguir con el de ahora.
    fn dejar_de_depurar(
        &self,
        nuevo: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let actual = self.depuracion.read(cx).terminal().and_then(|id| self.terminal(id));
        // Al repetir el mismo ya se sabe que reemplaza al anterior.
        let Some(actual) = actual.filter(|p| p.titulo != nuevo) else { return Task::ready(true) };
        let textos = &t().depuracion;
        let titulo = rellenar(textos.otra_titulo, &[("nombre", &actual.titulo)]);
        let opciones = vec![(textos.otra_detener, ButtonVariant::Primary)];
        let respuesta = preguntar(titulo, textos.otra_detalle.into(), opciones, window, cx);
        let vista = actual.vista.clone();
        cx.spawn(async move |_, cx| {
            let seguir = respuesta.await.is_some();
            if seguir {
                vista.read_with(cx, |vista, _| vista.cerrar());
            }
            seguir
        })
    }

    /// El depurador se descarga la primera vez, con permiso, y no se agrega al proyecto.
    fn ofrecer_depurador(
        &self,
        python: PythonDepurable,
        titulo: String,
        clase: Clase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().depuracion;
        let respuesta = preguntar(
            textos.falta_titulo.into(),
            textos.falta_detalle.into(),
            vec![(textos.instalar, ButtonVariant::Primary)],
            window,
            cx,
        );
        let depurar = self.servicios.depurar.clone();
        cx.spawn_in(window, async move |este, cx| {
            if respuesta.await.is_none() {
                return;
            }
            let cancelacion = Cancelacion::default();
            _ = este.update(cx, |este, cx| {
                este.depuracion.update(cx, |d, cx| {
                    d.preparando = Some(cancelacion.clone());
                    cx.notify();
                });
            });
            let nuestra = cancelacion.clone();
            let instalado =
                smol::unblock(move || depurar.instalar(&python, &|_| (), &cancelacion)).await;
            _ = este.update_in(cx, |este, window, cx| {
                if nuestra.cancelada() {
                    return;
                }
                este.depuracion.update(cx, |d, cx| {
                    d.preparando = None;
                    cx.notify();
                });
                match instalado {
                    Ok(()) => este.preparar_y_abrir(titulo, clase, window, cx),
                    Err(FalloDepurar::Cancelado) => {}
                    Err(fallo) => {
                        let texto = mensajes::depurar(&fallo);
                        window.push_notification(Notification::error(texto).autohide(false), cx);
                    }
                }
            });
        })
        .detach();
    }

    // Depuración --------------------------------------------------------------------------

    /// F5: empieza a depurar o, si está parado, sigue.
    pub(super) fn depurar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let depuracion = self.depuracion.read(cx);
        if depuracion.terminal().is_none() && depuracion.preparando.is_none() {
            return self.usar_configuracion(Clase::Depuracion, window, cx);
        }
        self.ver_lateral(Lateral::Depuracion, cx);
        self.avanzar(Avance::Continuar, cx);
    }

    pub(super) fn avanzar(&self, como: Avance, cx: &mut Context<Self>) {
        self.depuracion.update(cx, |d, cx| d.avanzar(como, cx));
    }

    pub(super) fn alternar_punto(&self, cx: &mut Context<Self>) {
        if let Some((ruta, linea)) = self.linea_de_python(cx) {
            self.depuracion.update(cx, |d, cx| d.alternar(&ruta, linea, cx));
        }
    }

    pub(super) fn al_usar_depuracion(
        &mut self,
        _: &Entity<PanelDepuracion>,
        evento: &EventoDepuracion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            // No es un sitio al que se quiera volver: no va al historial.
            EventoDepuracion::Ir(ruta, linea) => {
                self.mostrar(ruta.clone(), Destino::linea(*linea), window, cx);
            }
            EventoDepuracion::Parado => {
                self.ver_lateral(Lateral::Depuracion, cx);
                // Suele pararse por algo que se hizo en el navegador.
                window.activate_window();
            }
            EventoDepuracion::SinConexion => {
                let aviso = Notification::error(t().depuracion.sin_conexion);
                window.push_notification(aviso, cx);
            }
            EventoDepuracion::Condicion(ruta, linea) => {
                self.pedir_condicion(ruta.clone(), *linea, window, cx);
            }
            EventoDepuracion::Cambiado => self.programar_sesion(cx),
            EventoDepuracion::Detener => self.detener(cx),
            EventoDepuracion::Salir => self.enfocar(window, cx),
        }
    }

    /// Parado, el programa no atiende el teclado: en su terminal valen los atajos de Codia.
    pub(super) fn ceder_teclado(&self, cx: &mut Context<Self>) {
        let depuracion = self.depuracion.read(cx);
        let parada = depuracion.terminal().filter(|_| depuracion.parado());
        for pestaña in &self.terminales {
            let cedido = parada == Some(pestaña.id);
            if pestaña.vista.read(cx).teclado_cedido != cedido {
                pestaña.vista.update(cx, |vista, cx| {
                    vista.teclado_cedido = cedido;
                    cx.notify();
                });
            }
        }
    }

    // Pruebas -----------------------------------------------------------------------------

    pub(super) fn ver_pruebas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Pruebas, cx);
        self.pruebas.focus_handle(cx).focus(window, cx);
        self.pruebas.update(cx, |p, cx| p.poner_al_dia(cx)).detach();
    }

    fn probar(&mut self, pedido: PedidoPruebas, window: &mut Window, cx: &mut Context<Self>) {
        self.poner_en_marcha(t().pruebas.titulo.into(), Clase::Pruebas(pedido), window, cx);
    }

    /// Busca las pruebas si hace falta y ejecuta las que `elegir` diga. Sin ninguna, avisa.
    pub(super) fn probar_elegidas(
        &mut self,
        depurar: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        elegir: impl FnOnce(&PanelPruebas) -> Result<Vec<String>, &'static str> + 'static,
    ) {
        self.con_confianza(window, cx, move |este, window, cx| {
            este.ver_lateral(Lateral::Pruebas, cx);
            let guardados = este.guardar_sucios(window, cx);
            cx.spawn_in(window, async move |este, cx| {
                if !guardados.await {
                    return;
                }
                // Las líneas tienen que ser las de ahora.
                let buscadas =
                    este.update(cx, |este, cx| este.pruebas.update(cx, |p, cx| p.poner_al_dia(cx)));
                let Ok(buscadas) = buscadas else { return };
                buscadas.await;
                _ = este.update_in(cx, |este, window, cx| {
                    let elegidas = elegir(este.pruebas.read(cx));
                    match elegidas {
                        Ok(elegidas) => {
                            let pedido = este.pruebas.read(cx).pedido(elegidas, depurar);
                            este.probar(pedido, window, cx);
                        }
                        Err(motivo) => {
                            window.push_notification(Notification::info(motivo), cx);
                        }
                    }
                });
            })
            .detach();
        });
    }

    /// Las pruebas donde está el cursor.
    pub(super) fn probar_aqui(
        &mut self,
        depurar: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sitio = self.linea_de_python(cx);
        self.probar_elegidas(depurar, window, cx, move |pruebas| {
            let suyas = sitio.map(|(ruta, linea)| pruebas.en_linea(&ruta, linea));
            suyas.filter(|s| !s.is_empty()).ok_or(t().pruebas.ninguna_aqui)
        });
    }

    pub(super) fn al_usar_pruebas(
        &mut self,
        _: &Entity<PanelPruebas>,
        evento: &EventoPruebas,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoPruebas::Ir(ruta, linea) => {
                self.abrir(ruta.clone(), Destino::linea(*linea), window, cx);
            }
            EventoPruebas::Probar(pedido) => self.probar(pedido.clone(), window, cx),
            EventoPruebas::PedirConfianza => self.preguntar_confianza(window, cx).detach(),
            EventoPruebas::AgregarPytest => {
                self.ver_lateral(Lateral::Dependencias, cx);
                let este = cx.weak_entity();
                self.dependencias.update(cx, |d, cx| {
                    let grupo = GrupoDependencias::Desarrollo(GrupoDependencias::HABITUAL.into());
                    d.agregar_paquetes(vec![t().pruebas.pytest.into()], grupo, cx, move |cx| {
                        _ = este.update(cx, |este, cx| {
                            este.ver_lateral(Lateral::Pruebas, cx);
                            este.pruebas.update(cx, |p, cx| p.descubrir(cx)).detach();
                        });
                    });
                });
            }
            EventoPruebas::Cambiado => self.programar_sesion(cx),
            EventoPruebas::Salir => self.enfocar(window, cx),
        }
    }

    /// El programa de una terminal terminó o se cerró.
    pub(super) fn al_terminar(&self, id: usize, cx: &mut Context<Self>) {
        self.pruebas.update(cx, |p, _| p.terminar(id));
        self.depuracion.update(cx, |d, cx| d.terminar(id, cx));
    }
}

#[cfg(test)]
mod pruebas;
