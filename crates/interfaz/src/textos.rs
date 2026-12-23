//! Textos de la interfaz. Están en `textos/es.toml`; aquí solo se declara cuáles existen.

use std::sync::LazyLock;

use serde::{Deserialize, Deserializer};

/// Con un alias, serde no exige que el archivo de origen también sea permanente.
type Texto = &'static str;

const ESPAÑOL: &str = include_str!("../textos/es.toml");

macro_rules! textos {
    ($($seccion:ident: $tipo:ident { $($campo:ident),* $(,)? })*) => {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct Textos { $(pub $seccion: $tipo),* }

        $(#[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $tipo {
            $(#[serde(deserialize_with = "permanente")] pub $campo: Texto),*
        })*
    };
}

textos! {
    general: General {
        buscar, codia, ayuda, documentacion_uv, elegir_uv, abrir_registros, abrir_plantillas,
        licencias, version,
        cerrar_aviso, sin_carpetas, elegir_carpeta, no_es_carpeta, no_se_guardo,
    }
    inicio: Inicio {
        lema, nuevo, abrir, recientes, sin_recientes, cargando, no_encontrado, localizar, fijar,
        desfijar, quitar, abrir_proyecto, ahora, minutos, horas, ayer, dias, meses,
    }
    uv: Uv {
        buscando, disponible, ausente, ausente_detalle, no_funciona, no_funciona_detalle,
        ver_documentacion, volver_a_comprobar,
    }
    asistente: Asistente {
        titulo, volver, nombre, nombre_ejemplo, paquete, ubicacion, examinar, se_creara_en, python,
        consultando, sin_versiones, instalada, descargable, avanzadas, ocultar_avanzadas, tipo,
        plantillas_rechazadas, crear, abrir_existente,
        paquetes, de_desarrollo, otro_paquete, paquete_ejemplo, para_desarrollo, agregar,
        paquete_invalido, paquetes_nota,
    }
    nombre_invalido: NombreInvalido { caracter, reservado, punto, largo, no_importable, identificador }
    destino: Destino {
        ya_hay_proyecto, con_archivos, no_es_carpeta, ubicacion_invalida, sin_permiso, disco,
    }
    creacion: Creacion {
        titulo, descargar_python, crear_estructura, instalar_dependencias, preparar_entorno,
        crear_django, hecho,
        en_curso, pendiente, cancelar, cancelando,
    }
    fallo: Fallo {
        cancelado, sin_conexion, sin_permisos, sin_espacio, desconocido, durante, restos,
        reintentar, ver_salida, ocultar_salida, copiar,
    }
    proyecto: Proyecto {
        python, sin_archivo, sin_archivo_detalle, posicion, seleccion, mezclados, lf, crlf, cr,
        confiar_titulo, confiar_detalle, confiar, no_confiar, de_confianza, restringido, recuperado,
        sin_vigilancia, archivos, buscar, solo_lectura, dependencias,
    }
    menus: Menus { archivo, editar, ver, codigo, ejecutar, depurar, pruebas, git, django, claude }
    claude: ClaudeTextos {
        titulo, sin_archivo, espera, ya_abierto, falta_titulo, falta_detalle, orden_instalar,
        copiar_orden,
    }
    variables: Variables {
        sin_onepassword, no_existe, esta_en, esta_en_onepassword, sin_variables, muestra_al_dia,
        git_nuevo, ignorar, git_seguido, ver_git, consultando, falta_programa,
        fallo_secretos, elegir_boveda, elegir_elemento, elegir_campo, solo_nombres, volver_bovedas,
        volver_elementos, nada_aqui, desde_onepassword, nombre_variable, nombre_invalido,
        reemplazar_titulo, reemplazar_detalle, reemplazar, variable_lista, ordenes_detalle,
        ayuda_cuenta, orden_cuenta, ayuda_bovedas, orden_bovedas, ayuda_elementos, orden_elementos,
        ayuda_elemento, orden_elemento, ayuda_leer, orden_leer, ayuda_iniciar, orden_iniciar,
        orden_iniciar_django,
    }
    django: DjangoTextos {
        titulo, sin_manage, ordenes, servicios, aplicaciones, paquetes, servidor, worker, beat,
        iniciar_todo, detener_todo, sin_agregar, agregar_app, falta_configurar,
        ver_paquete, fallo, otra_detalle, argumentos, comillas, nombre_app, crear, agregar,
        agregar_titulo, configurar_titulo, cambio, sin_ajustes, sin_sitio, documentacion,
        faltan_rutas, copiar_rutas, sin_celery, celery_titulo, celery_detalle,
    }
    codigo: Codigo {
        funcion, metodo, clase, modulo, variable, constante, propiedad, palabra_clave, agregar,
        silenciar, sin_confianza, decidir, falta_analizador, falta_formateador, instalar,
        instalando, instalado, instalar_analizador, iniciando, reiniciando, detenido, resumen,
        problemas, referencias, sin_problemas, sin_referencias, cerrar_panel, sin_definicion,
        es_ajeno, desfasado, con_fallos, nada_que_renombrar, renombrar_titulo, renombrar_pregunta,
        renombrar_detalle, renombrar_nota, y_mas, renombrado, deshacer, deshecho,
        nada_que_deshacer, formato_lento, formato_sintaxis, formato_fallo,
    }
    acciones: Acciones {
        ver_django, nueva_app, runserver, makemigrations, migrate, createsuperuser, shell_django,
        check_django, otra_orden, iniciar_worker, iniciar_beat, iniciar_todo,
        variable_onepassword, ordenes_onepassword, crear_muestra,
        alternar_claude, referir_a_claude, continuar_claude, retomar_claude,
        nuevo_proyecto, abrir_carpeta, nuevo_archivo, nueva_carpeta, nuevo_paquete, guardar,
        guardar_todo, cerrar_archivo, cerrar_proyecto, ajustes, buscar, reemplazar,
        buscar_siguiente, buscar_anterior, buscar_en_proyecto, comentar, seleccionar_siguiente,
        cursor_arriba, cursor_abajo, renombrar, eliminar, ir_a_archivo, paleta, ir_a_linea,
        alternar_lateral, mostrar_arbol, dividir_panel, otro_panel, siguiente_archivo,
        anterior_archivo, plegar, desplegar, plegar_todo, desplegar_todo, ir_atras, ir_adelante,
        mostrar_problemas, completar, ver_documentacion, ver_firma, ir_a_definicion,
        ver_referencias, renombrar_simbolo, deshacer_renombrado, corregir, dar_formato,
        ordenar_importaciones, siguiente_problema, anterior_problema, reiniciar_analisis,
        ver_dependencias, ejecutar, ejecutar_archivo, detener, editar_configuraciones,
        cambiar_python, alternar_terminal, nueva_terminal, cerrar_terminal, copiar_terminal,
        pegar_terminal, limpiar_terminal, depurar, depurar_archivo, siguiente_linea, entrar, salir,
        pausar, alternar_punto, condicion_de_punto, ver_depuracion, probar_todo, probar_aqui,
        depurar_aqui, probar_fallidas, ver_pruebas,
        ver_git, ver_cambios_del_archivo, confirmar_cambios, cambiar_rama, crear_rama,
        consultar_servidor, recibir_cambios, enviar_cambios,
    }
    git: GitTextos {
        titulo, leyendo, sin_confianza, sin_git, descargar, sin_repositorio, iniciar,
        conflictos, preparados, pendientes, letra_modificado, letra_agregado,
        letra_eliminado, letra_renombrado, letra_copiado, letra_tipo, letra_nuevo,
        letra_conflicto, modificado, agregado, eliminado, renombrado, copiado, tipo, nuevo,
        en_conflicto, preparar, no_preparar, preparar_uno, no_preparar_uno, resolver_uno,
        abrir_uno, descartar_uno, preparar_todo, no_preparar_todo, descartar_todo,
        preparando, descartando, descartar_titulo, descartar_varios, descartar_detalle,
        descartar, marcas_titulo, marcas_detalle, dar_por_resuelto, mensaje,
        mensaje_ejemplo, enmendar, confirmar, confirmar_todo, confirmar_enmienda,
        confirmando, confirmado, falta_mensaje, nada_que_confirmar, antes_resuelve,
        compartida_titulo, compartida_detalle, cambiar_igual, identidad_nombre,
        identidad_correo, siguiente_paso, nombre_invalido, correo_invalido, limpio,
        consultar, consultando, recibir, recibiendo, recibido, enviar, publicar, enviando,
        enviado, detras, delante, suelta, sin_servidor, sin_remota, sin_rama,
        sin_confirmaciones, direccion_titulo, direccion_invalida, direccion_con_clave,
        unir_titulo, unir_detalle, unir_fusion, unir_base, rama_titulo, rama_detalle,
        rama_nueva, rama_actual, rama_del_servidor, crear_rama_titulo, crear_rama,
        nombre_de_rama_invalido, cambiando_rama, fusion, cambio_de_base, seleccion,
        reversion, a_medias, lista_para_seguir, continuar, continuando, abandonar,
        abandonando, abandonar_titulo, abandonar_detalle, antes, agregadas, quitadas,
        lado_a_lado, anterior, siguiente, abrir, cerrar, elige_versiones, resuelto,
        usar_resuelto, conflicto_borrado, sin_marcas, conflicto_ilegible, muy_grande, sin_vista,
        solo_formato, archivo_sin_cambios, sin_conexion, sin_acceso, rechazado, pisaria,
        con_conflictos, sin_identidad, ajeno, ocupado, desconocido,
    }
    pruebas: PruebasTextos {
        titulo, pytest, unittest, django, automatico, elegir_marco, buscar, buscando, ninguna,
        ninguna_aqui, sin_fallidas, agregar_pytest, sin_confianza, interrumpidas, sin_ejecutar,
        en_espera, en_marcha, bien, omitida, mal, error, segundos, probar_una, depurar_una,
        halladas, probando, resumen,
    }
    depuracion: DepuracionTextos {
        titulo, variables, inspecciones, pila, puntos, globales, sin_puntos, sin_inspecciones,
        expresion, falta_expresion, valor_nuevo, valor_y_tipo, condicion, quitar, quitar_puntos,
        activar, desactivar, imposible, continuar, opciones, no_controladas, todas_las_excepciones,
        nunca_en_excepciones, bibliotecas, preparando, sin_sesion, en_marcha, en_punto, en_paso,
        en_pausa, en_excepcion, sin_conexion, no_es_python, no_arranco, falta_titulo,
        falta_detalle, instalar, otra_titulo, otra_detalle, otra_detener,
    }
    terminal: TerminalTextos {
        titulo, nueva, nueva_ayuda, elegir_interprete, sin_interprete, no_se_abrio, en_marcha,
        deteniendo, termino_bien, termino_mal, cerrar, repetir, cerrar_titulo, cerrar_detalle,
        cerrar_programas,
    }
    ejecucion: EjecucionTextos {
        titulo, archivo_actual, que_ejecutar, sin_archivo, nombre, nombre_ejemplo, nombre_nueva,
        archivo, modulo, programa, objetivo, ayuda_archivo, ayuda_modulo, ayuda_programa,
        argumentos, argumentos_ejemplo, variables, variables_ejemplo, archivo_variables,
        archivo_variables_ejemplo, nueva, quitar, repetida, sin_nombre, sin_objetivo,
        modulo_invalido, comillas_abiertas, variable_invalida,
    }
    dependencias: DependenciasTextos {
        titulo, ejemplo, agregar_campo, agregar, agregando, grupo, principales, de_desarrollo,
        de_grupo, de_extra, sin_instalar, ninguna, quitar, quitar_paquete, quitar_titulo,
        quitar_detalle, quitando, actualizar_a, actualizando, actualizar_todo, actualizando_todo,
        sin_subir, buscar_nuevas, buscando, al_dia, preparar, preparando, ilegible, sin_uv,
        sin_uv_con_entorno, de_otra_herramienta, instalar_requisitos, instalar_titulo,
        instalar_crea, instalar_usa, instalar, instalando, pasar_a_uv, adoptar_titulo,
        adoptar_detalle, adoptar_nada, adoptar, adoptando, python_sin_uv, python_titulo,
        python_rango, python_actual, python_confirmar, python_detalle, python_cambiar,
        python_cambiando, python_listo, en_uso, sin_restaurar,
    }
    arbol: ArbolTextos {
        nombre_archivo, nombre_carpeta, nombre_paquete, vacio, abrir_fuera, mostrar_en_explorador,
        copiar_ruta, eliminar_titulo, eliminar_detalle, eliminar_abiertos, dentro_de_si, ya_existe,
        no_existe,
    }
    archivo: ArchivoTextos {
        no_es_texto, muy_grande, abrir_con_windows, codificacion, guardar_titulo, guardar_detalle,
        guardar_varios, guardar, no_guardar, cancelar, conflicto, usar_disco, conservar, borrado,
        cerrar, sin_guardar,
    }
    busqueda: Busqueda {
        buscar, reemplazar, mayusculas, palabra, regex, regex_no_valida, cuenta, nada, uno, todos,
        siguiente,
        anterior, cerrar, buscando, resumen, limitado, reemplazar_titulo, reemplazar_detalle,
        reemplazados, con_fallos, mostrar_reemplazo,
    }
    paleta: PaletaTextos { ejemplo, sin_resultados, linea }
    ajustes: AjustesTextos {
        titulo, fuente, tamano, menor, mayor, transparencia, transparencia_detalle,
        transparencia_windows, atajos, atajos_detalle, pulsa, ocupado, restablecer, sin_modificador,
        buscar_fuente, tarjeta, tarjeta_detalle, tarjeta_fallo, listo, formato, formato_detalle,
    }
}

