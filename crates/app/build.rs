//! Icono y datos del ejecutable de Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icono/solapa.ico");
    // Se mira el destino y no el equipo: el instalador también se puede generar desde un Mac.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../../assets/icono/solapa.ico");
        r.set("ProductName", "Solapa");
        r.set("FileDescription", "Solapa");
        if let Err(e) = r.compile() {
            println!("cargo:warning=sin icono en el ejecutable: {e}");
        }
    }
}
