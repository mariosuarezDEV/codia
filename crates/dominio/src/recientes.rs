use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
};

const MAXIMO_SIN_FIJAR: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reciente {
    pub ruta: PathBuf,
    /// Segundos desde 1970.
    pub abierto_en: u64,
    pub fijado: bool,
}

impl Reciente {
    pub fn nombre(&self) -> String {
        Self::nombre_de(&self.ruta)
    }

    /// El nombre de la carpeta, o la ruta completa si es la raíz de un disco.
    pub fn nombre_de(ruta: &Path) -> String {
        ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
    }
}

/// Proyectos recientes, siempre ordenados: primero los fijados y luego los más nuevos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recientes(Vec<Reciente>);

impl Recientes {
    pub fn nuevos(lista: impl IntoIterator<Item = Reciente>) -> Self {
        let mut recientes = Self::default();
        for reciente in lista {
            if recientes.buscar(&reciente.ruta).is_none() {
                recientes.0.push(reciente);
            }
        }
        recientes.ordenar();
        recientes
    }

    pub fn lista(&self) -> &[Reciente] {
        &self.0
    }

    pub fn registrar(&mut self, ruta: PathBuf, ahora: u64) {
        match self.buscar(&ruta) {
            Some(i) => self.0[i].abierto_en = ahora,
            None => self.0.push(Reciente { ruta, abierto_en: ahora, fijado: false }),
        }
        self.ordenar();
    }

    pub fn quitar(&mut self, ruta: &Path) {
        self.0.retain(|r| !misma_ruta(&r.ruta, ruta));
    }

    pub fn alternar_fijado(&mut self, ruta: &Path) {
        if let Some(i) = self.buscar(ruta) {
            self.0[i].fijado = !self.0[i].fijado;
            self.ordenar();
        }
    }

    /// El proyecto se movió: conserva su fecha y si estaba fijado.
    pub fn reubicar(&mut self, anterior: &Path, nueva: PathBuf) {
        let Some(i) = self.buscar(anterior) else { return };
        let mut movido = self.0.remove(i);
        self.quitar(&nueva);
        movido.ruta = nueva;
        self.0.push(movido);
        self.ordenar();
    }

    fn buscar(&self, ruta: &Path) -> Option<usize> {
        self.0.iter().position(|r| misma_ruta(&r.ruta, ruta))
    }

    fn ordenar(&mut self) {
        self.0.sort_by_key(|r| (!r.fijado, Reverse(r.abierto_en)));
        let fijados = self.0.iter().filter(|r| r.fijado).count();
        self.0.truncate(fijados + MAXIMO_SIN_FIJAR);
    }
}

/// Windows no distingue mayúsculas en las rutas.
fn misma_ruta(a: &Path, b: &Path) -> bool {
    let normal = |r: &Path| r.components().collect::<PathBuf>().to_string_lossy().to_lowercase();
    normal(a) == normal(b)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn rutas(recientes: &Recientes) -> Vec<String> {
        recientes.lista().iter().map(Reciente::nombre).collect()
    }

    fn ejemplo() -> Recientes {
        let mut recientes = Recientes::default();
        for (i, nombre) in ["uno", "dos", "tres"].iter().enumerate() {
            recientes.registrar(PathBuf::from(format!("C:/p/{nombre}")), i as u64);
        }
        recientes
    }

    #[test]
    fn ordena_del_mas_reciente_al_mas_antiguo() {
        let mut recientes = ejemplo();
        assert_eq!(rutas(&recientes), ["tres", "dos", "uno"]);
        recientes.registrar("c:\\P\\UNO\\".into(), 9);
        assert_eq!(rutas(&recientes), ["uno", "tres", "dos"], "misma carpeta, sin duplicar");
    }

    #[test]
    fn los_fijados_van_primero() {
        let mut recientes = ejemplo();
        recientes.alternar_fijado(Path::new("C:/p/uno"));
        assert_eq!(rutas(&recientes), ["uno", "tres", "dos"]);
        recientes.alternar_fijado(Path::new("C:/p/uno"));
        assert_eq!(rutas(&recientes), ["tres", "dos", "uno"]);
    }

    #[test]
    fn quita_y_reubica() {
        let mut recientes = ejemplo();
        recientes.quitar(Path::new("C:/p/dos"));
        recientes.alternar_fijado(Path::new("C:/p/uno"));
        recientes.reubicar(Path::new("C:/p/uno"), "D:/nuevo".into());
        assert_eq!(rutas(&recientes), ["nuevo", "tres"]);
        assert!(recientes.lista()[0].fijado);
        recientes.reubicar(Path::new("C:/no-esta"), "D:/x".into());
        assert_eq!(recientes.lista().len(), 2);
    }

    #[test]
    fn limita_los_no_fijados_y_descarta_duplicados() {
        let muchos = (0..50).map(|i| Reciente {
            ruta: format!("C:/p/{}", i % 40).into(),
            abierto_en: i,
            fijado: i < 5,
        });
        let recientes = Recientes::nuevos(muchos);
        assert_eq!(recientes.lista().len(), 5 + MAXIMO_SIN_FIJAR);
    }
}
