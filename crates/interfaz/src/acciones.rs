//! Todas las acciones de Codia. De esta tabla salen los menús, la paleta y los atajos.

use std::{collections::BTreeMap, rc::Rc};

use gpui_kit::{component::kbd::Kbd, *};

use crate::{ajustes::Ajustes, textos::t};

/// Contexto de teclado de toda la ventana.
pub const VENTANA: &str = "Ventana";

/// Dónde funciona una acción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contexto {
    Siempre,
    Proyecto,
    Arbol,
    Editor,
    Terminal,
}

impl Contexto {
    fn predicados(self) -> &'static [&'static str] {
        // `Input` es el contexto de los campos y del editor de gpui-kit. Gana el contexto más
        // interno: sin repetirlos ahí, sus atajos taparían a los de Codia.
        match self {
            // GPUI da prioridad a los atajos sin contexto: taparían a los de un menú o un campo.
            Self::Siempre => &[VENTANA],
            Self::Proyecto => &["Proyecto", "Codigo > Input"],
            Self::Arbol => &["Arbol"],
            Self::Editor => &["Codigo > Input"],
            Self::Terminal => &["Terminal"],
        }
    }

    /// Si dos acciones con la misma tecla podrían confundirse.
    fn choca(self, otro: Self) -> bool {
        // En el editor, el árbol y la terminal valen también las del proyecto: una taparía a la otra.
        self == otro
            || matches!(
                (self, otro),
                (Self::Proyecto, Self::Editor | Self::Arbol | Self::Terminal)
                    | (Self::Editor | Self::Arbol | Self::Terminal, Self::Proyecto)
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Archivo,
    Editar,
    Ver,
    Codigo,
    Ejecutar,
    Depurar,
    Pruebas,
    Git,
    /// Solo aparece en los proyectos de Django.
    Django,
    Claude,
}

pub struct Comando {
    pub id: &'static str,
    pub menu: Menu,
    pub tecla: &'static str,
    pub contexto: Contexto,
    pub accion: fn() -> Box<dyn Action>,
    pub texto: fn() -> &'static str,
}

macro_rules! comandos {
    ($($menu:ident / $contexto:ident: $accion:ident $id:ident $tecla:literal;)*) => {
        actions!(codia, [Volver, PasarAReemplazo, AceptarPropuesta, CerrarFirma, $($accion),*]);

        pub const COMANDOS: &[Comando] = &[$(Comando {
            id: stringify!($id),
            menu: Menu::$menu,
            tecla: $tecla,
            contexto: Contexto::$contexto,
            accion: || Box::new($accion),
            texto: || t().acciones.$id,
        }),*];
    };
}

comandos! {
    Archivo / Siempre: NuevoProyecto nuevo_proyecto "ctrl-n";
    Archivo / Siempre: AbrirCarpeta abrir_carpeta "ctrl-o";
    Archivo / Proyecto: NuevoArchivo nuevo_archivo "ctrl-n";
    Archivo / Proyecto: NuevaCarpeta nueva_carpeta "ctrl-shift-n";
    Archivo / Proyecto: NuevoPaquete nuevo_paquete "ctrl-alt-n";
    Archivo / Proyecto: Guardar guardar "ctrl-s";
    Archivo / Proyecto: GuardarTodo guardar_todo "ctrl-shift-s";
    Archivo / Proyecto: CerrarArchivo cerrar_archivo "ctrl-w";
    Archivo / Proyecto: CerrarProyecto cerrar_proyecto "ctrl-shift-w";
    Archivo / Siempre: AbrirAjustes ajustes "ctrl-,";
    Editar / Proyecto: Buscar buscar "ctrl-f";
    Editar / Proyecto: Reemplazar reemplazar "ctrl-h";
    Editar / Proyecto: BuscarSiguiente buscar_siguiente "f3";
    Editar / Proyecto: BuscarAnterior buscar_anterior "shift-f3";
    Editar / Proyecto: BuscarEnProyecto buscar_en_proyecto "ctrl-shift-f";
    Editar / Editor: Comentar comentar "ctrl-shift-c";
    Editar / Editor: SeleccionarSiguiente seleccionar_siguiente "ctrl-d";
    Editar / Editor: CursorArriba cursor_arriba "ctrl-alt-up";
    Editar / Editor: CursorAbajo cursor_abajo "ctrl-alt-down";
    Editar / Arbol: Renombrar renombrar "f2";
    Editar / Arbol: Eliminar eliminar "delete";
    Ver / Proyecto: IrAArchivo ir_a_archivo "ctrl-p";
    Ver / Proyecto: AbrirPaleta paleta "ctrl-shift-p";
    Ver / Proyecto: IrALinea ir_a_linea "ctrl-g";
    Ver / Proyecto: AlternarLateral alternar_lateral "ctrl-b";
    Ver / Proyecto: MostrarArbol mostrar_arbol "ctrl-shift-e";
    Ver / Proyecto: DividirPanel dividir_panel "ctrl-shift-d";
    Ver / Proyecto: OtroPanel otro_panel "f6";
    Ver / Proyecto: SiguienteArchivo siguiente_archivo "ctrl-tab";
    Ver / Proyecto: AnteriorArchivo anterior_archivo "ctrl-shift-tab";
    Ver / Editor: Plegar plegar "ctrl-k";
    Ver / Editor: Desplegar desplegar "ctrl-j";
    Ver / Editor: PlegarTodo plegar_todo "ctrl-shift-k";
    Ver / Editor: DesplegarTodo desplegar_todo "ctrl-shift-j";
    Ver / Proyecto: IrAtras ir_atras "alt-left";
    Ver / Proyecto: IrAdelante ir_adelante "alt-right";
    Ver / Proyecto: MostrarProblemas mostrar_problemas "ctrl-shift-m";
    Codigo / Editor: Completar completar "ctrl-space";
    Codigo / Editor: VerDocumentacion ver_documentacion "ctrl-i";
    Codigo / Editor: VerFirma ver_firma "ctrl-shift-space";
    Codigo / Editor: IrADefinicion ir_a_definicion "f12";
    Codigo / Editor: VerReferencias ver_referencias "shift-f12";
    Codigo / Editor: RenombrarSimbolo renombrar_simbolo "f2";
    Codigo / Proyecto: DeshacerRenombrado deshacer_renombrado "ctrl-alt-z";
    Codigo / Editor: Corregir corregir "ctrl-.";
    Codigo / Editor: DarFormato dar_formato "shift-alt-f";
    Codigo / Editor: OrdenarImportaciones ordenar_importaciones "shift-alt-o";
    Codigo / Proyecto: SiguienteProblema siguiente_problema "f8";
    Codigo / Proyecto: AnteriorProblema anterior_problema "shift-f8";
    Codigo / Proyecto: ReiniciarAnalisis reiniciar_analisis "ctrl-alt-r";
    Ver / Proyecto: VerDependencias ver_dependencias "ctrl-shift-x";
    Ejecutar / Proyecto: Ejecutar ejecutar "ctrl-f5";
    Ejecutar / Proyecto: EjecutarArchivo ejecutar_archivo "ctrl-shift-f5";
    Depurar / Proyecto: Depurar depurar "f5";
    Depurar / Proyecto: DepurarArchivo depurar_archivo "ctrl-alt-shift-f5";
    Depurar / Proyecto: SiguienteLinea siguiente_linea "f10";
    Depurar / Proyecto: Entrar entrar "f11";
    Depurar / Proyecto: Salir salir "shift-f11";
    Depurar / Proyecto: Pausar pausar "ctrl-alt-f8";
    Depurar / Editor: AlternarPunto alternar_punto "f9";
    Depurar / Editor: CondicionDePunto condicion_de_punto "shift-f9";
    Depurar / Proyecto: VerDepuracion ver_depuracion "ctrl-alt-d";
    Pruebas / Proyecto: ProbarTodo probar_todo "ctrl-shift-y";
    Pruebas / Proyecto: ProbarAqui probar_aqui "ctrl-alt-u";
    Pruebas / Proyecto: DepurarAqui depurar_aqui "ctrl-alt-y";
    Pruebas / Proyecto: ProbarFallidas probar_fallidas "ctrl-alt-i";
    Pruebas / Proyecto: VerPruebas ver_pruebas "ctrl-shift-u";
    Git / Proyecto: VerGit ver_git "ctrl-shift-g";
    Git / Proyecto: VerCambiosDelArchivo ver_cambios_del_archivo "ctrl-alt-v";
    Git / Proyecto: ConfirmarCambios confirmar_cambios "ctrl-alt-k";
    Git / Proyecto: CambiarRama cambiar_rama "ctrl-alt-b";
    Git / Proyecto: CrearRama crear_rama "ctrl-alt-shift-b";
    Git / Proyecto: ConsultarServidor consultar_servidor "ctrl-alt-g";
    Git / Proyecto: RecibirCambios recibir_cambios "ctrl-alt-l";
    Git / Proyecto: EnviarCambios enviar_cambios "ctrl-alt-s";
    Django / Proyecto: VerDjango ver_django "ctrl-alt-j";
    Django / Proyecto: NuevaApp nueva_app "ctrl-alt-shift-a";
    Django / Proyecto: Runserver runserver "ctrl-alt-shift-r";
    Django / Proyecto: Makemigrations makemigrations "ctrl-alt-shift-m";
    Django / Proyecto: Migrate migrate "ctrl-alt-shift-g";
    Django / Proyecto: Createsuperuser createsuperuser "ctrl-alt-shift-u";
    Django / Proyecto: ShellDjango shell_django "ctrl-alt-shift-s";
    Django / Proyecto: CheckDjango check_django "ctrl-alt-shift-c";
    Django / Proyecto: OtraOrden otra_orden "ctrl-alt-shift-o";
    Django / Proyecto: IniciarWorker iniciar_worker "ctrl-alt-shift-w";
    Django / Proyecto: IniciarBeat iniciar_beat "ctrl-alt-shift-t";
    Django / Proyecto: IniciarTodo iniciar_todo "ctrl-alt-shift-i";
    Codigo / Proyecto: VariableOnePassword variable_onepassword "ctrl-alt-shift-p";
    Codigo / Proyecto: OrdenesOnePassword ordenes_onepassword "ctrl-alt-shift-k";
    Codigo / Proyecto: CrearMuestra crear_muestra "ctrl-alt-shift-e";
    Claude / Proyecto: AlternarClaude alternar_claude "ctrl-alt-c";
    Claude / Proyecto: ReferirAClaude referir_a_claude "ctrl-alt-shift-l";
    Claude / Proyecto: ContinuarClaude continuar_claude "ctrl-alt-shift-h";
    Claude / Proyecto: RetomarClaude retomar_claude "ctrl-alt-shift-j";
    Ejecutar / Proyecto: Detener detener "shift-f5";
    Ejecutar / Proyecto: EditarConfiguraciones editar_configuraciones "ctrl-alt-f5";
    Ejecutar / Proyecto: CambiarPython cambiar_python "ctrl-alt-p";
    Ejecutar / Proyecto: AlternarTerminal alternar_terminal "ctrl-shift-t";
    Ejecutar / Proyecto: NuevaTerminal nueva_terminal "ctrl-alt-t";
    Ejecutar / Proyecto: CerrarTerminal cerrar_terminal "ctrl-alt-w";
    Ejecutar / Terminal: CopiarTerminal copiar_terminal "ctrl-shift-c";
    Ejecutar / Terminal: PegarTerminal pegar_terminal "ctrl-shift-v";
    Ejecutar / Terminal: LimpiarTerminal limpiar_terminal "ctrl-shift-l";
}

/// Atajos de los componentes, que hay que reponer cada vez que cambian los de Codia.
struct AtajosDeComponentes(Vec<KeyBinding>);

impl Global for AtajosDeComponentes {}

/// Tecla de un comando con los cambios del usuario.
pub fn tecla<'a>(comando: &Comando, propios: &'a BTreeMap<String, String>) -> &'a str {
    propios.get(comando.id).map_or(comando.tecla, String::as_str)
}

