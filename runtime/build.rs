use std::{fs, path::Path};

#[path = "src/command_names.rs"]
mod command_names;

fn main() {
    let dist = Path::new("dist");
    let tokens = Path::new("../packages/ui/tokens.css");
    fs::create_dir_all(dist).unwrap();
    for name in [
        "index.html",
        "style.css",
        "tabs.css",
        "field.css",
        "tabs.js",
        "toolbar.js",
        "field.js",
    ] {
        fs::copy(Path::new("ui").join(name), dist.join(name)).unwrap();
    }
    fs::copy(tokens, dist.join("tokens.css")).unwrap();
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed={}", tokens.display());

    let manifest = tauri_build::AppManifest::new().commands(&command_names::COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).unwrap();
}
