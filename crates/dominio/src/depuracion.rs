//! Puntos de interrupción y qué hace falta para depurar una ejecución.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use crate::{CambioTexto, Ejecucion, Objetivo};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Punto {
    /// Empieza en 1.
    pub linea: u32,
    pub activo: bool,
    /// Expresión de Python: solo se para si se cumple.
    pub condicion: Option<String>,
}

/// Cuándo se detiene un programa por una excepción.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ParadaEnExcepciones {
    Nunca,
    /// Las que nadie captura.
    #[default]
    NoControladas,
    /// También las que el programa captura.
    Todas,
}

/// Puntos de interrupción de un proyecto. En cada archivo van ordenados y no se repiten.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Puntos(BTreeMap<PathBuf, Vec<Punto>>);

impl Puntos {
    pub fn iter(&self) -> impl Iterator<Item = (&Path, &Punto)> {
        self.0.iter().flat_map(|(ruta, puntos)| puntos.iter().map(move |p| (ruta.as_path(), p)))
    }

    pub fn archivos(&self) -> impl Iterator<Item = (&PathBuf, &Vec<Punto>)> {
        self.0.iter()
    }

    pub fn de(&self, ruta: &Path) -> &[Punto] {
        self.0.get(ruta).map_or(&[], Vec::as_slice)
    }

    pub fn en(&self, ruta: &Path, linea: u32) -> Option<&Punto> {
        self.de(ruta).iter().find(|p| p.linea == linea)
    }

    pub fn poner(&mut self, ruta: &Path, punto: Punto) {
        let puntos = self.0.entry(ruta.to_owned()).or_default();
        match puntos.binary_search_by_key(&punto.linea, |p| p.linea) {
            Ok(i) => puntos[i] = punto,
            Err(i) => puntos.insert(i, punto),
        }
    }

    pub fn quitar(&mut self, ruta: &Path, linea: u32) -> Option<Punto> {
        let puntos = self.0.get_mut(ruta)?;
        let i = puntos.iter().position(|p| p.linea == linea)?;
        let quitado = puntos.remove(i);
        if puntos.is_empty() {
            self.0.remove(ruta);
        }
        Some(quitado)
    }

    /// Pone un punto o quita el que haya.
    pub fn alternar(&mut self, ruta: &Path, linea: u32) {
        if self.quitar(ruta, linea).is_none() {
            self.poner(ruta, Punto { linea, activo: true, condicion: None });
        }
    }

    pub fn vaciar(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.0).into_keys().collect()
    }

    /// El archivo cambió de sitio.
    pub fn mover(&mut self, de: &Path, a: &Path) {
        if let Some(puntos) = self.0.remove(de) {
            self.0.insert(a.to_owned(), puntos);
        }
    }

    /// Mueve los puntos con su línea cuando cambia el texto. Devuelve si alguno se movió.
    pub fn editar(&mut self, ruta: &Path, cambio: &CambioTexto) -> bool {
        let Some(puntos) = self.0.get_mut(ruta) else { return false };
        let antes = puntos.clone();
        puntos.retain_mut(|punto| match tras_editar(punto.linea - 1, cambio) {
            Some(linea) => {
                punto.linea = linea + 1;
                true
            }
            None => false,
        });
        puntos.dedup_by_key(|p| p.linea);
        let cambiado = *puntos != antes;
        if puntos.is_empty() {
            self.0.remove(ruta);
        }
        cambiado
    }
}

/// Dónde queda una línea, contada desde 0. `None` si se borró.
fn tras_editar(linea: u32, cambio: &CambioTexto) -> Option<u32> {
    let (inicio, fin) = (cambio.tramo.inicio, cambio.tramo.fin);
    let nuevas = cambio.nuevo.matches('\n').count() as u32;
    if linea < inicio.linea {
        return Some(linea);
    }
    if linea > fin.linea {
        return Some(linea - fin.linea + inicio.linea + nuevas);
    }
    let desde_el_principio = inicio.columna == 0;
    if linea == fin.linea && fin.columna == 0 && (linea > inicio.linea || desde_el_principio) {
        // Su texto quedó entero detrás de lo escrito.
        return Some(inicio.linea + nuevas);
    }
    if linea == inicio.linea && !(desde_el_principio && fin.linea > linea) {
        return Some(linea);
    }
    // Sus letras se sustituyeron: al dar formato, la línea sigue más o menos en su sitio.
    (!cambio.nuevo.is_empty()).then(|| linea.min(inicio.linea + nuevas))
}

