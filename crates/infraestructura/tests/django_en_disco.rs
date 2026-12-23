//! Reconoce proyectos de Django con distintas formas de repartir los ajustes.

use std::fs;

use codia_aplicacion::{ProyectoDjango, leer_django};
use codia_infraestructura::{ArchivosEnDisco, BuscadorEnDisco};

fn leer(archivos: &[(&str, &str)]) -> (tempfile::TempDir, Option<ProyectoDjango>) {
    let raiz = tempfile::tempdir().unwrap();
    for (ruta, texto) in archivos {
        let ruta = raiz.path().join(ruta);
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(ruta, texto).unwrap();
    }
    let leido = leer_django(&ArchivosEnDisco, &BuscadorEnDisco, raiz.path());
    (raiz, leido)
}

#[test]
fn encuentra_ajustes_apps_y_celery() {
    let (raiz, leido) = leer(&[
        ("manage.py", "os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')"),
        ("core/__init__.py", ""),
        ("core/settings.py", "INSTALLED_APPS = ['rest_framework', 'blog.apps.BlogConfig']\n"),
        ("blog/apps.py", "class C(AppConfig):\n    name = 'blog'\n"),
        ("web/tienda/apps.py", "class C(AppConfig):\n    name = 'web.tienda'\n"),
    ]);
    let leido = leido.unwrap();
    assert_eq!(leido.paquete(), Some("core"));
    assert_eq!(leido.ajustes, Some(raiz.path().join("core").join("settings.py")));
    let apps: Vec<_> = leido.apps.iter().map(|a| (a.nombre.as_str(), a.instalada)).collect();
    assert_eq!(apps, [("blog", true), ("web.tienda", false)]);
    assert_eq!(leido.configurados, ["djangorestframework"]);
    assert!(!leido.con_celery);
}

#[test]
fn entiende_los_ajustes_repartidos() {
    let (raiz, leido) = leer(&[
        ("manage.py", "os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings.dev')"),
        ("core/settings/dev.py", "from .base import *\nDEBUG = True\n"),
        ("core/settings/base.py", "INSTALLED_APPS = ['corsheaders']\n"),
        ("core/celery.py", "app = Celery('core')\n"),
    ]);
    let leido = leido.unwrap();
    assert_eq!(leido.ajustes, Some(raiz.path().join("core/settings").join("base.py")));
    assert!(leido.con_celery);
}

#[test]
fn sin_manage_no_es_de_django() {
    assert_eq!(leer(&[("web/manage.py", ""), ("main.py", "")]).1, None);
}
