use objc2_foundation::{NSString, NSURL};
use tauri::AppHandle;

use crate::{closing, downloads, links, opening, site};

#[tauri::command]
pub fn back(app: AppHandle) {
    site::on_active(&app, |webview| {
        unsafe { webview.goBack() };
    });
}

#[tauri::command]
pub fn forward(app: AppHandle) {
    site::on_active(&app, |webview| {
        unsafe { webview.goForward() };
    });
}

#[tauri::command]
pub fn reload(app: AppHandle) {
    site::on_active(&app, |webview| {
        unsafe { webview.reload() };
    });
}

#[tauri::command]
pub fn home(app: AppHandle) {
    site::on_active(&app, site::go_home);
}

#[tauri::command]
pub fn open_in_browser(app: AppHandle) {
    site::on_active(&app, |webview| {
        let page = links::page(webview).map(|page| NSString::from_str(page.as_str()));
        if let Some(url) = page.and_then(|page| NSURL::URLWithString(&page))
            && links::is_web(&url)
        {
            links::open(&url);
        }
    });
}

#[tauri::command]
pub fn new_tab(app: AppHandle) {
    site::on_main(&app, opening::open_home);
}

#[tauri::command]
pub fn select_tab(app: AppHandle, id: u32) {
    site::on_main(&app, move || site::show(id));
}

#[tauri::command]
pub fn close_tab(app: AppHandle, id: u32) {
    site::on_main(&app, move || closing::request(id));
}

#[tauri::command]
pub fn show_download(app: AppHandle, id: u32) {
    site::on_main(&app, move || downloads::show(id));
}