/// No es algo que ejecute Python.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoEsPython;

/// Argumentos de `python` para una ejecución: primero sus opciones y después el programa.
///
/// `ayudante` es el guion que abre programas instalados dentro del mismo Python.
pub fn argumentos_de_python(
    ejecucion: &Ejecucion,
    ayudante: &str,
) -> Result<(Vec<String>, Vec<String>), NoEsPython> {
    let argumentos = ejecucion.argumentos.iter().cloned();
    let con = |delante: &[&str]| {
        let delante = delante.iter().map(|a| (*a).to_owned());
        Ok((vec![], delante.chain(argumentos.clone()).collect()))
    };
    let es_guion = |nombre: &str| {
        let nombre = nombre.to_lowercase();
        nombre.ends_with(".py") || nombre.ends_with(".pyw")
    };
    match &ejecucion.objetivo {
        Objetivo::Archivo(ruta) if es_guion(ruta) => con(&[ruta]),
        Objetivo::Archivo(_) => Err(NoEsPython),
        Objetivo::Modulo(modulo) => con(&["-m", modulo]),
        Objetivo::Programa(programa) if es_guion(programa) => con(&[programa]),
        Objetivo::Programa(programa) if es_interprete(programa) => {
            separar_opciones(&ejecucion.argumentos)
        }
        Objetivo::Programa(programa) => con(&[ayudante, programa]),
    }
}

fn es_interprete(programa: &str) -> bool {
    let nombre = programa.rsplit(['/', '\\']).next().unwrap_or(programa).to_lowercase();
    let nombre = nombre.strip_suffix(".exe").unwrap_or(&nombre);
    let version = nombre.strip_prefix("python").or_else(|| nombre.strip_prefix("py"));
    version.is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.' || c == 'w'))
}

