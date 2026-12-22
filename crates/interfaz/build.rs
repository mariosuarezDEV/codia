//! Incrusta el icono y los datos de Codia que muestra Windows en las propiedades del ejecutable.

fn main() {
    println!("cargo::rerun-if-changed=recursos/codia.rc");
    println!("cargo::rerun-if-changed=recursos/logo/codia.ico");
    let parte = |nombre| std::env::var(format!("CARGO_PKG_VERSION_{nombre}")).unwrap_or_default();
    let partes = ["MAJOR", "MINOR", "PATCH"].map(parte);
    let version = format!("CODIA_VERSION={},0", partes.join(","));
    let texto = format!("CODIA_VERSION_TEXTO=\"{}\"", partes.join("."));
    embed_resource::compile("recursos/codia.rc", [version, texto])
        .manifest_required()
        .expect("no se pudieron incrustar los datos de Codia");
}
