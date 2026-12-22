//! Pruebas de un proyecto y lo que pasó la última vez que se ejecutaron.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Herramienta que ejecuta las pruebas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarcoPruebas {
    Pytest,
    Unittest,
    Django,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prueba {
    /// Como la conoce la herramienta que la ejecuta.
    pub id: String,
    pub nombre: String,
    /// Clases que la contienen, de fuera adentro.
    pub clases: Vec<String>,
    pub archivo: PathBuf,
    /// Empieza en 1.
    pub linea: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    Bien,
    Omitida,
    Mal,
    /// Falló algo que no es lo que se prueba, como su preparación.
    Error,
}

impl Resultado {
    pub fn es_fallo(self) -> bool {
        matches!(self, Self::Mal | Self::Error)
    }
}

/// Qué falló y en qué línea del proyecto hay que mirar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fallo {
    pub mensaje: String,
    pub lugar: Option<(PathBuf, u32)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum EstadoPrueba {
    #[default]
    SinEjecutar,
    EnEspera,
    EnMarcha,
    Terminada {
        resultado: Resultado,
        segundos: f64,
        /// También lleva el motivo de una prueba omitida.
        fallo: Option<Fallo>,
    },
}

impl EstadoPrueba {
    pub fn resultado(&self) -> Option<Resultado> {
        match self {
            Self::Terminada { resultado, .. } => Some(*resultado),
            _ => None,
        }
    }
}

/// Lo que se va sabiendo mientras se descubren o se ejecutan las pruebas.
#[derive(Debug, Clone, PartialEq)]
pub enum SucesoPruebas {
    Marco {
        elegido: MarcoPruebas,
        disponibles: Vec<MarcoPruebas>,
    },
    Descubierta(Prueba),
    /// Un archivo que no se pudo importar: no se sabe qué pruebas tiene.
    Ilegible(Fallo),
    Empieza(String),
    Acaba {
        id: String,
        resultado: Resultado,
        segundos: f64,
        fallo: Option<Fallo>,
    },
    Fin,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resumen {
    pub total: usize,
    pub bien: usize,
    pub mal: usize,
    pub omitidas: usize,
    pub en_curso: usize,
}

impl Resumen {
    /// Lo que se muestra de un grupo: primero lo que pide atención.
    pub fn estado(&self) -> EstadoPrueba {
        let terminada =
            |resultado| EstadoPrueba::Terminada { resultado, segundos: 0., fallo: None };
        if self.en_curso > 0 {
            EstadoPrueba::EnMarcha
        } else if self.mal > 0 {
            terminada(Resultado::Mal)
        } else if self.bien > 0 {
            terminada(Resultado::Bien)
        } else if self.omitidas > 0 {
            terminada(Resultado::Omitida)
        } else {
            EstadoPrueba::SinEjecutar
        }
    }
}

#[derive(Debug, Default)]
pub struct Pruebas {
    lista: Vec<(Prueba, EstadoPrueba)>,
    /// Posición de cada una por su identificador.
    indice: HashMap<String, usize>,
    pub ilegibles: Vec<Fallo>,
}

impl Pruebas {
    pub fn lista(&self) -> &[(Prueba, EstadoPrueba)] {
        &self.lista
    }

    pub fn esta_vacio(&self) -> bool {
        self.lista.is_empty()
    }

    pub fn una(&self, id: &str) -> Option<&(Prueba, EstadoPrueba)> {
        self.lista.get(*self.indice.get(id)?)
    }

    /// Cambia la lista por otra recién descubierta. Conserva los resultados de las que siguen.
    pub fn descubrir(&mut self, nuevas: Vec<Prueba>, ilegibles: Vec<Fallo>) {
        let mut anteriores: HashMap<_, _> =
            std::mem::take(&mut self.lista).into_iter().map(|(p, e)| (p.id, e)).collect();
        // Una biblioteca de pruebas mal hecha podría dar dos con el mismo identificador.
        let mut vistas = HashSet::new();
        self.lista = nuevas
            .into_iter()
            .filter(|p| vistas.insert(p.id.clone()))
            .map(|p| {
                let estado = anteriores.remove(&p.id).unwrap_or_default();
                (p, estado)
            })
            .collect();
        // Juntas las de cada archivo, en el orden en que están escritas.
        self.lista.sort_by(|(a, _), (b, _)| {
            (&a.archivo, a.linea.unwrap_or(u32::MAX))
                .cmp(&(&b.archivo, b.linea.unwrap_or(u32::MAX)))
        });
        self.indice = self.lista.iter().enumerate().map(|(i, (p, _))| (p.id.clone(), i)).collect();
        self.ilegibles = ilegibles;
    }

