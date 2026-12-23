//! Acciones sobre el código de Python: navegar, renombrar, corregir y dar formato.

use std::{path::PathBuf, time::Duration};

use codia_aplicacion::{
    Arreglo, CambiosArchivo, Cancelacion, Correccion, Edicion, EnEdicion, EstadoUv, FalloFormato,
    Lugar, OrdenUv,
};
use codia_dominio::{Tramo, es_identificador, tras_formatear, variable_en};
use gpui_kit::{
    base::input::Enter,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariant},
        notification::Notification,
    },
    *,
};

use super::{
    Archivo, Destino, Lateral, VistaProyecto,
    arbol::nombre,
    inferior::Seccion,
    posiciones,
    python::{Estado, EventoPython, Python},
};
use crate::{
    dialogos::{pedir_texto, preguntar},
    mensajes,
    textos::{rellenar, t},
};

/// Archivos que se nombran al pedir permiso para cambiarlos.
const NOMBRADOS: usize = 12;
/// Si el formateador no contesta, se guarda sin dar formato.
const LIMITE_FORMATO: Duration = Duration::from_secs(5);

pub const ANALIZADOR: &str = "basedpyright";
pub const FORMATEADOR: &str = "ruff";

/// El aviso de deshacer sustituye al de renombrar, cuyo botón ya no sirve.
struct AvisoRenombrado;

/// Resultado de cambiar varios archivos.
struct Reescrito {
    hechas: Vec<Edicion>,
    fallidos: Vec<String>,
}

/// Aviso con un botón que lo cierra y hace algo en el proyecto.
pub fn aviso_con_accion(
    aviso: Notification,
    texto: &'static str,
    hacer: impl Fn(&mut VistaProyecto, &mut Window, &mut Context<VistaProyecto>) + Clone + 'static,
    cx: &Context<VistaProyecto>,
) -> Notification {
    let este = cx.weak_entity();
    aviso.action(move |_, _, cx| {
        let (este, hacer) = (este.clone(), hacer.clone());
        Button::new("accion").label(texto).on_click(cx.listener(move |aviso, _, window, cx| {
            aviso.dismiss(window, cx);
            _ = este.update(cx, |este, cx| hacer(este, window, cx));
        }))
    })
}

impl VistaProyecto {
    fn python_activo(&self, cx: &App) -> Option<Entity<Archivo>> {
        self.activo().filter(|a| a.read(cx).documento.lenguaje().es_python()).cloned()
    }

    pub(super) fn al_usar_python(
        &mut self,
        _: &Entity<Python>,
        evento: &EventoPython,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evento {
            EventoPython::Ausente => self.ofrecer_instalar(ANALIZADOR, window, cx),
            EventoPython::Ir(lugar) => self.ir_a_lugar(lugar.clone(), window, cx),
            EventoPython::Corregir(correccion) => {
                self.corregir(correccion.clone(), window, cx);
            }
            EventoPython::Editado(ruta, cambios) => {
                self.depuracion.update(cx, |d, cx| d.al_editar(ruta, cambios, cx));
                // Se buscan al guardar: hasta entonces el disco no cambia.
                self.pruebas.update(cx, |p, cx| p.caducar(false, cx));
            }
        }
    }

    /// Enciende o apaga el análisis según se confíe o no en el proyecto.
    pub(super) fn cambiar_confianza(&mut self, confiar: bool, cx: &mut Context<Self>) {
        self.de_confianza = confiar;
        self.dependencias.update(cx, |d, _| d.de_confianza = confiar);
        self.pruebas.update(cx, |p, _| p.de_confianza = confiar);
        self.git.update(cx, |git, cx| git.confiar(confiar, cx));
        if confiar && self.a_la_vista(Lateral::Pruebas) {
            self.pruebas.update(cx, |p, cx| p.poner_al_dia(cx)).detach();
        }
        self.python.update(cx, |python, cx| match (confiar, python.estado()) {
            (true, Estado::Apagado) => python.iniciar(cx),
            (true, _) => {}
            (false, _) => python.apagar(cx),
        });
        cx.notify();
    }

