//! Lo que Codia hace con los archivos `.env`: muestra para compartir, Git y 1Password.

use std::{path::PathBuf, sync::Arc};

use codia_aplicacion::{CampoSecreto, Cancelacion, Edicion, FalloSecretos, GestorSecretos};
use codia_dominio::{
    CambioGit, ClaseCambio, ContenidoVariable, VariableEntorno, completar_muestra, con_referencia,
    es_archivo_de_variables, es_nombre_de_variable, ignorar_en_git, nombre_sugerido, variable_en,
    variables_de,
};
use gpui_kit::{
    component::{WindowExt as _, button::ButtonVariant, notification::Notification},
    *,
};

use super::{Destino, VistaProyecto, arbol::nombre, codigo::aviso_con_accion};
use crate::{
    dialogos::{Eleccion, elegir, elegir_o_volver, pedir_texto, preguntar},
    textos::{rellenar, t},
};

#[cfg(test)]
mod pruebas;

/// El que usan las bibliotecas si no se les dice otro.
const HABITUAL: &str = ".env";
const MUESTRA: &str = ".env.example";
const IGNORADOS: &str = ".gitignore";

/// Un `.env` que Git guardaría, y si todavía no lo sigue.
fn en_peligro(cambio: &CambioGit) -> Option<(String, bool)> {
    let archivo = cambio.ruta.rsplit('/').next().unwrap_or_default();
    let clases = [cambio.preparado, cambio.pendiente];
    // Quitarlo del repositorio es justo lo que hay que hacer.
    let queda = clases.iter().flatten().any(|c| *c != ClaseCambio::Eliminado);
    let sin_seguir = clases.iter().flatten().all(|c| *c == ClaseCambio::SinSeguir);
    (queda && es_archivo_de_variables(archivo)).then(|| (cambio.ruta.clone(), sin_seguir))
}

impl VistaProyecto {
    // Muestra para compartir --------------------------------------------------------------

    /// Crea o completa `.env.example` con los nombres que haya en los `.env`.
    pub(super) fn crear_muestra(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().variables;
        let nombres: Vec<VariableEntorno> =
            self.variables.read(cx).lista().iter().map(|c| c.variable.clone()).collect();
        if nombres.is_empty() {
            return window.push_notification(Notification::info(textos.sin_variables), cx);
        }
        let ruta = self.raiz.join(MUESTRA);
        let actual = self.leer_texto(&ruta, cx);
        cx.spawn_in(window, async move |este, cx| {
            let antes = actual.await.unwrap_or_default();
            let Some(despues) = completar_muestra(&antes, &nombres) else {
                _ = este.update_in(cx, |_, window, cx| {
                    window.push_notification(Notification::info(textos.muestra_al_dia), cx);
                });
                return;
            };
            let edicion = Edicion { ruta: ruta.clone(), antes, despues, cambios: 1 };
            let aplicada = este.update_in(cx, |este, w, cx| este.aplicar(vec![edicion], w, cx));
            if let Ok(aplicada) = aplicada
                && aplicada.await
            {
                _ = este.update_in(cx, |este, window, cx| {
                    este.abrir(ruta, Destino::Ninguno, window, cx);
                });
            }
        })
        .detach();
    }

    // Git ---------------------------------------------------------------------------------

