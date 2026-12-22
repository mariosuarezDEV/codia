use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use codia_dominio::{Reciente, Recientes};

use crate::{AlmacenRecientes, EstadoCarpeta, FalloDisco, SistemaArchivos};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProyectoReciente {
    pub reciente: Reciente,
    pub existe: bool,
}

pub struct ProyectosRecientes {
    almacen: Arc<dyn AlmacenRecientes>,
    archivos: Arc<dyn SistemaArchivos>,
    turno: Mutex<()>,
}

impl ProyectosRecientes {
    pub fn nuevo(almacen: Arc<dyn AlmacenRecientes>, archivos: Arc<dyn SistemaArchivos>) -> Self {
        Self { almacen, archivos, turno: Mutex::new(()) }
    }

    /// Puede tardar si alguna ruta está en red: no se debe llamar desde la interfaz.
    pub fn listar(&self) -> Vec<ProyectoReciente> {
        self.almacen
            .cargar()
            .lista()
            .iter()
            .map(|reciente| ProyectoReciente {
                existe: !matches!(
                    self.archivos.estado(&reciente.ruta),
                    Ok(EstadoCarpeta::NoExiste | EstadoCarpeta::NoEsCarpeta)
                ),
                reciente: reciente.clone(),
            })
            .collect()
    }

    pub fn registrar(&self, ruta: PathBuf) -> Result<(), FalloDisco> {
        let ahora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.cambiar(|r| r.registrar(ruta, ahora))
    }

    pub fn quitar(&self, ruta: &Path) -> Result<(), FalloDisco> {
        self.cambiar(|r| r.quitar(ruta))
    }

    pub fn alternar_fijado(&self, ruta: &Path) -> Result<(), FalloDisco> {
        self.cambiar(|r| r.alternar_fijado(ruta))
    }

    pub fn reubicar(&self, anterior: &Path, nueva: PathBuf) -> Result<(), FalloDisco> {
        self.cambiar(|r| r.reubicar(anterior, nueva))
    }

    fn cambiar(&self, cambio: impl FnOnce(&mut Recientes)) -> Result<(), FalloDisco> {
        let _turno = self.turno.lock().unwrap_or_else(|e| e.into_inner());
        // Se relee siempre: puede haber otra ventana de Codia abierta.
        let mut recientes = self.almacen.cargar();
        cambio(&mut recientes);
        self.almacen.guardar(&recientes)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::simulados::DiscoSimulado;

    #[derive(Default)]
    struct Memoria(Mutex<Recientes>);

    impl AlmacenRecientes for Memoria {
        fn cargar(&self) -> Recientes {
            self.0.lock().unwrap().clone()
        }

        fn guardar(&self, recientes: &Recientes) -> Result<(), FalloDisco> {
            *self.0.lock().unwrap() = recientes.clone();
            Ok(())
        }
    }

    #[test]
    fn registra_fija_quita_y_senala_los_que_faltan() {
        let disco = DiscoSimulado::con(&[("C:/p/vivo/a.py", ""), ("D:/movido/a.py", "")]);
        let servicio = ProyectosRecientes::nuevo(Arc::new(Memoria::default()), disco.clone());
        servicio.registrar("C:/p/borrado".into()).unwrap();
        servicio.registrar("C:/p/vivo".into()).unwrap();
        servicio.alternar_fijado(Path::new("C:/p/borrado")).unwrap();

        let lista = servicio.listar();
        assert_eq!(lista.len(), 2);
        assert!(lista[0].reciente.fijado && !lista[0].existe);
        assert!(lista[1].existe && lista[1].reciente.abierto_en > 0);

        servicio.reubicar(Path::new("C:/p/borrado"), "D:/movido".into()).unwrap();
        assert!(servicio.listar()[0].existe);
        servicio.quitar(Path::new("D:/movido")).unwrap();
        assert_eq!(servicio.listar().len(), 1);
        assert_eq!(disco.rutas().len(), 2, "los recientes no tocan los proyectos");
    }
}
