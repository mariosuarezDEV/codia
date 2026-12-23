use codia_aplicacion::{Arreglo, Avance};
use codia_dominio::{FinDeLinea, es_archivo_de_variables};
use gpui_kit::{
    assets::IconName,
    base::input::{AddCursorAbove, AddCursorBelow, ToggleCodeActions},
    component::{
        Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Editor,
        resizable::{h_resizable, resizable_panel, v_resizable},
        tab::{Tab, TabBar},
        v_flex,
    },
    prelude::*,
    *,
};

use super::{
    Archivo, Destino, Lateral, VistaProyecto,
    arbol::Nuevo,
    claude::Conversacion,
    codigo::ANALIZADOR,
    panel_django::Servicio,
    panel_git::{Pedido, nombre_de_rama},
    python::Estado,
    terminales::Clase,
};
use crate::{
    acciones::{self as a, Volver},
    ajustes::Ajustes,
    pantallas::EventoPantalla,
    tema,
    textos::{rellenar, t},
};

impl VistaProyecto {
    fn lateral(&self, cx: &App) -> impl IntoElement + use<> {
        let textos = &t().proyecto;
        let pestaña = |id: &'static str, icono, texto, lateral, accion: Box<dyn Action>| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icono))
                .tooltip_with_action(texto, &*accion, None)
                .selected(self.lateral == lateral)
                .on_click(move |_, window, cx| window.dispatch_action(accion.boxed_clone(), cx))
        };
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .child(pestaña(
                        "ver-archivos",
                        IconName::Files,
                        textos.archivos,
                        Lateral::Archivos,
                        Box::new(a::MostrarArbol),
                    ))
                    .child(pestaña(
                        "ver-busqueda",
                        IconName::Search,
                        textos.buscar,
                        Lateral::Busqueda,
                        Box::new(a::BuscarEnProyecto),
                    ))
                    .child(pestaña(
                        "ver-dependencias",
                        IconName::Package,
                        textos.dependencias,
                        Lateral::Dependencias,
                        Box::new(a::VerDependencias),
                    ))
                    .child(pestaña(
                        "ver-git",
                        IconName::GitBranch,
                        t().git.titulo,
                        Lateral::Git,
                        Box::new(a::VerGit),
                    ))
                    .child(pestaña(
                        "ver-pruebas",
                        IconName::FlaskConical,
                        t().pruebas.titulo,
                        Lateral::Pruebas,
                        Box::new(a::VerPruebas),
                    ))
                    .child(pestaña(
                        "ver-depuracion",
                        IconName::Bug,
                        t().depuracion.titulo,
                        Lateral::Depuracion,
                        Box::new(a::VerDepuracion),
                    ))
                    .when(self.es_django(cx), |este| {
                        este.child(pestaña(
                            "ver-django",
                            IconName::Server,
                            t().django.titulo,
                            Lateral::Django,
                            Box::new(a::VerDjango),
                        ))
                    }),
            )
            .child(div().flex_1().min_h_0().child(match self.lateral {
                Lateral::Archivos => self.arbol.clone().into_any_element(),
                Lateral::Busqueda => self.busqueda.clone().into_any_element(),
                Lateral::Dependencias => self.dependencias.clone().into_any_element(),
                Lateral::Git => self.git.clone().into_any_element(),
                Lateral::Pruebas => self.pruebas.clone().into_any_element(),
                Lateral::Depuracion => self.depuracion.clone().into_any_element(),
                Lateral::Django => self.django.clone().into_any_element(),
            }))
    }

    fn pestañas(&self, n: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = &self.paneles[n];
        let este = cx.weak_entity();
        let en_env = panel
            .pestañas
            .get(panel.activa)
            .is_some_and(|p| es_archivo_de_variables(&p.archivo.read(cx).nombre()));
        TabBar::new(("pestañas", n))
            .track_scroll(&panel.desplazamiento)
            .selected_index(panel.activa)
            .menu(panel.pestañas.len() > 5)
            .on_click(cx.listener(move |este, i: &usize, window, cx| {
                este.activar(n, *i, Destino::Ninguno, window, cx);
            }))
            .on_reorder(move |de, a, window, cx| {
                _ = este.update(cx, |este, cx| {
                    let panel = &mut este.paneles[n];
                    let pestaña = panel.pestañas.remove(de);
                    let a = a.min(panel.pestañas.len());
                    panel.pestañas.insert(a, pestaña);
                    este.activar(n, a, Destino::Ninguno, window, cx);
                });
            })
            .children(panel.pestañas.iter().map(|pestaña| {
                let entidad = pestaña.archivo.clone();
                let archivo = entidad.read(cx);
                let nombre = archivo.nombre();
                let (texto, icono) = if archivo.sucio {
                    let texto = rellenar(t().archivo.sin_guardar, &[("nombre", &nombre)]);
                    (texto, IconName::CircleSmall)
                } else {
                    (nombre.clone(), IconName::X)
                };
                let id = entidad.entity_id();
                let del_medio = entidad.clone();
                let cerrar = rellenar(t().archivo.cerrar, &[("nombre", &nombre)]);
                Tab::new()
                    .aria_label(texto)
                    .child(
                        div()
                            .px_1()
                            .when(archivo.borrado(), |d| d.line_through())
                            .when(archivo.conflicto.is_some(), |d| d.text_color(tema::aviso()))
                            .child(nombre)
                            // El botón central cierra, como en los navegadores.
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |este, _, window, cx| {
                                    este.cerrar_archivo(del_medio.clone(), window, cx);
                                }),
                            ),
                    )
                    .suffix(
                        Button::new(("cerrar", id))
                            .ghost()
                            .xsmall()
                            .icon(icono)
                            .tooltip(cerrar)
                            .mr_1()
                            .on_click(cx.listener(move |este, _, window, cx| {
                                cx.stop_propagation();
                                este.cerrar_archivo(entidad.clone(), window, cx);
                            })),
                    )
            }))
            // En un `.env`, lo más habitual está a la vista.
            .when(en_env, |este| {
                este.suffix(
                    Button::new(("onepassword", n))
                        .ghost()
                        .xsmall()
                        .mx_1()
                        .icon(IconName::KeyRound)
                        .label(t().variables.desde_onepassword)
                        .tooltip(t().acciones.variable_onepassword)
                        .on_click(cx.listener(|este, _, window, cx| {
                            este.variable_de_onepassword(window, cx);
                        })),
                )
            })
    }

    /// Aviso dentro del archivo cuando el disco no coincide con lo que se edita.
    fn aviso_disco(
        &self,
        archivo: &Entity<Archivo>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let textos = &t().archivo;
        let datos = archivo.read(cx);
        let conflicto = datos.conflicto.is_some();
        let texto = match (conflicto, datos.borrado()) {
            (true, _) => textos.conflicto,
            (_, true) => textos.borrado,
            _ => return None,
        };
        let boton = |id: &'static str, texto, del_disco| {
            let archivo = archivo.clone();
            Button::new(id).outline().xsmall().label(texto).on_click(move |_, window, cx| {
                archivo.update(cx, |a, cx| a.resolver(del_disco, window, cx));
            })
        };
        Some(
            h_flex()
                .p_2()
                .gap_2()
                .border_b_1()
                .border_color(tema::borde())
                .child(Icon::new(IconName::TriangleAlert).small().text_color(tema::aviso()))
                .child(div().flex_1().min_w_0().text_sm().child(texto))
                .when(conflicto, |este| {
                    este.child(boton("usar-disco", textos.usar_disco, true)).child(boton(
                        "conservar",
                        textos.conservar,
                        false,
                    ))
                }),
        )
    }

    fn panel(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let panel = &self.paneles[n];
        let Some(archivo) = panel.pestañas.get(panel.activa).map(|p| p.archivo.clone()) else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_1()
                .child(t().proyecto.sin_archivo)
                .child(
                    div()
                        .text_sm()
                        .text_color(tema::texto_suave())
                        .child(t().proyecto.sin_archivo_detalle),
                )
                .into_any_element();
        };
        let valores = &cx.global::<Ajustes>().valores;
        let (fuente, tamaño) = (valores.fuente.clone(), valores.tamaño_fuente);
        let con_barra = n == self.panel_activo && self.barra.read(cx).visible;
        v_flex()
            .id(("panel", n))
            .size_full()
            .capture_any_mouse_down(cx.listener(move |este, _, window, cx| {
                if este.panel_activo != n {
                    este.panel_activo = n;
                    este.al_cambiar_activo(window, cx);
                }
            }))
            .child(self.pestañas(n, cx))
            .children(self.aviso_disco(&archivo, cx))
            .when(con_barra, |este| este.child(self.barra.clone()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(tema::codigo())
                    .key_context("Codigo")
                    .capture_any_mouse_down({
                        let archivo = archivo.clone();
                        cx.listener(move |este, evento, window, cx| {
                            este.al_pulsar_margen(&archivo, evento, window, cx);
                        })
                    })
                    .child(
                        Editor::new(&archivo.read(cx).editor)
                            .aria_label(archivo.read(cx).nombre())
                            .readonly(archivo.read(cx).solo_lectura)
                            .appearance(false)
                            .h(relative(1.))
                            .font_family(fuente)
                            .text_size(px(tamaño)),
                    ),
            )
            .children(self.firma(&archivo, cx))
            .into_any_element()
    }

    fn estado(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().proyecto;
        let confianza = Button::new("confianza")
            .ghost()
            .xsmall()
            .map(|b| {
                if self.de_confianza {
                    b.icon(IconName::ShieldCheck).label(textos.de_confianza)
                } else {
                    b.icon(IconName::Shield).label(textos.restringido)
                }
            })
            .on_click(cx.listener(|este, _, window, cx| {
                este.preguntar_confianza(window, cx).detach();
            }));
        let entorno = &self.dependencias.read(cx).entorno;
        let version = entorno.version.clone().or_else(|| entorno.fijada.clone());
        let python = version.map(|version| {
            Button::new("python")
                .ghost()
                .xsmall()
                .label(rellenar(textos.python, &[("version", &version)]))
                .tooltip_with_action(t().acciones.cambiar_python, &a::CambiarPython, None)
                .on_click(cx.listener(|este, _, window, cx| este.cambiar_python(window, cx)))
        });
        let datos = self.activo().map(|archivo| {
            let archivo = archivo.read(cx);
            let (linea, columna, elegidos) = Self::posicion(archivo, cx);
            let formato = &archivo.documento.formato;
            let fin = match formato.fin_de_linea() {
                Some(FinDeLinea::Lf) => textos.lf,
                Some(FinDeLinea::CrLf) => textos.crlf,
                Some(FinDeLinea::Cr) => textos.cr,
                None => textos.mezclados,
            };
            let posicion = [("linea", linea.to_string()), ("columna", columna.to_string())];
            let posicion = posicion.each_ref().map(|(k, v)| (*k, v.as_str()));
            h_flex()
                .gap_4()
                .when(elegidos > 0, |e| {
                    e.child(rellenar(textos.seleccion, &[("n", &elegidos.to_string())]))
                })
                .child(rellenar(textos.posicion, &posicion))
                .when(archivo.solo_lectura, |e| e.child(textos.solo_lectura))
                .child(formato.codificacion().nombre())
                .child(fin)
        });
        h_flex()
            .id("estado")
            .h(px(28.))
            .px_3()
            .justify_between()
            .text_xs()
            .text_color(tema::texto_suave())
            .child(
                h_flex()
                    .gap_3()
                    .child(confianza)
                    .children(self.rama(cx))
                    .children(python)
                    .children(self.analisis(cx)),
            )
            .children(datos)
    }

    /// Rama en la que se está y lo que falta por enviar o recibir.
    fn rama(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (_, estado) = self.git.read(cx).repositorio()?;
        let mut texto = nombre_de_rama(estado);
        for (n, plantilla) in [(estado.detras, t().git.detras), (estado.delante, t().git.delante)] {
            if n > 0 {
                texto = format!("{texto} {}", rellenar(plantilla, &[("n", &n.to_string())]));
            }
        }
        Some(
            Button::new("rama-estado")
                .ghost()
                .xsmall()
                .icon(IconName::GitBranch)
                .label(texto)
                .tooltip_with_action(t().acciones.cambiar_rama, &a::CambiarRama, None)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(a::CambiarRama), cx)),
        )
    }

    /// Estado del analizador y cuántos problemas ve.
    fn analisis(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let textos = &t().codigo;
        let boton = |icono, texto: &'static str| {
            Button::new("analisis").ghost().xsmall().icon(Icon::new(icono)).label(texto)
        };
        let reiniciar =
            cx.listener(|este, _: &ClickEvent, window, cx| este.reiniciar_analisis(window, cx));
        Some(match self.python.read(cx).estado() {
            Estado::Apagado => return None,
            Estado::Iniciando => div().child(textos.iniciando).into_any_element(),
            Estado::Reiniciando => {
                div().text_color(tema::aviso()).child(textos.reiniciando).into_any_element()
            }
            Estado::Detenido => {
                boton(IconName::RotateCcw, textos.detenido).on_click(reiniciar).into_any_element()
            }
            Estado::Ausente => boton(IconName::Download, textos.instalar_analizador)
                .on_click(cx.listener(|este, _, window, cx| este.instalar(ANALIZADOR, window, cx)))
                .into_any_element(),
            Estado::Activo => {
                let (errores, avisos) = self.python.read(cx).cuentas();
                let datos = [("errores", errores.to_string()), ("avisos", avisos.to_string())];
                let datos = datos.each_ref().map(|(k, v)| (*k, v.as_str()));
                let cuenta = |icono, color, n: usize| {
                    h_flex()
                        .gap_1()
                        .child(Icon::new(icono).xsmall().when(n > 0, |i| i.text_color(color)))
                        .child(n.to_string())
                };
                Button::new("problemas")
                    .ghost()
                    .xsmall()
                    .accessibility_label(rellenar(textos.resumen, &datos))
                    .tooltip_with_action(
                        rellenar(textos.resumen, &datos),
                        &a::MostrarProblemas,
                        None,
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(cuenta(IconName::CircleX, tema::peligro(), errores))
                            .child(cuenta(IconName::TriangleAlert, tema::aviso(), avisos)),
                    )
                    .on_click(cx.listener(|este, _, window, cx| {
                        este.alternar_problemas(window, cx);
                    }))
                    .into_any_element()
            }
        })
    }

    /// Conecta cada acción con lo que hace. Funcionan desde cualquier parte del proyecto.
    fn con_acciones<E: InteractiveElement>(elemento: E, cx: &mut Context<Self>) -> E {
        macro_rules! acciones {
            ($($accion:ident => |$este:ident, $w:ident, $cx:ident| $hacer:expr;)*) => {
                elemento$(.on_action(cx.listener(|$este, _: &a::$accion, $w, $cx| $hacer)))*
            };
        }
        macro_rules! archivo {
            ($este:ident, $cx:ident, |$a:ident, $c:ident| $hacer:expr) => {
                if let Some(archivo) = $este.activo().cloned() {
                    archivo.update($cx, |$a, $c| $hacer);
                }
            };
        }
        macro_rules! terminal {
            ($este:ident, $cx:ident, |$v:ident, $c:ident| $hacer:expr) => {
                if let Some(vista) = $este.terminal_visible().map(|p| p.vista.clone()) {
                    vista.update($cx, |$v, $c| $hacer);
                }
            };
        }
        acciones! {
            NuevoArchivo => |e, w, cx| e.crear(Nuevo::Archivo, w, cx);
            NuevaCarpeta => |e, w, cx| e.crear(Nuevo::Carpeta, w, cx);
            NuevoPaquete => |e, w, cx| e.crear(Nuevo::Paquete, w, cx);
            Renombrar => |e, w, cx| {
                e.mostrar_arbol(w, cx);
                e.arbol.update(cx, |arbol, cx| arbol.renombrar(w, cx));
            };
            Eliminar => |e, _w, cx| e.arbol.update(cx, |arbol, cx| arbol.pedir_eliminar(cx));
            Guardar => |e, w, cx| e.guardar_activo(w, cx);
            GuardarTodo => |e, w, cx| e.guardar_todo(w, cx);
            CerrarArchivo => |e, w, cx| {
                if e.cerrar_diferencias(w, cx) {
                    return;
                }
                if let Some(archivo) = e.activo().cloned() {
                    e.cerrar_archivo(archivo, w, cx);
                }
            };
            CerrarProyecto => |_e, _w, cx| cx.emit(EventoPantalla::Inicio);
            VerGit => |e, w, cx| e.ver_git(w, cx);
            ConfirmarCambios => |e, w, cx| {
                e.ver_lateral(Lateral::Git, cx);
                e.pedir_a_git(Pedido::Confirmar, w, cx);
            };
            CambiarRama => |e, w, cx| e.en_panel_git(w, cx, |g, w, cx| g.cambiar_rama(w, cx));
            CrearRama => |e, w, cx| e.en_panel_git(w, cx, |g, w, cx| g.crear_rama(w, cx));
            RecibirCambios => |e, w, cx| {
                e.ver_lateral(Lateral::Git, cx);
                e.pedir_a_git(Pedido::Recibir, w, cx);
            };
            EnviarCambios => |e, w, cx| e.en_panel_git(w, cx, |g, w, cx| g.enviar(w, cx));
            ConsultarServidor => |e, w, cx| e.en_panel_git(w, cx, |g, w, cx| g.consultar(w, cx));
            VerCambiosDelArchivo => |e, w, cx| e.ver_cambios_del_archivo(w, cx);
            Buscar => |e, w, cx| {
                e.cerrar_diferencias(w, cx);
                e.barra.update(cx, |b, cx| b.abrir(false, w, cx));
            };
            Reemplazar => |e, w, cx| {
                e.cerrar_diferencias(w, cx);
                e.barra.update(cx, |b, cx| b.abrir(true, w, cx));
            };
            BuscarSiguiente => |e, w, cx| e.barra.update(cx, |b, cx| b.ir(false, w, cx));
            BuscarAnterior => |e, w, cx| e.barra.update(cx, |b, cx| b.ir(true, w, cx));
            BuscarEnProyecto => |e, w, cx| e.buscar_en_proyecto(w, cx);
            Comentar => |e, w, cx| archivo!(e, cx, |a, cx| a.comentar(w, cx));
            SeleccionarSiguiente => |e, _w, cx| archivo!(e, cx, |a, cx| a.seleccionar_siguiente(cx));
            CursorArriba => |e, w, cx| {
                e.enfocar(w, cx);
                w.dispatch_action(Box::new(AddCursorAbove), cx);
            };
            CursorAbajo => |e, w, cx| {
                e.enfocar(w, cx);
                w.dispatch_action(Box::new(AddCursorBelow), cx);
            };
            Plegar => |e, _w, cx| archivo!(e, cx, |a, cx| a.plegar(true, cx));
            Desplegar => |e, _w, cx| archivo!(e, cx, |a, cx| a.plegar(false, cx));
            PlegarTodo => |e, _w, cx| archivo!(e, cx, |a, cx| a.plegar_todo(true, cx));
            DesplegarTodo => |e, _w, cx| archivo!(e, cx, |a, cx| a.plegar_todo(false, cx));
            IrAArchivo => |e, w, cx| e.abrir_paleta("", w, cx);
            AbrirPaleta => |e, w, cx| e.abrir_paleta(">", w, cx);
            IrALinea => |e, w, cx| e.abrir_paleta(":", w, cx);
            AlternarLateral => |e, w, cx| {
                e.lateral_oculto = !e.lateral_oculto;
                if e.lateral_oculto {
                    e.enfocar(w, cx);
                }
                e.programar_sesion(cx);
                cx.notify();
            };
            MostrarArbol => |e, w, cx| {
                e.mostrar_arbol(w, cx);
            };
            DividirPanel => |e, w, cx| e.dividir(w, cx);
            OtroPanel => |e, w, cx| e.otro_panel(w, cx);
            Completar => |e, w, cx| {
                archivo!(e, cx, |a, cx| a.editor.update(cx, |e, cx| e.show_completions(w, cx)));
            };
            AceptarPropuesta => |e, w, cx| e.aceptar_propuesta(w, cx);
            VerDocumentacion => |e, w, cx| {
                archivo!(e, cx, |a, cx| a.editor.update(cx, |e, cx| e.show_hover(w, cx)));
            };
            VerFirma => |e, _w, cx| e.ver_firma(cx);
            CerrarFirma => |e, _w, cx| e.cerrar_firma(cx);
            IrADefinicion => |e, w, cx| e.ir_a_definicion(w, cx);
            VerReferencias => |e, w, cx| e.ver_referencias(w, cx);
            RenombrarSimbolo => |e, w, cx| e.renombrar_simbolo(w, cx);
            DeshacerRenombrado => |e, w, cx| e.deshacer_renombrado(w, cx);
            Corregir => |e, w, cx| {
                e.enfocar(w, cx);
                w.dispatch_action(Box::new(ToggleCodeActions), cx);
            };
            DarFormato => |e, w, cx| e.dar_formato(Arreglo::Formato, w, cx);
            OrdenarImportaciones => |e, w, cx| e.dar_formato(Arreglo::Importaciones, w, cx);
            SiguienteProblema => |e, w, cx| e.ir_a_problema(false, w, cx);
            AnteriorProblema => |e, w, cx| e.ir_a_problema(true, w, cx);
            MostrarProblemas => |e, w, cx| e.alternar_problemas(w, cx);
            IrAtras => |e, w, cx| e.recorrer_historial(true, w, cx);
            IrAdelante => |e, w, cx| e.recorrer_historial(false, w, cx);
            ReiniciarAnalisis => |e, w, cx| e.reiniciar_analisis(w, cx);
            VerDependencias => |e, w, cx| e.ver_dependencias(w, cx);
            Ejecutar => |e, w, cx| e.usar_configuracion(Clase::Programa, w, cx);
            EjecutarArchivo => |e, w, cx| e.usar_archivo(Clase::Programa, w, cx);
            Depurar => |e, w, cx| e.depurar(w, cx);
            DepurarArchivo => |e, w, cx| e.usar_archivo(Clase::Depuracion, w, cx);
            SiguienteLinea => |e, _w, cx| e.avanzar(Avance::Siguiente, cx);
            Entrar => |e, _w, cx| e.avanzar(Avance::Entrar, cx);
            Salir => |e, _w, cx| e.avanzar(Avance::Salir, cx);
            Pausar => |e, _w, cx| e.depuracion.read(cx).pausar();
            AlternarPunto => |e, _w, cx| e.alternar_punto(cx);
            CondicionDePunto => |e, w, cx| {
                if let Some((ruta, linea)) = e.linea_de_python(cx) {
                    e.pedir_condicion(ruta, linea, w, cx);
                }
            };
            VerDepuracion => |e, w, cx| {
                e.ver_lateral(Lateral::Depuracion, cx);
                e.depuracion.focus_handle(cx).focus(w, cx);
            };
            VerPruebas => |e, w, cx| e.ver_pruebas(w, cx);
            ProbarTodo => |e, w, cx| e.probar_elegidas(false, w, cx, |_| Ok(vec![]));
            ProbarAqui => |e, w, cx| e.probar_aqui(false, w, cx);
            DepurarAqui => |e, w, cx| e.probar_aqui(true, w, cx);
            ProbarFallidas => |e, w, cx| e.probar_elegidas(false, w, cx, |p| {
                Some(p.fallidas()).filter(|f| !f.is_empty()).ok_or(t().pruebas.sin_fallidas)
            });
            VerDjango => |e, w, cx| e.ver_django(w, cx);
            NuevaApp => |e, w, cx| e.nueva_app(w, cx);
            Runserver => |e, w, cx| e.ordenar("runserver", false, w, cx);
            Makemigrations => |e, w, cx| e.ordenar("makemigrations", false, w, cx);
            Migrate => |e, w, cx| e.ordenar("migrate", false, w, cx);
            Createsuperuser => |e, w, cx| e.ordenar("createsuperuser", false, w, cx);
            ShellDjango => |e, w, cx| e.ordenar("shell", false, w, cx);
            CheckDjango => |e, w, cx| e.ordenar("check", false, w, cx);
            OtraOrden => |e, w, cx| e.otra_orden(w, cx);
            IniciarWorker => |e, w, cx| e.iniciar_celery(vec![Servicio::Worker], w, cx);
            IniciarBeat => |e, w, cx| e.iniciar_celery(vec![Servicio::Beat], w, cx);
            IniciarTodo => |e, w, cx| e.iniciar_todo(w, cx);
            VariableOnePassword => |e, w, cx| e.variable_de_onepassword(w, cx);
            OrdenesOnePassword => |e, w, cx| e.ordenes_de_onepassword(w, cx);
            CrearMuestra => |e, w, cx| e.crear_muestra(w, cx);
            AlternarClaude => |e, w, cx| e.alternar_claude(w, cx);
            ReferirAClaude => |e, w, cx| e.referir_a_claude(w, cx);
            ContinuarClaude => |e, w, cx| e.abrir_claude(Conversacion::Ultima, None, w, cx);
            RetomarClaude => |e, w, cx| e.abrir_claude(Conversacion::Elegir, None, w, cx);
            Detener => |e, _w, cx| e.detener(cx);
            EditarConfiguraciones => |e, w, cx| e.editar_configuraciones(w, cx);
            CambiarPython => |e, w, cx| e.cambiar_python(w, cx);
            AlternarTerminal => |e, w, cx| e.alternar_terminal(w, cx);
            NuevaTerminal => |e, w, cx| e.nueva_terminal(None, w, cx);
            CerrarTerminal => |e, w, cx| {
                if let Some(id) = e.terminal_visible().map(|p| p.id) {
                    e.cerrar_terminal(id, w, cx);
                }
            };
            CopiarTerminal => |e, _w, cx| terminal!(e, cx, |v, cx| _ = v.copiar(cx));
            PegarTerminal => |e, _w, cx| terminal!(e, cx, |v, cx| v.pegar(cx));
            LimpiarTerminal => |e, _w, cx| terminal!(e, cx, |v, _cx| v.limpiar());
            SiguienteArchivo => |e, w, cx| e.cambiar_pestaña(1, w, cx);
            AnteriorArchivo => |e, w, cx| e.cambiar_pestaña(-1, w, cx);
        }
    }

    fn mostrar_arbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Archivos, cx);
        self.arbol.focus_handle(cx).focus(window, cx);
    }

    fn ver_dependencias(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ver_lateral(Lateral::Dependencias, cx);
        self.dependencias.focus_handle(cx).focus(window, cx);
    }

    fn cambiar_python(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.con_confianza(window, cx, |este, window, cx| {
            // Ahí se ve cómo avanza.
            este.ver_lateral(Lateral::Dependencias, cx);
            este.dependencias.update(cx, |d, cx| d.cambiar_python(window, cx));
        });
    }

    fn crear(&mut self, nuevo: Nuevo, window: &mut Window, cx: &mut Context<Self>) {
        self.mostrar_arbol(window, cx);
        self.arbol.update(cx, |arbol, cx| arbol.crear(nuevo, window, cx));
    }
}

