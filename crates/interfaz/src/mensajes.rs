//! Convierte los resultados del núcleo en textos para el usuario.

use codia_aplicacion::{
    CausaDisco, CausaGit, CausaUv, Etapa, FalloAbrir, FalloCreacion, FalloDepurar, FalloDisco,
    FalloGestion, FalloGit, FalloGuardar, FalloPruebas, FalloUv, MotivoFallo,
};
use codia_dominio::{ConfiguracionInvalida, NombreInvalido};

use crate::textos::{rellenar, t};

/// `None` si el nombre está vacío: todavía no es un error, solo falta escribirlo.
pub fn nombre_invalido(motivo: &NombreInvalido) -> Option<String> {
    let textos = &t().nombre_invalido;
    Some(match motivo {
        NombreInvalido::Vacio => return None,
        NombreInvalido::CaracterProhibido(c) => {
            rellenar(textos.caracter, &[("caracter", &c.to_string())])
        }
        NombreInvalido::Reservado => textos.reservado.into(),
        NombreInvalido::TerminaEnPunto => textos.punto.into(),
        NombreInvalido::MuyLargo => textos.largo.into(),
        NombreInvalido::NoImportable => textos.no_importable.into(),
    })
}

pub fn motivo(motivo: &MotivoFallo) -> String {
    match motivo {
        MotivoFallo::YaHayProyecto => t().destino.ya_hay_proyecto.into(),
        MotivoFallo::CarpetaConArchivos => t().destino.con_archivos.into(),
        MotivoFallo::NoEsCarpeta => t().destino.no_es_carpeta.into(),
        MotivoFallo::Disco(fallo) => disco(fallo),
        MotivoFallo::Uv(fallo) => uv(fallo).into(),
    }
}

pub fn uv(fallo: &FalloUv) -> &'static str {
    let textos = &t().fallo;
    match fallo {
        FalloUv::Cancelado => textos.cancelado,
        FalloUv::Error { causa, .. } => match causa {
            CausaUv::SinConexion => textos.sin_conexion,
            CausaUv::SinPermisos => textos.sin_permisos,
            CausaUv::SinEspacio => textos.sin_espacio,
            CausaUv::Desconocida => textos.desconocido,
        },
    }
}

pub fn git(fallo: &FalloGit) -> String {
    let textos = &t().git;
    let causa = match fallo {
        FalloGit::Cancelado => return t().fallo.cancelado.into(),
        FalloGit::SinRemoto => return textos.sin_servidor.into(),
        FalloGit::Disco(fallo) => return disco(fallo),
        FalloGit::Error { causa, .. } => causa,
    };
    let texto = match causa {
        CausaGit::SinConexion => textos.sin_conexion,
        CausaGit::SinAcceso => textos.sin_acceso,
        CausaGit::Rechazado => textos.rechazado,
        CausaGit::Divergente => textos.unir_titulo,
        CausaGit::Pisaria => textos.pisaria,
        CausaGit::Conflictos => textos.con_conflictos,
        CausaGit::SinIdentidad => textos.sin_identidad,
        CausaGit::Ajeno => textos.ajeno,
        CausaGit::Ocupado => textos.ocupado,
        CausaGit::Desconocida => textos.desconocido,
    };
    texto.into()
}

pub fn configuracion(motivo: &ConfiguracionInvalida) -> &'static str {
    let textos = &t().ejecucion;
    match motivo {
        ConfiguracionInvalida::SinNombre => textos.sin_nombre,
        ConfiguracionInvalida::SinObjetivo => textos.sin_objetivo,
        ConfiguracionInvalida::Modulo => textos.modulo_invalido,
        ConfiguracionInvalida::ComillasAbiertas => textos.comillas_abiertas,
        ConfiguracionInvalida::Variable(_) => textos.variable_invalida,
    }
}

/// `None` si el propio usuario canceló la operación.
pub fn operacion(fallo: &FalloDisco) -> Option<String> {
    (fallo.causa != CausaDisco::Rechazada).then(|| disco(fallo))
}

/// `None` si no hay nada que explicar.
pub fn gestion(fallo: &FalloGestion) -> Option<String> {
    match fallo {
        FalloGestion::Nombre(motivo) => nombre_invalido(motivo),
        FalloGestion::Disco(fallo) => operacion(fallo),
        FalloGestion::DentroDeSiMisma => Some(t().arbol.dentro_de_si.into()),
    }
}

pub fn abrir(fallo: &FalloAbrir, nombre: &str) -> String {
    match fallo {
        FalloAbrir::NoEsTexto => rellenar(t().archivo.no_es_texto, &[("nombre", nombre)]),
        FalloAbrir::Disco(fallo) if fallo.causa == CausaDisco::MuyGrande => {
            rellenar(t().archivo.muy_grande, &[("nombre", nombre), ("detalle", &fallo.detalle)])
        }
        FalloAbrir::Disco(fallo) => disco(fallo),
    }
}

pub fn guardar(fallo: &FalloGuardar, nombre: &str) -> String {
    match fallo {
        FalloGuardar::Disco(fallo) => disco(fallo),
        FalloGuardar::Conflicto(_) => t().archivo.conflicto.into(),
        FalloGuardar::Codificacion(fallo) => rellenar(
            t().archivo.codificacion,
            &[
                ("nombre", nombre),
                ("codificacion", &fallo.codificacion),
                ("caracter", &fallo.caracter.to_string()),
            ],
        ),
    }
}

