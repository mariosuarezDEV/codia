// Sin consola al abrir Codia desde el Explorador.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acciones;
mod ajustes;
mod dialogos;
mod entorno;
mod lenguajes;
mod logo;
mod mensajes;
mod pantallas;
mod servicios;
mod tema;
mod textos;
mod ventana;

use std::{path::PathBuf, process::ExitCode};

use codia_infraestructura::{Rutas, iniciar_registro, señalar_abierta};
use gpui_kit::{component::TitleBar, prelude::*, *};

use crate::{ajustes::Ajustes, servicios::Servicios, textos::t, ventana::Ventana};

fn main() -> ExitCode {
    let Some(rutas) = Rutas::del_usuario() else {
        eprintln!("{}", t().general.sin_carpetas);
        return ExitCode::FAILURE;
    };
    // Sin registros Codia funciona igual; no es motivo para no abrir.
    let _registro = iniciar_registro(rutas.registros.clone());
    log::info!(target: "codia", "Codia {} iniciado", env!("CARGO_PKG_VERSION"));

    señalar_abierta();

    let carpeta = std::env::args_os().nth(1).map(PathBuf::from);
    let servicios = Servicios::nuevos(rutas);
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::component::set_locale("es");
        lenguajes::registrar();
        Ajustes::iniciar(servicios.configuracion.clone(), cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let opciones = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1080.), px(760.)), cx)),
            window_min_size: Some(size(px(720.), px(520.))),
            window_background: tema::fondo_ventana(cx.global::<Ajustes>().transparente),
            titlebar: Some(TitlebarOptions {
                title: Some(t().general.codia.into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(opciones, cx, move |window, cx| {
            window.on_next_frame(|_, _| log::info!(target: "codia", "Primera pantalla visible"));
            cx.new(|cx| Ventana::nueva(servicios, carpeta, window, cx))
        })
        .detach_and_log_err(cx);
    });
    ExitCode::SUCCESS
}