/// Los textos se cargan una sola vez y viven tanto como el programa.
fn permanente<'de, D: Deserializer<'de>>(origen: D) -> Result<&'static str, D::Error> {
    String::deserialize(origen).map(|texto| &*texto.leak())
}

pub fn t() -> &'static Textos {
    static TEXTOS: LazyLock<Textos> = LazyLock::new(|| {
        toml::from_str(ESPAÑOL).expect("una prueba comprueba que es.toml está completo")
    });
    &TEXTOS
}

/// Sustituye `{clave}` por su valor.
pub fn rellenar(texto: &str, valores: &[(&str, &str)]) -> String {
    valores
        .iter()
        .fold(texto.to_owned(), |t, (clave, valor)| t.replace(&format!("{{{clave}}}"), valor))
}

#[cfg(test)]
mod pruebas {
    use std::{fs, path::Path};

    use super::*;

    #[test]
    fn no_falta_ni_sobra_ningun_texto() {
        toml::from_str::<Textos>(ESPAÑOL).unwrap();
        let secciones: toml::Table = toml::from_str(ESPAÑOL).unwrap();
        for (seccion, textos) in &secciones {
            for (clave, texto) in textos.as_table().unwrap() {
                assert!(!texto.as_str().unwrap().trim().is_empty(), "{seccion}.{clave} vacío");
            }
        }
    }

