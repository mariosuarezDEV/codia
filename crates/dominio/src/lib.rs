//! Reglas de Codia. Este crate no conoce archivos, procesos ni ventanas.

mod busqueda;
mod cambios;
mod comentario;
mod dependencias;
mod depuracion;
mod ejecucion;
mod git;
mod historial;
mod lenguaje;
mod nombre;
mod plantilla;
mod prueba;
mod python;
mod recientes;
mod similitud;
mod terminal;
mod texto;

pub use busqueda::{Consulta, Patron, PatronInvalido};
pub use cambios::{
    CambioTexto, Posicion, Tramo, aplicar_cambios, byte_de, bytes_de, desplazar, tras_formatear,
};
pub use comentario::alternar_comentario;
pub use dependencias::{
    Dependencia, GrupoDependencias, es_requisito, normalizar_paquete, paquete_de, requisitos_de,
};
pub use depuracion::{NoEsPython, ParadaEnExcepciones, Punto, Puntos, argumentos_de_python};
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
pub use plantilla::{ArchivoInicial, Plantilla, PlantillaInvalida};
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
