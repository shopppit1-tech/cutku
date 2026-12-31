fn main() {
    println!("cargo:rerun-if-changed=assets/cutku.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !std::path::Path::new("assets/cutku.ico").exists() {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/cutku.ico").set("ProductName", "CutKu").set("FileDescription", "CutKu - editor video").set_language(0x0421);
    // Tanpa Windows SDK program tetap jadi, hanya tanpa ikon di file exe.
    if let Err(e) = r.compile() {
        println!("cargo:warning=ikon exe dilewati: {e}");
    }
}