    /// Avisa una vez de cada `.env` que Git guardaría.
    pub(super) fn revisar_variables_en_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let estado = self.git.read(cx).repositorio().map(|(_, estado)| estado);
        let hallados: Vec<_> =
            estado.map_or(vec![], |e| e.cambios.iter().filter_map(en_peligro).collect());
        let nuevos: Vec<_> =
            hallados.iter().filter(|h| !self.variables_en_git.contains(h)).cloned().collect();
        self.variables_en_git = hallados;
        let textos = &t().variables;
        for sin_seguir in [true, false] {
            let rutas: Vec<_> =
                nuevos.iter().filter(|(_, s)| *s == sin_seguir).map(|(r, _)| r.clone()).collect();
            if rutas.is_empty() {
                continue;
            }
            let datos = [("lista", rutas.join(", "))];
            let datos = datos.each_ref().map(|(k, v)| (*k, v.as_str()));
            let aviso = |texto| Notification::warning(rellenar(texto, &datos)).autohide(false);
            let aviso = if sin_seguir {
                aviso_con_accion(
                    aviso(textos.git_nuevo),
                    textos.ignorar,
                    move |este, window, cx| este.ignorar(rutas.clone(), window, cx),
                    cx,
                )
            } else {
                aviso_con_accion(
                    aviso(textos.git_seguido),
                    textos.ver_git,
                    |este, window, cx| este.ver_git(window, cx),
                    cx,
                )
            };
            window.push_notification(aviso, cx);
        }
    }

    fn ignorar(&mut self, rutas: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let ruta = self.raiz.join(IGNORADOS);
        let actual = self.leer_texto(&ruta, cx);
        let nombres: Vec<_> = rutas.iter().map(|r| nombre(&PathBuf::from(r))).collect();
        cx.spawn_in(window, async move |este, cx| {
            let antes = actual.await.unwrap_or_default();
            let despues = ignorar_en_git(&antes, &nombres);
            let edicion = Edicion { ruta, antes, despues, cambios: 1 };
            _ = este
                .update_in(cx, |este, window, cx| este.aplicar(vec![edicion], window, cx).detach());
        })
        .detach();
    }

    // 1Password ---------------------------------------------------------------------------

    /// Elige un secreto por su nombre y crea una variable que dice dónde está. Si ya hay un
    /// nombre junto al cursor, en un `.env` o en el código, lo propone.
    pub(super) fn variable_de_onepassword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().variables;
        let habitual = self.raiz.join(HABITUAL);
        let activo = self.activo().map(|a| a.read(cx));
        let en_env = activo.filter(|a| es_archivo_de_variables(&a.nombre()));
        let propuesto = activo.and_then(|a| {
            let (texto, cursor) = (a.texto(cx), a.cursor(cx));
            if en_env.is_some() {
                let linea = texto[..cursor].matches('\n').count() as u32;
                // Una que ya tiene valor no se propone: lo normal es querer otra nueva.
                let vacia = |v: &VariableEntorno| {
                    v.linea == linea && v.contenido == ContenidoVariable::Vacia
                };
                variables_de(&texto).into_iter().find(vacia).map(|v| v.nombre)
            } else if a.documento.lenguaje().es_python() {
                variable_en(&texto, cursor).map(|r| texto[r].to_owned())
            } else {
                None
            }
        });
        // Quien estaba escribiendo código sigue en él.
        let desde_codigo = en_env.is_none() && propuesto.is_some();
        let ruta = en_env.map_or(habitual, |a| a.ruta().to_owned());
        let secretos = self.servicios.secretos.clone();
        window.push_notification(Notification::info(textos.consultando), cx);
        cx.spawn_in(window, async move |este, cx| {
            let secreto = match elegir_secreto(secretos, cx).await {
                Ok(Some(secreto)) => secreto,
                Ok(None) | Err(FalloSecretos::Cancelado) => return,
                Err(fallo) => {
                    _ = cx.update(|window, cx| {
                        let aviso = match fallo {
                            FalloSecretos::Error(detalle) => {
                                rellenar(textos.fallo_secretos, &[("detalle", &detalle)])
                            }
                            _ => textos.falta_programa.to_owned(),
                        };
                        window.push_notification(Notification::error(aviso).autohide(false), cx);
                    });
                    return;
                }
            };
            let propuesto = propuesto
                .filter(|n| es_nombre_de_variable(n))
                .unwrap_or_else(|| nombre_sugerido(&secreto.elemento, &secreto.campo));
            let titulo = rellenar(textos.nombre_variable, &[("archivo", &nombre(&ruta))]);
            let validar = |texto: &str| {
                (!es_nombre_de_variable(texto)).then_some(t().variables.nombre_invalido)
            };
            let elegido = cx
                .update(|w, cx| pedir_texto(titulo, propuesto, validar, t().django.agregar, w, cx));
            let Ok(elegido) = elegido else { return };
            let Some(variable) = elegido.await else { return };
            let Ok(actual) = este.update(cx, |este, cx| este.leer_texto(&ruta, cx)) else { return };
            let antes = actual.await.unwrap_or_default();
            let ocupada = variables_de(&antes)
                .iter()
                .any(|v| v.nombre == variable && v.contenido != ContenidoVariable::Vacia);
            if ocupada {
                let titulo = rellenar(textos.reemplazar_titulo, &[("nombre", &variable)]);
                let opciones = vec![(textos.reemplazar, ButtonVariant::Primary)];
                let detalle = textos.reemplazar_detalle.to_owned();
                let respuesta = cx.update(|w, cx| preguntar(titulo, detalle, opciones, w, cx));
                let Ok(respuesta) = respuesta else { return };
                if respuesta.await.is_none() {
                    return;
                }
            }
            let despues = con_referencia(&antes, &variable, &secreto.referencia);
            let linea = variables_de(&despues)
                .iter()
                .rfind(|v| v.nombre == variable)
                .map_or(0, |v| v.linea);
            let edicion = Edicion { ruta: ruta.clone(), antes, despues, cambios: 1 };
            let hecho = este.update_in(cx, |este, w, cx| este.aplicar(vec![edicion], w, cx));
            let Ok(hecho) = hecho else { return };
            if !hecho.await {
                return;
            }
            _ = este.update_in(cx, |este, window, cx| {
                let datos = [("nombre", variable.as_str()), ("archivo", &nombre(&ruta))];
                let aviso = rellenar(textos.variable_lista, &datos);
                window.push_notification(Notification::success(aviso), cx);
                if desde_codigo {
                    este.enfocar(window, cx);
                } else {
                    este.abrir(ruta, Destino::linea(linea + 1), window, cx);
                }
            });
        })
        .detach();
    }

    /// Enseña las órdenes de `op` más útiles. La elegida queda escrita en la terminal, sin
    /// ejecutarla, para poder cambiarla antes.
    pub(super) fn ordenes_de_onepassword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let textos = &t().variables;
        let iniciar =
            if self.es_django(cx) { textos.orden_iniciar_django } else { textos.orden_iniciar };
        let ordenes = [
            (textos.ayuda_cuenta, textos.orden_cuenta),
            (textos.ayuda_bovedas, textos.orden_bovedas),
            (textos.ayuda_elementos, textos.orden_elementos),
            (textos.ayuda_elemento, textos.orden_elemento),
            (textos.ayuda_leer, textos.orden_leer),
            (textos.ayuda_iniciar, iniciar),
        ];
        let opciones = ordenes.iter().map(|(ayuda, orden)| (ayuda.to_string(), *orden)).collect();
        let (titulo, detalle) = (t().acciones.ordenes_onepassword, textos.ordenes_detalle);
        let elegida = elegir(titulo.into(), detalle.into(), opciones, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let Some(i) = elegida.await else { return };
            _ = este.update_in(cx, |este, window, cx| {
                este.escribir_en_terminal(ordenes[i].1.to_owned(), window, cx);
            });
        })
        .detach();
    }
}

