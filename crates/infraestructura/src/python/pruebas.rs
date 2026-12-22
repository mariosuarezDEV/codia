//! Usan el basedpyright y el uv instalados. Si faltan, las pruebas se omiten.

use std::{
    fs,
    process::Command,
    task::{Context, Poll, Waker},
};

use codia_aplicacion::{ClaseSimbolo, EstadoUv, GestorUv as _, Gravedad, Problema};
use codia_dominio::aplicar_cambios;

use super::*;
use crate::AlmacenConfiguracion;

const LIMITE: Duration = Duration::from_secs(30);

pub fn esperar<T>(futuro: impl Future<Output = T>) -> T {
    let mut futuro = std::pin::pin!(futuro);
    let inicio = Instant::now();
    loop {
        if let Poll::Ready(valor) = futuro.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return valor;
        }
        assert!(inicio.elapsed() < LIMITE, "sin respuesta");
        thread::sleep(Duration::from_millis(2));
    }
}

struct Caso {
    raiz: PathBuf,
    sesion: Sesion,
    avisos: mpsc::Receiver<AvisoPython>,
    _carpeta: tempfile::TempDir,
}

fn p(linea: u32, columna: u32) -> Posicion {
    Posicion { linea, columna }
}

fn analizador(carpeta: &Path, lugares: Lugares) -> Basedpyright {
    let configuracion = AlmacenConfiguracion::nuevo(carpeta.join("c.json"));
    let uv = Uv::nuevo(configuracion, Lugares::del_sistema());
    Basedpyright::nuevo(lugares, Arc::new(uv))
}

