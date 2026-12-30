mod actions;
mod address;
mod blocking;
mod border;
mod center;
#[cfg(debug_assertions)]
mod check;
mod closing;
mod comfort;
#[cfg(any(debug_assertions, test))]
mod command_names;
mod commands;
mod delegate;
mod dialogs;
mod downloads;
mod failure;
mod field;
mod fullscreen;
mod geometry;
mod input;
mod isolation;
mod landing;
mod later;
mod leaving;
mod lights;
mod links;
mod menu;
mod new_window;
mod notifications;
mod notifier;
mod opening;
mod pages;
mod permission;
mod popup;
mod private;
mod questions;
mod quit;
mod row;
mod screens;
mod session;
mod settings;
mod shell;
mod site;
mod text;
mod trial;
mod unread;
mod unsaved;
mod watcher;
mod window;
mod zoom;

use std::{fs::File, time::Duration};

use islnd_core::{AppId, AppRecord, Error, Paths, Store, hold_open, log, log_error, log_panics};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSBundle, NSString};
use tauri::{App, RunEvent};

/// How long to wait for islnd to finish changing this app.
const PATIENCE: Duration = Duration::from_secs(10);
const MISSING: &str = "This app's settings are missing. Open islnd to repair it.";

fn main() {
    log_panics();
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    match load() {
        Ok((record, held)) => run(record, held),
        Err(reason) => {
            log_error("can't start", &reason);
            match reason {
                Error::Changing => stop(&reason.to_string(), mtm),
                _ => stop(MISSING, mtm),
            }
        }
    }
}

/// The record, and the lock that keeps islnd from deleting the app while it runs.
fn load() -> Result<(AppRecord, File), Error> {
    let bundle_id = NSBundle::mainBundle().bundleIdentifier();
    let id = bundle_id.and_then(|id| AppId::from_bundle_id(&id.to_string()));
    let id = id.ok_or(Error::InvalidId)?;
    let paths = paths();
    let held = hold_open(&id, &paths, PATIENCE)?;
    Ok((Store::new(&paths).load(&id)?, held))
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

fn stop(message: &str, mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(message));
    alert.addButtonWithTitle(&NSString::from_str("Quit"));
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    alert.runModal();
}

fn run(record: AppRecord, held: File) {
    #[cfg(debug_assertions)]
    let record = check::prepare(record);

    let mut context = tauri::generate_context!();
    context.config_mut().identifier = record.id.bundle_id();
    context.config_mut().product_name = Some(record.name.clone());
    context.package_info_mut().name = record.name.clone();
    context.set_default_window_icon(None);

    let result = tauri::Builder::default()
        .enable_macos_default_menu(false)
        .invoke_handler(tauri::generate_handler![
            commands::back,
            commands::forward,
            commands::reload,
            commands::home,
            commands::new_tab,
            commands::select_tab,
            commands::close_tab,
            commands::show_download,
            commands::ask_about_blocking,
            commands::open_in_browser,
            commands::open_address,
            commands::find,
            commands::close_field,
        ])
        .setup(move |app| {
            open(app, record)?;
            #[cfg(debug_assertions)]
            check::start(app);
            Ok(())
        })
        .build(context);
    match result {
        Ok(app) => app.run(move |_, event| {
            let _held = &held;
            match event {
                RunEvent::Reopen { .. } => window::show(),
                RunEvent::Exit => {
                    session::finish();
                    notifier::finish();
                    questions::abandon();
                    downloads::abandon();
                }
                _ => {}
            }
        }),
        Err(e) => {
            log_error("can't start", &e);
            std::process::exit(1);
        }
    }
}

fn open(app: &mut App, record: AppRecord) -> tauri::Result<()> {
    let mtm = MainThreadMarker::new().expect("setup runs on the main thread");
    let saved = session::start(paths(), record.id.clone(), &record.url);
    downloads::tidy();
    comfort::follow();
    input::watch();
    quit::watch(mtm);
    menu::install(&record.name, record.tabs, mtm);
    site::start(app.handle(), &record, &saved);
    notifier::start(app.handle(), record.notifications, saved.mac_refuses);
    window::build(app, &record.name, saved.frame)?;
    blocking::start(app.handle(), &paths(), &record);
    blocking::prepare(|| {
        site::show_first();
        for name in private::missing() {
            log("this version of macOS lacks a call of WebKit's:");
            log(name);
        }
    });
    settings::follow(app.handle().clone(), &paths(), record);
    Ok(())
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
    fn the_top_row_is_served_the_shared_font() {
        let page = include_str!("../dist/index.html");
        assert!(page.contains(r#"<link rel="stylesheet" href="fonts.css">"#));
        let fonts = include_str!("../dist/fonts.css");
        assert_eq!(fonts, include_str!("../../packages/ui/fonts.css"));
        let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
        for url in fonts.split("url(\"./").skip(1) {
            let file = url.split('"').next().unwrap();
            assert!(dist.join(file).is_file(), "{file}");
        }
        assert!(include_str!("../tauri.conf.json").contains("font-src 'self';"));
    }
}
