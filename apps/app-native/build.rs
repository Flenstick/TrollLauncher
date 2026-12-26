//! На Windows вшивает в trolllauncher.exe иконку и описание файла,
//! на Linux — окно на языке Blood (его собирает packaging/blood-ui.sh; без него — прежнее окно).
fn main() {
    let ui = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("blood-ui.tar.zst");
    println!("cargo::rerun-if-changed={}", ui.display());
    let linux = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux");
    let ui = if linux && ui.exists() {
        ui
    } else {
        let none = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("no-ui");
        std::fs::write(&none, b"").unwrap();
        none
    };
    println!("cargo::rustc-env=BLOOD_UI={}", ui.display());
    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico").set("FileDescription", "TrollLauncher").set("ProductName", "TrollLauncher");
        if let Err(e) = res.compile() {
            println!("cargo::warning=иконка exe не вшита: {e}");
        }
    }
}
