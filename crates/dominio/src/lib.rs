//! Reglas de Codia. Este crate no conoce archivos, procesos ni ventanas.

mod busqueda;
mod cambios;
mod claude;
mod comentario;
mod dependencias;
mod depuracion;
mod django;
mod ejecucion;
mod git;
mod historial;
mod lenguaje;
mod nombre;
mod plantilla;
mod prueba;
mod python;
mod python_sencillo;
mod recientes;
mod similitud;
mod terminal;
mod texto;
mod variables_entorno;

pub use busqueda::{Consulta, Patron, PatronInvalido};
pub use cambios::{
    CambioTexto, Posicion, Tramo, aplicar_cambios, byte_de, bytes_de, desplazar, tras_formatear,
};
pub use claude::{lineas_de, referencia_para_claude};
pub use comentario::alternar_comentario;
pub use dependencias::{
    Dependencia, GrupoDependencias, es_requisito, normalizar_paquete, paquete_de, requisitos_de,
};
pub use depuracion::{NoEsPython, ParadaEnExcepciones, Punto, Puntos, argumentos_de_python};
pub use django::{
    CELERY_AL_INICIAR, INTEGRACIONES, Insercion, Integracion, agregar_a, aplicacion_de_celery,
    lineas_nuevas, modulo_de_ajustes, nombre_de_app, ordenes_de, textos_de,
};
pub use ejecucion::{
    Configuracion, ConfiguracionInvalida, Ejecucion, Objetivo, leer_variables, separar_argumentos,
};
pub use git::{
    CambioGit, ClaseCambio, EstadoGit, OperacionGit, RamaGit, es_nombre_de_rama, lleva_contraseña,
    quedan_marcas,
};
pub use historial::Historial;
pub use lenguaje::Lenguaje;
pub use nombre::{
    NombreInvalido, NombreProyecto, es_identificador, validar_nombre, validar_paquete,
};
pub use plantilla::{ArchivoInicial, DependenciaInicial, Plantilla, PlantillaInvalida};
pub use prueba::{
    EstadoPrueba, Fallo, MarcoPruebas, Prueba, Pruebas, Resultado, Resumen, SucesoPruebas,
};
pub use python::{RangoPython, VersionPython, version_recomendada, versiones_habituales};
pub use recientes::{Reciente, Recientes};
pub use similitud::similitud;
pub use terminal::{
    AccionRaton, BotonRaton, Enlace, Modificadores, ModosTerminal, PaletaTerminal, Rgb, enlace_en,
    secuencia_de_raton, secuencia_de_tecla, texto_pegado,
};
pub use texto::{Codificacion, FinDeLinea, Formato, NoEsTexto, NoSePuedeCodificar};
pub use variables_entorno::{
    ContenidoVariable, UsoVariable, VariableEntorno, completar_muestra, con_referencia,
    es_archivo_de_variables, es_muestra_de_variables, es_nombre_de_variable, es_referencia,
    ignorar_en_git, nombre_sugerido, pide_variable, usos_de_variables, variable_en, variables_de,
};
