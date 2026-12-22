//! Logo de Codia dentro de la ventana. Los archivos se generan con el ejemplo `generar_logo`.

use std::sync::{Arc, LazyLock};

use gpui_kit::{prelude::*, *};

static PEQUENO: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../recursos/logo/codia-32.png")));
static GRANDE: LazyLock<Arc<Image>> =
    LazyLock::new(|| png(include_bytes!("../recursos/logo/codia-128.png")));

fn png(datos: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, datos.to_vec()))
}

/// Para la barra de título.
pub fn pequeno() -> Img {
    img(PEQUENO.clone()).size(px(18.)).flex_none()
}

/// Para la pantalla de inicio.
pub fn grande() -> Img {
    img(GRANDE.clone()).size(px(64.)).flex_none()
}