/// Separa las opciones de Python de lo que tiene que ejecutar.
fn separar_opciones(argumentos: &[String]) -> Result<(Vec<String>, Vec<String>), NoEsPython> {
    let mut i = 0;
    while let Some(argumento) = argumentos.get(i) {
        match argumento.as_str() {
            "-m" | "-c" => break,
            // Su valor va aparte.
            "-X" | "-W" => i += 2,
            // Lo lee de la entrada: no hay ningún archivo que depurar.
            "-" | "-i" => return Err(NoEsPython),
            opcion if opcion.starts_with('-') => i += 1,
            _ => break,
        }
    }
    let (opciones, programa) = argumentos.split_at(i.min(argumentos.len()));
    if programa.is_empty() {
        return Err(NoEsPython);
    }
    Ok((opciones.to_vec(), programa.to_vec()))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{Posicion, Tramo};

    fn puntos(lineas: &[u32]) -> Puntos {
        let mut puntos = Puntos::default();
        for linea in lineas {
            puntos.alternar(Path::new("a.py"), *linea);
        }
        puntos
    }

    fn lineas(puntos: &Puntos) -> Vec<u32> {
        puntos.de(Path::new("a.py")).iter().map(|p| p.linea).collect()
    }

    fn tras(antes: &[u32], inicio: (u32, u32), fin: (u32, u32), nuevo: &str) -> Vec<u32> {
        let mut puntos = puntos(antes);
        let posicion = |(linea, columna)| Posicion { linea, columna };
        let tramo = Tramo { inicio: posicion(inicio), fin: posicion(fin) };
        puntos.editar(Path::new("a.py"), &CambioTexto { tramo, nuevo: nuevo.into() });
        lineas(&puntos)
    }

    #[test]
    fn se_ponen_se_quitan_y_no_se_repiten() {
        let mut p = puntos(&[5, 2, 9]);
        assert_eq!(lineas(&p), [2, 5, 9]);
        let ruta = Path::new("a.py");
        p.alternar(ruta, 5);
        p.poner(ruta, Punto { linea: 2, activo: false, condicion: Some("n > 1".into()) });
        assert_eq!(lineas(&p), [2, 9]);
        assert!(!p.en(ruta, 2).unwrap().activo);
        p.mover(ruta, Path::new("b.py"));
        assert_eq!(p.iter().map(|(r, p)| (r, p.linea)).collect::<Vec<_>>().len(), 2);
        assert_eq!(p.vaciar(), [PathBuf::from("b.py")]);
        assert_eq!(p, Puntos::default());
        assert!(p.quitar(ruta, 1).is_none());
    }

    #[test]
    fn siguen_a_su_linea_al_escribir() {
        // Los puntos cuentan desde 1 y los cambios desde 0.
        assert_eq!(tras(&[2, 5], (3, 0), (3, 0), "x\ny\n"), [2, 7], "líneas nuevas encima");
        assert_eq!(tras(&[5], (4, 0), (4, 0), "\n"), [6], "Intro al principio de su línea");
        assert_eq!(tras(&[5], (4, 3), (4, 3), "\n    "), [5], "Intro en medio de su línea");
        assert_eq!(tras(&[5], (4, 1), (4, 4), "abc"), [5]);
        assert_eq!(tras(&[5], (9, 0), (12, 0), ""), [5], "por debajo no cambia");
    }

    #[test]
    fn se_van_con_su_linea_al_borrarla() {
        assert_eq!(tras(&[3, 4, 6], (2, 0), (4, 0), ""), [4], "se borran dos líneas enteras");
        assert_eq!(tras(&[4], (2, 5), (3, 0), ""), [3], "se une con la anterior");
        assert_eq!(tras(&[3, 4], (1, 0), (9, 3), ""), [], "todo borrado");
        assert_eq!(tras(&[3], (0, 0), (9, 0), "a\nb\nc\nd\n"), [3], "al dar formato se conserva");
    }

    fn ejecucion(objetivo: Objetivo, argumentos: &[&str]) -> Ejecucion {
        Ejecucion {
            objetivo,
            argumentos: argumentos.iter().map(|a| (*a).to_owned()).collect(),
            variables: vec![],
            archivo_variables: None,
        }
    }

    fn traducida(objetivo: Objetivo, argumentos: &[&str]) -> Option<(String, String)> {
        let (opciones, programa) =
            argumentos_de_python(&ejecucion(objetivo, argumentos), "ayuda.py").ok()?;
        Some((opciones.join(" "), programa.join(" ")))
    }

    #[test]
    fn traduce_cada_clase_de_ejecucion() {
        let programa = |p: &str| Objetivo::Programa(p.into());
        let como = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(traducida(Objetivo::Archivo("a.PY".into()), &["1"]), como("", "a.PY 1"));
        assert_eq!(traducida(Objetivo::Modulo("a.b".into()), &["1"]), como("", "-m a.b 1"));
        assert_eq!(
            traducida(programa("uvicorn"), &["app:app"]),
            como("", "ayuda.py uvicorn app:app")
        );
        assert_eq!(
            traducida(programa("manage.py"), &["runserver"]),
            como("", "manage.py runserver")
        );
        assert_eq!(
            traducida(programa("python"), &["-u", "-X", "dev", "a.py", "-v"]),
            como("-u -X dev", "a.py -v")
        );
        assert_eq!(
            traducida(programa(r"C:\x\Python3.12.exe"), &["-m", "http.server"]),
            como("", "-m http.server")
        );
        // «pytest» y «pyramid» no son intérpretes.
        assert_eq!(traducida(programa("pytest"), &[]), como("", "ayuda.py pytest"));
    }

    #[test]
    fn no_todo_se_puede_depurar() {
        assert_eq!(traducida(Objetivo::Archivo("a.ps1".into()), &[]), None);
        for argumentos in [&[][..], &["-i", "a.py"], &["-X"], &["-"]] {
            assert_eq!(traducida(Objetivo::Programa("python".into()), argumentos), None);
        }
    }
}
