//! Lo que Codia sabe de un proyecto de Django sin ejecutarlo, y los cambios que propone.

use std::ops::Range;

use crate::python_sencillo::{Parte, partes};

/// Módulo de ajustes que nombra `manage.py`, por ejemplo `core.settings`.
pub fn modulo_de_ajustes(manage: &str) -> Option<String> {
    let cadenas: Vec<_> = cadenas(manage).collect();
    let i = cadenas.iter().position(|r| &manage[r.clone()] == "DJANGO_SETTINGS_MODULE")?;
    let modulo = &manage[cadenas.get(i + 1)?.clone()];
    modulo.split('.').all(crate::es_identificador).then(|| modulo.to_owned())
}

/// Nombre completo de una aplicación según su `apps.py`.
pub fn nombre_de_app(apps: &str) -> Option<String> {
    cadenas(apps)
        .find(|r| {
            let antes = apps[..r.start - 1].trim_end();
            antes.strip_suffix('=').is_some_and(|a| {
                let linea = a.rsplit('\n').next().unwrap_or_default();
                linea.trim() == "name"
            })
        })
        .map(|r| apps[r].to_owned())
}

/// Órdenes de `manage.py`, tal como las escribe `manage.py help --commands`.
pub fn ordenes_de(salida: &str) -> Vec<String> {
    let mut ordenes: Vec<_> = salida
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(str::to_owned)
        .collect();
    ordenes.sort();
    ordenes.dedup();
    ordenes
}

fn cadenas(texto: &str) -> impl Iterator<Item = Range<usize>> {
    partes(texto).into_iter().filter_map(|parte| match parte {
        Parte::Cadena { contenido, .. } => Some(contenido),
        Parte::Comentario(_) => None,
    })
}

/// Lista, tupla o diccionario escrito como `NOMBRE = […]`.
struct Coleccion {
    /// Entre los corchetes.
    dentro: Range<usize>,
    cadenas: Vec<Range<usize>>,
    /// Final de lo último que hay dentro, sin contar comentarios. `None` si está vacía.
    ultimo: Option<usize>,
}

fn coleccion(texto: &str, nombre: &str) -> Option<Coleccion> {
    let partes = partes(texto);
    let en_parte = |i: usize| {
        partes.iter().find(|p| {
            let (Parte::Cadena { entera: r, .. } | Parte::Comentario(r)) = p;
            r.contains(&i)
        })
    };
    let abre = texto.match_indices(nombre).find_map(|(i, _)| {
        let al_principio = i == 0 || texto.as_bytes()[i - 1] == b'\n';
        let resto = texto[i + nombre.len()..].trim_start_matches([' ', '\t']);
        // `NOMBRE: list[str] = [` también vale.
        let resto = match resto.strip_prefix(':') {
            Some(anotada) => &anotada[anotada.find('=')?..],
            None => resto,
        };
        let valor = resto.strip_prefix('=')?.trim_start_matches([' ', '\t']);
        let vale = al_principio && valor.starts_with(['[', '(', '{']) && en_parte(i).is_none();
        vale.then(|| texto.len() - valor.len())
    })?;
    let (mut nivel, mut ultimo, mut i) = (0, None, abre);
    while i < texto.len() {
        if let Some(parte) = en_parte(i) {
            match parte {
                Parte::Cadena { entera, .. } => {
                    ultimo = Some(entera.end);
                    i = entera.end;
                }
                Parte::Comentario(rango) => i = rango.end,
            }
            continue;
        }
        let c = texto[i..].chars().next()?;
        match c {
            '[' | '(' | '{' => nivel += 1,
            ']' | ')' | '}' => nivel -= 1,
            _ => {}
        }
        if nivel == 0 {
            let dentro = abre + 1..i;
            let cadenas = partes.iter().filter_map(|p| match p {
                Parte::Cadena { entera, contenido, .. } if dentro.contains(&entera.start) => {
                    Some(contenido.clone())
                }
                _ => None,
            });
            return Some(Coleccion { cadenas: cadenas.collect(), dentro, ultimo });
        }
        if !c.is_whitespace() && i > abre {
            ultimo = Some(i + c.len_utf8());
        }
        i += c.len_utf8();
    }
    None
}

/// Textos de una lista de los ajustes. `None` si no está escrita como una lista.
pub fn textos_de(ajustes: &str, nombre: &str) -> Option<Vec<String>> {
    let hallada = coleccion(ajustes, nombre)?;
    Some(hallada.cadenas.into_iter().map(|r| ajustes[r].to_owned()).collect())
}

