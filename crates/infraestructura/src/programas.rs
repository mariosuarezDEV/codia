use std::{
    env::consts::EXE_SUFFIX,
    path::{Path, PathBuf},
};

/// Carpetas donde pueden estar uv y las herramientas que instala, en orden de preferencia.
#[derive(Debug, Clone, Default)]
pub struct Lugares {
    path: Vec<PathBuf>,
    /// Destinos habituales de los instaladores. Permiten detectar lo recién instalado,
    /// cuando el `PATH` de Codia todavía es el antiguo.
    habituales: Vec<PathBuf>,
}

impl Lugares {
    pub fn del_sistema() -> Self {
        let carpeta = |variable| std::env::var_os(variable).map(PathBuf::from);
        let usuario = carpeta("USERPROFILE");
        let path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        let habituales = [
            carpeta("UV_TOOL_BIN_DIR"),
            usuario.as_ref().map(|u| u.join(".local").join("bin")),
            carpeta("LOCALAPPDATA").map(|l| l.join("Microsoft").join("WinGet").join("Links")),
            usuario.as_ref().map(|u| u.join("scoop").join("shims")),
            usuario.as_ref().map(|u| u.join(".cargo").join("bin")),
            carpeta("ProgramFiles").map(|p| p.join("Git").join("cmd")),
            carpeta("LOCALAPPDATA").map(|l| l.join("Programs").join("Git").join("cmd")),
        ];
        let mut habituales: Vec<_> = habituales.into_iter().flatten().collect();
        // WinGet no siempre crea un enlace a lo que instala.
        if let Some(paquetes) =
            carpeta("LOCALAPPDATA").map(|l| l.join("Microsoft").join("WinGet").join("Packages"))
        {
            habituales.extend(que_empiezan_por(&paquetes, "AgileBits.1Password.CLI"));
        }
        Self::en(path, habituales)
    }

    pub fn en(path: Vec<PathBuf>, habituales: Vec<PathBuf>) -> Self {
        Self { path, habituales }
    }

    /// Ejecutables que se pueden probar. La ruta elegida a mano manda; después el `PATH` y
    /// los lugares habituales.
    pub(crate) fn candidatos(
        &self,
        programa: &str,
        elegida: Option<PathBuf>,
    ) -> impl Iterator<Item = PathBuf> {
        let ejecutable = format!("{programa}{EXE_SUFFIX}");
        let del_path = self.path.iter().filter(|c| !pertenece_a_un_proyecto(c));
        let en_carpetas = del_path.chain(&self.habituales).map(move |c| c.join(&ejecutable));
        // Una ruta relativa dependería de la carpeta actual, que puede ser la de un proyecto.
        elegida.into_iter().chain(en_carpetas).filter(|ruta| ruta.is_absolute() && ruta.is_file())
    }
}

fn que_empiezan_por(carpeta: &Path, comienzo: &str) -> Vec<PathBuf> {
    let entradas = std::fs::read_dir(carpeta).into_iter().flatten().flatten();
    entradas
        .filter(|e| e.file_name().to_string_lossy().starts_with(comienzo))
        .map(|e| e.path())
        .collect()
}

/// Un entorno activado agrega al `PATH` carpetas del proyecto, y su contenido no es de fiar.
fn pertenece_a_un_proyecto(carpeta: &Path) -> bool {
    carpeta
        .ancestors()
        .any(|c| c.join("pyproject.toml").is_file() || c.join("pyvenv.cfg").is_file())
}

#[cfg(test)]
mod pruebas {
    use std::fs;

    use super::*;

    const EJECUTABLE: &str = "uv.exe";

    fn con_uv(raiz: &Path, nombre: &str) -> PathBuf {
        let carpeta = raiz.join(nombre);
        fs::create_dir_all(&carpeta).unwrap();
        fs::write(carpeta.join(EJECUTABLE), "").unwrap();
        carpeta
    }

    fn primero(lugares: &Lugares, elegida: Option<PathBuf>) -> Option<PathBuf> {
        lugares.candidatos("uv", elegida).next()
    }

    #[test]
    fn respeta_el_orden_de_busqueda() {
        let raiz = tempfile::tempdir().unwrap();
        let [path, habitual, elegida] =
            ["path", "habitual", "elegida"].map(|n| con_uv(raiz.path(), n));
        let elegida = elegida.join(EJECUTABLE);
        let lugares = Lugares::en(vec![path.clone()], vec![habitual.clone()]);
        assert_eq!(primero(&lugares, Some(elegida.clone())), Some(elegida));
        assert_eq!(primero(&lugares, None), Some(path.join(EJECUTABLE)));

        let sin_path = Lugares::en(vec![raiz.path().join("nada")], vec![habitual.clone()]);
        assert_eq!(primero(&sin_path, None), Some(habitual.join(EJECUTABLE)));
        assert_eq!(primero(&Lugares::default(), None), None);
    }

    #[test]
    fn ignora_un_uv_dentro_del_proyecto_o_en_ruta_relativa() {
        let raiz = tempfile::tempdir().unwrap();
        let falso = con_uv(raiz.path(), "proyecto/.venv/Scripts");
        fs::write(raiz.path().join("proyecto/pyproject.toml"), "").unwrap();
        let bueno = con_uv(raiz.path(), "bueno");
        let lugares =
            Lugares::en(vec![PathBuf::from("."), PathBuf::new(), falso, bueno.clone()], vec![]);
        assert_eq!(primero(&lugares, Some("uv.exe".into())), Some(bueno.join(EJECUTABLE)));
    }
}
