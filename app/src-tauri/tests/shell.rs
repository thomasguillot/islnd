use islnd_app::{COMMANDS, ErrorCode, is_own_page, transparency_script};
use serde_json::{Value, json};

const BINDINGS: &str = include_str!("../../src/bindings.ts");
const CAPABILITY: &str = include_str!("../capabilities/main.json");
const CONFIG: &str = include_str!("../tauri.conf.json");

fn listed(name: &str) -> Vec<&'static str> {
    let start = format!("export const {name} = [");
    let (_, rest) = BINDINGS.split_once(&start).expect(name);
    let (list, _) = rest.split_once(']').expect(name);
    list.split('"').skip(1).step_by(2).collect()
}

fn codes() -> Vec<String> {
    ErrorCode::ALL
        .iter()
        .map(|code| serde_json::to_value(code).unwrap().as_str().unwrap().into())
        .collect()
}

#[test]
fn the_page_knows_the_same_commands_and_error_codes() {
    assert_eq!(listed("commandNames"), COMMANDS);
    assert_eq!(listed("errorCodes"), codes());
    for command in COMMANDS {
        let call = format!("(\"{command}\"");
        assert!(BINDINGS.contains(&call), "{command} is never called");
    }
}

#[test]
fn every_error_code_has_words_in_both_languages() {
    for text in [
        include_str!("../../src/locales/en/common.json"),
        include_str!("../../src/locales/en-GB/common.json"),
    ] {
        let words: Value = serde_json::from_str(text).unwrap();
        let errors = words["errors"].as_object().unwrap();
        let mut known: Vec<_> = errors.keys().cloned().collect();
        let mut wanted = codes();
        known.sort();
        wanted.sort();
        assert_eq!(known, wanted);
        assert!(!text.contains('\u{2014}'));
    }
}

#[test]
fn the_window_may_only_use_these_commands_and_be_dragged() {
    let capability: Value = serde_json::from_str(CAPABILITY).unwrap();
    let mut wanted: Vec<String> = COMMANDS
        .iter()
        .map(|command| format!("allow-{}", command.replace('_', "-")))
        .collect();
    wanted.extend(
        [
            "core:window:allow-start-dragging",
            "core:window:allow-internal-toggle-maximize",
            "core:event:allow-listen",
            "core:event:allow-unlisten",
        ]
        .map(String::from),
    );
    assert_eq!(capability["permissions"], json!(wanted));
    assert_eq!(capability["windows"], json!(["main"]));
    assert_eq!(capability["remote"], Value::Null);
}

#[test]
fn the_window_and_its_policy_are_as_agreed() {
    let config: Value = serde_json::from_str(CONFIG).unwrap();
    let app = &config["app"];
    assert_eq!(app["withGlobalTauri"], false);
    let window = &app["windows"][0];
    assert_eq!(window["width"], 1000);
    assert_eq!(window["height"], 680);
    assert_eq!(window["minWidth"], 720);
    assert_eq!(window["minHeight"], 520);
    assert_eq!(window["titleBarStyle"], "Overlay");
    // Its events would give the page the paths of the files dragged over the window.
    assert_eq!(window["dragDropEnabled"], false);
    let csp = app["security"]["csp"].as_str().unwrap();
    assert!(csp.contains("default-src 'self'; script-src 'self';"));
    assert!(csp.contains("img-src 'self' data: blob:;"));
    assert!(!csp.contains("unsafe"));
    assert_eq!(app["security"]["devCsp"], Value::Null);
    assert_eq!(
        app["security"]["dangerousDisableAssetCspModification"],
        Value::Null
    );
}

#[test]
fn the_page_is_told_about_reduce_transparency() {
    assert_eq!(
        transparency_script(true),
        "window.isTransparencyReduced = true;"
    );
    assert_eq!(
        transparency_script(false),
        "window.isTransparencyReduced = false;"
    );
    assert!(BINDINGS.contains("window.isTransparencyReduced === true"));
    let commands = include_str!("../src/commands.rs");
    assert!(commands.contains("\"transparency-reduced\""));
    assert!(BINDINGS.contains("(\"transparency-reduced\""));
}

#[test]
fn the_window_stays_on_its_own_page() {
    assert!(is_own_page(&"tauri://localhost".parse().unwrap()));
    assert!(is_own_page(&"tauri://localhost/".parse().unwrap()));
    for url in [
        "tauri://localhost/other.html",
        "tauri://evil/",
        "http://localhost:1420/",
        "https://example.com/",
        "file:///etc/hosts",
        "data:text/html,hello",
        "about:blank",
    ] {
        assert!(!is_own_page(&url.parse().unwrap()), "{url}");
    }
}

// A window can't be asked what it was built with, so the source is.
#[test]
fn the_window_is_built_to_stay_on_its_own_page() {
    let config: Value = serde_json::from_str(CONFIG).unwrap();
    // Tauri would otherwise open it by itself, without any of this.
    assert_eq!(config["app"]["windows"][0]["create"], false);
    let (_, built) = include_str!("../src/lib.rs")
        .split_once("WebviewWindowBuilder::from_config(app, &config)?")
        .unwrap();
    let (built, _) = built.split_once(".build()?").unwrap();
    assert!(built.contains(".on_navigation(is_own_page)"), "{built}");
}
