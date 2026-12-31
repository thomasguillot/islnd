//! Debug builds only. With ISLND_CHECK set to a log file, the app serves the pages in
//! tests/fixtures on its own address, uses itself through real events, and quits.

mod blocking;
mod clipboard;
mod cookies;
mod crashes;
mod dialogs;
mod downloads;
mod driver;
mod ending;
mod events;
mod fullscreen;
mod hostile;
mod notifications;
mod page;
mod popups;
mod restart;
mod server;
mod shortcuts;
mod signing_in;
mod still;
mod tabs;
mod visit;

use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    sync::Mutex,
    thread::{self, sleep},
    time::Duration,
};

use islnd_core::{AppRecord, Store};
use objc2_foundation::NSURL;
use tauri::{
    ActivationPolicy, App, AppHandle, Wry, utils::config::WindowConfig, webview::WebviewBuilder,
    window::WindowBuilder,
};

use crate::{later::later, site};
use driver::Driver;
pub use notifications::StandIn;

static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log_file() -> Option<PathBuf> {
    env::var_os("ISLND_CHECK").map(PathBuf::from)
}

pub fn on() -> bool {
    log_file().is_some()
}

fn log(line: &str) {
    let path = log_file().expect("only called during a check");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

fn check(name: &str, passed: bool, seen: impl std::fmt::Display) {
    let verdict = if passed { "PASS" } else { "FAIL" };
    let seen = seen.to_string();
    let seen = seen.lines().next().unwrap_or_default();
    log(&format!("{verdict} {name}: {seen}"));
}

fn expect(name: &str, seen: String, wanted: &str) {
    check(name, seen == wanted, seen);
}

pub fn intercepted(url: &NSURL) -> bool {
    if on() {
        let url = url.absoluteString().unwrap().to_string();
        OPENED.lock().unwrap().push(url);
    }
    on()
}

pub fn adapt(builder: WebviewBuilder<Wry>) -> WebviewBuilder<Wry> {
    if on() {
        builder.focused(false).accept_first_mouse(true)
    } else {
        builder
    }
}

pub fn adapt_popup(builder: WindowBuilder<Wry, AppHandle>) -> WindowBuilder<Wry, AppHandle> {
    if on() {
        builder.focused(false)
    } else {
        builder
    }
}

pub fn adapt_window(app: &mut App, config: WindowConfig) -> WindowConfig {
    if !on() {
        return config;
    }
    app.set_activation_policy(ActivationPolicy::Accessory);
    let config = WindowConfig {
        focus: false,
        ..config
    };
    if config.x.is_some() {
        return config;
    }
    WindowConfig {
        width: 640.0,
        height: 440.0,
        x: Some(20.0),
        y: Some(60.0),
        ..config
    }
}

/// Also undoes what a run that broke off left in the settings.
pub fn prepare(record: AppRecord) -> AppRecord {
    if !on() {
        return record;
    }
    clipboard::use_private();
    server::start(record.url.port().unwrap());
    let is_refused = env::var("ISLND_CHECK_ONLY").as_deref() == Ok("refused");
    if is_refused {
        notifications::refuse();
    }
    let record = AppRecord {
        tabs: true,
        toolbar: true,
        notifications: is_refused,
        unread_count: false,
        ..record
    };
    let record = blocking::prepare(record);
    Store::new(&crate::paths()).save(&record).unwrap();
    record
}

pub fn start(app: &App) {
    if !on() {
        return;
    }
    start_with_a_page(app.handle().clone());
}

fn start_with_a_page(app: AppHandle) {
    if site::active().is_none() {
        return later(0.02, move || start_with_a_page(app));
    }
    let driver = Driver::new(&app);
    thread::spawn(move || {
        let run = std::panic::AssertUnwindSafe(|| {
            let wanted = env::var("ISLND_CHECK_ONLY").unwrap_or("page".into());
            driver.wait("the first page", || {
                wanted.starts_with("restored")
                    || wanted == "refused"
                    || driver.title().starts_with("Home")
            });
            // The top row ignores clicks until it has been drawn.
            sleep(Duration::from_millis(500));
            for part in wanted.split(',') {
                log(&format!("== {part}"));
                match part {
                    "page" => driver.everything(),
                    "certificate" => driver.certificate(),
                    "windows" => driver.windows(),
                    "popups" => driver.small_windows(),
                    "shortcuts" => driver.shortcuts(),
                    "signing_in" => driver.signing_in(),
                    "settings" => driver.settings(),
                    "settings_item" => driver.settings_item(),
                    "hiding" => driver.hiding(),
                    "ending" => driver.ending(),
                    "quitting" => driver.quitting(),
                    "restored" => driver.restored(),
                    "fullscreen" => driver.fullscreen(),
                    "still" => driver.still(),
                    "dialogs" => driver.dialogs(),
                    "downloads" => driver.downloads(),
                    "notifications" => driver.notifications(),
                    "hostile" => driver.hostile(),
                    "refused" => driver.still_refused(),
                    "unread" => driver.unread(),
                    "blocking" => driver.blocking(),
                    "cookies" => driver.cookies(),
                    "cookies_hostile" => driver.cookies_hostile(),
                    "crashes" => driver.crashes(),
                    "crashes_and_history" => driver.crashes_and_history(),
                    "still_off" => driver.still_off(),
                    "cut" => driver.cut(),
                    "damaged_middle" | "damaged_end" => driver.damaged(),
                    "later_middle" => driver.damaged_later("later-middle"),
                    "later_end" => driver.damaged_later("later-end"),
                    "later_blocked" => driver.damaged_later("later-blocked"),
                    "signing_in_blocking" => driver.signing_in_blocking(),
                    _ => panic!("no check called {part}"),
                }
            }
        });
        let result = std::panic::catch_unwind(run);
        check("the run finished", result.is_ok(), "");
        driver.app.exit(0);
    });
}

fn opened() -> String {
    OPENED.lock().unwrap().join(" ")
}