/// Agrega un elemento a una lista o un diccionario de los ajustes, con el estilo que ya tiene.
/// `None` si no la encuentra.
pub fn agregar_a(ajustes: &str, nombre: &str, elemento: &str, primero: bool) -> Option<String> {
    let Coleccion { dentro, cadenas, ultimo } = coleccion(ajustes, nombre)?;
    let simples = cadenas.first().is_some_and(|r| ajustes[..r.start].ends_with('\''));
    let elemento = if simples && !elemento.contains('\'') {
        elemento.replace('"', "'")
    } else {
        elemento.to_owned()
    };
    let contenido = &ajustes[dentro.clone()];
    let mut nuevo = ajustes.to_owned();
    let varias_lineas = contenido.contains('\n');
    let sangria = contenido
        .lines()
        .skip(1)
        .find(|l| !l.trim().is_empty())
        .map_or("    ", |l| &l[..l.len() - l.trim_start().len()]);
    let Some(ultimo) = ultimo else {
        // Vacía: se escribe entera. Un comentario que hubiera dentro se conserva.
        nuevo.insert_str(dentro.start, &format!("\n    {elemento},\n"));
        return Some(nuevo);
    };
    if primero {
        let texto = if varias_lineas && contenido.trim_start_matches([' ', '\t']).starts_with('\n')
        {
            format!("\n{sangria}{elemento},")
        } else {
            format!("{elemento}, ")
        };
        nuevo.insert_str(dentro.start, &texto);
        return Some(nuevo);
    }
    let con_coma = ajustes[..ultimo].ends_with(',');
    // El cierre en su propia línea: el elemento va en una nueva, detrás de los comentarios.
    let linea_del_cierre = ajustes[..dentro.end].rfind('\n').map(|i| i + 1);
    match linea_del_cierre.filter(|i| *i > ultimo) {
        Some(inicio) => {
            nuevo.insert_str(inicio, &format!("{sangria}{elemento},\n"));
            if !con_coma {
                nuevo.insert(ultimo, ',');
            }
        }
        None => {
            let separador = if con_coma { " " } else { ", " };
            nuevo.insert_str(ultimo, &format!("{separador}{elemento}"));
        }
    }
    Some(nuevo)
}

/// Algo que un paquete necesita en una lista o un diccionario de los ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insercion {
    pub coleccion: &'static str,
    pub elemento: &'static str,
    /// Texto que, si ya está en los ajustes, significa que el usuario ya lo decidió.
    pub señal: &'static str,
    pub primero: bool,
}

/// Lo que dice la documentación de un paquete que hay que poner en los ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Integracion {
    pub paquete: &'static str,
    pub documentacion: &'static str,
    pub inserciones: &'static [Insercion],
    /// Se agrega al final, con el módulo que necesita importar y la señal de que ya está.
    pub bloque: Option<(&'static str, &'static str, &'static str)>,
    /// Líneas para `urls.py`. Codia las enseña, pero no decide dónde van.
    pub rutas: &'static str,
}

const fn app(elemento: &'static str, señal: &'static str) -> Insercion {
    Insercion { coleccion: "INSTALLED_APPS", elemento, señal, primero: false }
}

const fn intermedio(elemento: &'static str, señal: &'static str) -> Insercion {
    Insercion { coleccion: "MIDDLEWARE", elemento, señal, primero: true }
}

const fn rest(elemento: &'static str, señal: &'static str) -> Insercion {
    Insercion { coleccion: "REST_FRAMEWORK", elemento, señal, primero: false }
}

