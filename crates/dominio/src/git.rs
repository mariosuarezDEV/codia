//! Estado de un repositorio de Git tal como se le enseña al usuario.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaseCambio {
    Modificado,
    Agregado,
    Eliminado,
    Renombrado,
    Copiado,
    /// Un archivo normal pasó a ser un enlace, o al revés.
    Tipo,
    SinSeguir,
}

/// Lo que cambió en un archivo. Las rutas son relativas al repositorio y se separan con `/`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CambioGit {
    pub ruta: String,
    /// Cómo se llamaba, si cambió de nombre.
    pub anterior: Option<String>,
    /// Lo que entrará en la próxima confirmación.
    pub preparado: Option<ClaseCambio>,
    pub pendiente: Option<ClaseCambio>,
    pub conflicto: bool,
    /// Es otro repositorio dentro de este.
    pub submodulo: bool,
}

impl CambioGit {
    /// Todas las rutas que hay que indicarle a Git para tratar este cambio entero.
    pub fn rutas(&self) -> Vec<String> {
        self.anterior.iter().chain([&self.ruta]).cloned().collect()
    }
}

/// Trabajo de Git que quedó a medias, normalmente por un conflicto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperacionGit {
    Fusion,
    CambioDeBase,
    Seleccion,
    Reversion,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EstadoGit {
    /// `None` si no se está en ninguna rama.
    pub rama: Option<String>,
    /// `None` si todavía no hay ninguna confirmación.
    pub confirmacion: Option<String>,
    /// Rama del servidor con la que se compara, como `origin/main`.
    pub remota: Option<String>,
    /// Confirmaciones que el servidor no tiene.
    pub delante: usize,
    /// Confirmaciones del servidor que faltan aquí.
    pub detras: usize,
    pub remotos: Vec<String>,
    pub operacion: Option<OperacionGit>,
    pub cambios: Vec<CambioGit>,
}

impl EstadoGit {
    pub fn conflictos(&self) -> impl Iterator<Item = &CambioGit> {
        self.cambios.iter().filter(|c| c.conflicto)
    }

    pub fn preparados(&self) -> impl Iterator<Item = &CambioGit> {
        self.cambios.iter().filter(|c| !c.conflicto && c.preparado.is_some())
    }

    pub fn pendientes(&self) -> impl Iterator<Item = &CambioGit> {
        self.cambios.iter().filter(|c| !c.conflicto && c.pendiente.is_some())
    }

    /// Servidor al que se publica una rama nueva.
    pub fn remoto_habitual(&self) -> Option<&str> {
        let origen = self.remotos.iter().find(|r| *r == "origin");
        origen.or_else(|| self.remotos.first()).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RamaGit {
    /// Con el servidor delante si es remota, como `origin/main`.
    pub nombre: String,
    pub remota: bool,
    pub actual: bool,
}

/// Si un texto conserva alguna marca de las que Git pone en un conflicto.
pub fn quedan_marcas(texto: &str) -> bool {
    texto.lines().any(|linea| linea.starts_with("<<<<<<< ") || linea.starts_with(">>>>>>> "))
}

/// Si una dirección de un servidor lleva dentro una contraseña, que quedaría a la vista.
pub fn lleva_contraseña(direccion: &str) -> bool {
    let resto = direccion.split_once("://").map(|(_, resto)| resto);
    let usuario = resto.and_then(|r| r.split('/').next()?.rsplit_once('@')).map(|(u, _)| u);
    usuario.is_some_and(|u| u.contains(':'))
}

/// Si Git admitiría ese nombre para una rama.
pub fn es_nombre_de_rama(nombre: &str) -> bool {
    let prohibido =
        |c: char| c.is_control() || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\');
    // Windows guarda cada rama como un archivo.
    let en_windows = |c: char| matches!(c, '"' | '<' | '>' | '|');
    !nombre.is_empty()
        && nombre != "@"
        && nombre != "HEAD"
        && !nombre.starts_with('-')
        && !nombre.ends_with('.')
        && !nombre.contains("..")
        && !nombre.contains("@{")
        && !nombre.contains(|c| prohibido(c) || en_windows(c))
        && nombre
            .split('/')
            .all(|parte| !parte.is_empty() && !parte.starts_with('.') && !parte.ends_with(".lock"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn separa_lo_preparado_de_lo_pendiente() {
        let cambio = |ruta: &str, preparado, pendiente, conflicto| CambioGit {
            ruta: ruta.into(),
            preparado,
            pendiente,
            conflicto,
            ..Default::default()
        };
        let modificado = Some(ClaseCambio::Modificado);
        let mut estado = EstadoGit {
            cambios: vec![
                cambio("ambos", modificado, modificado, false),
                cambio("listo", modificado, None, false),
                cambio("nuevo", None, Some(ClaseCambio::SinSeguir), false),
                cambio("choca", modificado, modificado, true),
            ],
            ..Default::default()
        };
        let rutas = |i: &mut dyn Iterator<Item = &CambioGit>| {
            i.map(|c| c.ruta.clone()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(rutas(&mut estado.preparados()), "ambos listo");
        assert_eq!(rutas(&mut estado.pendientes()), "ambos nuevo");
        assert_eq!(rutas(&mut estado.conflictos()), "choca");
        estado.cambios[1].anterior = Some("antes".into());
        assert_eq!(estado.cambios[1].rutas(), ["antes", "listo"]);

        assert_eq!(estado.remoto_habitual(), None);
        estado.remotos = vec!["copia".into(), "origin".into()];
        assert_eq!(estado.remoto_habitual(), Some("origin"));
        estado.remotos.pop();
        assert_eq!(estado.remoto_habitual(), Some("copia"));
    }

    #[test]
    fn reconoce_marcas_y_contraseñas() {
        assert!(quedan_marcas("a\n<<<<<<< HEAD\nb") && quedan_marcas(">>>>>>> otra"));
        assert!(!quedan_marcas("=======\n<<<<<<<<\n  >>>>>>> x"));
        assert!(lleva_contraseña("https://ana:secreto@ejemplo.test/r.git"));
        for sana in ["https://ana@ejemplo.test/r.git", "git@ejemplo.test:r.git", r"C:\r.git"] {
            assert!(!lleva_contraseña(sana), "{sana}");
        }
        assert!(!lleva_contraseña("https://ejemplo.test:8443/a@b:c"));
    }

    #[test]
    fn reconoce_nombres_de_rama() {
        for bueno in ["main", "función/ñandú", "v1.2", "a-b_c", "a@b"] {
            assert!(es_nombre_de_rama(bueno), "{bueno}");
        }
        let malos = "|-x|a b|a..b|a~1|a:b|a/|/a|a//b|.a|a/.b|a.lock|a.|@|a@{1}|a\\b|HEAD|a\"b";
        for malo in malos.split('|') {
            assert!(!es_nombre_de_rama(malo), "{malo}");
        }
    }
}