impl Render for VistaProyecto {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut paneles = h_resizable("paneles");
        if let Some((diferencias, _)) = &self.diferencias {
            paneles = paneles.child(
                resizable_panel()
                    .child(tema::panel().size_full().overflow_hidden().child(diferencias.clone())),
            );
        }
        let editores = if self.diferencias.is_some() { 0 } else { self.paneles.len() };
        for n in 0..editores {
            paneles = paneles.child(
                resizable_panel()
                    .child(tema::panel().size_full().overflow_hidden().child(self.panel(n, cx))),
            );
        }
        let este = cx.weak_entity();
        let paneles = match self.seccion {
            None => paneles.into_any_element(),
            Some(seccion) => v_resizable("alturas")
                .on_resize({
                    let este = este.clone();
                    move |estado, _, cx| {
                        let alto = estado.read(cx).sizes().get(1).copied();
                        _ = este.update(cx, |este, _| {
                            este.alto_inferior = alto.map_or(este.alto_inferior, f32::from);
                        });
                    }
                })
                .child(resizable_panel().child(paneles.into_any_element()))
                .child(
                    resizable_panel()
                        .size(px(self.alto_inferior))
                        .size_range(px(90.)..px(600.))
                        .flex_none()
                        .child(
                            tema::panel()
                                .size_full()
                                .overflow_hidden()
                                .child(self.panel_inferior(seccion, cx)),
                        ),
                )
                .into_any_element(),
        };
        let cuerpo = if self.lateral_oculto {
            paneles
        } else {
            h_resizable("cuerpo")
                .on_resize(move |estado, _, cx| {
                    let ancho = estado.read(cx).sizes().first().copied();
                    _ = este.update(cx, |este, cx| {
                        este.ancho_lateral = ancho.map_or(este.ancho_lateral, f32::from);
                        este.programar_sesion(cx);
                    });
                })
                .child(
                    resizable_panel()
                        .size(px(self.ancho_lateral))
                        .size_range(px(150.)..px(800.))
                        .flex_none()
                        .child(self.lateral(cx)),
                )
                .child(resizable_panel().child(paneles))
                .into_any_element()
        };
        Self::con_acciones(v_flex(), cx)
            .id("proyecto")
            .key_context("Proyecto")
            .track_focus(&self.foco)
            .size_full()
            .relative()
            .child(div().flex_1().min_h_0().px_2().child(cuerpo))
            .child(self.estado(cx))
            .when_some(self.paleta.as_ref().map(|(p, _)| p.clone()), |este, paleta| {
                este.child(
                    div()
                        .id("fondo-paleta")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt_4()
                        .on_action(cx.listener(|este, _: &Volver, window, cx| {
                            este.cerrar_paleta(window, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|este, _, window, cx| este.cerrar_paleta(window, cx)),
                        )
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(paleta),
                        ),
                )
            })
    }
}
