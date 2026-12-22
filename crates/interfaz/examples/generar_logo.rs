//! Genera los PNG y el `.ico` de Codia a partir de los SVG de `recursos/logo`.
//! Uso, tras cambiar un SVG: cargo run -p codia-interfaz --example generar_logo

use std::{error::Error, fs, path::Path};

use resvg::{
    tiny_skia::{
        Color, GradientStop, LinearGradient, Paint, Pixmap, Point, Rect, SpreadMode, Transform,
    },
    usvg::{Options, Tree},
};

/// Hasta este tamaño se usa el dibujo simplificado: los detalles se verían borrosos.
const MAXIMO_PEQUENO: u16 = 32;
const TAMANOS_ICO: [u16; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const TAMANOS_PNG: [u16; 7] = [16, 32, 48, 64, 128, 256, 512];

fn main() -> Result<(), Box<dyn Error>> {
    let carpeta = Path::new(env!("CARGO_MANIFEST_DIR")).join("recursos/logo");
    let leer = |nombre: &str| -> Result<Tree, Box<dyn Error>> {
        Ok(Tree::from_data(&fs::read(carpeta.join(nombre))?, &Options::default())?)
    };
    let (completo, pequeno) = (leer("codia.svg")?, leer("codia-pequeno.svg")?);
    let dibujar = |lado| png(if lado <= MAXIMO_PEQUENO { &pequeno } else { &completo }, lado);

    for lado in TAMANOS_PNG {
        fs::write(carpeta.join(format!("codia-{lado}.png")), dibujar(lado)?)?;
    }
    let simbolo = leer("codia-simbolo.svg")?;
    fs::write(carpeta.join("codia-simbolo-512.png"), png(&simbolo, 512)?)?;
    fs::write(carpeta.join("codia-instalador.png"), lateral(&simbolo)?)?;

    let mut imagenes = Vec::new();
    for lado in TAMANOS_ICO {
        imagenes.push((lado, dibujar(lado)?));
    }
    fs::write(carpeta.join("codia.ico"), ico(&imagenes)?)?;
    println!("Logo generado en {}", carpeta.display());
    Ok(())
}

fn png(dibujo: &Tree, lado: u16) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut lienzo = Pixmap::new(lado.into(), lado.into()).ok_or("tamaño no válido")?;
    let escala = f32::from(lado) / dibujo.size().width();
    resvg::render(dibujo, Transform::from_scale(escala, escala), &mut lienzo.as_mut());
    Ok(lienzo.encode_png()?)
}

/// La franja izquierda del instalador, al doble de su tamaño para las pantallas de alta densidad.
fn lateral(simbolo: &Tree) -> Result<Vec<u8>, Box<dyn Error>> {
    const ANCHO: u16 = 328;
    const ALTO: u16 = 628;
    const LADO: u16 = 260;
    let (ancho, alto) = (f32::from(ANCHO), f32::from(ALTO));
    let colores = [
        GradientStop::new(0., Color::from_rgba8(0x22, 0x32, 0x4F, 255)),
        GradientStop::new(1., Color::from_rgba8(0x0B, 0x11, 0x1E, 255)),
    ];
    let shader = LinearGradient::new(
        Point::zero(),
        Point::from_xy(ancho, alto),
        colores.into(),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .ok_or("degradado no válido")?;
    let mut lienzo = Pixmap::new(ANCHO.into(), ALTO.into()).ok_or("tamaño no válido")?;
    let todo = Rect::from_xywh(0., 0., ancho, alto).ok_or("tamaño no válido")?;
    lienzo.fill_rect(todo, &Paint { shader, ..Paint::default() }, Transform::identity(), None);
    let (lado, escala) = (f32::from(LADO), f32::from(LADO) / simbolo.size().width());
    let sitio = Transform::from_translate((ancho - lado) / 2., (alto - lado) / 2.);
    resvg::render(simbolo, sitio.pre_scale(escala, escala), &mut lienzo.as_mut());
    Ok(lienzo.encode_png()?)
}

/// Un `.ico` es una cabecera, una entrada de 16 bytes por imagen y las imágenes seguidas.
fn ico(imagenes: &[(u16, Vec<u8>)]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut archivo = Vec::new();
    for valor in [0, 1, u16::try_from(imagenes.len())?] {
        archivo.extend(valor.to_le_bytes());
    }
    let mut posicion = 6 + 16 * imagenes.len();
    for (lado, datos) in imagenes {
        // El formato representa 256 con un 0.
        let lado = u8::try_from(*lado).unwrap_or(0);
        archivo.extend([lado, lado, 0, 0, 1, 0, 32, 0]);
        archivo.extend(u32::try_from(datos.len())?.to_le_bytes());
        archivo.extend(u32::try_from(posicion)?.to_le_bytes());
        posicion += datos.len();
    }
    archivo.extend(imagenes.iter().flat_map(|(_, datos)| datos));
    Ok(archivo)
}