/// Las conexiones a bases de datos, Redis y servidores no están: son cosa de cada proyecto.
pub const INTEGRACIONES: &[Integracion] = &[
    Integracion {
        paquete: "djangorestframework",
        documentacion: "https://www.django-rest-framework.org/#installation",
        inserciones: &[app("\"rest_framework\"", "rest_framework")],
        bloque: None,
        rutas: "",
    },
    Integracion {
        paquete: "djangorestframework-simplejwt",
        documentacion: "https://django-rest-framework-simplejwt.readthedocs.io/en/latest/getting_started.html",
        inserciones: &[
            app("\"rest_framework\"", "rest_framework"),
            rest(
                "\"DEFAULT_AUTHENTICATION_CLASSES\": [\n        \
                 \"rest_framework_simplejwt.authentication.JWTAuthentication\",\n    ]",
                "DEFAULT_AUTHENTICATION_CLASSES",
            ),
        ],
        bloque: None,
        rutas: "from rest_framework_simplejwt.views import TokenObtainPairView, TokenRefreshView\n\n    \
            path(\"api/token/\", TokenObtainPairView.as_view(), name=\"token_obtain_pair\"),\n    \
            path(\"api/token/refresh/\", TokenRefreshView.as_view(), name=\"token_refresh\"),\n",
    },
    Integracion {
        paquete: "drf-spectacular",
        documentacion: "https://drf-spectacular.readthedocs.io/en/latest/readme.html#installation",
        inserciones: &[
            app("\"rest_framework\"", "rest_framework"),
            app("\"drf_spectacular\"", "drf_spectacular"),
            rest(
                "\"DEFAULT_SCHEMA_CLASS\": \"drf_spectacular.openapi.AutoSchema\"",
                "DEFAULT_SCHEMA_CLASS",
            ),
        ],
        bloque: None,
        rutas: "from drf_spectacular.views import SpectacularAPIView, SpectacularSwaggerView\n\n    \
            path(\"api/schema/\", SpectacularAPIView.as_view(), name=\"schema\"),\n    \
            path(\"api/docs/\", SpectacularSwaggerView.as_view(url_name=\"schema\"), name=\"docs\"),\n",
    },
    Integracion {
        paquete: "django-debug-toolbar",
        documentacion: "https://django-debug-toolbar.readthedocs.io/en/latest/installation.html",
        inserciones: &[],
        // Su documentación pide no activarla durante las pruebas.
        bloque: Some((
            "sys",
            "\n# django-debug-toolbar\nINTERNAL_IPS = [\"127.0.0.1\"]\n\
             TESTING = \"test\" in sys.argv or \"pytest\" in sys.modules\nif not TESTING:\n    \
             INSTALLED_APPS = [*INSTALLED_APPS, \"debug_toolbar\"]\n    MIDDLEWARE = [\n        \
             \"debug_toolbar.middleware.DebugToolbarMiddleware\",\n        *MIDDLEWARE,\n    ]\n",
            "debug_toolbar",
        )),
        rutas: "from debug_toolbar.toolbar import debug_toolbar_urls\n\n\
            urlpatterns += debug_toolbar_urls()\n",
    },
    Integracion {
        paquete: "django-silk",
        documentacion: "https://github.com/jazzband/django-silk#installation",
        inserciones: &[
            intermedio("\"silk.middleware.SilkyMiddleware\"", "silk.middleware.SilkyMiddleware"),
            app("\"silk\"", "silk"),
        ],
        bloque: None,
        rutas: "from django.urls import include, path\n\n    \
            path(\"silk/\", include(\"silk.urls\", namespace=\"silk\")),\n",
    },
    Integracion {
        paquete: "django-cors-headers",
        documentacion: "https://github.com/adamchainz/django-cors-headers#setup",
        inserciones: &[
            intermedio(
                "\"corsheaders.middleware.CorsMiddleware\"",
                "corsheaders.middleware.CorsMiddleware",
            ),
            app("\"corsheaders\"", "corsheaders"),
        ],
        bloque: None,
        rutas: "",
    },
    Integracion {
        paquete: "django-filter",
        documentacion: "https://django-filter.readthedocs.io/en/stable/guide/install.html",
        inserciones: &[app("\"django_filters\"", "django_filters")],
        bloque: None,
        rutas: "",
    },
];

impl Integracion {
    fn faltan<'a>(&'a self, textos: &'a [&str]) -> impl Iterator<Item = &'a Insercion> {
        self.inserciones.iter().filter(|i| !textos.contains(&i.señal))
    }

    pub fn configurada(&self, ajustes: &str) -> bool {
        let textos: Vec<_> = cadenas(ajustes).map(|r| &ajustes[r]).collect();
        self.faltan(&textos).next().is_none()
            && self.bloque.is_none_or(|(_, _, señal)| textos.contains(&señal))
    }

