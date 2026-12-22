use std::time::{Duration, Instant};

const PRIMERA_ESPERA: Duration = Duration::from_millis(500);
const MAXIMOS: u32 = 5;
/// Si funcionó durante este tiempo, el fallo siguiente se cuenta como el primero.
const ESTABLE: Duration = Duration::from_secs(120);

/// Decide cuándo volver a iniciar un programa que se cierra solo, sin insistir para siempre.
#[derive(Debug, Default)]
pub struct Reintentos {
    seguidos: u32,
    ultimo: Option<Instant>,
}

impl Reintentos {
    /// Cuánto esperar antes del próximo intento. `None` si ya no vale la pena.
    pub fn tras_fallo(&mut self, ahora: Instant) -> Option<Duration> {
        if self.ultimo.is_some_and(|u| ahora.duration_since(u) > ESTABLE) {
            self.seguidos = 0;
        }
        self.ultimo = Some(ahora);
        self.seguidos += 1;
        (self.seguidos <= MAXIMOS).then(|| PRIMERA_ESPERA * 2u32.pow(self.seguidos - 1))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn espera_cada_vez_mas_y_se_rinde() {
        let mut reintentos = Reintentos::default();
        let ahora = Instant::now();
        let esperas: Vec<_> = (0..6).map(|_| reintentos.tras_fallo(ahora)).collect();
        let ms = |n| Some(Duration::from_millis(n));
        assert_eq!(esperas, [ms(500), ms(1000), ms(2000), ms(4000), ms(8000), None]);
    }

    #[test]
    fn un_fallo_aislado_no_se_acumula() {
        let mut reintentos = Reintentos::default();
        let ahora = Instant::now();
        for hora in 0..20 {
            let espera = reintentos.tras_fallo(ahora + Duration::from_secs(3600) * hora);
            assert_eq!(espera, Some(PRIMERA_ESPERA));
        }
    }
}
