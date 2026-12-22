use std::cmp::Reverse;

/// Una versión de Python que uv conoce, instalada o descargable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionPython {
    /// Identificador completo de uv, por ejemplo `cpython-3.15.3-windows-x86_64-none`.
    pub clave: String,
    pub version: String,
    pub numeros: (u32, u32, u32),
    pub implementacion: String,
    pub variante: String,
    pub instalada: bool,
}

impl VersionPython {
    pub fn es_preliminar(&self) -> bool {
        self.version.contains(|c: char| c.is_ascii_alphabetic())
    }

    /// Versión con lo que la distingue: `3.15.3 freethreaded`, `pypy 3.11.13`.
    pub fn nombre(&self) -> String {
        let mut nombre = self.version.clone();
        if self.implementacion != "cpython" {
            nombre = format!("{} {nombre}", self.implementacion);
        }
        if self.variante != "default" {
            nombre = format!("{nombre} {}", self.variante);
        }
        nombre
    }

    /// Las que casi nadie necesita: preliminares, otras implementaciones y variantes.
    pub fn es_avanzada(&self) -> bool {
        self.es_preliminar() || self.implementacion != "cpython" || self.variante != "default"
    }

    /// Cómo pedírsela a uv: `3.15` si es la habitual; si no, su clave exacta.
    pub fn peticion(&self) -> String {
        if self.es_avanzada() {
            self.clave.clone()
        } else {
            format!("{}.{}", self.numeros.0, self.numeros.1)
        }
    }
}

/// Una por cada versión menor, de la más nueva a la más antigua: la instalada si la hay.
/// Las demás revisiones serían opciones equivalentes, porque a uv se le pide `3.15`.
pub fn versiones_habituales(versiones: &[VersionPython]) -> Vec<VersionPython> {
    let mut habituales: Vec<_> = versiones.iter().filter(|v| !v.es_avanzada()).cloned().collect();
    habituales.sort_by_key(|v| {
        let (mayor, menor, revision) = v.numeros;
        (Reverse((mayor, menor)), !v.instalada, Reverse(revision))
    });
    habituales.dedup_by_key(|v| (v.numeros.0, v.numeros.1));
    habituales
}

/// La estable más reciente ya instalada; si no hay ninguna, la estable más reciente.
pub fn version_recomendada(versiones: &[VersionPython]) -> Option<usize> {
    versiones
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.es_avanzada())
        .min_by_key(|(_, v)| (!v.instalada, Reverse(v.numeros)))
        .map(|(indice, _)| indice)
}

/// Versiones que admite un proyecto, como `>=3.11,<3.14`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RangoPython(Vec<(Comparacion, Vec<u32>)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparacion {
    Igual,
    Distinta,
    Menor,
    MenorOIgual,
    Mayor,
    MayorOIgual,
    Compatible,
}

impl RangoPython {
    /// `None` si no se entiende: entonces decide uv.
    pub fn leer(texto: &str) -> Option<Self> {
        use Comparacion::*;
        let partes = texto.split(',').map(str::trim).filter(|p| !p.is_empty());
        let condiciones = partes.map(|parte| {
            let operadores = [
                ("==", Igual),
                ("!=", Distinta),
                ("<=", MenorOIgual),
                (">=", MayorOIgual),
                ("~=", Compatible),
                ("<", Menor),
                (">", Mayor),
            ];
            let (version, comparacion) =
                operadores.iter().find_map(|(o, c)| Some((parte.strip_prefix(o)?.trim(), *c)))?;
            // `==3.12.*` compara solo lo que está escrito, igual que aquí `==3.12`.
            let version = version.strip_suffix(".*").unwrap_or(version);
            let numeros = version.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>()?;
            Some((comparacion, numeros))
        });
        condiciones.collect::<Option<Vec<_>>>().map(Self)
    }

