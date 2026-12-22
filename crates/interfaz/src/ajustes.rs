//! Preferencias del usuario, disponibles en toda la interfaz.

use codia_infraestructura::{AlmacenConfiguracion, Configuracion, transparencia_activada};
use gpui_kit::*;

use crate::{acciones, tema};

pub const TAMAÑOS: std::ops::RangeInclusive<f32> = 8. ..=40.;

pub struct Ajustes {
    pub valores: Configuracion,
    almacen: AlmacenConfiguracion,
    /// Lo pide el usuario y Windows no lo tiene desactivado.
    pub transparente: bool,
}

impl Global for Ajustes {}

impl Ajustes {
    pub fn iniciar(almacen: AlmacenConfiguracion, cx: &mut App) {
        let valores = almacen.cargar();
        cx.set_global(Self { valores, almacen, transparente: true });
        Self::aplicar(cx);
    }

    /// Cambia, aplica y guarda. Los cambios se ven sin reiniciar.
    pub fn cambiar(cx: &mut App, cambio: impl Fn(&mut Configuracion) + Send + 'static) {
        cambio(&mut cx.global_mut::<Self>().valores);
        Self::aplicar(cx);
        let almacen = cx.global::<Self>().almacen.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(fallo) = almacen.cambiar(cambio) {
                    log::warn!(target: "codia", "Configuración sin guardar: {fallo}");
                }
            })
            .detach();
    }

    fn aplicar(cx: &mut App) {
        let ajustes = cx.global_mut::<Self>();
        let tamaño = ajustes.valores.tamaño_fuente;
        ajustes.valores.tamaño_fuente = if tamaño.is_finite() {
            tamaño.clamp(*TAMAÑOS.start(), *TAMAÑOS.end())
        } else {
            14.
        };
        ajustes.transparente = ajustes.valores.transparencia && transparencia_activada();
        let (transparente, atajos) = (ajustes.transparente, ajustes.valores.atajos.clone());
        tema::aplicar(cx, transparente);
        acciones::registrar_atajos(cx, &atajos);
    }

    /// Ajusta el fondo de la ventana y atiende los cambios hechos en Windows.
    pub fn revisar_ventana(window: &mut Window, cx: &mut App) {
        let ajustes = cx.global::<Self>();
        if ajustes.transparente != (ajustes.valores.transparencia && transparencia_activada()) {
            Self::aplicar(cx);
        }
        window.set_background_appearance(tema::fondo_ventana(cx.global::<Self>().transparente));
    }
}
