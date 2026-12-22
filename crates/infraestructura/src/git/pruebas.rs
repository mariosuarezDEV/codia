//! Con el Git del equipo y sin tocar la configuración del usuario.

use std::{fs, process::Command};

use codia_aplicacion::CausaGit;

use super::*;

struct Caso {
    carpeta: tempfile::TempDir,
    git: Git,
}

fn caso() -> Caso {
    let carpeta = tempfile::tempdir().unwrap();
    let configuracion = carpeta.path().join("configuracion");
    let texto = "[user]\nname = Prueba\nemail = prueba@ejemplo.test\n[init]\ndefaultBranch = main\n\
                 [core]\nautocrlf = false\n";
    fs::write(&configuracion, texto).unwrap();
    let git = Git::nuevo(Lugares::del_sistema()).con_configuracion(configuracion);
    let caso = Caso { carpeta, git };
    fs::create_dir(caso.ruta("")).unwrap();
    caso
}

impl Caso {
    fn ruta(&self, relativa: &str) -> PathBuf {
        self.carpeta.path().join("p").join(relativa)
    }

    fn escribir(&self, relativa: &str, texto: &str) {
        let ruta = self.ruta(relativa);
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(ruta, texto).unwrap();
    }

    fn leer(&self) -> (Repositorio, EstadoGit) {
        match self.git.leer(&self.ruta("")).unwrap() {
            HalladoGit::Hallado(repositorio, estado) => (repositorio, estado),
            otro => panic!("{otro:?}"),
        }
    }

    fn hacer(&self, orden: OrdenGit) -> Result<(), FalloGit> {
        self.git.ejecutar(&self.leer().0, &orden, &|_| (), &Cancelacion::default())
    }

    fn confirmar(&self, mensaje: &str) {
        self.hacer(OrdenGit::PrepararTodo).unwrap();
        let mensaje = mensaje.to_owned();
        self.hacer(OrdenGit::Confirmar { mensaje, enmendar: false }).unwrap();
    }

    fn orden(&self, carpeta: &str, argumentos: &[&str]) -> Command {
        let git = Lugares::del_sistema().candidatos("git", None).next().unwrap();
        let mut orden = Command::new(git);
        orden
            .current_dir(self.carpeta.path().join(carpeta))
            .env("GIT_CONFIG_GLOBAL", self.carpeta.path().join("configuracion"))
            .args(argumentos);
        orden
    }

    /// Lo que diría Git en una terminal.
    fn a_mano(&self, carpeta: &str, argumentos: &[&str]) -> String {
        let salida = self.orden(carpeta, argumentos).output().unwrap();
        let texto = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert!(salida.status.success(), "{argumentos:?}: {}", texto(&salida.stderr));
        texto(&salida.stdout)
    }

    fn con_historial() -> Self {
        let caso = caso();
        caso.git.iniciar(&caso.ruta("")).unwrap();
        caso.escribir("a.py", "a\nb\nc\n");
        caso.escribir("viejo.py", "x\ny\nz\n");
        caso.escribir("fuera.py", "1\n");
        caso.confirmar("Primera");
        caso
    }
}

/// Las dos letras y la ruta que da `git status --short`.
fn en_corto(estado: &EstadoGit) -> Vec<String> {
    let letra = |clase: Option<ClaseCambio>| match clase {
        None => ' ',
        Some(ClaseCambio::Modificado) => 'M',
        Some(ClaseCambio::Agregado) => 'A',
        Some(ClaseCambio::Eliminado) => 'D',
        Some(ClaseCambio::Renombrado) => 'R',
        Some(ClaseCambio::Copiado) => 'C',
        Some(ClaseCambio::Tipo) => 'T',
        Some(ClaseCambio::SinSeguir) => '?',
    };
    let linea = |c: &CambioGit| {
        let pendiente = letra(c.pendiente);
        let preparado = if pendiente == '?' { '?' } else { letra(c.preparado) };
        format!("{preparado}{pendiente} {}", c.ruta)
    };
    let mut lineas: Vec<_> = estado.cambios.iter().map(linea).collect();
    lineas.sort();
    lineas
}

