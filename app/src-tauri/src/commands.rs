use std::{sync::Arc, thread, time::Duration};

use islnd_core::{log_error, parse_address};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, async_runtime::spawn_blocking};

use crate::{
    dto::{App, Deleted, Details, Draft, Library, Refreshed, Site},
    error::{ErrorCode, Failure},
    filters,
    maker::Maker,
    self_update::{Answer, Updates},
};

type Shared<'a> = State<'a, Arc<Maker>>;

// Files, processes and the network all take time, so none of it runs on the main thread.
async fn run<T: Send + 'static>(
    maker: Shared<'_>,
    work: impl FnOnce(&Maker) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let maker = maker.inner().clone();
    spawn_blocking(move || work(&maker))
        .await
        .unwrap_or_else(|e| Err(Failure::new(ErrorCode::Unexpected, e)))
}

// Sent once apps have been brought up to date, after starting or after one quits.
const REFRESHED: &str = "apps-refreshed";

pub fn report<R: Runtime>(app: &AppHandle<R>, refreshed: Refreshed) {
    if let Err(e) = app.emit(REFRESHED, refreshed) {
        log_error("can't tell the page that apps were updated", &e);
    }
}

// Sent when "Reduce transparency" may have changed.
const TRANSPARENCY: &str = "transparency-reduced";

pub fn report_transparency<R: Runtime>(app: &AppHandle<R>, is_reduced: bool) {
    if let Err(e) = app.emit(TRANSPARENCY, is_reduced) {
        log_error("can't tell the page about transparency", &e);
    }
}

const HELP_WANTED: &str = "help-wanted";

pub fn show_help<R: Runtime>(app: &AppHandle<R>) {
    ask_page(app, HELP_WANTED, "can't ask the page for the help");
}

fn ask_page<R: Runtime>(app: &AppHandle<R>, event: &str, failed: &'static str) {
    // In the Dock, the window would show it unseen.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
    }
    if let Err(e) = app.emit(event, ()) {
        log_error(failed, &e);
    }
}

const UPDATE_WANTED: &str = "update-wanted";

pub fn show_update<R: Runtime>(app: &AppHandle<R>) {
    ask_page(app, UPDATE_WANTED, "can't ask the page for updates");
}

const SETTINGS_WANTED: &str = "settings-wanted";

/// Something opened islnd again, maybe one of the apps to have its settings shown. The page asks.
pub fn opened_again<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
    }
    if let Err(e) = app.emit(SETTINGS_WANTED, ()) {
        log_error("can't tell the page that settings may be wanted", &e);
    }
}

// The update starts with the first list, as the page is listening for its result by then.
fn start_refresh<R: Runtime>(app: AppHandle<R>, maker: Arc<Maker>) {
    if !maker.claim_refresh() {
        return;
    }
    thread::spawn(move || report(&app, maker.refresh_all()));
}

#[tauri::command]
pub async fn list_apps<R: Runtime>(
    app: AppHandle<R>,
    maker: Shared<'_>,
) -> Result<Library, Failure> {
    let refreshed = maker.inner().clone();
    let library = run(maker, Maker::list).await;
    start_refresh(app, refreshed);
    library
}

#[tauri::command]
pub async fn look_up_site(maker: Shared<'_>, url: String) -> Result<Site, Failure> {
    let url = parse_address(&url)?;
    let stop = maker.look_ups.next();
    run(maker, move |maker| maker.look_up(&url, &stop)).await
}

#[tauri::command]
pub async fn cancel_look_up(maker: Shared<'_>) -> Result<(), Failure> {
    maker.look_ups.cancel();
    Ok(())
}

#[tauri::command]
pub async fn make_app<R: Runtime>(
    app: AppHandle<R>,
    maker: Shared<'_>,
    draft: Draft,
) -> Result<App, Failure> {
    let made = run(maker, move |maker| maker.make(&draft)).await;
    if made.is_ok() {
        filters::check_soon(&app);
    }
    made
}

#[tauri::command]
pub async fn change_app<R: Runtime>(
    app: AppHandle<R>,
    maker: Shared<'_>,
    id: String,
    draft: Draft,
) -> Result<App, Failure> {
    let changed = run(maker, move |maker| maker.change(&id, &draft)).await;
    if changed.is_ok() {
        filters::check_soon(&app);
    }
    changed
}

#[tauri::command]
pub async fn repair_app(maker: Shared<'_>, id: String) -> Result<App, Failure> {
    run(maker, move |maker| maker.repair(&id)).await
}

#[tauri::command]
pub async fn delete_app(
    maker: Shared<'_>,
    id: String,
    remove_data_anyway: bool,
) -> Result<Deleted, Failure> {
    run(maker, move |maker| maker.delete(&id, remove_data_anyway)).await
}

#[tauri::command]
pub async fn clear_app_data(maker: Shared<'_>, id: String) -> Result<(), Failure> {
    run(maker, move |maker| maker.clear_data(&id)).await
}

#[tauri::command]
pub async fn open_app(maker: Shared<'_>, id: String) -> Result<(), Failure> {
    run(maker, move |maker| maker.open(&id)).await
}

#[tauri::command]
pub async fn quit_app(maker: Shared<'_>, id: String) -> Result<(), Failure> {
    run(maker, move |maker| maker.quit(&id)).await
}

#[tauri::command]
pub async fn open_notification_settings(maker: Shared<'_>, id: String) -> Result<(), Failure> {
    run(maker, move |maker| maker.open_notification_settings(&id)).await
}

#[tauri::command]
pub async fn app_details(maker: Shared<'_>, id: String) -> Result<Details, Failure> {
    run(maker, move |maker| maker.details(&id)).await
}

#[tauri::command]
pub async fn choose_picture(maker: Shared<'_>) -> Result<Option<String>, Failure> {
    run(maker, Maker::choose_picture).await
}

#[tauri::command]
pub async fn read_picture(maker: Shared<'_>, picture: String) -> Result<String, Failure> {
    run(maker, move |maker| maker.read_picture(&picture)).await
}

#[tauri::command]
pub async fn take_wanted_settings(maker: Shared<'_>) -> Result<Option<String>, Failure> {
    run(maker, |maker| Ok(maker.take_wanted_settings())).await
}

type SharedUpdates<'a> = State<'a, Arc<Updates>>;

// How long replacing islnd waits for the changes to apps under way to end.
const INSTALL_WAIT: Duration = Duration::from_secs(15);

#[tauri::command]
pub async fn look_for_update<R: Runtime>(
    app: AppHandle<R>,
    updates: SharedUpdates<'_>,
    asked: bool,
) -> Result<Answer, Failure> {
    updates.look(&app, asked).await
}

#[tauri::command]
pub async fn download_update<R: Runtime>(
    app: AppHandle<R>,
    updates: SharedUpdates<'_>,
) -> Result<(), Failure> {
    updates.download(&app).await
}

#[tauri::command]
pub async fn cancel_update(updates: SharedUpdates<'_>) -> Result<(), Failure> {
    updates.cancel();
    Ok(())
}

/// Quits islnd once it is replaced, and the new one opens.
#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    maker: Shared<'_>,
    updates: SharedUpdates<'_>,
) -> Result<(), Failure> {
    let updates = updates.inner().clone();
    run(maker, move |maker| updates.install(maker, INSTALL_WAIT)).await?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn skip_update(updates: SharedUpdates<'_>, version: String) -> Result<(), Failure> {
    updates.skip(&version)
}