    /// Cómo quedarían los ajustes. `None` si no hay dónde poner algo de lo que falta.
    pub fn aplicar(&self, ajustes: &str) -> Option<String> {
        let mut nuevo = ajustes.to_owned();
        let textos: Vec<_> = cadenas(ajustes).map(|r| &ajustes[r]).collect();
        for Insercion { coleccion: nombre, elemento, primero, .. } in self.faltan(&textos) {
            nuevo = match agregar_a(&nuevo, nombre, elemento, *primero) {
                Some(agregado) => agregado,
                // Un diccionario propio del paquete se puede estrenar; las listas de Django, no.
                None if elemento.contains("\": ") && !nuevo.contains(nombre) => {
                    format!("{}\n\n{nombre} = {{\n    {elemento},\n}}\n", nuevo.trim_end())
                }
                None => return None,
            };
        }
        if let Some((modulo, bloque, señal)) = self.bloque
            && !textos.contains(&señal)
        {
            nuevo = con_importacion(&format!("{}\n{bloque}", nuevo.trim_end()), modulo);
        }
        Some(nuevo)
    }
}

/// Lo que `celery/__init__` del proyecto necesita para que Django cargue Celery.
pub const CELERY_AL_INICIAR: &str =
    "from .celery import app as celery_app\n\n__all__ = (\"celery_app\",)\n";

/// Contenido de `celery.py` según su documentación, para unos ajustes concretos.
pub fn aplicacion_de_celery(modulo: &str) -> String {
    let paquete = modulo.split('.').next().unwrap_or(modulo);
    format!(
        "import os\n\nfrom celery import Celery\n\n\
         os.environ.setdefault(\"DJANGO_SETTINGS_MODULE\", \"{modulo}\")\n\n\
         app = Celery(\"{paquete}\")\n\
         app.config_from_object(\"django.conf:settings\", namespace=\"CELERY\")\n\
         app.autodiscover_tasks()\n"
    )
}

/// Líneas de `despues` que no están en `antes`, para enseñar un cambio antes de hacerlo.
pub fn lineas_nuevas(antes: &str, despues: &str) -> Vec<String> {
    let (antes, despues): (Vec<_>, Vec<_>) = (antes.lines().collect(), despues.lines().collect());
    // Se descarta lo igual de los extremos: la tabla solo cubre lo que cambió.
    let inicio = antes.iter().zip(&despues).take_while(|(a, b)| a == b).count();
    let (antes, despues) = (&antes[inicio..], &despues[inicio..]);
    let fin = antes.iter().rev().zip(despues.iter().rev()).take_while(|(a, b)| a == b).count();
    let (antes, despues) = (&antes[..antes.len() - fin], &despues[..despues.len() - fin]);
    // Largo de la parte común más larga desde cada par de líneas.
    let mut comun = vec![vec![0usize; despues.len() + 1]; antes.len() + 1];
    for i in (0..antes.len()).rev() {
        for j in (0..despues.len()).rev() {
            comun[i][j] = if antes[i] == despues[j] {
                comun[i + 1][j + 1] + 1
            } else {
                comun[i + 1][j].max(comun[i][j + 1])
            };
        }
    }
    let (mut i, mut nuevas) = (0, vec![]);
    for (j, linea) in despues.iter().enumerate() {
        while i < antes.len() && antes[i] != *linea && comun[i + 1][j] >= comun[i][j + 1] {
            i += 1;
        }
        if i < antes.len() && antes[i] == *linea {
            i += 1;
        } else {
            nuevas.push((*linea).to_owned());
        }
    }
    nuevas
}