    /// Explica una sola vez por qué no hay ayudas en un proyecto sin confianza.
    pub(super) fn avisar_sin_analisis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.de_confianza
            || self.avisado_sin_analisis
            || !self.restaurada
            || self.python_activo(cx).is_none()
        {
            return;
        }
        self.avisado_sin_analisis = true;
        let aviso = aviso_con_accion(
            Notification::info(t().codigo.sin_confianza),
            t().codigo.decidir,
            |este, window, cx| este.preguntar_confianza(window, cx).detach(),
            cx,
        );
        window.push_notification(aviso, cx);
    }

    pub(super) fn reiniciar_analisis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.de_confianza {
            self.python.update(cx, |python, cx| python.iniciar(cx));
        } else {
            self.preguntar_confianza(window, cx).detach();
        }
    }

    // Herramientas ------------------------------------------------------------------------

    fn ofrecer_instalar(
        &self,
        herramienta: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let textos = &t().codigo;
        let texto = if herramienta == ANALIZADOR {
            textos.falta_analizador
        } else {
            textos.falta_formateador
        };
        let aviso = aviso_con_accion(
            Notification::warning(texto),
            textos.instalar,
            move |este, window, cx| este.instalar(herramienta, window, cx),
            cx,
        );
        window.push_notification(aviso, cx);
    }

    pub(super) fn instalar(
        &mut self,
        herramienta: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::replace(&mut self.instalando, true) {
            return;
        }
        let textos = &t().codigo;
        let datos = [("nombre", herramienta)];
        window.push_notification(Notification::info(rellenar(textos.instalando, &datos)), cx);
        let uv = self.servicios.uv.clone();
        cx.spawn_in(window, async move |este, cx| {
            let resultado = smol::unblock(move || {
                let EstadoUv::Disponible { ruta, .. } = uv.detectar() else {
                    return Err(t().uv.ausente);
                };
                let orden = OrdenUv::InstalarHerramienta { nombre: herramienta.into() };
                uv.ejecutar(&ruta, &orden, &|_| (), &Cancelacion::default())
                    .map_err(|fallo| mensajes::uv(&fallo))
            })
            .await;
            _ = este.update_in(cx, |este, window, cx| {
                este.instalando = false;
                let aviso = match resultado {
                    Ok(()) => {
                        if herramienta == ANALIZADOR && este.de_confianza {
                            este.python.update(cx, |python, cx| python.iniciar(cx));
                        }
                        Notification::success(rellenar(textos.instalado, &datos))
                    }
                    Err(texto) => Notification::error(texto).autohide(false),
                };
                window.push_notification(aviso, cx);
            });
        })
        .detach();
    }

    // Ayudas mientras se escribe ----------------------------------------------------------

    /// Tab elige la propuesta señalada. Sin propuestas hace lo de siempre.
    pub(super) fn aceptar_propuesta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let aceptada = self.activo().cloned().is_some_and(|archivo| {
            let editor = archivo.read(cx).editor.clone();
            editor.update(cx, |editor, cx| {
                editor.completion_menu_state().open
                    && editor.route_overlay_action(
                        Box::new(Enter { secondary: false, shift: false }),
                        window,
                        cx,
                    )
            })
        });
        if !aceptada {
            cx.propagate();
        }
    }

    pub(super) fn cerrar_firma(&mut self, cx: &mut Context<Self>) {
        let menu_abierto =
            self.activo().is_some_and(|a| a.read(cx).editor.read(cx).completion_menu_state().open);
        let hay =
            self.activo().is_some_and(|a| self.python.read(cx).firma(a.entity_id()).is_some());
        if hay && !menu_abierto {
            self.python.update(cx, |python, cx| python.cerrar_firma(cx));
        } else {
            cx.propagate();
        }
    }

    pub(super) fn ver_firma(&mut self, cx: &mut Context<Self>) {
        if let Some(archivo) = self.python_activo(cx) {
            self.python.update(cx, |python, cx| python.pedir_firma(archivo.entity_id(), cx));
        }
    }

    // Navegación --------------------------------------------------------------------------

    fn ir_a_lugar(&mut self, lugar: Lugar, window: &mut Window, cx: &mut Context<Self>) {
        self.abrir(lugar.ruta, Destino::Tramo(lugar.tramo), window, cx);
    }

    fn avisar_sin_resultado(texto: &'static str, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::info(texto), cx);
    }

    pub(super) fn ir_a_definicion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(archivo) = self.python_activo(cx) else { return };
        let (posicion, ruta) = {
            let datos = archivo.read(cx);
            let editor = datos.editor.read(cx);
            (posiciones::posicion(editor.text(), editor.cursor()), datos.ruta().to_owned())
        };
        let variable = {
            let (texto, byte) = (archivo.read(cx).texto(cx), archivo.read(cx).cursor(cx));
            let nombre = variable_en(&texto, byte).map(|r| &texto[r]);
            nombre.and_then(|n| self.variables.read(cx).buscar(n)).map(|c| c.lugar())
        };
        if let Some(lugar) = variable {
            return self.ir_a_lugar(lugar, window, cx);
        }
        let respuesta = self
            .python
            .read(cx)
            .consultar(archivo.entity_id(), |sesion, ruta| sesion.definiciones(ruta, posicion));
        let Some(respuesta) = respuesta else { return self.explicar_sin_analisis(window, cx) };
        cx.spawn_in(window, async move |este, cx| {
            let lugares = respuesta.await.unwrap_or_default();
            _ = este.update_in(cx, |este, window, cx| {
                let aqui = |l: &Lugar| {
                    l.ruta == ruta && l.tramo.inicio <= posicion && posicion <= l.tramo.fin
                };
                match &lugares[..] {
                    [] => Self::avisar_sin_resultado(t().codigo.sin_definicion, window, cx),
                    // Ya se está en la definición: lo útil es ver dónde se usa.
                    [unico] if aqui(unico) => este.ver_referencias(window, cx),
                    [unico] => este.ir_a_lugar(unico.clone(), window, cx),
                    _ => este.mostrar_lugares(lugares, window, cx),
                }
            });
        })
        .detach();
    }

    pub(super) fn ver_referencias(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(archivo) = self.python_activo(cx) else { return };
        let posicion = {
            let editor = archivo.read(cx).editor.read(cx);
            posiciones::posicion(editor.text(), editor.cursor())
        };
        let respuesta = self
            .python
            .read(cx)
            .consultar(archivo.entity_id(), |sesion, ruta| sesion.referencias(ruta, posicion));
        let Some(respuesta) = respuesta else { return self.explicar_sin_analisis(window, cx) };
        cx.spawn_in(window, async move |este, cx| {
            let lugares = respuesta.await.unwrap_or_default();
            _ = este.update_in(cx, |este, window, cx| {
                if lugares.is_empty() {
                    Self::avisar_sin_resultado(t().codigo.sin_referencias, window, cx);
                } else {
                    este.mostrar_lugares(lugares, window, cx);
                }
            });
        })
        .detach();
    }

    fn mostrar_lugares(
        &mut self,
        lugares: Vec<Lugar>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (documentos, editado) = (self.servicios.documentos.clone(), self.en_edicion(cx));
        cx.spawn_in(window, async move |este, cx| {
            let hallados = smol::unblock(move || documentos.situar(lugares, &editado)).await;
            _ = este.update_in(cx, |este, window, cx| {
                let grupos = hallados.into_iter().map(Into::into).collect();
                este.referencias.update(cx, |lista, cx| lista.poner(grupos, cx));
                este.mostrar_seccion(Seccion::Referencias, window, cx);
            });
        })
        .detach();
    }

    /// Si se pide algo y no hay análisis, se dice por qué.
    fn explicar_sin_analisis(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.python.read(cx).estado() {
            Estado::Apagado => {
                self.avisado_sin_analisis = false;
                self.avisar_sin_analisis(window, cx);
            }
            Estado::Ausente => self.ofrecer_instalar(ANALIZADOR, window, cx),
            _ => {}
        }
    }

    pub(super) fn ir_a_problema(
        &mut self,
        atras: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // El problema visitado queda seleccionado: cuenta dónde empieza, no el cursor.
        let sitio = self
            .activo()
            .map(|a| a.read(cx))
            .map(|a| (a.ruta().to_owned(), a.editor.read(cx).selected_range().start));
        let (ruta, byte) = sitio.unwrap_or_default();
        if let Some((ruta, rango)) = self.python.read(cx).problema_junto_a(&ruta, byte, atras) {
            self.abrir(ruta, Destino::Problema(rango), window, cx);
        }
    }

    // Cambios en varios archivos ----------------------------------------------------------

    fn en_edicion(&self, cx: &App) -> EnEdicion {
        self.archivos().map(|a| a.read(cx)).map(|a| (a.ruta().to_owned(), a.texto(cx))).collect()
    }

    /// Calcula los cambios y comprueba que valen para el texto actual.
    fn preparar(
        &self,
        cambios: Vec<CambiosArchivo>,
        anterior: Option<String>,
        cx: &App,
    ) -> Task<Result<Vec<Edicion>, String>> {
        let ajeno = cambios.iter().find(|c| self.es_ajeno(&c.ruta)).map(|c| nombre(&c.ruta));
        if let Some(nombre) = ajeno {
            return Task::ready(Err(rellenar(t().codigo.es_ajeno, &[("nombre", &nombre)])));
        }
        let (documentos, editado) = (self.servicios.documentos.clone(), self.en_edicion(cx));
        cx.background_spawn(smol::unblock(move || {
            documentos.preparar(&cambios, &editado, anterior.as_deref()).map_err(|fallo| {
                log::warn!(target: "codia", "Cambios descartados: {fallo}");
                t().codigo.desfasado.to_owned()
            })
        }))
    }

    /// Los archivos abiertos cambian en su editor, sin guardarse; los demás, en el disco.
    fn reescribir(
        &self,
        ediciones: Vec<Edicion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Reescrito> {
        let (mut hechas, mut fallidos, mut cerradas) = (vec![], vec![], vec![]);
        for edicion in ediciones {
            let Some((panel, i)) = self.lugar(&edicion.ruta, cx) else {
                cerradas.push(edicion);
                continue;
            };
            let archivo = self.paneles[panel].pestañas[i].archivo.clone();
            if archivo.read(cx).texto(cx) == edicion.antes {
                archivo.update(cx, |a, cx| a.sustituir_todo(&edicion.despues, window, cx));
                hechas.push(edicion);
            } else {
                fallidos.push(nombre(&edicion.ruta));
            }
        }
        let documentos = self.servicios.documentos.clone();
        cx.background_spawn(smol::unblock(move || {
            for edicion in cerradas {
                match documentos.escribir(&edicion) {
                    Ok(()) => hechas.push(edicion),
                    Err(fallo) => {
                        log::warn!(target: "codia", "{}: {fallo}", edicion.ruta.display());
                        fallidos.push(nombre(&edicion.ruta));
                    }
                }
            }
            Reescrito { hechas, fallidos }
        }))
    }

    /// Hace cambios que ya se aceptaron, creando los archivos que falten. Todos quedan guardados,
    /// salvo los que tuvieran algo más sin guardar. `false` si alguno no se pudo cambiar.
    pub(super) fn aplicar(
        &mut self,
        ediciones: Vec<Edicion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let limpios: Vec<_> = ediciones
            .iter()
            .filter_map(|e| self.lugar(&e.ruta, cx))
            .map(|(panel, i)| self.paneles[panel].pestañas[i].archivo.clone())
            .filter(|a| !a.read(cx).sucio)
            .collect();
        let archivos = self.servicios.archivos.clone();
        let nuevos: Vec<_> =
            ediciones.iter().filter(|e| e.antes.is_empty()).map(|e| e.ruta.clone()).collect();
        cx.spawn_in(window, async move |este, cx| {
            smol::unblock(move || {
                for ruta in nuevos {
                    // Que ya exista no es un fallo, y de lo demás informa la escritura.
                    _ = archivos.crear_archivo(&ruta);
                }
            })
            .await;
            let reescrito = este.update_in(cx, |este, w, cx| este.reescribir(ediciones, w, cx));
            let Ok(reescrito) = reescrito else { return false };
            let fallidos = reescrito.await.fallidos;
            let guardados = este.update_in(cx, |este, window, cx| {
                este.avisar_fallidos(&fallidos, window, cx);
                limpios.iter().map(|a| este.guardar(a, window, cx)).collect::<Vec<_>>()
            });
            let mut bien = fallidos.is_empty();
            for guardado in guardados.unwrap_or_default() {
                bien &= guardado.await;
            }
            bien
        })
    }

    fn corregir(&mut self, correccion: Correccion, window: &mut Window, cx: &mut Context<Self>) {
        let preparadas = self.preparar(correccion.archivos, None, cx);
        cx.spawn_in(window, async move |este, cx| {
            let preparadas = preparadas.await;
            let reescrito = este.update_in(cx, |este, window, cx| match preparadas {
                Ok(ediciones) => Some(este.reescribir(ediciones, window, cx)),
                Err(texto) => {
                    window.push_notification(Notification::warning(texto), cx);
                    None
                }
            });
            if let Ok(Some(reescrito)) = reescrito {
                let fallidos = reescrito.await.fallidos;
                _ = este.update_in(cx, |este, window, cx| {
                    este.avisar_fallidos(&fallidos, window, cx);
                });
            }
        })
        .detach();
    }

    fn avisar_fallidos(&self, fallidos: &[String], window: &mut Window, cx: &mut App) {
        if !fallidos.is_empty() {
            let texto = rellenar(t().codigo.con_fallos, &[("lista", &fallidos.join(", "))]);
            window.push_notification(Notification::warning(texto).autohide(false), cx);
        }
    }

    pub(super) fn renombrar_simbolo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(archivo) = self.python_activo(cx) else { return };
        let id = archivo.entity_id();
        if self.python.read(cx).estado() != Estado::Activo {
            return self.explicar_sin_analisis(window, cx);
        }
        let (anterior, posicion) = {
            let editor = archivo.read(cx).editor.read(cx);
            let (texto, cursor) = (editor.text(), editor.cursor());
            let rango = posiciones::palabra_en(texto, cursor);
            (texto.slice(rango.clone()).to_string(), posiciones::posicion(texto, rango.start))
        };
        let textos = &t().codigo;
        if !es_identificador(&anterior) {
            return Self::avisar_sin_resultado(textos.nada_que_renombrar, window, cx);
        }
        let titulo = rellenar(textos.renombrar_titulo, &[("nombre", &anterior)]);
        let nuevo = pedir_texto(
            titulo,
            anterior.clone(),
            |texto| (!es_identificador(texto)).then_some(t().nombre_invalido.identificador),
            t().acciones.renombrar,
            window,
            cx,
        );
        cx.spawn_in(window, async move |este, cx| {
            let Some(nuevo) = nuevo.await.filter(|n| *n != anterior) else { return };
            let respuesta = este.read_with(cx, |este, cx| {
                let python = este.python.read(cx);
                python.consultar(id, |sesion, ruta| sesion.renombrar(ruta, posicion, &nuevo))
            });
            let cambios = match respuesta {
                Ok(Some(respuesta)) => respuesta.await.unwrap_or_default(),
                _ => return,
            };
            let Ok(preparadas) =
                este.read_with(cx, |este, cx| este.preparar(cambios, Some(anterior.clone()), cx))
            else {
                return;
            };
            let preparadas = preparadas.await;
            let respuesta = este.update_in(cx, |este, window, cx| match &preparadas {
                Ok(ediciones) if ediciones.is_empty() => {
                    Self::avisar_sin_resultado(textos.nada_que_renombrar, window, cx);
                    None
                }
                Ok(ediciones) => {
                    Some(este.confirmar_renombrado(&anterior, &nuevo, ediciones, window, cx))
                }
                Err(texto) => {
                    window.push_notification(Notification::warning(texto.clone()), cx);
                    None
                }
            });
            let (Ok(Some(respuesta)), Ok(ediciones)) = (respuesta, preparadas) else { return };
            if respuesta.await.is_some() {
                _ = este.update_in(cx, |este, window, cx| {
                    este.aplicar_renombrado(ediciones, true, window, cx);
                });
            }
        })
        .detach();
    }

    /// Enseña qué archivos van a cambiar y pide permiso.
    fn confirmar_renombrado(
        &self,
        anterior: &str,
        nuevo: &str,
        ediciones: &[Edicion],
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = Option<usize>> + use<> {
        let textos = &t().codigo;
        let total: usize = ediciones.iter().map(|e| e.cambios).sum();
        let datos = [("anterior", anterior), ("nuevo", nuevo)];
        let mut lineas = vec![rellenar(
            textos.renombrar_detalle,
            &[("n", &total.to_string()), ("archivos", &ediciones.len().to_string())],
        )];
        lineas.push(String::new());
        lineas.extend(ediciones.iter().take(NOMBRADOS).map(|e| {
            let ruta = e.ruta.strip_prefix(&self.raiz).unwrap_or(&e.ruta).to_string_lossy();
            format!("{ruta} ({})", e.cambios)
        }));
        if let Some(resto) = ediciones.len().checked_sub(NOMBRADOS).filter(|n| *n > 0) {
            lineas.push(rellenar(textos.y_mas, &[("n", &resto.to_string())]));
        }
        lineas.extend([String::new(), textos.renombrar_nota.to_owned()]);
        let opciones = vec![(t().acciones.renombrar, ButtonVariant::Primary)];
        let titulo = rellenar(textos.renombrar_pregunta, &datos);
        preguntar(titulo, lineas.join("\n"), opciones, window, cx)
    }

    fn aplicar_renombrado(
        &mut self,
        ediciones: Vec<Edicion>,
        se_puede_deshacer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reescrito = self.reescribir(ediciones, window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let Reescrito { hechas, fallidos } = reescrito.await;
            _ = este.update_in(cx, |este, window, cx| {
                let textos = &t().codigo;
                este.avisar_fallidos(&fallidos, window, cx);
                if hechas.is_empty() {
                    return;
                }
                let n = hechas.len().to_string();
                if se_puede_deshacer {
                    este.renombrado = hechas;
                    let aviso = aviso_con_accion(
                        Notification::success(rellenar(textos.renombrado, &[("n", &n)]))
                            .id::<AvisoRenombrado>(),
                        textos.deshacer,
                        Self::deshacer_renombrado,
                        cx,
                    );
                    window.push_notification(aviso, cx);
                } else {
                    let texto = rellenar(textos.deshecho, &[("n", &n)]);
                    window.push_notification(
                        Notification::success(texto).id::<AvisoRenombrado>(),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    pub(super) fn deshacer_renombrado(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ediciones: Vec<_> =
            std::mem::take(&mut self.renombrado).into_iter().map(Edicion::invertida).collect();
        if ediciones.is_empty() {
            return Self::avisar_sin_resultado(t().codigo.nada_que_deshacer, window, cx);
        }
        self.aplicar_renombrado(ediciones, false, window, cx);
    }

    // Formato -----------------------------------------------------------------------------

    /// Arregla el archivo y devuelve el fallo, si lo hubo. No toca nada si mientras tanto se
    /// siguió escribiendo.
    pub(super) fn arreglar(
        &self,
        archivo: &Entity<Archivo>,
        arreglos: Vec<Arreglo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<FalloFormato>> {
        let (formateador, proyecto) = (self.servicios.formateador.clone(), self.raiz.clone());
        let (ruta, antes) = (archivo.read(cx).ruta().to_owned(), archivo.read(cx).texto(cx));
        let archivo = archivo.downgrade();
        cx.spawn_in(window, async move |_, cx| {
            let original = antes.clone();
            let arreglo =
                smol::unblock(move || formateador.arreglar(&proyecto, &ruta, original, &arreglos));
            let limite = cx.background_executor().timer(LIMITE_FORMATO);
            let resultado = smol::future::or(async { Some(arreglo.await) }, async {
                limite.await;
                None
            })
            .await;
            let despues = match resultado {
                Some(Ok(despues)) => despues,
                Some(Err(fallo)) => return Some(fallo),
                None => return Some(FalloFormato::Otro(t().codigo.formato_lento.into())),
            };
            _ = archivo.update_in(cx, |archivo, window, cx| {
                if archivo.texto(cx) == antes {
                    let mover = |i| tras_formatear(&antes, &despues, i);
                    archivo.sustituir_moviendo(&despues, mover, window, cx);
                }
            });
            None
        })
    }

    pub(super) fn dar_formato(
        &mut self,
        arreglo: Arreglo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(archivo) = self.python_activo(cx).filter(|a| !a.read(cx).solo_lectura) else {
            return;
        };
        let arreglado = self.arreglar(&archivo, vec![arreglo], window, cx);
        cx.spawn_in(window, async move |este, cx| {
            let Some(fallo) = arreglado.await else { return };
            _ = este.update_in(cx, |este, window, cx| este.avisar_formato(&fallo, window, cx));
        })
        .detach();
    }

    pub(super) fn avisar_formato(
        &self,
        fallo: &FalloFormato,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texto = match fallo {
            FalloFormato::Ausente => return self.ofrecer_instalar(FORMATEADOR, window, cx),
            FalloFormato::Sintaxis(_) => t().codigo.formato_sintaxis.to_owned(),
            FalloFormato::Otro(detalle) => {
                rellenar(t().codigo.formato_fallo, &[("detalle", detalle)])
            }
        };
        window.push_notification(Notification::warning(texto), cx);
    }

    /// No es código del proyecto: se puede leer, pero cambiarlo rompería otras cosas.
    pub(super) fn es_ajeno(&self, ruta: &std::path::Path) -> bool {
        !ruta.starts_with(&self.raiz) || ruta.components().any(|c| c.as_os_str() == "site-packages")
    }

    /// Archivo activo y posición del cursor.
    pub(super) fn sitio_actual(&self, cx: &App) -> Option<(PathBuf, usize)> {
        let archivo = self.activo()?.read(cx);
        Some((archivo.ruta().to_owned(), archivo.editor.read(cx).cursor()))
    }

    pub(super) fn recorrer_historial(
        &mut self,
        atras: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let actual = self.sitio_actual(cx);
        let destino =
            if atras { self.historial.atras(actual) } else { self.historial.adelante(actual) };
        if let Some((ruta, byte)) = destino {
            self.mostrar(ruta, Destino::Bytes(byte..byte), window, cx);
        }
    }
}

/// Rango de bytes de un destino dentro de un texto que pudo cambiar.
pub fn resolver(texto: &str, destino: &Destino) -> Option<std::ops::Range<usize>> {
    let ajustar = |i: usize| texto.floor_char_boundary(i.min(texto.len()));
    match destino {
        Destino::Ninguno => None,
        Destino::Bytes(rango) | Destino::Problema(rango) => {
            Some(ajustar(rango.start)..ajustar(rango.end))
        }
        Destino::Tramo(tramo) => Some(codia_dominio::bytes_de(texto, Tramo { ..*tramo })),
    }
}

#[cfg(test)]
pub mod pruebas;
