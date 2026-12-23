//! Descubrir y ejecutar las pruebas de un proyecto.

use std::{path::Path, sync::Arc};

use codia_dominio::{Ejecucion, Fallo, MarcoPruebas, Prueba, SucesoPruebas};
use thiserror::Error;

use crate::{
    Cancelacion, Ejecutor, FalloDisco, FalloLanzar, FalloPrograma, Lanzador, ejecucion_de_python,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PedidoPruebas {
    /// Solo dice cuáles hay.
    pub descubrir: bool,
    /// Sin indicarlo, se elige según lo que use el proyecto.
    pub marco: Option<MarcoPruebas>,
    /// Vacío son todas.
    pub pruebas: Vec<String>,
    pub depurar: bool,
}

/// Lo que cuenta una ejecución mientras ocurre.
pub trait Relato: Send {
    /// Lo que pasó desde la última vez. No espera.
    fn nuevos(&mut self) -> Vec<SucesoPruebas>;
}

pub trait GuionPruebas: Send + Sync {
    /// Argumentos con los que `python` atiende el pedido, y dónde lo va contando.
    fn preparar(
        &self,
        pedido: &PedidoPruebas,
    ) -> Result<(Vec<String>, Box<dyn Relato>), FalloDisco>;
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FalloPruebas {
    #[error("uv no está instalado")]
    SinUv,
    #[error("1Password no está instalado")]
    SinOnePassword,
    #[error("operación cancelada")]
    Cancelado,
    #[error(transparent)]
    Disco(#[from] FalloDisco),
    /// Python no llegó a terminar su trabajo. Lleva lo que escribió.
    #[error("{0}")]
    Interrumpido(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Descubrimiento {
    pub marco: Option<MarcoPruebas>,
    pub disponibles: Vec<MarcoPruebas>,
    pub pruebas: Vec<Prueba>,
    pub ilegibles: Vec<Fallo>,
}

pub struct Probar {
    lanzador: Arc<Lanzador>,
    ejecutor: Arc<dyn Ejecutor>,
    guion: Arc<dyn GuionPruebas>,
}

impl Probar {
    pub fn nuevo(
        lanzador: Arc<Lanzador>,
        ejecutor: Arc<dyn Ejecutor>,
        guion: Arc<dyn GuionPruebas>,
    ) -> Self {
        Self { lanzador, ejecutor, guion }
    }

    /// Importa los archivos de pruebas del proyecto: ejecuta su código.
    pub fn descubrir(
        &self,
        proyecto: &Path,
        marco: Option<MarcoPruebas>,
        cancelacion: &Cancelacion,
    ) -> Result<Descubrimiento, FalloPruebas> {
        let pedido = PedidoPruebas { descubrir: true, marco, ..Default::default() };
        let (argumentos, mut relato) = self.guion.preparar(&pedido)?;
        let lanzamiento = self
            .lanzador
            .preparar(proyecto, &ejecucion_de_python(argumentos))
            .map_err(|fallo| match fallo {
                FalloLanzar::SinUv => FalloPruebas::SinUv,
                FalloLanzar::SinOnePassword => FalloPruebas::SinOnePassword,
            })?;
        let salida = match self.ejecutor.ejecutar(&lanzamiento, cancelacion) {
            Err(FalloPrograma::Cancelado) => return Err(FalloPruebas::Cancelado),
            // Que alguna no se pueda importar también termina con un código de error.
            Ok(salida) | Err(FalloPrograma::Error(salida)) => salida,
        };
        let mut hallado = Descubrimiento::default();
        let mut completo = false;
        for suceso in relato.nuevos() {
            match suceso {
                SucesoPruebas::Marco { elegido, disponibles } => {
                    hallado.marco = Some(elegido);
                    hallado.disponibles = disponibles;
                }
                SucesoPruebas::Descubierta(prueba) => hallado.pruebas.push(prueba),
                SucesoPruebas::Ilegible(fallo) => hallado.ilegibles.push(fallo),
                SucesoPruebas::Fin => completo = true,
                SucesoPruebas::Empieza(_) | SucesoPruebas::Acaba { .. } => {}
            }
        }
        if completo { Ok(hallado) } else { Err(FalloPruebas::Interrumpido(salida)) }
    }

    /// Prepara una ejecución de pruebas para abrirla en una terminal o depurarla.
    pub fn preparar(
        &self,
        pedido: &PedidoPruebas,
    ) -> Result<(Ejecucion, Box<dyn Relato>), FalloPruebas> {
        let (argumentos, relato) = self.guion.preparar(pedido)?;
        Ok((ejecucion_de_python(argumentos), relato))
    }
}

#[cfg(test)]
mod pruebas {
    use std::sync::Mutex;

    use super::*;
    use crate::simulados::{EntornoSimulado, UvSimulado};

    struct Contado(Vec<SucesoPruebas>);

    impl Relato for Contado {
        fn nuevos(&mut self) -> Vec<SucesoPruebas> {
            std::mem::take(&mut self.0)
        }
    }

    struct Guion(Vec<SucesoPruebas>);

    impl GuionPruebas for Guion {
        fn preparar(
            &self,
            pedido: &PedidoPruebas,
        ) -> Result<(Vec<String>, Box<dyn Relato>), FalloDisco> {
            let argumentos = vec!["guion.py".into(), pedido.descubrir.to_string()];
            Ok((argumentos, Box::new(Contado(self.0.clone()))))
        }
    }

    struct Oculto(Result<String, FalloPrograma>, Mutex<Vec<String>>);

    impl Ejecutor for Oculto {
        fn ejecutar(
            &self,
            lanzamiento: &crate::Lanzamiento,
            _: &Cancelacion,
        ) -> Result<String, FalloPrograma> {
            let argumentos = lanzamiento.argumentos.iter().map(|a| a.to_string_lossy().into());
            self.1.lock().unwrap().extend(argumentos);
            self.0.clone()
        }
    }

    fn descubrir(
        sucesos: Vec<SucesoPruebas>,
        salida: Result<String, FalloPrograma>,
        uv: UvSimulado,
    ) -> (Result<Descubrimiento, FalloPruebas>, Vec<String>) {
        let oculto = Arc::new(Oculto(salida, Mutex::default()));
        let lanzador = Lanzador::nuevo(Arc::new(uv), Arc::new(EntornoSimulado::default()));
        let probar = Probar::nuevo(Arc::new(lanzador), oculto.clone(), Arc::new(Guion(sucesos)));
        let hallado = probar.descubrir(Path::new("C:/p"), None, &Cancelacion::default());
        (hallado, oculto.1.lock().unwrap().clone())
    }

    #[test]
    fn junta_lo_que_cuenta_el_guion() {
        let prueba = Prueba {
            id: "a".into(),
            nombre: "a".into(),
            clases: vec![],
            archivo: "a.py".into(),
            linea: Some(1),
        };
        let fallo = Fallo { mensaje: "no importa".into(), lugar: None };
        let disponibles = vec![MarcoPruebas::Pytest, MarcoPruebas::Unittest];
        let sucesos = vec![
            SucesoPruebas::Marco {
                elegido: MarcoPruebas::Pytest,
                disponibles: disponibles.clone(),
            },
            SucesoPruebas::Descubierta(prueba.clone()),
            SucesoPruebas::Ilegible(fallo.clone()),
            SucesoPruebas::Fin,
        ];
        let falla = Err(FalloPrograma::Error("código 2".into()));
        let (hallado, argumentos) = descubrir(sucesos, falla, UvSimulado::instalado());
        let esperado = Descubrimiento {
            marco: Some(MarcoPruebas::Pytest),
            disponibles,
            pruebas: vec![prueba],
            ilegibles: vec![fallo],
        };
        assert_eq!(hallado, Ok(esperado));
        assert_eq!(argumentos, ["python", "guion.py", "true"]);
    }

    #[test]
    fn explica_por_que_no_pudo() {
        let sin_terminar = descubrir(vec![], Ok("se cayó".into()), UvSimulado::instalado());
        assert_eq!(sin_terminar.0, Err(FalloPruebas::Interrumpido("se cayó".into())));
        let cancelada = descubrir(vec![], Err(FalloPrograma::Cancelado), UvSimulado::instalado());
        assert_eq!(cancelada.0, Err(FalloPruebas::Cancelado));
        let sin_uv = descubrir(vec![SucesoPruebas::Fin], Ok("".into()), UvSimulado::default());
        assert_eq!(sin_uv, (Err(FalloPruebas::SinUv), vec![]));
    }
}
