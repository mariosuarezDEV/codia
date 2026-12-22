//! Diálogo para crear, cambiar y quitar configuraciones de ejecución.

use codia_aplicacion::Configuraciones;
use codia_dominio::{Configuracion, Objetivo};
use gpui_kit::{
    assets::IconName,
    component::{
        Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState, Textarea, TextareaState},
        v_flex,
    },
    prelude::*,
    *,
};

use super::VistaProyecto;
use crate::{mensajes, tema, textos::t};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clase {
    Archivo,
    Modulo,
    Programa,
}

pub struct EditorConfiguraciones {
    valores: Configuraciones,
    /// Cuál se está editando. Se conserva aunque el usuario elija ejecutar otra.
    editada: Option<usize>,
    clase: Clase,
    nombre: Entity<InputState>,
    objetivo: Entity<InputState>,
    argumentos: Entity<InputState>,
    variables: Entity<TextareaState>,
    archivo_variables: Entity<InputState>,
    /// Archivo que se propone al crear una.
    archivo: Option<String>,
    error: Option<&'static str>,
}

type AlGuardar = std::rc::Rc<dyn Fn(Configuraciones, &mut Window, &mut App)>;

impl EditorConfiguraciones {
    pub fn nuevo(
        valores: Configuraciones,
        archivo: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let textos = &t().ejecucion;
        let mut campo =
            |ejemplo: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(ejemplo));
        let [nombre, objetivo, argumentos, archivo_variables] = [
            campo(textos.nombre_ejemplo),
            campo(""),
            campo(textos.argumentos_ejemplo),
            campo(textos.archivo_variables_ejemplo),
        ];
        let variables = cx
            .new(|cx| TextareaState::new(window, cx).rows(3).placeholder(textos.variables_ejemplo));
        let mut este = Self {
            editada: valores.elegida.or_else(|| (!valores.lista.is_empty()).then_some(0)),
            valores,
            clase: Clase::Archivo,
            nombre,
            objetivo,
            argumentos,
            variables,
            archivo_variables,
            archivo,
            error: None,
        };
        if este.editada.is_none() {
            este.agregar(window, cx);
        } else {
            este.cargar(window, cx);
        }
        este
    }

    pub fn abrir(
        editor: &Entity<Self>,
        window: &mut Window,
        cx: &mut App,
        al_guardar: impl Fn(Configuraciones, &mut Window, &mut App) + 'static,
    ) {
        let (vista, al_guardar): (_, AlGuardar) = (editor.clone(), std::rc::Rc::new(al_guardar));
        window.open_dialog(cx, move |dialogo, _, _| {
            let guardar = {
                let (vista, al_guardar) = (vista.clone(), al_guardar.clone());
                move |window: &mut Window, cx: &mut App| {
                    if let Some(valores) = vista.update(cx, |v, cx| v.aceptar(window, cx)) {
                        al_guardar(valores, window, cx);
                        window.close_dialog(cx);
                    }
                }
            };
            let con_intro = guardar.clone();
            dialogo
                .title(t().ejecucion.titulo)
                .bg(tema::menu())
                .w(px(620.))
                .margin_top(px(50.))
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    con_intro(window, cx);
                    false
                })
                .child(vista.clone())
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .flex_row_reverse()
                        .child(
                            Button::new("guardar-configuraciones")
                                .primary()
                                .label(t().archivo.guardar)
                                .on_click(move |_, window, cx| guardar(window, cx)),
                        )
                        .child(
                            Button::new("cancelar")
                                .ghost()
                                .label(t().archivo.cancelar)
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
        let nombre = editor.read(cx).nombre.clone();
        window.defer(cx, move |window, cx| nombre.focus_handle(cx).focus(window, cx));
    }

    /// Lleva lo escrito en los campos a la configuración que se edita.
    fn anotar(&mut self, cx: &App) {
        let Some(actual) = self.editada.and_then(|i| self.valores.lista.get_mut(i)) else { return };
        let texto = |campo: &Entity<InputState>| campo.read(cx).value().to_string();
        let objetivo = texto(&self.objetivo);
        *actual = Configuracion {
            nombre: texto(&self.nombre).trim().to_owned(),
            objetivo: match self.clase {
                Clase::Archivo => Objetivo::Archivo(objetivo),
                Clase::Modulo => Objetivo::Modulo(objetivo),
                Clase::Programa => Objetivo::Programa(objetivo),
            },
            argumentos: texto(&self.argumentos),
            variables: self.variables.read(cx).value().to_string(),
            archivo_variables: Some(texto(&self.archivo_variables))
                .filter(|archivo| !archivo.trim().is_empty()),
        };
    }

    fn cargar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
        let Some(actual) = self.editada.and_then(|i| self.valores.lista.get(i)).cloned() else {
            return;
        };
        self.clase = match actual.objetivo {
            Objetivo::Archivo(_) => Clase::Archivo,
            Objetivo::Modulo(_) => Clase::Modulo,
            Objetivo::Programa(_) => Clase::Programa,
        };
        for (campo, valor) in [
            (&self.nombre, actual.nombre.clone()),
            (&self.objetivo, actual.objetivo.texto().to_owned()),
            (&self.argumentos, actual.argumentos.clone()),
            (&self.archivo_variables, actual.archivo_variables.clone().unwrap_or_default()),
        ] {
            campo.update(cx, |campo, cx| campo.set_value(valor, window, cx));
        }
        self.variables.update(cx, |v, cx| v.set_value(actual.variables, window, cx));
    }

    fn editar(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.anotar(cx);
        self.editada = Some(i);
        self.cargar(window, cx);
    }

    fn agregar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.anotar(cx);
        let base = self
            .archivo
            .as_deref()
            .and_then(|ruta| std::path::Path::new(ruta).file_stem()?.to_str())
            .unwrap_or(t().ejecucion.nombre_nueva);
        let repetido = |nombre: &str| self.valores.lista.iter().any(|c| c.nombre == nombre);
        let nombre = std::iter::once(base.to_owned())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|nombre| !repetido(nombre))
            .unwrap_or_default();
        self.valores.lista.push(VistaProyecto::configuracion_para(self.archivo.clone(), nombre));
        self.editada = Some(self.valores.lista.len() - 1);
        self.cargar(window, cx);
        self.nombre.focus_handle(cx).focus(window, cx);
    }

    fn quitar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.editada else { return };
        self.valores.lista.remove(i);
        self.valores.elegida = match self.valores.elegida {
            Some(elegida) if elegida == i => None,
            Some(elegida) if elegida > i => Some(elegida - 1),
            otra => otra,
        };
        let quedan = self.valores.lista.len();
        self.editada = (quedan > 0).then(|| i.min(quedan - 1));
        self.cargar(window, cx);
    }

    /// `None` si alguna no es válida: entonces la muestra con la explicación.
    fn aceptar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Configuraciones> {
        self.anotar(cx);
        let lista = &self.valores.lista;
        let invalida = lista.iter().enumerate().find_map(|(i, c)| {
            if lista[..i].iter().any(|otra| otra.nombre == c.nombre) {
                return Some((i, t().ejecucion.repetida));
            }
            Some((i, mensajes::configuracion(&c.preparar().err()?)))
        });
        if let Some((i, error)) = invalida {
            self.editada = Some(i);
            self.cargar(window, cx);
            self.error = Some(error);
            return None;
        }
        // Lo que se acaba de editar es casi siempre lo que se quiere ejecutar.
        self.valores.elegida = self.editada;
        Some(self.valores.clone())
    }

    fn formulario(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let textos = &t().ejecucion;
        let campo = |titulo: &'static str, contenido: AnyElement| {
            v_flex().gap_1().child(div().text_sm().child(titulo)).child(contenido)
        };
        let clase = |id: &'static str, texto: &'static str, suya: Clase| {
            Button::new(id)
                .outline()
                .small()
                .label(texto)
                .role(Role::RadioButton)
                .aria_selected(self.clase == suya)
                .selected(self.clase == suya)
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.clase = suya;
                    este.error = None;
                    cx.notify();
                }))
        };
        let ayuda = match self.clase {
            Clase::Archivo => textos.ayuda_archivo,
            Clase::Modulo => textos.ayuda_modulo,
            Clase::Programa => textos.ayuda_programa,
        };
        let entrada = |estado: &Entity<InputState>, titulo: &'static str| {
            Input::new(estado).aria_label(titulo).into_any_element()
        };
        v_flex()
            .gap_3()
            .child(campo(textos.nombre, entrada(&self.nombre, textos.nombre)))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(clase("clase-archivo", textos.archivo, Clase::Archivo))
                            .child(clase("clase-modulo", textos.modulo, Clase::Modulo))
                            .child(clase("clase-programa", textos.programa, Clase::Programa)),
                    )
                    .child(entrada(&self.objetivo, textos.objetivo))
                    .child(div().text_xs().text_color(tema::texto_suave()).child(ayuda)),
            )
            .child(campo(textos.argumentos, entrada(&self.argumentos, textos.argumentos)))
            .child(campo(
                textos.variables,
                Textarea::new(&self.variables).aria_label(textos.variables).into_any_element(),
            ))
            .child(campo(
                textos.archivo_variables,
                entrada(&self.archivo_variables, textos.archivo_variables),
            ))
    }
}