    fn cambiar(&mut self, id: &str, estado: EstadoPrueba) {
        if let Some((_, actual)) = self.indice.get(id).and_then(|i| self.lista.get_mut(*i)) {
            *actual = estado;
        }
    }

    /// Prepara una ejecución. Sin elegir ninguna, son todas.
    pub fn preparar(&mut self, elegidas: &[String]) {
        if elegidas.is_empty() {
            for (_, estado) in &mut self.lista {
                *estado = EstadoPrueba::EnEspera;
            }
        }
        for id in elegidas {
            self.cambiar(id, EstadoPrueba::EnEspera);
        }
    }

    pub fn aplicar(&mut self, suceso: SucesoPruebas) {
        match suceso {
            SucesoPruebas::Empieza(id) => self.cambiar(&id, EstadoPrueba::EnMarcha),
            SucesoPruebas::Acaba { id, resultado, segundos, fallo } => {
                self.cambiar(&id, EstadoPrueba::Terminada { resultado, segundos, fallo });
            }
            SucesoPruebas::Ilegible(fallo) if !self.ilegibles.contains(&fallo) => {
                self.ilegibles.push(fallo);
            }
            _ => {}
        }
    }

    /// La ejecución se acabó: lo que no llegó a terminar queda sin resultado.
    pub fn terminar(&mut self) {
        for (_, estado) in &mut self.lista {
            if matches!(estado, EstadoPrueba::EnEspera | EstadoPrueba::EnMarcha) {
                *estado = EstadoPrueba::SinEjecutar;
            }
        }
    }

    pub fn resumir<'a>(estados: impl IntoIterator<Item = &'a EstadoPrueba>) -> Resumen {
        let mut resumen = Resumen::default();
        for estado in estados {
            resumen.total += 1;
            match estado {
                EstadoPrueba::SinEjecutar => {}
                EstadoPrueba::EnEspera | EstadoPrueba::EnMarcha => resumen.en_curso += 1,
                EstadoPrueba::Terminada { resultado, .. } => match resultado {
                    Resultado::Bien => resumen.bien += 1,
                    Resultado::Omitida => resumen.omitidas += 1,
                    Resultado::Mal | Resultado::Error => resumen.mal += 1,
                },
            }
        }
        resumen
    }

    pub fn resumen(&self) -> Resumen {
        Self::resumir(self.lista.iter().map(|(_, e)| e))
    }

    pub fn fallidas(&self) -> Vec<String> {
        let fallo = |e: &EstadoPrueba| e.resultado().is_some_and(Resultado::es_fallo);
        self.lista.iter().filter(|(_, e)| fallo(e)).map(|(p, _)| p.id.clone()).collect()
    }