struct SecretoElegido {
    elemento: String,
    campo: String,
    referencia: String,
}

/// Pregunta por la bóveda, el elemento y el campo. Solo se ven nombres, y se puede volver atrás.
async fn elegir_secreto(
    secretos: Arc<dyn GestorSecretos>,
    cx: &mut AsyncWindowContext,
) -> Result<Option<SecretoElegido>, FalloSecretos> {
    let textos = &t().variables;
    let bovedas = consultar(&secretos, |s, c| s.bovedas(c)).await?;
    loop {
        let nombres = bovedas.iter().map(|b| b.nombre.clone()).collect();
        let Some(Eleccion::Una(i)) = uno_de(textos.elegir_boveda.into(), nombres, None, cx).await
        else {
            return Ok(None);
        };
        let boveda = bovedas[i].clone();
        let id = boveda.id.clone();
        let elementos = consultar(&secretos, move |s, c| s.elementos(&id, c)).await?;
        loop {
            let nombres = elementos.iter().map(|e| e.nombre.clone()).collect();
            let titulo = rellenar(textos.elegir_elemento, &[("boveda", &boveda.nombre)]);
            let elemento = match uno_de(titulo, nombres, Some(textos.volver_bovedas), cx).await {
                None => return Ok(None),
                Some(Eleccion::Volver) => break,
                Some(Eleccion::Una(i)) => elementos[i].clone(),
            };
            let ids = (boveda.id.clone(), elemento.id.clone());
            let mut campos = consultar(&secretos, move |s, c| s.campos(&ids.0, &ids.1, c)).await?;
            let nombres = campos.iter().map(|c| c.nombre.clone()).collect();
            let titulo = rellenar(textos.elegir_campo, &[("elemento", &elemento.nombre)]);
            match uno_de(titulo, nombres, Some(textos.volver_elementos), cx).await {
                None => return Ok(None),
                Some(Eleccion::Volver) => {}
                Some(Eleccion::Una(i)) => {
                    let CampoSecreto { nombre: campo, referencia } = campos.swap_remove(i);
                    let elemento = elemento.nombre;
                    return Ok(Some(SecretoElegido { elemento, campo, referencia }));
                }
            }
        }
    }
}

/// Pregunta a 1Password en otro hilo: puede estar esperando a que el usuario dé permiso.
async fn consultar<T: Send + 'static>(
    secretos: &Arc<dyn GestorSecretos>,
    pregunta: impl FnOnce(&dyn GestorSecretos, &Cancelacion) -> Result<T, FalloSecretos>
    + Send
    + 'static,
) -> Result<T, FalloSecretos> {
    let secretos = secretos.clone();
    smol::unblock(move || pregunta(&*secretos, &Cancelacion::default())).await
}

async fn uno_de(
    titulo: String,
    nombres: Vec<String>,
    volver: Option<&'static str>,
    cx: &mut AsyncWindowContext,
) -> Option<Eleccion> {
    let textos = &t().variables;
    let detalle = if nombres.is_empty() { textos.nada_aqui } else { textos.solo_nombres };
    let opciones = nombres.into_iter().map(|n| (n, "")).collect();
    let elegida =
        cx.update(|w, cx| elegir_o_volver(titulo, detalle.into(), opciones, volver, w, cx)).ok()?;
    elegida.await
}
