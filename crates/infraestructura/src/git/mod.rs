//! Único lugar que conoce la línea de comandos y la salida de Git.

mod estado;
mod fallos;
#[cfg(test)]
mod pruebas;

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use codia_aplicacion::{
    Cancelacion, ControlVersiones, FalloGit, HalladoGit, OrdenGit, Repositorio, Union,
};
use codia_dominio::{CambioGit, ClaseCambio, EstadoGit, OperacionGit, RamaGit};

use crate::{
    Lugares,
    proceso::{self, Salida},
};

/// Con archivos más grandes solo se enseña lo que rodea a cada cambio.
const ENTERO_HASTA: u64 = 512 * 1024;

/// Lo que otra herramienta pudo dejar en el entorno y haría trabajar en otro repositorio.
const AJENAS: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_EXTERNAL_DIFF",
];

pub struct Git {
    lugares: Lugares,
    /// Variables de más, para que las pruebas no usen la configuración del usuario.
    variables: Vec<(&'static str, OsString)>,
}

impl Git {
    pub fn nuevo(lugares: Lugares) -> Self {
        Self { lugares, variables: vec![] }
    }

    /// Lee y escribe la configuración del usuario en otro archivo.
    pub fn con_configuracion(mut self, archivo: PathBuf) -> Self {
        self.variables.push(("GIT_CONFIG_GLOBAL", archivo.into()));
        self
    }