impl Render for EditorConfiguraciones {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textos = &t().ejecucion;
        let editada = self.editada;
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(self.valores.lista.iter().enumerate().map(|(i, c)| {
                        let nombre =
                            if c.nombre.is_empty() { textos.nombre_nueva } else { &c.nombre };
                        Button::new(("configuracion", i))
                            .ghost()
                            .small()
                            .label(nombre.to_owned())
                            .selected(editada == Some(i))
                            .on_click(cx.listener(move |este, _, window, cx| {
                                este.editar(i, window, cx);
                            }))
                    }))
                    .child(
                        Button::new("agregar-configuracion")
                            .ghost()
                            .small()
                            .icon(IconName::Plus)
                            .label(textos.nueva)
                            .on_click(cx.listener(|este, _, window, cx| este.agregar(window, cx))),
                    ),
            )
            .when(editada.is_some(), |este| este.child(self.formulario(cx)))
            .child(
                h_flex()
                    .min_h(px(28.))
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(tema::aviso())
                            .child(self.error.unwrap_or_default()),
                    )
                    .when(editada.is_some(), |este| {
                        este.child(
                            Button::new("quitar-configuracion")
                                .ghost()
                                .small()
                                .icon(IconName::Trash)
                                .label(textos.quitar)
                                .on_click(
                                    cx.listener(|este, _, window, cx| este.quitar(window, cx)),
                                ),
                        )
                    }),
            )
    }
}
