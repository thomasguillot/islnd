//! The field in the top row, for an address or for a word to find.

use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::NSBeep;
use objc2_foundation::NSString;
use objc2_web_kit::{WKFindConfiguration, WKFindResult, WKWebView};
use serde::Serialize;
use tauri::Url;

use crate::{later::later, links, row, site, window};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Address,
    Find,
}

thread_local! {
    static OPEN: Cell<Option<Kind>> = const { Cell::new(None) };
    static SOUGHT: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn is_open() -> bool {
    OPEN.get().is_some()
}

pub fn ask_address() {
    let page = site::active().and_then(|webview| links::page(&webview));
    let address = page.filter(|url| matches!(url.scheme(), "http" | "https"));
    open(
        Kind::Address,
        &address.map(without_credentials).unwrap_or_default(),
    );
}

/// For a new tab, which already loads the home page.
pub fn offer_address() {
    open(Kind::Address, "");
}

pub fn ask_find() {
    open(Kind::Find, &SOUGHT.with_borrow(Clone::clone));
}

fn open(kind: Kind, text: &str) {
    OPEN.set(Some(kind));
    window::show();
    window::arrange();
    if let (Some(window), Some(row)) = (window::native(), site::top_row()) {
        window.makeFirstResponder(Some(&row));
    }
    row::run("showField", &(kind, text));
}

/// Hides the field, and gives the page the keyboard unless a click already does.
pub fn close(focus_page: bool) {
    if OPEN.take().is_none() {
        return;
    }
    window::arrange();
    row::run("hideField", &());
    if focus_page {
        site::show_active(true);
    }
}

/// A click or key press in a page ends the field, once the page has it.
pub fn pressed_elsewhere() {
    if is_open() {
        later(0.0, || close(false));
    }
}

pub fn go(url: &Url) {
    close(true);
    if let Some(webview) = site::active() {
        links::load(&webview, url);
    }
}

pub fn can_find_again() -> bool {
    SOUGHT.with_borrow(|sought| !sought.is_empty())
}

pub fn find_again(backwards: bool) {
    find(SOUGHT.with_borrow(Clone::clone), backwards, false);
}

/// Selects the next match. While someone types, the match already selected may stay.
pub fn find(text: String, backwards: bool, typing: bool) {
    SOUGHT.replace(text.clone());
    let Some(webview) = site::active() else {
        return;
    };
    if text.is_empty() {
        return tell(&text, true);
    }
    if typing {
        start_from_selection(&webview);
    }
    let mtm = MainThreadMarker::from(&*webview);
    let sought = NSString::from_str(&text);
    let done = RcBlock::new(move |result: NonNull<WKFindResult>| {
        // SAFETY: the result is alive until the block returns.
        tell(&text, unsafe { result.as_ref().matchFound() });
    });
    // SAFETY: called on the main thread, and the web engine copies the block.
    unsafe {
        let how = WKFindConfiguration::new(mtm);
        how.setBackwards(backwards);
        webview.findString_withConfiguration_completionHandler(&sought, Some(&how), &done);
    }
}

// The web engine looks after the selection, which would skip a match with every letter.
fn start_from_selection(webview: &WKWebView) {
    let script = "(s=>s.rangeCount&&s.collapseToStart())(getSelection())";
    links::run_in_frame(webview, None, script);
}

fn tell(text: &str, found: bool) {
    if OPEN.get() == Some(Kind::Find) {
        row::run("showFound", &(text, found));
    } else if !found {
        NSBeep();
    }
}

fn without_credentials(mut url: Url) -> String {
    // Both fail only for addresses that can't hold credentials.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.into()
}