    #[test]
    fn rellena_los_valores() {
        assert_eq!(rellenar("Hace {n} min en {x}", &[("n", "5"), ("x", "a")]), "Hace 5 min en a");
    }

    /// Una cadena con una palabra que empieza por mayúscula o con espacios es casi siempre un
    /// texto para el usuario, y debe estar en `es.toml`.
    #[test]
    fn no_hay_textos_escritos_en_el_codigo() {
        fn revisar(carpeta: &Path, hallazgos: &mut Vec<String>) {
            for entrada in fs::read_dir(carpeta).unwrap() {
                let ruta = entrada.unwrap().path();
                if ruta.is_dir() {
                    revisar(&ruta, hallazgos);
                    continue;
                }
                if ruta.file_name().is_some_and(|n| n == "pruebas.rs") {
                    continue;
                }
                let codigo = fs::read_to_string(&ruta).unwrap();
                let codigo = codigo.split("#[cfg(test)]").next().unwrap();
                for (n, linea) in codigo.lines().enumerate() {
                    let ignorar = ["//", "log::", "expect(", "#["];
                    if ignorar.iter().any(|marca| linea.contains(marca)) {
                        continue;
                    }
                    for literal in linea.split('"').skip(1).step_by(2) {
                        // Lo que va entre llaves es un valor, no un texto.
                        let fijo: String = literal
                            .split('{')
                            .map(|parte| parte.rsplit('}').next().unwrap_or_default())
                            .collect();
                        let tiene_letras = fijo.contains(char::is_alphabetic);
                        let parece_texto =
                            fijo.contains(' ') || fijo.starts_with(char::is_uppercase);
                        if tiene_letras && parece_texto {
                            hallazgos.push(format!("{}:{}: {literal:?}", ruta.display(), n + 1));
                        }
                    }
                }
            }
        }
        let mut hallazgos = vec![];
        revisar(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut hallazgos);
        // Identificadores técnicos que no se muestran.
        let tecnicos = [
            "USERPROFILE",
            "Proyectos",
            "Consolas",
            "CARGO_PKG_VERSION",
            // Contextos de teclado.
            "Ventana",
            "Proyecto",
            "Arbol",
            "Codigo",
            "Terminal terminada",
            "Terminal && !terminada",
            "Codigo > Input",
            "Consulta",
            "Consulta > Input",
            "Lista",
            "Pruebas",
            "Depuracion",
            "Diferencias",
            "Git",
            "Django",
            "CommandError:",
            "Terminal",
            "VIRTUAL_ENV",
            "Scripts",
            "from ",
            "import ",
        ];
        hallazgos.retain(|h| !tecnicos.iter().any(|t| h.ends_with(&format!("\"{t}\""))));
        assert!(hallazgos.is_empty(), "textos fuera de es.toml:\n{}", hallazgos.join("\n"));
    }
}