    pub fn admite(&self, version: (u32, u32, u32)) -> bool {
        use {Comparacion::*, std::cmp::Ordering};
        let version = [version.0, version.1, version.2];
        self.0.iter().all(|(comparacion, pedida)| {
            let pedida = &pedida[..pedida.len().min(3)];
            let escrita = version[..pedida.len()].cmp(pedida);
            // Lo que no se escribe vale cero: 3.12.1 es mayor que 3.12.
            let resto = version[pedida.len()..].iter().any(|n| *n > 0);
            let orden = if escrita.is_eq() && resto { Ordering::Greater } else { escrita };
            match comparacion {
                Igual => escrita.is_eq(),
                Distinta => escrita.is_ne(),
                Menor => orden.is_lt(),
                MenorOIgual => orden.is_le(),
                Mayor => orden.is_gt(),
                MayorOIgual => orden.is_ge(),
                Compatible => {
                    let fijas = pedida.len().saturating_sub(1);
                    orden.is_ge() && version[..fijas] == pedida[..fijas]
                }
            }
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn version(texto: &str, numeros: (u32, u32, u32), instalada: bool) -> VersionPython {
        VersionPython {
            clave: format!("cpython-{texto}-windows-x86_64-none"),
            version: texto.into(),
            numeros,
            implementacion: "cpython".into(),
            variante: "default".into(),
            instalada,
        }
    }

    #[test]
    fn nunca_recomienda_una_preliminar() {
        let versiones = [
            version("3.16.0a3", (3, 16, 0), true),
            version("3.15.3", (3, 15, 3), false),
            version("3.13.2", (3, 13, 2), true),
            version("3.14.1", (3, 14, 1), true),
        ];
        assert_eq!(version_recomendada(&versiones), Some(3));
        assert_eq!(version_recomendada(&versiones[..2]), Some(1));
        assert_eq!(version_recomendada(&versiones[..1]), None);
    }

    #[test]
    fn ofrece_una_opcion_por_version_menor() {
        let versiones = [
            version("3.14.2", (3, 14, 2), false),
            version("3.15.1", (3, 15, 1), true),
            version("3.15.3", (3, 15, 3), false),
            version("3.16.0a3", (3, 16, 0), true),
            version("3.14.1", (3, 14, 1), false),
        ];
        let textos: Vec<_> =
            versiones_habituales(&versiones).into_iter().map(|v| v.version).collect();
        assert_eq!(textos, ["3.15.1", "3.14.2"]);
    }

    #[test]
    fn separa_las_avanzadas_y_las_pide_por_su_clave() {
        let normal = version("3.15.3", (3, 15, 3), true);
        assert!(!normal.es_avanzada());
        assert_eq!(normal.peticion(), "3.15");

        let libre = VersionPython { variante: "freethreaded".into(), ..normal.clone() };
        assert_ne!(libre.nombre(), normal.nombre());
        let pypy = VersionPython { implementacion: "pypy".into(), ..normal.clone() };
        for avanzada in [libre, pypy, version("3.16.0rc1", (3, 16, 0), false)] {
            assert!(avanzada.es_avanzada());
            assert_eq!(avanzada.peticion(), avanzada.clave);
        }
    }

    #[test]
    fn compara_con_las_versiones_que_admite_el_proyecto() {
        for (rango, si, no) in [
            (">=3.11,<3.14", vec![(3, 11, 0), (3, 13, 9)], vec![(3, 10, 9), (3, 14, 0)]),
            ("==3.12.*", vec![(3, 12, 4)], vec![(3, 13, 0)]),
            ("~=3.12", vec![(3, 12, 0), (3, 15, 1)], vec![(3, 11, 9), (4, 0, 0)]),
            ("~=3.12.2", vec![(3, 12, 5)], vec![(3, 12, 1), (3, 13, 0)]),
            (">3.12, !=3.13", vec![(3, 12, 1), (3, 14, 0)], vec![(3, 12, 0), (3, 13, 2)]),
            ("<=3.12", vec![(3, 12, 0)], vec![(3, 12, 1)]),
            ("", vec![(3, 15, 0)], vec![]),
        ] {
            let leido = RangoPython::leer(rango).unwrap();
            assert!(si.iter().all(|v| leido.admite(*v)), "{rango}");
            assert!(!no.iter().any(|v| leido.admite(*v)), "{rango}");
        }
        assert_eq!(RangoPython::leer("tres"), None);
        assert_eq!(RangoPython::leer(">=3.13rc1"), None);
    }
}
