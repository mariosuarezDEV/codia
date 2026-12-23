//! Usa un `op` de mentira y el uv instalado. Nunca llama al 1Password de verdad.

use std::{path::Path, process::Command, sync::Arc};

use codia_aplicacion::{
    Cancelacion, Ejecutor, FalloLanzar, GestorSecretos, Lanzador, ejecucion_de_python,
};
use codia_infraestructura::{
    AlmacenConfiguracion, Disco, EjecutorOculto, EntornoEnDisco, Lugares, OnePassword, Uv,
};

fn compilar_op(carpeta: &Path) {
    let codigo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/op_simulado/main.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let estado = Command::new(rustc)
        .args(["--edition", "2024", "-o"])
        .arg(carpeta.join("op.exe"))
        .arg(codigo)
        .status();
    assert!(estado.unwrap().success());
}

fn lanzador(carpeta: &Path, op: OnePassword) -> Lanzador {
    let configuracion = AlmacenConfiguracion::nuevo(carpeta.join("c.json"));
    let uv = Arc::new(Uv::nuevo(configuracion, Lugares::del_sistema()));
    Lanzador::nuevo(uv, Arc::new(EntornoEnDisco)).con_secretos(Arc::new(op), Arc::new(Disco))
}

#[test]
fn enseña_nombres_y_entrega_los_secretos_solo_al_programa() {
    let raiz = tempfile::tempdir().unwrap();
    compilar_op(raiz.path());
    let nuevo = || OnePassword::nuevo(Lugares::en(vec![raiz.path().to_owned()], vec![]));
    let (op, nunca) = (nuevo(), Cancelacion::default());

    let nombres = |lista: Vec<codia_aplicacion::NombreSecreto>| {
        lista.into_iter().map(|n| n.nombre).collect::<Vec<_>>()
    };
    assert_eq!(nombres(op.bovedas(&nunca).unwrap()), ["Desarrollo", "Personal"]);
    assert_eq!(nombres(op.elementos("b1", &nunca).unwrap()), ["Base de datos", "Correo"]);
    let campos = op.campos("b1", "e1", &nunca).unwrap();
    assert_eq!(campos.len(), 2, "sin referencia no se puede usar");
    assert_eq!(campos[1].referencia, "op://Desarrollo/Base de datos/password");
    assert!(!format!("{campos:?}").contains("VALOR"), "un valor llegó a Codia");
    assert!(op.elementos("otra", &nunca).unwrap_err().to_string().starts_with("no se entiende"));

    let proyecto = raiz.path().join("mi proyecto");
    std::fs::create_dir(&proyecto).unwrap();
    let codigo = "import os; print(os.environ.get('CLAVE'), os.environ.get('OP_SIMULADO'))";
    let ejecucion = ejecucion_de_python(vec!["-c".into(), codigo.into()]);
    let con_op = lanzador(raiz.path(), nuevo());
    if con_op.uv().is_none() {
        return eprintln!("Prueba omitida: no hay uv");
    }
    let responde = |lanzador: &Lanzador| {
        let lanzamiento = lanzador.preparar(&proyecto, &ejecucion).unwrap();
        EjecutorOculto.ejecutar(&lanzamiento, &nunca).unwrap().trim().to_owned()
    };
    // Un `.env` corriente no tiene nada que ver con 1Password, esté instalado o no.
    std::fs::write(proyecto.join(".env"), "CLAVE=normal\n").unwrap();
    assert_eq!(responde(&con_op), "None None");
    let sin_op = lanzador(raiz.path(), OnePassword::nuevo(Lugares::default()));
    assert_eq!(responde(&sin_op), "None None");

    std::fs::write(proyecto.join(".env"), "CLAVE=\"op://Desarrollo/api/clave\"\n").unwrap();
    assert_eq!(responde(&con_op), "resuelto:Desarrollo/api/clave 1");
    assert_eq!(sin_op.preparar(&proyecto, &ejecucion), Err(FalloLanzar::SinOnePassword));
}