    fn llamar(
        &self,
        git: &Path,
        carpeta: &Path,
        argumentos: &[&str],
        entrada: Option<String>,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<Salida, FalloGit> {
        let mut orden = proceso::preparar(git);
        for variable in AJENAS {
            orden.env_remove(variable);
        }
        orden
            .current_dir(carpeta)
            // Los nombres de archivo se toman tal cual, aunque lleven `*` o `:`.
            .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
            .args(argumentos)
            // Los mensajes en inglés permiten reconocer qué pasó.
            .env("LC_ALL", "C.UTF-8")
            // No hay una terminal donde contestar: las credenciales las pide su propio programa.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .envs(self.variables.iter().map(|(clave, valor)| (clave, valor)));
        proceso::esperar(orden, entrada, avisar, cancelacion).map_err(|fallo| match fallo {
            proceso::Fallo::Cancelado => FalloGit::Cancelado,
            proceso::Fallo::Sistema(error) => fallos::desconocido(error.to_string()),
        })
    }

    /// Pregunta algo sin cambiar nada. No bloquea el repositorio a otros programas.
    fn consultar(
        &self,
        git: &Path,
        carpeta: &Path,
        argumentos: &[&str],
    ) -> Result<Salida, FalloGit> {
        let mut todos = vec!["--no-optional-locks"];
        todos.extend(argumentos);
        self.llamar(git, carpeta, &todos, None, &|_| (), &Cancelacion::default())
    }

    fn leer_texto(
        &self,
        repositorio: &Repositorio,
        argumentos: &[&str],
    ) -> Result<String, FalloGit> {
        let salida = self.consultar(&repositorio.git, &repositorio.raiz, argumentos)?;
        fallos::comprobar(salida).map(|s| s.texto)
    }

    fn buscar(&self, git: PathBuf, carpeta: &Path) -> Result<Option<Repositorio>, FalloGit> {
        let argumentos =
            ["rev-parse", "--is-inside-work-tree", "--absolute-git-dir", "--show-prefix"];
        let salida = self.consultar(&git, carpeta, &argumentos)?;
        if salida.codigo != Some(0) && salida.errores.contains("not a git repository") {
            return Ok(None);
        }
        let salida = fallos::comprobar(salida)?;
        let mut lineas = salida.texto.lines();
        let (dentro, interna) = (lineas.next(), lineas.next().unwrap_or_default());
        if dentro != Some("true") {
            return Ok(None);
        }
        // Se sube desde la carpeta en vez de preguntar la raíz: así las rutas se escriben igual
        // que las del proyecto, aunque Windows tenga otra forma de nombrarlas.
        let niveles = lineas.next().unwrap_or_default().split('/').filter(|p| !p.is_empty());
        let raiz = carpeta.ancestors().nth(niveles.count()).unwrap_or(carpeta).to_owned();
        Ok(Some(Repositorio { git, raiz, interna: interna.replace('/', "\\").into() }))
    }

    /// Opción para que SSH no espere una respuesta que nadie puede escribir.
    fn ssh_sin_preguntas(&self, repositorio: &Repositorio) -> Option<String> {
        if std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() {
            return None;
        }
        let propio = self.leer_texto(repositorio, &["config", "core.sshCommand"]);
        let propio = propio.map(|p| p.trim().to_owned()).unwrap_or_default();
        let programa = if propio.is_empty() { "ssh" } else { &propio };
        // Otros programas, como plink, no entienden esa opción.
        let sin_comillas = programa.trim_end_matches(['"', '\'']).to_lowercase();
        let es_ssh = ["ssh", "ssh.exe"].iter().any(|fin| {
            let resto = sin_comillas.strip_suffix(fin);
            resto.is_some_and(|r| r.is_empty() || r.ends_with(['/', '\\']))
        });
        es_ssh.then(|| format!("core.sshCommand={programa} -oBatchMode=yes"))
    }
}

fn operacion(interna: &Path) -> Option<OperacionGit> {
    let hay = |nombre: &str| interna.join(nombre).exists();
    // Un cambio de base también usa los demás: se mira primero.
    if hay("rebase-merge") || hay("rebase-apply") {
        Some(OperacionGit::CambioDeBase)
    } else if hay("MERGE_HEAD") {
        Some(OperacionGit::Fusion)
    } else if hay("CHERRY_PICK_HEAD") {
        Some(OperacionGit::Seleccion)
    } else if hay("REVERT_HEAD") {
        Some(OperacionGit::Reversion)
    } else {
        None
    }
}

fn nombre_de(operacion: OperacionGit) -> &'static str {
    match operacion {
        OperacionGit::Fusion => "merge",
        OperacionGit::CambioDeBase => "rebase",
        OperacionGit::Seleccion => "cherry-pick",
        OperacionGit::Reversion => "revert",
    }
}

/// Argumentos y entrada de una orden. Las rutas van por la entrada: así caben todas.
fn traducir(orden: &OrdenGit) -> (Vec<&str>, Option<String>) {
    let con_rutas = |orden: &[&'static str], rutas: &[String]| {
        let mut argumentos = orden.to_vec();
        argumentos.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        (argumentos, Some(rutas.join("\0")))
    };
    let sola = |argumentos: &[&'static str]| (argumentos.to_vec(), None);
    match orden {
        OrdenGit::Preparar(rutas) => con_rutas(&["add", "--all"], rutas),
        OrdenGit::PrepararTodo => sola(&["add", "--all"]),
        OrdenGit::NoPreparar(rutas) => con_rutas(&["reset", "--quiet"], rutas),
        OrdenGit::Restaurar(rutas) => con_rutas(&["restore", "--worktree"], rutas),
        OrdenGit::Confirmar { mensaje, enmendar } => {
            let mut argumentos = vec!["commit", "--file=-"];
            if *enmendar {
                argumentos.push("--amend");
            }
            (argumentos, Some(mensaje.clone()))
        }
        OrdenGit::CambiarRama(rama) => (vec!["switch", "--no-guess", rama], None),
        OrdenGit::SeguirRama(rama) => (vec!["switch", "--track", rama], None),
        OrdenGit::CrearRama(rama) => (vec!["switch", "--create", rama], None),
        OrdenGit::Consultar => sola(&["fetch", "--prune"]),
        OrdenGit::Recibir(None) => sola(&["pull"]),
        OrdenGit::Recibir(Some(Union::Fusion)) => sola(&["pull", "--no-rebase", "--no-ff"]),
        OrdenGit::Recibir(Some(Union::CambioDeBase)) => sola(&["pull", "--rebase"]),
        OrdenGit::Enviar => sola(&["push"]),
        OrdenGit::Publicar { remoto } => {
            (vec!["push", "--set-upstream", "--", remoto, "HEAD"], None)
        }
        OrdenGit::AgregarRemoto(direccion) => {
            (vec!["remote", "add", "--", "origin", direccion], None)
        }
        // Son dos órdenes: las reparte `ejecutar`.
        OrdenGit::Identificar { nombre, .. } => {
            (vec!["config", "--global", "user.name", nombre], None)
        }
        OrdenGit::Abandonar(operacion) => (vec![nombre_de(*operacion), "--abort"], None),
        OrdenGit::Continuar(operacion) => (vec![nombre_de(*operacion), "--continue"], None),
    }
}

impl ControlVersiones for Git {
    fn leer(&self, carpeta: &Path) -> Result<HalladoGit, FalloGit> {
        let Some(git) = self.lugares.candidatos("git", None).next() else {
            return Ok(HalladoGit::SinGit);
        };
        let Some(repositorio) = self.buscar(git, carpeta)? else {
            return Ok(HalladoGit::SinRepositorio);
        };
        let texto = self.leer_texto(
            &repositorio,
            &["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"],
        )?;
        let remotos = self.leer_texto(&repositorio, &["remote"])?;
        let estado = EstadoGit {
            remotos: remotos.lines().map(str::to_owned).collect(),
            operacion: operacion(&repositorio.interna),
            ..estado::leer(&texto)
        };
        Ok(HalladoGit::Hallado(repositorio, estado))
    }

    fn iniciar(&self, carpeta: &Path) -> Result<(), FalloGit> {
        let git = self.lugares.candidatos("git", None).next();
        let git = git.ok_or_else(|| fallos::desconocido(String::new()))?;
        let salida =
            self.llamar(&git, carpeta, &["init"], None, &|_| (), &Cancelacion::default())?;
        fallos::comprobar(salida).map(|_| ())
    }

    fn ramas(&self, repositorio: &Repositorio) -> Result<Vec<RamaGit>, FalloGit> {
        let texto = self.leer_texto(
            repositorio,
            &[
                "for-each-ref",
                "--sort=-committerdate",
                // La última parte solo la tienen los nombres que apuntan a otra rama.
                "--format=%(HEAD)%00%(refname)%00%(symref)",
                "refs/heads",
                "refs/remotes",
            ],
        )?;
        let leer = |linea: &str| {
            let mut partes = linea.split('\0');
            let (actual, referencia) = (partes.next()? == "*", partes.next()?);
            if partes.next().is_some_and(|otra| !otra.is_empty()) {
                return None;
            }
            let local = referencia.strip_prefix("refs/heads/");
            let nombre = local.or_else(|| referencia.strip_prefix("refs/remotes/"))?.to_owned();
            Some(RamaGit { nombre, remota: local.is_none(), actual })
        };
        Ok(texto.lines().filter_map(leer).collect())
    }

    fn diferencias(
        &self,
        repositorio: &Repositorio,
        cambio: &CambioGit,
        preparado: bool,
    ) -> Result<String, FalloGit> {
        let largo = fs::metadata(repositorio.en_disco(&cambio.ruta)).map_or(0, |m| m.len());
        let contexto = if largo > ENTERO_HASTA { "--unified=3" } else { "--unified=1000000" };
        // Sin programas externos: lo que se ve es lo que Git guarda.
        let mut argumentos = vec!["diff", "--no-color", "--no-ext-diff", "--no-textconv", contexto];
        let sin_seguir = !preparado && cambio.pendiente == Some(ClaseCambio::SinSeguir);
        let rutas = cambio.rutas();
        if sin_seguir {
            argumentos.extend(["--no-index", "--", "/dev/null", &cambio.ruta]);
        } else {
            if preparado {
                argumentos.push("--cached");
            }
            argumentos.extend(["--find-renames", "--"]);
            argumentos.extend(rutas.iter().map(String::as_str));
        }
        let salida = self.consultar(&repositorio.git, &repositorio.raiz, &argumentos)?;
        // Al comparar dos archivos sueltos, 1 significa que son distintos.
        if sin_seguir && salida.codigo == Some(1) {
            return Ok(salida.texto);
        }
        fallos::comprobar(salida).map(|s| s.texto)
    }

    fn ultimo_mensaje(&self, repositorio: &Repositorio) -> Result<String, FalloGit> {
        let texto = self.leer_texto(repositorio, &["log", "-1", "--format=%B"])?;
        Ok(texto.trim_end().to_owned())
    }

    fn hay_identidad(&self, repositorio: &Repositorio) -> bool {
        // Es lo que Git comprueba al confirmar: configuración, variables y archivos incluidos.
        self.leer_texto(repositorio, &["var", "GIT_COMMITTER_IDENT"]).is_ok()
            && self.leer_texto(repositorio, &["var", "GIT_AUTHOR_IDENT"]).is_ok()
    }

    fn ejecutar(
        &self,
        repositorio: &Repositorio,
        orden: &OrdenGit,
        avisar: &dyn Fn(&str),
        cancelacion: &Cancelacion,
    ) -> Result<(), FalloGit> {
        let (argumentos, entrada) = traducir(orden);
        let con_servidor = matches!(
            orden,
            OrdenGit::Consultar
                | OrdenGit::Recibir(_)
                | OrdenGit::Enviar
                | OrdenGit::Publicar { .. }
        );
        let ssh = con_servidor.then(|| self.ssh_sin_preguntas(repositorio)).flatten();
        let mut todos = vec![];
        if let Some(ssh) = &ssh {
            todos.extend(["-c", ssh.as_str()]);
        }
        todos.extend(argumentos);
        let llamar = |argumentos: &[&str], entrada| {
            let Repositorio { git, raiz, .. } = repositorio;
            self.llamar(git, raiz, argumentos, entrada, avisar, cancelacion)
                .and_then(fallos::comprobar)
        };
        llamar(&todos, entrada)?;
        if let OrdenGit::Identificar { correo, .. } = orden {
            llamar(&["config", "--global", "user.email", correo], None)?;
        }
        Ok(())
    }
}
