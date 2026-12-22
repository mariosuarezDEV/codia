use std::path::PathBuf;

use codia_aplicacion::{EstadoUv, FalloUv};
use codia_dominio::VersionPython;
use gpui_kit::*;

use crate::servicios::Servicios;

/// Estado de uv y de las versiones de Python, compartido por las pantallas.
pub struct Entorno {
    servicios: Servicios,
    /// `None` mientras se comprueba.
    pub uv: Option<EstadoUv>,
    /// `None` mientras uv responde, que puede tardar unos segundos.
    pub versiones: Option<Result<Vec<VersionPython>, FalloUv>>,
    _deteccion: Task<()>,
    _consulta: Task<()>,
}

impl Entorno {
    pub fn nuevo(servicios: Servicios, cx: &mut Context<Self>) -> Self {
        let mut entorno = Self {
            servicios,
            uv: None,
            versiones: None,
            _deteccion: Task::ready(()),
            _consulta: Task::ready(()),
        };
        entorno.comprobar(cx);
        entorno
    }

    pub fn ruta_uv(&self) -> Option<PathBuf> {
        match &self.uv {
            Some(EstadoUv::Disponible { ruta, .. }) => Some(ruta.clone()),
            _ => None,
        }
    }

    pub fn comprobar(&mut self, cx: &mut Context<Self>) {
        let uv = self.servicios.uv.clone();
        self.actualizar(move || uv.detectar(), cx);
    }

    pub fn elegir(&mut self, ruta: PathBuf, cx: &mut Context<Self>) {
        let uv = self.servicios.uv.clone();
        self.actualizar(move || uv.elegir(ruta), cx);
    }

    pub fn consultar_versiones(&mut self, cx: &mut Context<Self>) {
        self.versiones = None;
        cx.notify();
        let Some(ruta) = self.ruta_uv() else { return };
        let uv = self.servicios.uv.clone();
        self._consulta = cx.spawn(async move |este, cx| {
            let versiones = smol::unblock(move || uv.versiones_python(&ruta)).await;
            _ = este.update(cx, |este, cx| {
                este.versiones = Some(versiones);
                cx.notify();
            });
        });
    }

    fn actualizar(
        &mut self,
        consulta: impl FnOnce() -> EstadoUv + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.uv = None;
        cx.notify();
        self._deteccion = cx.spawn(async move |este, cx| {
            let estado = smol::unblock(consulta).await;
            log::info!(target: "codia", "uv: {estado:?}");
            _ = este.update(cx, |este, cx| {
                este.uv = Some(estado);
                // Se piden ya para que estén listas al abrir el asistente.
                este.consultar_versiones(cx);
            });
        });
    }
}