impl Caso {
    /// Un proyecto con su entorno. `None` si falta alguna herramienta.
    fn nuevo(archivos: &[(&str, &str)]) -> Option<Self> {
        let carpeta = tempfile::tempdir().unwrap();
        // Windows da la carpeta temporal en formato corto, que el servidor no conserva.
        let raiz = carpeta.path().canonicalize().unwrap();
        let raiz = PathBuf::from(raiz.to_str().unwrap().trim_start_matches(r"\\?\")).join("año 1");
        fs::create_dir(&raiz).unwrap();
        for (ruta, texto) in archivos {
            fs::write(raiz.join(ruta), texto).unwrap();
        }
        let lugares = Lugares::del_sistema();
        let analizador = analizador(carpeta.path(), lugares.clone());
        let EstadoUv::Disponible { ruta: uv, .. } = analizador.uv.detectar() else {
            eprintln!("Prueba omitida: falta uv");
            return None;
        };
        if lugares.candidatos(SERVIDOR, None).next().is_none() {
            eprintln!("Prueba omitida: falta basedpyright");
            return None;
        }
        let mut entorno = Command::new(uv);
        entorno.args(["venv", "-q", "--offline"]).current_dir(&raiz);
        assert!(entorno.status().unwrap().success());
        let (enviar, avisos) = mpsc::channel();
        let avisar = Box::new(move |aviso| _ = enviar.send(aviso));
        let sesion = analizador.abrir_sesion(&raiz, avisar);
        assert_eq!(avisos.recv_timeout(LIMITE), Ok(AvisoPython::Listo));
        Some(Self { raiz, sesion, avisos, _carpeta: carpeta })
    }

    fn abrir(&self, nombre: &str) -> PathBuf {
        let ruta = self.raiz.join(nombre);
        self.sesion.abrir(&ruta, fs::read_to_string(&ruta).unwrap());
        ruta
    }

    /// Espera a que los problemas de un archivo sean los esperados.
    fn hasta(&self, ruta: &Path, cumple: impl Fn(&[Problema]) -> bool) -> Vec<Problema> {
        let inicio = Instant::now();
        let mut ultimos = vec![];
        while inicio.elapsed() < LIMITE {
            if let Ok(AvisoPython::Problemas { ruta: r, problemas }) =
                self.avisos.recv_timeout(Duration::from_secs(1))
                && r == ruta
            {
                if cumple(&problemas) {
                    return problemas;
                }
                ultimos = problemas;
            }
        }
        panic!("los problemas no llegaron a ser los esperados: {ultimos:?}");
    }
}

#[test]
fn ayuda_a_escribir_python() {
    let texto = "import json\nimport inventado\n\nñ = '😀'; json.dumps(ñ, \nPath\n";
    let archivos = [("a.py", texto), ("b.py", "from a import ñ\nprint(ñ)\n")];
    let Some(caso) = Caso::nuevo(&archivos) else { return };
    let ruta = caso.abrir("a.py");

    let problemas = caso.hasta(&ruta, |p| p.len() >= 2);
    let importacion =
        problemas.iter().find(|p| p.codigo.as_deref() == Some("reportMissingImports")).unwrap();
    assert_eq!(importacion.gravedad, Gravedad::Error);
    assert_eq!(importacion.tramo, Tramo { inicio: p(1, 7), fin: p(1, 16) });
    assert!(importacion.mensaje.contains("importación"), "en español: {}", importacion.mensaje);

    let propuestas = esperar(caso.sesion.completar(&ruta, p(4, 4))).unwrap();
    let path = propuestas
        .iter()
        .find(|p| p.texto == "Path" && p.importa_de.as_deref() == Some("pathlib"))
        .unwrap();
    assert_eq!(path.clase, ClaseSimbolo::Clase);
    let con_importacion = aplicar_cambios(texto, &path.adicionales).unwrap();
    assert!(con_importacion.contains("from pathlib import Path\n"), "{con_importacion}");

    let firma = esperar(caso.sesion.firma(&ruta, p(3, 24))).unwrap();
    assert!(firma.texto.contains("obj: Any"), "{firma:?}");
    let descripcion = esperar(caso.sesion.describir(&ruta, p(3, 15))).unwrap();
    assert!(descripcion.texto.contains("def dumps"), "{descripcion:?}");
    let definicion = esperar(caso.sesion.definiciones(&ruta, p(3, 15))).unwrap();
    assert!(definicion[0].ruta.is_file(), "{definicion:?}");

    let correcciones =
        esperar(caso.sesion.correcciones(&ruta, Tramo { inicio: p(4, 0), fin: p(4, 0) })).unwrap();
    assert!(correcciones.iter().any(|c| c.titulo.contains("from pathlib import Path")));
    assert!(correcciones.iter().any(|c| c.silencia));

    let referencias = esperar(caso.sesion.referencias(&ruta, p(3, 0))).unwrap();
    assert_eq!(referencias.len(), 4, "{referencias:?}");
    let cambios = esperar(caso.sesion.renombrar(&ruta, p(3, 0), "cara")).unwrap();
    let b = cambios.iter().find(|c| c.ruta == caso.raiz.join("b.py")).unwrap();
    let nuevo = aplicar_cambios(archivos[1].1, &b.cambios).unwrap();
    assert_eq!(nuevo, "from a import cara\nprint(cara)\n");

    // Al corregir la importación, su error desaparece.
    let tramo = Tramo { inicio: p(1, 7), fin: p(1, 16) };
    caso.sesion.cambiar(&ruta, vec![CambioTexto { tramo, nuevo: "sys".into() }]);
    caso.hasta(&ruta, |p| p.iter().all(|p| p.codigo.as_deref() != Some("reportMissingImports")));
}

#[test]
fn ve_los_paquetes_recien_instalados() {
    let Some(caso) = Caso::nuevo(&[("a.py", "import nuevo\nnuevo.\n")]) else { return };
    let ruta = caso.abrir("a.py");
    let falta = |p: &Problema| p.codigo.as_deref() == Some("reportMissingImports");
    caso.hasta(&ruta, |p| p.iter().any(falta));
    let paquete = caso.raiz.join(".venv/Lib/site-packages/nuevo");
    fs::create_dir(&paquete).unwrap();
    fs::write(paquete.join("__init__.py"), "def saludar() -> str: ...\n").unwrap();
    caso.sesion.disco_cambiado(&[paquete.clone(), paquete.join("__init__.py")]);
    caso.hasta(&ruta, |p| !p.iter().any(falta));
    let propuestas = esperar(caso.sesion.completar(&ruta, p(1, 6))).unwrap();
    assert!(propuestas.iter().any(|p| p.texto == "saludar"), "{}", propuestas.len());

    // Un módulo propio creado fuera de Codia también se reconoce.
    fs::write(caso.raiz.join("otro.py"), "x = 1\n").unwrap();
    let tramo = Tramo { inicio: p(0, 7), fin: p(0, 12) };
    caso.sesion.cambiar(&ruta, vec![CambioTexto { tramo, nuevo: "otro".into() }]);
    caso.sesion.disco_cambiado(&[caso.raiz.join("otro.py")]);
    caso.hasta(&ruta, |p| !p.iter().any(falta));
}

#[test]
fn vuelve_solo_si_lo_cierran() {
    let Some(caso) = Caso::nuevo(&[("a.py", "import inventado\n")]) else { return };
    let ruta = caso.abrir("a.py");
    caso.hasta(&ruta, |p| !p.is_empty());
    let conexion = bloquear(&caso.sesion.interior.estado).conexion.clone().unwrap();
    conexion.terminar();
    drop(conexion);
    let aviso = || caso.avisos.recv_timeout(LIMITE).unwrap();
    assert_eq!(aviso(), AvisoPython::Reiniciando);
    // Mientras tanto, nada falla ni se queda esperando.
    caso.sesion.cambiar(&ruta, vec![]);
    assert_eq!(esperar(caso.sesion.completar(&ruta, p(0, 0))), None);
    assert_eq!(aviso(), AvisoPython::Listo);
    caso.abrir("a.py");
    caso.hasta(&ruta, |p| !p.is_empty());
    // Al soltar la sesión todo termina: nadie más puede avisar.
    drop(caso.sesion);
    let fin = Instant::now();
    while caso.avisos.recv_timeout(Duration::from_secs(5)).is_ok() {}
    assert!(fin.elapsed() < Duration::from_secs(5), "el supervisor sigue vivo");
}

#[test]
fn avisa_si_no_esta_instalado() {
    let carpeta = tempfile::tempdir().unwrap();
    let (enviar, avisos) = mpsc::channel();
    let avisar = Box::new(move |aviso| _ = enviar.send(aviso));
    let _sesion = analizador(carpeta.path(), Lugares::default()).iniciar(carpeta.path(), avisar);
    assert_eq!(avisos.recv_timeout(LIMITE), Ok(AvisoPython::Ausente));
}
