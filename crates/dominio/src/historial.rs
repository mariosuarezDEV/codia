/// Lugares que quedan guardados. Los más antiguos se olvidan.
const MAXIMO: usize = 100;

/// Lugares visitados, para volver atrás y adelante como en un navegador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Historial<T> {
    atras: Vec<T>,
    adelante: Vec<T>,
}

impl<T> Default for Historial<T> {
    fn default() -> Self {
        Self { atras: vec![], adelante: vec![] }
    }
}

impl<T: PartialEq> Historial<T> {
    /// Se va a dejar `actual` para ir a otro sitio.
    pub fn salir_de(&mut self, actual: T) {
        self.adelante.clear();
        if self.atras.last() != Some(&actual) {
            self.atras.push(actual);
        }
        if self.atras.len() > MAXIMO {
            self.atras.remove(0);
        }
    }

    pub fn atras(&mut self, actual: Option<T>) -> Option<T> {
        Self::pasar(&mut self.atras, &mut self.adelante, actual)
    }

    pub fn adelante(&mut self, actual: Option<T>) -> Option<T> {
        Self::pasar(&mut self.adelante, &mut self.atras, actual)
    }

    fn pasar(de: &mut Vec<T>, a: &mut Vec<T>, actual: Option<T>) -> Option<T> {
        let destino = de.pop()?;
        a.extend(actual);
        Some(destino)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn va_y_vuelve() {
        let mut historial = Historial::default();
        assert_eq!(historial.atras(Some(1)), None);
        historial.salir_de(1);
        historial.salir_de(1);
        historial.salir_de(2);
        assert_eq!(historial.atras(Some(3)), Some(2));
        assert_eq!(historial.atras(Some(2)), Some(1));
        assert_eq!(historial.atras(Some(1)), None);
        assert_eq!(historial.adelante(Some(1)), Some(2));
        historial.salir_de(2);
        assert_eq!(historial.adelante(Some(9)), None, "un camino nuevo olvida el anterior");
        for n in 0..500 {
            historial.salir_de(n);
        }
        assert_eq!(historial.atras.len(), MAXIMO);
    }
}
