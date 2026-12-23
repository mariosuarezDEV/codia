//! Lo que Codia necesita de una terminal.

use std::{ffi::OsString, io, ops::Range, path::PathBuf, sync::Arc};

use codia_dominio::{ModosTerminal, PaletaTerminal, Rgb};

/// Un programa que se abre dentro de una terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lanzamiento {
    pub programa: PathBuf,
    /// Por separado: nunca se construye una orden con texto.
    pub argumentos: Vec<OsString>,
    pub carpeta: PathBuf,
    pub variables: Vec<(String, String)>,
    /// Carpetas que se miran antes que las del `PATH`.
    pub rutas: Vec<PathBuf>,
    /// Al detenerlo se cierran también los procesos que haya iniciado. En un intérprete de
    /// órdenes no conviene: cerraría los programas que el usuario abrió desde él.
    pub con_descendientes: bool,
}

/// Intérprete de órdenes instalado en el equipo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interprete {
    pub nombre: &'static str,
    pub ruta: PathBuf,
    pub argumentos: Vec<OsString>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TamañoTerminal {
    pub columnas: u16,
    pub filas: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvisoTerminal {
    /// Hay algo nuevo que dibujar. No se repite hasta que se pide el contenido.
    Cambio,
    /// Ya no habrá más salida. Lleva el código con el que terminó el programa.
    Terminado(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormaCursor {
    Bloque,
    Barra,
    Subrayado,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContenidoTerminal {
    pub filas: Vec<Vec<Trozo>>,
    /// Fila, columna y forma. `None` si el programa lo oculta o no está a la vista.
    pub cursor: Option<(usize, usize, FormaCursor)>,
    /// Filas ocultas por arriba.
    pub historial: usize,
    /// Cuántas filas se subió desde el final.
    pub subido: usize,
    pub modos: ModosTerminal,
}

/// Texto seguido con el mismo aspecto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trozo {
    pub columna: usize,
    pub columnas: usize,
    pub texto: String,
    pub estilo: EstiloTrozo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EstiloTrozo {
    pub color: Rgb,
    /// `None` si es el fondo normal de la terminal.
    pub fondo: Option<Rgb>,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub elegido: bool,
}

/// Lugar de la parte visible. `derecha` dice en qué mitad de la celda está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Celda {
    pub fila: usize,
    pub columna: usize,
    pub derecha: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaseSeleccion {
    Libre,
    Palabra,
    Linea,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desplazamiento {
    /// Hacia arriba si es positivo.
    Filas(i32),
    PaginaArriba,
    PaginaAbajo,
    Final,
}

/// Línea completa aunque ocupe varias filas, con el byte que corresponde a una celda.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineaLogica {
    pub texto: String,
    pub byte: usize,
    /// Byte, fila visible y columna de cada carácter. La fila es negativa si no se ve.
    pub celdas: Vec<(usize, i32, usize)>,
}

impl LineaLogica {
    /// Partes visibles que ocupan unos bytes: fila y columnas.
    pub fn tramos(&self, bytes: Range<usize>) -> Vec<(usize, Range<usize>)> {
        let mut tramos: Vec<(usize, Range<usize>)> = vec![];
        for (byte, fila, columna) in &self.celdas {
            let Ok(fila) = usize::try_from(*fila) else { continue };
            if !bytes.contains(byte) {
                continue;
            }
            match tramos.last_mut() {
                Some((ultima, columnas)) if *ultima == fila => columnas.end = columna + 1,
                _ => tramos.push((fila, *columna..columna + 1)),
            }
        }
        tramos
    }
}

/// Un programa en marcha con su pantalla. Al soltarlo se cierra.
pub trait Terminal: Send + Sync {
    fn escribir(&self, bytes: Vec<u8>);

    fn cambiar_tamaño(&self, tamaño: TamañoTerminal);

    fn contenido(&self) -> ContenidoTerminal;

    fn desplazar(&self, cuanto: Desplazamiento);

    /// Empieza una selección nueva.
    fn seleccionar(&self, celda: Celda, clase: ClaseSeleccion);

    fn extender_seleccion(&self, celda: Celda);

    fn quitar_seleccion(&self);

    fn texto_elegido(&self) -> Option<String>;

    fn linea_en(&self, celda: Celda) -> LineaLogica;

    /// Borra la pantalla y el historial.
    fn limpiar(&self);

    /// Cierra el programa sin esperar a que termine por su cuenta.
    fn cerrar(&self);
}

pub type AvisarTerminal = Arc<dyn Fn(AvisoTerminal) + Send + Sync>;

pub trait Terminales: Send + Sync {
    /// Intérpretes disponibles; primero el recomendado.
    fn interpretes(&self) -> Vec<Interprete>;

    /// Dónde está Claude Code, si está instalado.
    fn claude(&self) -> Option<PathBuf>;

    fn abrir(
        &self,
        lanzamiento: &Lanzamiento,
        tamaño: TamañoTerminal,
        paleta: PaletaTerminal,
        avisar: AvisarTerminal,
    ) -> io::Result<Arc<dyn Terminal>>;
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_enlace_partido_ocupa_varias_filas() {
        // «abcdef» en una terminal de tres columnas, con la primera fila fuera de la vista.
        let celdas = (0..9).map(|i| (i, i as i32 / 3 - 1, i % 3)).collect();
        let linea = LineaLogica { texto: "abcdefghi".into(), byte: 4, celdas };
        assert_eq!(linea.tramos(1..5), [(0, 0..2)]);
        assert_eq!(linea.tramos(4..8), [(0, 1..3), (1, 0..2)]);
        assert_eq!(linea.tramos(0..2), []);
    }
}
