use codia_aplicacion::{Cancelacion, Ejecutor, FalloPrograma, Lanzamiento};

use crate::proceso::{self, Fallo};

/// Ejecuta programas sin ventana y sin dejar procesos sueltos.
#[derive(Debug, Clone, Copy, Default)]
pub struct EjecutorOculto;

impl Ejecutor for EjecutorOculto {
    fn ejecutar(
        &self,
        lanzamiento: &Lanzamiento,
        cancelacion: &Cancelacion,
    ) -> Result<String, FalloPrograma> {
        let Lanzamiento { programa, argumentos, carpeta, variables, .. } = lanzamiento;
        let mut orden = proceso::preparar(programa);
        orden
            .args(argumentos)
            .current_dir(carpeta)
            // Sin una terminal, Python escribiría con la codificación de Windows.
            .env("PYTHONIOENCODING", "utf-8")
            .envs(variables.iter().map(|(n, v)| (n, v)));
        let salida =
            proceso::esperar(orden, None, &|_| (), cancelacion).map_err(|fallo| match fallo {
                Fallo::Cancelado => FalloPrograma::Cancelado,
                Fallo::Sistema(error) => FalloPrograma::Error(error.to_string()),
            })?;
        if salida.codigo == Some(0) {
            return Ok(salida.texto);
        }
        let juntas = [salida.texto.trim(), salida.errores.trim()].join("\n");
        Err(FalloPrograma::Error(juntas.trim().to_owned()))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cmd(orden: &str) -> Lanzamiento {
        Lanzamiento {
            programa: "cmd.exe".into(),
            argumentos: vec!["/c".into(), orden.into()],
            carpeta: std::env::temp_dir(),
            variables: vec![("SALUDO".into(), "hola".into())],
            rutas: vec![],
            con_descendientes: true,
        }
    }

    #[test]
    fn devuelve_lo_que_escribe_o_por_que_fallo() {
        let nunca = Cancelacion::default();
        let salida = EjecutorOculto.ejecutar(&cmd("echo %SALUDO%"), &nunca).unwrap();
        assert_eq!(salida.trim(), "hola");
        let fallo = EjecutorOculto.ejecutar(&cmd("echo mal 1>&2 & exit 3"), &nunca);
        assert_eq!(fallo, Err(FalloPrograma::Error("mal".into())));
        nunca.cancelar();
        let cancelado = EjecutorOculto.ejecutar(&cmd("pause"), &nunca);
        assert_eq!(cancelado, Err(FalloPrograma::Cancelado));
    }
}