fn causa(resultado: Result<(), FalloGit>) -> CausaGit {
    match resultado {
        Err(FalloGit::Error { causa, .. }) => causa,
        otro => panic!("{otro:?}"),
    }
}

#[test]
fn ve_lo_mismo_que_git_status() {
    let caso = caso();
    assert_eq!(caso.git.leer(&caso.ruta("")).unwrap(), HalladoGit::SinRepositorio);
    let sin_git = Git::nuevo(Lugares::default()).leer(&caso.ruta(""));
    assert_eq!(sin_git.unwrap(), HalladoGit::SinGit);

    let caso = Caso::con_historial();
    let (repositorio, limpio) = caso.leer();
    assert_eq!((limpio.rama.as_deref(), limpio.cambios.len()), (Some("main"), 0));
    assert_eq!(repositorio.raiz, caso.ruta(""));

    caso.escribir("a.py", "a\nB\nc\n");
    caso.hacer(OrdenGit::Preparar(vec!["a.py".into()])).unwrap();
    caso.escribir("a.py", "a\nB\nC\n");
    fs::rename(caso.ruta("viejo.py"), caso.ruta("nuevo.py")).unwrap();
    caso.hacer(OrdenGit::Preparar(vec!["viejo.py".into(), "nuevo.py".into()])).unwrap();
    fs::remove_file(caso.ruta("fuera.py")).unwrap();
    caso.escribir("sub carpeta/ñ [1] 'x'.py", "1");
    let (_, estado) = caso.leer();
    let texto = caso.a_mano("p", &["status", "--short", "-z", "-uall"]);
    let mut suyas = vec![];
    let mut partes = texto.split('\0').filter(|p| !p.is_empty());
    while let Some(parte) = partes.next() {
        suyas.push(parte.to_owned());
        if parte.starts_with('R') {
            partes.next();
        }
    }
    suyas.sort();
    assert_eq!(en_corto(&estado), suyas);
    assert_eq!(suyas, [" D fuera.py", "?? sub carpeta/ñ [1] 'x'.py", "MM a.py", "R  nuevo.py"]);
    let nuevo = estado.cambios.iter().find(|c| c.ruta == "nuevo.py").unwrap();
    assert_eq!(nuevo.anterior.as_deref(), Some("viejo.py"));

    // Desde una carpeta de dentro es el mismo repositorio.
    let desde_dentro = caso.git.leer(&caso.ruta("sub carpeta")).unwrap();
    assert_eq!(desde_dentro, HalladoGit::Hallado(repositorio, estado));
}

#[test]
fn enseña_cada_diferencia() {
    let caso = Caso::con_historial();
    caso.escribir("a.py", "a\nB\nc\n");
    caso.hacer(OrdenGit::Preparar(vec!["a.py".into()])).unwrap();
    caso.escribir("a.py", "a\nB\nC\n");
    caso.escribir("ñ.py", "nuevo\n");
    let (repositorio, estado) = caso.leer();
    let diferencias = |ruta: &str, preparado| {
        let cambio = estado.cambios.iter().find(|c| c.ruta == ruta).unwrap();
        caso.git.diferencias(&repositorio, cambio, preparado).unwrap()
    };
    let preparado = diferencias("a.py", true);
    assert!(preparado.contains("-b\n+B\n c\n"), "{preparado}");
    let pendiente = diferencias("a.py", false);
    assert!(pendiente.contains(" a\n B\n-c\n+C\n"), "{pendiente}");
    let nuevo = diferencias("ñ.py", false);
    assert!(nuevo.contains("+++ b/ñ.py") && nuevo.contains("+nuevo\n"), "{nuevo}");
}