    /// Pruebas de la función donde está el cursor o, por encima de la primera, todas las del
    /// archivo. Una con parámetros da varias.
    pub fn en_linea(&self, archivo: &Path, linea: u32) -> Vec<String> {
        let suyas = || self.lista.iter().map(|(p, _)| p).filter(|p| p.archivo == archivo);
        let cerca = suyas().filter_map(|p| p.linea).filter(|l| *l <= linea).max();
        suyas().filter(|p| cerca.is_none() || p.linea == cerca).map(|p| p.id.clone()).collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn prueba(id: &str, archivo: &str, linea: u32) -> Prueba {
        Prueba {
            id: id.into(),
            nombre: id.into(),
            clases: vec![],
            archivo: archivo.into(),
            linea: Some(linea),
        }
    }

    fn acaba(id: &str, resultado: Resultado) -> SucesoPruebas {
        SucesoPruebas::Acaba { id: id.into(), resultado, segundos: 0.1, fallo: None }
    }

    fn ejemplo() -> Pruebas {
        let mut pruebas = Pruebas::default();
        let lista = [("c", "b.py", 3), ("b1", "a.py", 9), ("b2", "a.py", 9), ("a", "a.py", 2)];
        pruebas.descubrir(lista.map(|(id, a, l)| prueba(id, a, l)).to_vec(), vec![]);
        pruebas
    }

    #[test]
    fn van_en_el_orden_del_codigo() {
        let pruebas = ejemplo();
        let ids: Vec<_> = pruebas.lista().iter().map(|(p, _)| p.id.as_str()).collect();
        assert_eq!(ids, ["a", "b1", "b2", "c"]);
        assert_eq!(pruebas.una("c").unwrap().0.archivo, Path::new("b.py"));
    }

    #[test]
    fn cuenta_lo_que_pasa_con_cada_una() {
        let mut pruebas = ejemplo();
        pruebas.preparar(&[]);
        assert_eq!(pruebas.resumen().en_curso, 4);
        pruebas.aplicar(SucesoPruebas::Empieza("a".into()));
        assert_eq!(pruebas.una("a").unwrap().1, EstadoPrueba::EnMarcha);
        pruebas.aplicar(acaba("a", Resultado::Bien));
        pruebas.aplicar(acaba("b1", Resultado::Error));
        pruebas.aplicar(acaba("c", Resultado::Omitida));
        pruebas.aplicar(acaba("desconocida", Resultado::Mal));
        // Se detuvo antes de llegar a la última.
        pruebas.terminar();
        let esperado = Resumen { total: 4, bien: 1, mal: 1, omitidas: 1, en_curso: 0 };
        assert_eq!(pruebas.resumen(), esperado);
        assert_eq!(pruebas.fallidas(), ["b1"]);
        assert_eq!(pruebas.resumen().estado().resultado(), Some(Resultado::Mal));
        assert_eq!(pruebas.una("b2").unwrap().1, EstadoPrueba::SinEjecutar);
    }

    #[test]
    fn volver_a_descubrir_conserva_los_resultados() {
        let mut pruebas = ejemplo();
        pruebas.aplicar(acaba("a", Resultado::Bien));
        pruebas.aplicar(acaba("c", Resultado::Mal));
        let roto = Fallo { mensaje: "x".into(), lugar: None };
        // La segunda «a» repetida no cuenta.
        let nuevas = vec![prueba("a", "a.py", 5), prueba("a", "a.py", 6), prueba("n", "a.py", 1)];
        pruebas.descubrir(nuevas, vec![roto.clone()]);
        assert_eq!(pruebas.una("a").unwrap().1.resultado(), Some(Resultado::Bien));
        assert_eq!(pruebas.resumen(), Resumen { total: 2, bien: 1, ..Default::default() });
        pruebas.aplicar(SucesoPruebas::Ilegible(roto.clone()));
        assert_eq!(pruebas.ilegibles, [roto]);
    }

    #[test]
    fn solo_se_preparan_las_elegidas() {
        let mut pruebas = ejemplo();
        pruebas.preparar(&["b1".into()]);
        assert_eq!(pruebas.resumen().en_curso, 1);
    }

    #[test]
    fn encuentra_la_prueba_del_cursor() {
        let pruebas = ejemplo();
        let en = |archivo: &str, linea| pruebas.en_linea(Path::new(archivo), linea);
        assert_eq!(en("a.py", 8), ["a"]);
        assert_eq!(en("a.py", 20), ["b1", "b2"], "todos los casos de una prueba con parámetros");
        assert_eq!(en("a.py", 1), ["a", "b1", "b2"]);
        assert!(en("otro.py", 1).is_empty());
    }

    #[test]
    fn un_grupo_muestra_lo_mas_importante() {
        let estado = |r: Resumen| r.estado();
        let con =
            |bien, mal, omitidas, en_curso| Resumen { total: 9, bien, mal, omitidas, en_curso };
        assert_eq!(estado(con(1, 1, 1, 1)), EstadoPrueba::EnMarcha);
        assert_eq!(estado(con(1, 0, 1, 0)).resultado(), Some(Resultado::Bien));
        assert_eq!(estado(con(0, 0, 1, 0)).resultado(), Some(Resultado::Omitida));
        assert_eq!(estado(con(0, 0, 0, 0)), EstadoPrueba::SinEjecutar);
    }
}
