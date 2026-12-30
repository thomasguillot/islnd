use std::{env, fs, path::Path};

use base64::{Engine, engine::general_purpose::STANDARD};

#[path = "src/command_names.rs"]
mod command_names;

fn main() {
    let dist = Path::new("dist");
    let tokens = Path::new("../packages/ui/tokens.css");
    fs::create_dir_all(dist).unwrap();
    for name in [
        "index.html",
        "glass.css",
        "style.css",
        "tabs.css",
        "field.css",
        "tabs.js",
        "toolbar.js",
        "field.js",
        "glide.js",
    ] {
        fs::copy(Path::new("ui").join(name), dist.join(name)).unwrap();
    }
    fs::copy(tokens, dist.join("tokens.css")).unwrap();
    share_font(dist);
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed={}", tokens.display());

    let manifest = tauri_build::AppManifest::new().commands(&command_names::COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).unwrap();
}

// The top row loads the files. Our pages in a site's web view get them inline, as nothing
// serves them a file.
fn share_font(dist: &Path) {
    let shared = Path::new("../packages/ui");
    let css = fs::read_to_string(shared.join("fonts.css")).unwrap();
    fs::create_dir_all(dist.join("fonts")).unwrap();
    let mut inline = css.clone();
    for url in css.split("url(\"./").skip(1) {
        let file = url.split('"').next().unwrap();
        fs::copy(shared.join(file), dist.join(file)).unwrap();
        let data = STANDARD.encode(fs::read(shared.join(file)).unwrap());
        inline = inline.replace(
            &format!("./{file}"),
            &format!("data:font/woff2;base64,{data}"),
        );
    }
    fs::write(dist.join("fonts.css"), &css).unwrap();
    let out = env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&out).join("fonts.css"), inline).unwrap();
    println!(
        "cargo:rerun-if-changed={}",
        shared.join("fonts.css").display()
    );
    println!("cargo:rerun-if-changed={}", shared.join("fonts").display());
}