#[test]
fn prepara_confirma_y_corrige() {
    let caso = caso();
    caso.git.iniciar(&caso.ruta("")).unwrap();
    // Antes de la primera confirmación también se puede dejar de preparar.
    caso.escribir("[x].py", "1");
    caso.escribir("b.py", "1");
    caso.hacer(OrdenGit::PrepararTodo).unwrap();
    caso.hacer(OrdenGit::NoPreparar(vec!["b.py".into()])).unwrap();
    assert_eq!(en_corto(&caso.leer().1).last().unwrap(), "A  [x].py");
    let mensaje = "Título con ñ y \"comillas\"\n\n# no es un comentario".to_owned();
    caso.hacer(OrdenGit::Confirmar { mensaje: mensaje.clone(), enmendar: false }).unwrap();
    let repositorio = caso.leer().0;
    assert_eq!(caso.git.ultimo_mensaje(&repositorio).unwrap(), mensaje);
    caso.hacer(OrdenGit::Confirmar { mensaje: "Otro".into(), enmendar: true }).unwrap();
    assert_eq!(caso.a_mano("p", &["log", "--format=%s"]).trim(), "Otro");

    caso.escribir("[x].py", "2");
    caso.hacer(OrdenGit::Restaurar(vec!["[x].py".into()])).unwrap();
    assert_eq!(fs::read_to_string(caso.ruta("[x].py")).unwrap(), "1");
}

#[test]
fn pide_la_identidad_si_falta() {
    let caso = Caso::con_historial();
    let configuracion = caso.carpeta.path().join("configuracion");
    fs::write(&configuracion, "[user]\nuseConfigOnly = true\n").unwrap();
    let repositorio = caso.leer().0;
    assert!(!caso.git.hay_identidad(&repositorio));
    caso.escribir("a.py", "2");
    caso.hacer(OrdenGit::PrepararTodo).unwrap();
    let confirmar = || OrdenGit::Confirmar { mensaje: "x".into(), enmendar: false };
    assert_eq!(causa(caso.hacer(confirmar())), CausaGit::SinIdentidad);
    let (nombre, correo) = ("Ana Ñ".to_owned(), "ana@ejemplo.test".to_owned());
    caso.hacer(OrdenGit::Identificar { nombre, correo }).unwrap();
    assert!(caso.git.hay_identidad(&repositorio));
    caso.hacer(confirmar()).unwrap();
    let autor = caso.a_mano("p", &["log", "-1", "--format=%an <%ae>"]);
    assert_eq!(autor.trim(), "Ana Ñ <ana@ejemplo.test>");
}

#[test]
fn cambia_de_rama_y_no_pisa_lo_que_hay() {
    let caso = Caso::con_historial();
    caso.hacer(OrdenGit::CrearRama("función/uno".into())).unwrap();
    caso.escribir("a.py", "otra\n");
    caso.confirmar("En la rama");
    caso.hacer(OrdenGit::CambiarRama("main".into())).unwrap();
    assert_eq!(fs::read_to_string(caso.ruta("a.py")).unwrap(), "a\nb\nc\n");
    let ramas = caso.git.ramas(&caso.leer().0).unwrap();
    let ramas: Vec<_> = ramas.iter().map(|r| (r.nombre.as_str(), r.actual)).collect();
    assert!(ramas.contains(&("main", true)) && ramas.contains(&("función/uno", false)));

    caso.escribir("a.py", "sin confirmar\n");
    let cambiar = caso.hacer(OrdenGit::CambiarRama("función/uno".into()));
    assert_eq!(causa(cambiar), CausaGit::Pisaria);
    assert_eq!(fs::read_to_string(caso.ruta("a.py")).unwrap(), "sin confirmar\n");
}

