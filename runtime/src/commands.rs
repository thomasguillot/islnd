use objc2_web_kit::WKWebView;
use tauri::AppHandle;

use crate::{
    actions::{self, Action},
    address, blocking, closing, downloads, field, opening, site,
};

#[tauri::command]
pub fn back(app: AppHandle) {
    site::on_active(&app, act(Action::Back));
}

#[tauri::command]
pub fn forward(app: AppHandle) {
    site::on_active(&app, act(Action::Forward));
}

#[tauri::command]
pub fn reload(app: AppHandle) {
    site::on_active(&app, act(Action::Reload));
}

#[tauri::command(rename = "blocking")]
pub fn ask_about_blocking(app: AppHandle) {
    site::on_active(&app, |_| blocking::ask());
}

#[tauri::command]
pub fn open_in_browser(app: AppHandle) {
    site::on_active(&app, act(Action::OpenInBrowser));
}

fn act(action: Action) -> impl FnOnce(&WKWebView) + Send + 'static {
    move |page| actions::on_page(action, page)
}

#[tauri::command]
pub fn home(app: AppHandle) {
    site::on_active(&app, site::go_home);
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

/// Goes to what was typed. Says no when it isn't a web address.
#[tauri::command]
pub fn open_address(app: AppHandle, text: &str) -> bool {
    let Some(url) = address::typed(text) else {
        return false;
    };
    site::on_active(&app, move |_| field::go(&url));
    true
}

#[tauri::command]
pub fn find(app: AppHandle, text: String, backwards: bool, typing: bool) {
    site::on_main(&app, move || field::find(text, backwards, typing));
}

#[tauri::command]
pub fn close_field(app: AppHandle) {
    site::on_main(&app, || field::close(true));
}
