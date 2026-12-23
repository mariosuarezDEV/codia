//! Un `op` de mentira. Responde como el de 1Password con datos inventados, sin pedir permiso.

use std::{env, fs, process::Command};

fn main() {
    let argumentos: Vec<String> = env::args().skip(1).collect();
    let partes: Vec<&str> = argumentos.iter().map(String::as_str).collect();
    match &partes[..] {
        ["run", "--env-file", archivo, "--", programa, resto @ ..] => {
            let mut orden = Command::new(programa);
            orden.args(resto).env("OP_SIMULADO", "1");
            for linea in fs::read_to_string(archivo).expect("falta el archivo").lines() {
                let Some((nombre, valor)) = linea.split_once('=') else { continue };
                let valor = valor.trim_matches('"');
                let secreto = valor.strip_prefix("op://").map(|r| format!("resuelto:{r}"));
                orden.env(nombre, secreto.as_deref().unwrap_or(valor));
            }
            let estado = orden.status().expect("no se pudo iniciar");
            std::process::exit(estado.code().unwrap_or(1));
        }
        ["vault", "list", ..] => println!(
            r#"[{{"id":"b1","name":"Desarrollo","items":2}},{{"id":"b2","name":"Personal"}}]"#
        ),
        ["item", "list", "--vault", "b1", ..] => {
            println!(r#"[{{"id":"e1","title":"Base de datos"}},{{"id":"e2","title":"Correo"}}]"#)
        }
        ["item", "list", "--vault", "b2", ..] => println!("[]"),
        ["item", "get", "e1", "--vault", "b1", ..] => println!(
            r#"{{"id":"e1","fields":[
                {{"id":"username","label":"usuario","value":"VALOR-1","reference":"op://Desarrollo/Base de datos/usuario"}},
                {{"id":"password","label":"contraseña","value":"VALOR-2","reference":"op://Desarrollo/Base de datos/password"}},
                {{"id":"notes","value":"VALOR-3"}}]}}"#
        ),
        _ => {
            eprintln!("[ERROR] 2026/12/22 10:00:00 no se entiende la orden");
            std::process::exit(1);
        }
    }
}
