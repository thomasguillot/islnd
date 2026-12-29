use tauri::AppHandle;

use crate::{links, site};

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
        if let Some(url) = unsafe { webview.URL() }
            && links::is_web(&url)
        {
            links::open(&url);
        }
    });
}