fn leer_tecla(texto: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(texto, OperatingSystem::Windows).ok()
}

/// Si una tecla pertenece al programa de la terminal: Ctrl+C, Alt+F, F2, Tab…
fn es_del_programa(tecla: &Keystroke) -> bool {
    let Modifiers { control, alt, shift, .. } = tecla.modifiers;
    // Mayús+F5 detiene el programa: tiene que servir justo cuando no responde.
    if shift && tecla.key == "f5" {
        return false;
    }
    let simbolo = tecla.key.chars().count() == 1 && tecla.key != ",";
    match (control, alt) {
        (false, _) => true,
        (true, false) => !shift && (simbolo || tecla.key == "space"),
        (true, true) => false,
    }
}

/// Dibuja la tecla de un comando.
pub fn tecla_visible(comando: &Comando, cx: &App) -> Option<Kbd> {
    let propios = &cx.global::<Ajustes>().valores.atajos;
    leer_tecla(tecla(comando, propios)).map(Kbd::new)
}

/// Otro comando que ya usa esa tecla en el mismo sitio.
pub fn ocupada(
    id: &str,
    nueva: &str,
    propios: &BTreeMap<String, String>,
) -> Option<&'static Comando> {
    let este = COMANDOS.iter().find(|c| c.id == id)?;
    // «shift-ctrl-a» y «ctrl-shift-a» son la misma.
    let nueva = leer_tecla(nueva)?;
    COMANDOS.iter().find(|c| {
        c.id != id
            && c.contexto.choca(este.contexto)
            && leer_tecla(tecla(c, propios)).as_ref() == Some(&nueva)
    })
}

