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
mod cookies;
mod delegate;
mod dialogs;
mod downloads;
mod failure;
mod field;
mod fullscreen;
mod geometry;
mod input;
mod islnd;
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

use std::{fs::File, io::ErrorKind, time::Duration};

use islnd_core::{AppId, AppRecord, Error, Paths, Store, hold_open, log, log_error, log_panics};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSBundle, NSString};
use tauri::{App, RunEvent};

/// How long to wait for islnd to finish changing this app.
const PATIENCE: Duration = Duration::from_secs(10);

fn main() {
    log_panics();
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    match load() {
        Ok((record, held)) => run(record, held),
        Err(reason) => {
            log_error("can't start", &reason);
            stop(&explained(&reason), mtm);
        }
    }
}

/// What to tell the person. It only names a way out that islnd has.
fn explained(reason: &Error) -> String {
    let start_again = "islnd can't repair it. Delete it in islnd, then add the website again.";
    match reason {
        Error::Changing | Error::NewerVersion => reason.to_string(),
        Error::InvalidId => "Part of this app is damaged. Open islnd to repair it.".to_owned(),
        Error::Io(e) if e.kind() == ErrorKind::NotFound => {
            format!("This app's settings are missing. {start_again}")
        }
        Error::Format(_)
        | Error::InvalidName(_)
        | Error::InvalidAddress(_)
        | Error::DesignTooLarge
        | Error::UnreadableDesign => {
            format!("This app's settings can't be read. {start_again}")
        }
        _ => "This app couldn't be started. Try again in a moment.".to_owned(),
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
    cookies::start(&record);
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
    fn only_what_islnd_can_do_is_promised() {
        let said = |reason: Error| {
            let text = explained(&reason);
            (text.contains("to repair it"), text.contains("Delete it"))
        };
        let io = |kind: ErrorKind| Error::Io(kind.into());
        assert_eq!(said(Error::InvalidId), (true, false));
        assert_eq!(said(io(ErrorKind::NotFound)), (false, true));
        assert_eq!(said(Error::Format("cut".into())), (false, true));
        assert_eq!(said(Error::InvalidAddress("x".into())), (false, true));
        assert_eq!(said(io(ErrorKind::PermissionDenied)), (false, false));
        assert_eq!(said(Error::Changing), (false, false));
        assert!(!explained(&Error::InvalidAddress("me.test".into())).contains("me.test"));
        assert_eq!(
            explained(&Error::NewerVersion),
            "This app was made with a newer islnd. Update islnd."
        );
    }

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
