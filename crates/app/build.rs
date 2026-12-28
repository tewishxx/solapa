//! Icono y datos del ejecutable de Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icono/solapa.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../../assets/icono/solapa.ico");
        r.set("ProductName", "Solapa");
        r.set("FileDescription", "Solapa");
        if let Err(e) = r.compile() {
            println!("cargo:warning=sin icono en el ejecutable: {e}");
        }
    }
}
