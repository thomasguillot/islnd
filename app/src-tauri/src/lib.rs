mod changes;
mod command_names;
mod commands;
mod drawing;
mod dto;
mod error;
mod filters;
mod icons;
mod look_ups;
mod mac;
mod maker;
mod menu;
mod only_one;
mod picture;
mod self_update;
mod updates;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use islnd_core::{BUNDLE_PREFIX, Paths, SiteData, log_error, log_panics, macos_major};
use only_one::Claim;
use tauri::{
    App, Builder, Context, Manager, RunEvent, Runtime, Url, WebviewWindowBuilder,
    webview::{NewWindowResponse, PermissionResponse},
};

pub use command_names::COMMANDS;
pub use drawing::draw_picture;
pub use dto::Refreshed;
pub use error::{ErrorCode, Failure};
pub use filters::{Outcome, Problem, update, update_within, wakes};
pub use maker::{Maker, Setup, System};
pub use self_update::{Answer, Source, Updates};

const QUIT_WAIT: Duration = Duration::from_secs(10);
// How long quitting islnd waits for the changes to apps under way to end.
const EXIT_WAIT: Duration = Duration::from_secs(15);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn context<R: Runtime>() -> Context<R> {
    tauri::generate_context!()
}

pub fn builder<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder.invoke_handler(tauri::generate_handler![
        commands::list_apps,
        commands::look_up_site,
        commands::cancel_look_up,
        commands::make_app,
        commands::change_app,
        commands::repair_app,
        commands::delete_app,
        commands::clear_app_data,
        commands::open_app,
        commands::quit_app,
        commands::open_notification_settings,
        commands::app_details,
        commands::choose_picture,
        commands::read_picture,
        commands::take_wanted_settings,
        commands::look_for_update,
        commands::download_update,
        commands::cancel_update,
        commands::install_update,
        commands::skip_update,
    ])
}

pub fn is_own_page(url: &Url) -> bool {
    // Tauri serves index.html at the bare address.
    matches!(url.as_str(), "tauri://localhost" | "tauri://localhost/")
}

/// Tells the page before it is drawn, so that it never shows glass it has to take back.
pub fn transparency_script(is_reduced: bool) -> String {
    format!("window.isTransparencyReduced = {is_reduced};")
}

struct Places {
    paths: Paths,
    data: SiteData,
    trash: Option<PathBuf>,
    template: Option<PathBuf>,
}

fn places() -> Places {
    // Test folders, which a release build never looks for.
    #[cfg(debug_assertions)]
    {
        let folder = |name| std::env::var_os(name).map(PathBuf::from);
        let apps = folder("ISLND_APPS");
        if let Some(data) = folder("ISLND_DATA") {
            return Places {
                data: SiteData {
                    library: data.join("Library"),
                    temporary: data.join("C"),
                },
                trash: Some(data.join("Trash")),
                template: folder("ISLND_TEMPLATE"),
                paths: Paths {
                    apps: apps.unwrap_or_else(|| data.join("Applications")),
                    data,
                },
            };
        }
        // Half a test setup would put test apps among the real ones.
        assert!(apps.is_none(), "ISLND_APPS needs ISLND_DATA");
    }
    Places {
        paths: Paths::system(),
        data: SiteData::system(),
        trash: None,
        template: None,
    }
}

pub fn run() {
    log_panics();
    drawing::run_if_asked();
    let places = places();
    filters::run_if_asked(&places.paths);
    let mut lock = match only_one::claim(&places.paths.data) {
        Claim::Ours(lock) => Some(lock),
        Claim::Theirs(process) => {
            if let Some(process) = process {
                mac::bring_forward(process);
            }
            return;
        }
        // A lock that can't be taken at all must not keep islnd from starting.
        Claim::Unknown(e) => {
            log_error("can't check for another islnd", &e);
            None
        }
    };
    let context = context();
    let source = self_update::source(context.config().plugins.0.get("updater"));
    // Without its own place, islnd still works, and only can't be replaced.
    let program = std::env::current_exe().unwrap_or_default();
    let updates = Arc::new(Updates::new(&places.paths.data, source, program));
    let result = builder(Builder::default())
        .manage(updates.clone())
        .menu(menu::build)
        .on_menu_event(menu::choose)
        .setup(move |app| {
            start(app, places)?;
            Ok(())
        })
        .build(context);
    match result {
        // Closing the window and quitting from the menu or the Dock both end here.
        Ok(app) => app.run(move |app, event| match event {
            RunEvent::Reopen { .. } => commands::opened_again(app),
            RunEvent::Exit => {
                if let Some(maker) = app.try_state::<Arc<Maker>>() {
                    maker.stop_changes(EXIT_WAIT);
                }
                // A program that is just being started holds a copy, so closing isn't enough.
                if let Some(lock) = lock.take() {
                    let _ = lock.unlock();
                }
                updates.open_new();
            }
            _ => {}
        }),
        Err(e) => {
            log_error("can't start", &e);
            std::process::exit(1);
        }
    }
}

fn start(app: &mut App, places: Places) -> tauri::Result<()> {
    let template = match places.template {
        Some(template) => template,
        None => app.path().resource_dir()?.join("template"),
    };
    filters::keep_fresh(app.handle());
    menu::add_shortcuts();
    let setup = Setup {
        paths: places.paths,
        data: places.data,
        template,
        macos: macos_major(),
        quit_wait: QUIT_WAIT,
    };
    let system = mac::Mac {
        app: app.handle().clone(),
        trash_folder: places.trash,
    };
    let maker = Arc::new(Maker::new(setup, Box::new(system)));
    app.manage(maker.clone());

    let handle = app.handle().clone();
    mac::watch_quits(move |bundle_id| {
        if !bundle_id.starts_with(BUNDLE_PREFIX) {
            return;
        }
        let (handle, maker) = (handle.clone(), maker.clone());
        thread::spawn(move || {
            if let Some(refreshed) = maker.app_quit(&bundle_id) {
                commands::report(&handle, refreshed);
            }
        });
    });

    let handle = app.handle().clone();
    mac::watch_display_settings(move || {
        commands::report_transparency(&handle, mac::is_transparency_reduced());
    });

    #[cfg(debug_assertions)]
    self_update::unattended::run(
        app.handle(),
        app.state::<Arc<Updates>>().inner().clone(),
        app.state::<Arc<Maker>>().inner().clone(),
    );

    #[cfg_attr(not(debug_assertions), expect(unused_mut))]
    let mut config = app.config().app.windows[0].clone();
    #[cfg(debug_assertions)]
    if self_update::unattended::is_wanted() {
        config.visible = false;
    }
    let window = WebviewWindowBuilder::from_config(app, &config)?
        .initialization_script(transparency_script(mac::is_transparency_reduced()))
        .on_navigation(is_own_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        // Without a handler, the camera and microphone are granted without asking.
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .build()?;
    mac::remember_place(window.ns_window()?);
    Ok(())
}
