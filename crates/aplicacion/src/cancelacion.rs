use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Señal compartida para detener una operación larga.
#[derive(Debug, Clone, Default)]
pub struct Cancelacion(Arc<AtomicBool>);

impl Cancelacion {
    pub fn cancelar(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn cancelada(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
