use std::{env, fs, path::Path};

include!("src/command_names.rs");

const PLACEHOLDER: &str = "<!doctype html><title>islnd</title><p>Build the page first.</p>\n";

fn main() {
    // Lets cargo build and test without Node, but never lets a release ship without the page.
    // Written only when there is no page, as writing it again would rebuild the app each time.
    let page = Path::new("../dist/index.html");
    if !page.exists() {
        fs::create_dir_all("../dist").unwrap();
        fs::write(page, PLACEHOLDER).unwrap();
    }
    assert!(
        env::var("PROFILE").as_deref() != Ok("release")
            || fs::read_to_string(page).is_ok_and(|html| html != PLACEHOLDER),
        "Build the page before a release build: pnpm --dir app build"
    );
    println!("cargo:rerun-if-changed=../dist");

    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).unwrap();
}