/// Importa un módulo de la biblioteca estándar delante de la primera importación.
fn con_importacion(texto: &str, modulo: &str) -> String {
    let linea = format!("import {modulo}");
    if texto.lines().any(|l| l.trim_end() == linea) {
        return texto.to_owned();
    }
    let partes = partes(texto);
    let dentro_de_cadena = |i: usize| {
        partes.iter().any(|p| matches!(p, Parte::Cadena { entera, .. } if entera.contains(&i)))
    };
    let mut inicio = 0;
    for actual in texto.split_inclusive('\n') {
        let importa = actual.starts_with("import ") || actual.starts_with("from ");
        if importa && !dentro_de_cadena(inicio) {
            return format!("{}{linea}\n{}", &texto[..inicio], &texto[inicio..]);
        }
        inicio += actual.len();
    }
    format!("{linea}\n{texto}")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const AJUSTES: &str = "\"\"\"\nfrom x import y\n\"\"\"\nfrom pathlib import Path\n\n\
        # INSTALLED_APPS = []\nINSTALLED_APPS = [\n    'django.contrib.admin',\n    \
        'django.contrib.auth'  # ]\n    # fin\n]\n\nMIDDLEWARE = [\n    \
        'django.middleware.security.SecurityMiddleware',\n]\nOTRA = ['a', 'b']\nVACIA = []\n";

    #[test]
    fn lee_manage_apps_y_ordenes() {
        let manage =
            "def main():\n    os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')\n";
        assert_eq!(modulo_de_ajustes(manage).as_deref(), Some("core.settings"));
        assert_eq!(modulo_de_ajustes("print('hola')"), None);
        let apps =
            "class BlogConfig(AppConfig):\n    verbose_name = 'El blog'\n    name = \"web.blog\"\n";
        assert_eq!(nombre_de_app(apps).as_deref(), Some("web.blog"));
        assert_eq!(ordenes_de("migrate\r\ncheck\n\nun aviso raro\n"), ["check", "migrate"]);
    }

    #[test]
    fn agrega_con_el_estilo_que_ya_hay() {
        let con_app = agregar_a(AJUSTES, "INSTALLED_APPS", "\"blog\"", false).unwrap();
        assert!(
            con_app.contains("'django.contrib.auth',  # ]\n    # fin\n    'blog',\n]\n"),
            "{con_app}"
        );
        assert_eq!(
            textos_de(&con_app, "INSTALLED_APPS").unwrap(),
            ["django.contrib.admin", "django.contrib.auth", "blog"]
        );
        let primero = agregar_a(AJUSTES, "MIDDLEWARE", "\"x\"", true).unwrap();
        assert!(primero.contains("MIDDLEWARE = [\n    'x',\n    'django"), "{primero}");
        let en_linea = agregar_a(AJUSTES, "OTRA", "\"c\"", false).unwrap();
        assert!(en_linea.contains("OTRA = ['a', 'b', 'c']\n"));
        let vacia = agregar_a(AJUSTES, "VACIA", "\"c\"", false).unwrap();
        assert!(vacia.contains("VACIA = [\n    \"c\",\n]\n"), "{vacia}");
        assert_eq!(agregar_a(AJUSTES, "NADA", "\"c\"", false), None);
        assert_eq!(agregar_a("X = Y + [1]\n", "X", "\"c\"", false), None);
        assert_eq!(agregar_a("X = [1,\n", "X", "\"c\"", false), None, "sin cerrar");
    }

    #[test]
    fn cada_integracion_se_aplica_una_sola_vez() {
        let mut ajustes = AJUSTES.to_owned();
        for integracion in INTEGRACIONES {
            assert!(!integracion.configurada(AJUSTES), "{}", integracion.paquete);
            ajustes = integracion.aplicar(&ajustes).unwrap();
            assert!(integracion.configurada(&ajustes), "{}", integracion.paquete);
            assert_eq!(integracion.aplicar(&ajustes).as_deref(), Some(&*ajustes));
        }
        assert_eq!(ajustes.matches("REST_FRAMEWORK = {").count(), 1);
        assert!(ajustes.contains("\"\"\"\nimport sys\nfrom pathlib import Path"), "{ajustes}");
        assert_eq!(INTEGRACIONES[0].aplicar("INSTALLED_APPS = otra()\n"), None);
    }

    #[test]
    fn enseña_solo_lo_que_cambia() {
        assert_eq!(lineas_nuevas("a\nb\nc", "a\nx\nb\nc\ny"), ["x", "y"]);
        assert_eq!(lineas_nuevas("a\n'b'\nc", "a\n'b',\nx\nc"), ["'b',", "x"]);
        assert!(lineas_nuevas("a", "a").is_empty());
        let silk = INTEGRACIONES.iter().find(|i| i.paquete == "django-silk").unwrap();
        let nuevas = lineas_nuevas(AJUSTES, &silk.aplicar(AJUSTES).unwrap());
        assert!(nuevas.contains(&"    'silk.middleware.SilkyMiddleware',".to_owned()));
        assert!(!nuevas.iter().any(|l| l.contains("SecurityMiddleware")), "{nuevas:?}");
    }

    #[test]
    fn respeta_lo_que_el_usuario_ya_decidio() {
        let suyo = format!("{AJUSTES}REST_FRAMEWORK = {{'DEFAULT_AUTHENTICATION_CLASSES': []}}\n");
        let jwt = INTEGRACIONES.iter().find(|i| i.paquete.ends_with("simplejwt")).unwrap();
        let nuevo = jwt.aplicar(&suyo).unwrap();
        assert!(!nuevo.contains("JWTAuthentication"));
        assert!(jwt.configurada(&nuevo));
    }
}
