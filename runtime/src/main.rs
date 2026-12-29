mod address;
#[cfg(debug_assertions)]
mod check;
mod closing;
#[cfg(any(debug_assertions, test))]
mod command_names;
mod commands;
mod delegate;
mod dialogs;
mod downloads;
mod failure;
mod geometry;
mod input;
mod landing;
mod later;
mod links;
mod new_window;
mod opening;
mod permission;
mod popup;
mod questions;
mod row;
mod shell;
mod site;

use islnd_core::{AppId, AppRecord, Paths, Store};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationActivationPolicy, NSAutoresizingMaskOptions,
};
use objc2_foundation::{NSBundle, NSString};
use tauri::{
    App, LogicalPosition, LogicalSize, RunEvent, TitleBarStyle, Url, WebviewUrl,
    utils::config::{LogicalPosition as ConfigPosition, WindowConfig},
    webview::{PageLoadEvent, WebviewBuilder},
    window::WindowBuilder,
};

const WIDTH: f64 = 1000.0;
const HEIGHT: f64 = 680.0;

fn main() {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    match load() {
        Ok(record) => run(record),
        Err(reason) => {
            eprintln!("{reason}");
            show_missing(mtm);
        }
    }
}

fn load() -> Result<AppRecord, String> {
    let bundle_id = NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
        .unwrap_or_default();
    let id = AppId::from_bundle_id(&bundle_id)
        .ok_or_else(|| format!("\"{bundle_id}\" isn't an Islnd app."))?;
    Store::new(&paths()).load(&id).map_err(|e| e.to_string())
}

fn paths() -> Paths {
    #[cfg(debug_assertions)]
    if let Some(data) = std::env::var_os("ISLND_DATA") {
        return Paths {
            apps: std::path::Path::new(&data).join("Applications"),
            data: data.into(),
        };
    }
    Paths::data_only()
}

fn show_missing(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        "This app's settings are missing. Open Islnd to repair it.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Quit"));
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    alert.runModal();
}

fn run(record: AppRecord) {
    let mut context = tauri::generate_context!();
    context.config_mut().identifier = record.id.bundle_id();
    context.config_mut().product_name = Some(record.name.clone());
    context.package_info_mut().name = record.name.clone();
    context.set_default_window_icon(None);

    #[cfg(debug_assertions)]
    check::prepare(&record);

    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::back,
            commands::forward,
            commands::reload,
            commands::home,
            commands::new_tab,
            commands::select_tab,
            commands::close_tab,
            commands::show_download,
            commands::open_in_browser,
        ])
        .setup(move |app| {
            input::watch();
            open_window(app, &record)?;
            #[cfg(debug_assertions)]
            check::start(app);
            Ok(())
        })
        .build(context);
    match result {
        Ok(app) => app.run(|_, event| {
            if let RunEvent::Exit = event {
                questions::abandon();
                downloads::abandon();
            }
        }),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

fn open_window(app: &mut App, record: &AppRecord) -> tauri::Result<()> {
    let config = WindowConfig {
        label: "main".to_owned(),
        title: record.name.clone(),
        width: WIDTH,
        height: HEIGHT,
        min_width: Some(640.0),
        min_height: Some(320.0),
        title_bar_style: TitleBarStyle::Overlay,
        hidden_title: true,
        traffic_light_position: record
            .toolbar
            .then_some(ConfigPosition { x: 20.0, y: 24.0 }),
        ..WindowConfig::default()
    };
    #[cfg(debug_assertions)]
    let config = check::adapt_window(app, config);
    let layout = geometry::layout(config.width, config.height, record.toolbar);
    let window = WindowBuilder::from_config(app, &config)?.build()?;

    site::start(&window, &record.name, &record.url, record.toolbar);
    let toolbar = WebviewBuilder::new("toolbar", WebviewUrl::App("index.html".into()))
        .on_navigation(is_top_row)
        .on_page_load(|_, page| {
            if page.event() == PageLoadEvent::Finished {
                row::push_row();
            }
        });
    let toolbar = window.add_child(
        site::common(toolbar),
        LogicalPosition::new(layout.toolbar.x, layout.toolbar.y),
        LogicalSize::new(layout.toolbar.width, layout.toolbar.height),
    )?;
    toolbar.with_webview(|platform| {
        let view = site::native(&platform);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        site::keep_top_row(view);
    })?;

    site::open_first(&window)
}

fn is_top_row(url: &Url) -> bool {
    // Tauri serves index.html at the bare address.
    matches!(url.as_str(), "tauri://localhost" | "tauri://localhost/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_row_may_call_every_command_and_little_else() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/toolbar.json")).unwrap();
        let mut wanted: Vec<_> = command_names::COMMANDS
            .iter()
            .map(|command| format!("allow-{}", command.replace('_', "-")))
            .collect();
        wanted.push("core:window:allow-start-dragging".into());
        wanted.push("core:window:allow-internal-toggle-maximize".into());
        assert_eq!(capability["permissions"], serde_json::json!(wanted));
        assert_eq!(capability["webviews"], serde_json::json!(["toolbar"]));
    }

    #[test]
    fn the_top_row_only_shows_its_own_page() {
        assert!(is_top_row(&"tauri://localhost".parse().unwrap()));
        for url in [
            "tauri://localhost/other.html",
            "tauri://evil/",
            "https://localhost/",
            "file:///index.html",
            "about:blank",
        ] {
            assert!(!is_top_row(&url.parse().unwrap()), "{url}");
        }
    }
}