#[test]
fn un_conflicto_se_resuelve_o_se_abandona() {
    let caso = Caso::con_historial();
    caso.hacer(OrdenGit::CrearRama("otra".into())).unwrap();
    caso.escribir("a.py", "a\nOTRA\nc\n");
    caso.confirmar("Otra");
    caso.hacer(OrdenGit::CambiarRama("main".into())).unwrap();
    caso.escribir("a.py", "a\nMIA\nc\n");
    caso.confirmar("Mía");
    let fusionar = || {
        // Termina con error por el conflicto.
        caso.orden("p", &["merge", "otra"]).output().unwrap();
        caso.leer().1
    };
    let estado = fusionar();
    assert_eq!(estado.operacion, Some(OperacionGit::Fusion));
    assert_eq!(estado.conflictos().map(|c| c.ruta.as_str()).collect::<Vec<_>>(), ["a.py"]);
    caso.hacer(OrdenGit::Abandonar(OperacionGit::Fusion)).unwrap();
    assert_eq!(caso.leer().1.operacion, None);

    fusionar();
    caso.escribir("a.py", "a\nAMBAS\nc\n");
    caso.hacer(OrdenGit::Preparar(vec!["a.py".into()])).unwrap();
    caso.hacer(OrdenGit::Confirmar { mensaje: "Unión".into(), enmendar: false }).unwrap();
    let (_, estado) = caso.leer();
    assert_eq!((estado.operacion, estado.cambios.len()), (None, 0));
}

#[test]
fn envia_y_recibe_de_un_servidor() {
    let caso = Caso::con_historial();
    caso.a_mano("", &["init", "--bare", "servidor.git"]);
    let servidor = caso.carpeta.path().join("servidor.git").to_string_lossy().into_owned();
    caso.hacer(OrdenGit::AgregarRemoto(servidor.clone())).unwrap();
    assert_eq!(caso.leer().1.remotos, ["origin"]);
    caso.hacer(OrdenGit::Publicar { remoto: "origin".into() }).unwrap();
    assert_eq!(caso.leer().1.remota.as_deref(), Some("origin/main"));

    // Otra persona envía algo.
    caso.a_mano("", &["clone", "--quiet", &servidor, "otra"]);
    let otra = |texto: &str| {
        fs::write(caso.carpeta.path().join("otra/fuera.py"), texto).unwrap();
        caso.a_mano("otra", &["commit", "-qam", texto]);
        caso.a_mano("otra", &["push", "-q"]);
    };
    otra("2\n");
    caso.escribir("a.py", "mio\n");
    caso.confirmar("Mío");
    assert_eq!(causa(caso.hacer(OrdenGit::Enviar)), CausaGit::Rechazado);
    caso.hacer(OrdenGit::Consultar).unwrap();
    let (_, estado) = caso.leer();
    assert_eq!((estado.delante, estado.detras), (1, 1));
    caso.a_mano("p", &["config", "pull.ff", "only"]);
    assert_eq!(causa(caso.hacer(OrdenGit::Recibir(None))), CausaGit::Divergente);
    caso.hacer(OrdenGit::Recibir(Some(Union::CambioDeBase))).unwrap();
    assert_eq!(fs::read_to_string(caso.ruta("fuera.py")).unwrap(), "2\n");
    caso.hacer(OrdenGit::Enviar).unwrap();
    let (_, estado) = caso.leer();
    assert_eq!((estado.delante, estado.detras), (0, 0));

    // Una rama que solo está en el servidor.
    caso.a_mano("otra", &["pull", "-q"]);
    caso.a_mano("otra", &["switch", "-qc", "suya"]);
    caso.a_mano("otra", &["push", "-qu", "origin", "suya"]);
    caso.hacer(OrdenGit::Consultar).unwrap();
    let ramas = caso.git.ramas(&caso.leer().0).unwrap();
    assert!(ramas.iter().any(|r| r.remota && r.nombre == "origin/suya"), "{ramas:?}");
    caso.hacer(OrdenGit::SeguirRama("origin/suya".into())).unwrap();
    let (_, estado) = caso.leer();
    assert_eq!(estado.rama.as_deref(), Some("suya"));
    assert_eq!(estado.remota.as_deref(), Some("origin/suya"));
}
