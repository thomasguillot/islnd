use std::{fs, path::Path};

fn main() {
    let dist = Path::new("dist");
    let tokens = Path::new("../packages/ui/tokens.css");
    fs::create_dir_all(dist).unwrap();
    for name in ["index.html", "style.css", "toolbar.js"] {
        fs::copy(Path::new("ui").join(name), dist.join(name)).unwrap();
    }
    fs::copy(tokens, dist.join("tokens.css")).unwrap();
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed={}", tokens.display());

    let commands = &["back", "forward", "reload", "home", "open_in_browser"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).unwrap();
}
