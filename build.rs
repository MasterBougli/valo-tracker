//! Icône et informations de version de l'exe (clic droit → Propriétés → Détails).

fn main() {
    println!("cargo:rerun-if-changed=assets/valo-tracker.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // Généré par `cargo test write_ico -- --ignored` (voir src/icon/tests.rs).
    if std::path::Path::new("assets/valo-tracker.ico").exists() {
        res.set_icon("assets/valo-tracker.ico");
    }
    // FileVersion et ProductVersion viennent de Cargo.toml.
    res.set("ProductName", "Valo Tracker")
        .set("FileDescription", "Valo Tracker")
        .set("OriginalFilename", "valo-tracker.exe")
        .set("LegalCopyright", "Licence MIT")
        .set("CompanyName", "Valo Tracker");
    res.compile().expect("ressources Windows (icône, version)");
}