pub fn registrar_atajos(cx: &mut App, propios: &BTreeMap<String, String>) {
    if !cx.has_global::<AtajosDeComponentes>() {
        let actuales = cx.key_bindings().borrow().bindings().cloned().collect();
        cx.set_global(AtajosDeComponentes(actuales));
    }
    let mut atajos = cx.global::<AtajosDeComponentes>().0.clone();
    atajos.push(KeyBinding::new("escape", Volver, Some(VENTANA)));
    atajos.push(KeyBinding::new("tab", PasarAReemplazo, Some("Consulta > Input")));
    // Si no hay nada que aceptar o cerrar, siguen haciendo lo de siempre.
    atajos.push(KeyBinding::new("tab", AceptarPropuesta, Some("Codigo > Input")));
    atajos.push(KeyBinding::new("escape", CerrarFirma, Some("Codigo > Input")));
    for comando in COMANDOS {
        for contexto in comando.contexto.predicados() {
            let contexto: Rc<KeyBindingContextPredicate> =
                KeyBindingContextPredicate::parse(contexto)
                    .expect("los contextos son fijos")
                    .into();
            let crear = |tecla: &str| {
                KeyBinding::load(tecla, (comando.accion)(), Some(contexto.clone()), false, None, cx)
            };
            let atajo = crear(tecla(comando, propios)).or_else(|error| {
                log::warn!(target: "codia", "Atajo de {} no válido: {error}", comando.id);
                crear(comando.tecla)
            });
            atajos.push(atajo.expect("los atajos por defecto son válidos"));
        }
    }
    // Dentro de una terminal, esas teclas no son de Codia.
    let nuestras = COMANDOS
        .iter()
        .filter(|c| matches!(c.contexto, Contexto::Siempre | Contexto::Proyecto))
        .map(|c| tecla(c, propios).to_owned());
    let de_componentes = ["escape", "tab", "shift-tab"].map(str::to_owned);
    for tecla in nuestras.chain(de_componentes) {
        if leer_tecla(&tecla).is_some_and(|t| es_del_programa(&t)) {
            let contexto =
                KeyBindingContextPredicate::parse("Terminal && !terminada").ok().map(Rc::new);
            let atajo = KeyBinding::load(&tecla, Box::new(NoAction {}), contexto, false, None, cx);
            atajos.extend(atajo.ok());
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(atajos);
}

#[cfg(test)]
mod pruebas {
    use std::collections::BTreeMap;

    use gpui_kit::Keystroke;

    use super::{COMANDOS, es_del_programa, leer_tecla, ocupada};

    #[test]
    fn la_terminal_recibe_sus_teclas() {
        let suya = |tecla| es_del_programa(&leer_tecla(tecla).unwrap());
        for tecla in ["ctrl-c", "ctrl-p", "alt-left", "f2", "shift-f3", "ctrl-space", "ctrl-["] {
            assert!(suya(tecla), "{tecla}");
        }
        for tecla in ["ctrl-f5", "shift-f5", "ctrl-shift-t", "ctrl-alt-t", "ctrl-tab", "ctrl-,"] {
            assert!(!suya(tecla), "{tecla}");
        }
    }

    #[test]
    fn cada_accion_tiene_un_atajo_valido_y_unico() {
        let ninguno = BTreeMap::new();
        for comando in COMANDOS {
            assert!(Keystroke::parse(comando.tecla).is_ok(), "{}", comando.id);
            let otro = ocupada(comando.id, comando.tecla, &ninguno).map(|c| c.id);
            assert_eq!(otro, None, "{} repite la tecla", comando.id);
        }
    }

    #[test]
    fn detecta_teclas_ocupadas_tras_un_cambio() {
        let propios = BTreeMap::from([("guardar".to_owned(), "f9".to_owned())]);
        let quien = |id, tecla| ocupada(id, tecla, &propios).map(|c| c.id);
        assert_eq!(quien("buscar", "f9"), Some("guardar"));
        assert_eq!(quien("buscar", "ctrl-s"), None, "quedó libre");
        assert_eq!(quien("plegar", "delete"), None, "el árbol y el editor no coinciden");
        assert_eq!(quien("plegar", "f9"), Some("guardar"), "vale también en el editor");
    }
}
