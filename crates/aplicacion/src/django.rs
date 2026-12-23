//! Reconoce un proyecto de Django leyendo sus archivos. No ejecuta nada.

use std::path::{Path, PathBuf};

use codia_dominio::{INTEGRACIONES, modulo_de_ajustes, nombre_de_app, textos_de};

use crate::{ArchivosProyecto, Buscador, Cancelacion};

pub const MANAGE: &str = "manage.py";
pub const INSTALADAS: &str = "INSTALLED_APPS";
/// Ningún archivo de ajustes escrito a mano se acerca a esto.
const MAXIMO: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDjango {
    /// Con el que se la nombra en los ajustes, por ejemplo `web.blog`.
    pub nombre: String,
    pub carpeta: PathBuf,
    pub instalada: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProyectoDjango {
    /// `core.settings`, si `manage.py` lo dice.
    pub modulo: Option<String>,
    /// El archivo donde está escrita la lista de aplicaciones.
    pub ajustes: Option<PathBuf>,
    pub apps: Vec<AppDjango>,
    /// Paquetes que ya tienen en los ajustes lo que necesitan.
    pub configurados: Vec<&'static str>,
    /// Ya define la aplicación de Celery.
    pub con_celery: bool,
}

impl ProyectoDjango {
    /// Paquete principal: `core` en `core.settings`.
    pub fn paquete(&self) -> Option<&str> {
        self.modulo.as_deref()?.split('.').next()
    }
}

/// `None` si no hay `manage.py` en la raíz.
pub fn leer_django(
    archivos: &dyn ArchivosProyecto,
    buscador: &dyn Buscador,
    raiz: &Path,
) -> Option<ProyectoDjango> {
    let leer = |ruta: &Path| {
        let bytes = archivos.leer(ruta, MAXIMO).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let modulo = modulo_de_ajustes(&leer(&raiz.join(MANAGE))?);
    let candidatos = modulo.as_deref().map_or(vec![], |m| archivos_de_ajustes(archivos, raiz, m));
    let textos: Vec<_> = candidatos.into_iter().filter_map(|r| Some((leer(&r)?, r))).collect();
    let con_lista =
        textos.iter().find_map(|(texto, ruta)| Some((textos_de(texto, INSTALADAS)?, ruta.clone())));
    let (instaladas, ajustes) = con_lista.unzip();
    let instaladas = instaladas.unwrap_or_default();
    let juntos = textos.iter().map(|(texto, _)| texto.as_str()).collect::<Vec<_>>().join("\n");

    let mut apps: Vec<_> = buscador
        .archivos(raiz, &Cancelacion::default())
        .into_iter()
        .filter(|ruta| ruta.file_name().is_some_and(|n| n == "apps.py"))
        .filter_map(|ruta| {
            let nombre = nombre_de_app(&leer(&ruta)?)?;
            // También se la puede nombrar por su configuración: `blog.apps.BlogConfig`.
            let por_configuracion = format!("{nombre}.apps.");
            let instalada =
                instaladas.iter().any(|i| *i == nombre || i.starts_with(&por_configuracion));
            Some(AppDjango { nombre, carpeta: ruta.parent()?.to_owned(), instalada })
        })
        .collect();
    apps.sort_by(|a, b| a.nombre.cmp(&b.nombre));

    let configurados =
        INTEGRACIONES.iter().filter(|i| i.configurada(&juntos)).map(|i| i.paquete).collect();
    let paquete = modulo.as_deref().and_then(|m| m.split('.').next()).map(|p| raiz.join(p));
    let con_celery = paquete.is_some_and(|p| {
        leer(&p.join("celery.py")).is_some()
            || leer(&p.join("__init__.py")).is_some_and(|t| t.contains("celery"))
    });
    Some(ProyectoDjango { modulo, ajustes, apps, configurados, con_celery })
}

/// El módulo y, si los ajustes están repartidos en una carpeta, sus vecinos.
fn archivos_de_ajustes(archivos: &dyn ArchivosProyecto, raiz: &Path, modulo: &str) -> Vec<PathBuf> {
    let base = modulo.split('.').fold(raiz.to_owned(), |ruta, parte| ruta.join(parte));
    let mut rutas = vec![base.with_extension("py"), base.join("__init__.py")];
    let repartidos = [Some(base.as_path()), base.parent()];
    let es_de_ajustes =
        |c: &&Path| *c != raiz && c.file_name().is_some_and(|n| n == "settings" || n == "config");
    for carpeta in repartidos.into_iter().flatten().filter(es_de_ajustes) {
        let vecinos = archivos.listar(carpeta).unwrap_or_default().into_iter().map(|e| e.ruta);
        rutas.extend(vecinos.filter(|r| r.extension().is_some_and(|e| e == "py")));
    }
    let mut unicas: Vec<PathBuf> = vec![];
    for ruta in rutas {
        if !unicas.contains(&ruta) {
            unicas.push(ruta);
        }
    }
    unicas
}
