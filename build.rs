// Icône et informations de version de silverdoc.exe (Windows uniquement).
fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/silverdoc.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/windows/silverdoc.ico")
            .set("ProductName", "SilverDoc")
            .set("FileDescription", "SilverDoc — documentation SilverCS");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône Windows non intégrée : {e}");
        }
    }
}