pub fn disco(fallo: &FalloDisco) -> String {
    let nombre = || fallo.ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let texto = match fallo.causa {
        CausaDisco::YaExiste => return rellenar(t().arbol.ya_existe, &[("nombre", &nombre())]),
        CausaDisco::NoExiste => return rellenar(t().arbol.no_existe, &[("nombre", &nombre())]),
        CausaDisco::SinPermiso => t().destino.sin_permiso,
        _ => t().destino.disco,
    };
    rellenar(texto, &[("ruta", &fallo.ruta.to_string_lossy()), ("detalle", &fallo.detalle)])
}

pub fn depurar(fallo: &FalloDepurar) -> String {
    let textos = &t().depuracion;
    match fallo {
        FalloDepurar::SinUv => t().uv.ausente.into(),
        FalloDepurar::SinOnePassword => t().variables.sin_onepassword.into(),
        FalloDepurar::NoEsPython => textos.no_es_python.into(),
        FalloDepurar::Falta(_) => textos.falta_titulo.into(),
        FalloDepurar::Cancelado => t().fallo.cancelado.into(),
        FalloDepurar::Uv(fallo) => uv(fallo).into(),
        FalloDepurar::Disco(fallo) => disco(fallo),
        FalloDepurar::Otro(detalle) => rellenar(textos.no_arranco, &[("detalle", detalle)]),
    }
}

pub fn pruebas(fallo: &FalloPruebas) -> String {
    match fallo {
        FalloPruebas::SinUv => t().uv.ausente.into(),
        FalloPruebas::SinOnePassword => t().variables.sin_onepassword.into(),
        FalloPruebas::Cancelado => t().fallo.cancelado.into(),
        FalloPruebas::Disco(fallo) => disco(fallo),
        FalloPruebas::Interrumpido(detalle) => {
            rellenar(t().pruebas.interrumpidas, &[("detalle", detalle)])
        }
    }
}

pub fn etapa(etapa: Etapa, version: &str) -> String {
    let textos = &t().creacion;
    match etapa {
        Etapa::DescargarPython => rellenar(textos.descargar_python, &[("version", version)]),
        Etapa::CrearEstructura => textos.crear_estructura.into(),
        Etapa::InstalarDependencias => textos.instalar_dependencias.into(),
        Etapa::PrepararEntorno => textos.preparar_entorno.into(),
        Etapa::CrearDjango => textos.crear_django.into(),
    }
}

/// Explicación completa de por qué no se creó el proyecto.
pub fn creacion(fallo: &FalloCreacion, version: &str) -> String {
    let cancelado = fallo.motivo == MotivoFallo::Uv(FalloUv::Cancelado);
    let mut partes = vec![];
    if let (Some(e), false) = (fallo.etapa, cancelado) {
        partes.push(rellenar(t().fallo.durante, &[("etapa", &etapa(e, version))]));
    }
    // Si quedaron restos, no se puede afirmar que la cancelación lo limpió todo.
    if !(cancelado && fallo.restos.is_some()) {
        partes.push(motivo(&fallo.motivo));
    }
    if let Some(restos) = &fallo.restos {
        partes.push(rellenar(t().fallo.restos, &[("ruta", &restos.to_string_lossy())]));
    }
    partes.join(" ")
}

pub fn hace(ahora: u64, momento: u64) -> String {
    let textos = &t().inicio;
    let minutos = ahora.saturating_sub(momento) / 60;
    let con = |texto, n: u64| rellenar(texto, &[("n", &n.to_string())]);
    match minutos {
        0 => textos.ahora.into(),
        1..60 => con(textos.minutos, minutos),
        60..1440 => con(textos.horas, minutos / 60),
        1440..2880 => textos.ayer.into(),
        2880..43200 => con(textos.dias, minutos / 1440),
        _ => textos.meses.into(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn explica_la_causa_y_el_paso() {
        let fallo = FalloCreacion {
            motivo: MotivoFallo::Uv(FalloUv::Error {
                causa: CausaUv::SinConexion,
                salida: String::new(),
            }),
            etapa: Some(Etapa::DescargarPython),
            restos: None,
        };
        let texto = creacion(&fallo, "3.14");
        assert!(texto.contains("Descargar Python 3.14") && texto.contains("conexión"), "{texto}");
    }

    #[test]
    fn no_promete_una_limpieza_que_no_ocurrio() {
        let mut fallo = FalloCreacion {
            motivo: MotivoFallo::Uv(FalloUv::Cancelado),
            etapa: Some(Etapa::PrepararEntorno),
            restos: None,
        };
        assert_eq!(creacion(&fallo, ""), t().fallo.cancelado);
        fallo.restos = Some("C:/p".into());
        let texto = creacion(&fallo, "");
        assert!(!texto.contains(t().fallo.cancelado) && texto.contains("C:/p"), "{texto}");
    }

    #[test]
    fn expresa_el_tiempo_transcurrido() {
        const DIA: u64 = 86_400;
        for (segundos, texto) in [
            (5, "Hace un momento"),
            (300, "Hace 5 min"),
            (7200, "Hace 2 h"),
            (DIA + 5, "Ayer"),
            (DIA * 3, "Hace 3 días"),
            (DIA * 90, "Hace más de un mes"),
        ] {
            assert_eq!(hace(DIA * 100, DIA * 100 - segundos), texto);
        }
        assert_eq!(hace(0, 50), "Hace un momento", "reloj atrasado");
    }
}
