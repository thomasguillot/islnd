use std::{cell::RefCell, time::Instant};

use islnd_core::TabList;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow};
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_web_kit::WKWebView;
use tauri::{
    AppHandle, Manager, Url, Webview, Window, WindowEvent,
    webview::{PlatformWebview, WebviewBuilder},
};

use crate::{
    delegate::Attached,
    dialogs::Turn,
    input,
    opening::{self, Source},
    popup, questions,
    row::push_row,
};

// Tabs count up from 1.
const FIRST_POPUP: u32 = 1 << 31;

/// A web view, as a tab of the main window or in a small window of its own.
pub struct Site {
    pub id: u32,
    pub popup: Option<Window>,
    pub closing: bool,
    pub attached: Attached,
    pub webview: Webview,
}

pub struct Sites {
    pub app: AppHandle,
    pub top_row: Option<Retained<WKWebView>>,
    pub name: String,
    pub home: Url,
    pub toolbar: bool,
    pub tabs: TabList,
    pub open: Vec<Site>,
    pub next_popup: u32,
}

thread_local! {
    static SITES: RefCell<Option<Sites>> = const { RefCell::new(None) };
}

pub fn read<T>(act: impl FnOnce(&Sites) -> Option<T>) -> Option<T> {
    SITES.with_borrow(|sites| act(sites.as_ref()?))
}

pub fn change<T>(act: impl FnOnce(&mut Sites) -> Option<T>) -> Option<T> {
    SITES.with_borrow_mut(|sites| act(sites.as_mut()?))
}

pub fn read_site<T>(id: u32, act: impl FnOnce(&Site) -> T) -> Option<T> {
    read(|sites| sites.open.iter().find(|site| site.id == id).map(act))
}

pub fn change_site<T>(id: u32, act: impl FnOnce(&mut Site) -> T) -> Option<T> {
    change(|sites| sites.open.iter_mut().find(|site| site.id == id).map(act))
}

pub fn start(window: &Window, name: &str, home: &Url, toolbar: bool) {
    let tabs = TabList::new(home.clone());
    SITES.set(Some(Sites {
        app: window.app_handle().clone(),
        name: name.to_owned(),
        home: home.clone(),
        top_row: None,
        toolbar,
        tabs,
        open: Vec::new(),
        next_popup: FIRST_POPUP,
    }));
    window.on_window_event(|event| {
        if let WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed = event {
            popup::close_all();
        }
    });
}

pub fn open_first(window: &Window) -> tauri::Result<()> {
    let Some((first, home)) = read(|sites| Some((sites.tabs.active().id, sites.home.clone())))
    else {
        return Ok(());
    };
    opening::build(
        window,
        first,
        None,
        Source::Address(&home),
        opening::tab_area(window)?,
    )?;
    show(first);
    Ok(())
}

/// Brings a tab to the front and gives it the keyboard.
pub fn show(id: u32) {
    change(|sites| Some(sites.tabs.select(id)));
    show_active(true);
}

pub fn show_active(focus: bool) {
    let Some((active, views)) = read(|sites| {
        let tabs = sites.open.iter().filter(|site| site.popup.is_none());
        let views: Vec<_> = tabs
            .map(|site| (site.id, site.attached.webview.clone()))
            .collect();
        Some((sites.tabs.active().id, views))
    }) else {
        return;
    };
    for (id, view) in &views {
        if view.isHidden() != (*id != active) {
            view.setHidden(*id != active);
        }
    }
    if let Some((_, view)) = views.iter().find(|(id, _)| *id == active) {
        if focus && let Some(window) = view.window() {
            window.makeFirstResponder(Some(view));
        }
        // Without this, the Tab key never leaves the page.
        if let Some(row) = top_row() {
            unsafe {
                row.setNextKeyView(Some(view));
                view.setNextKeyView(Some(&row));
            }
        }
    }
    questions::refresh();
    push_row();
}

pub fn common(builder: WebviewBuilder<tauri::Wry>) -> WebviewBuilder<tauri::Wry> {
    let builder = builder.devtools(cfg!(debug_assertions));
    #[cfg(debug_assertions)]
    let builder = crate::check::adapt(builder);
    builder
}

pub fn native(platform: &PlatformWebview) -> Retained<WKWebView> {
    unsafe { Retained::retain(platform.inner().cast()) }.expect("the webview is alive")
}

pub fn view(id: u32) -> Option<Retained<WKWebView>> {
    read_site(id, |site| site.attached.webview.clone())
}

pub fn active() -> Option<Retained<WKWebView>> {
    view(read(|sites| Some(sites.tabs.active().id))?)
}

/// The site a native view belongs to.
pub fn owner(inner: &NSView) -> Option<(u32, Retained<WKWebView>)> {
    read(|sites| {
        let mut open = sites.open.iter();
        let site = open.find(|site| inner.isDescendantOf(&site.attached.webview))?;
        Some((site.id, site.attached.webview.clone()))
    })
}

/// The window of a tab in front or of a pop-up.
pub fn window_if_shown(id: u32) -> Option<Retained<NSWindow>> {
    let shown = read(|sites| {
        let site = sites.open.iter().find(|site| site.id == id)?;
        Some(site.popup.is_some() || sites.tabs.active().id == id)
    })?;
    view(id).filter(|_| shown)?.window()
}

pub fn keep_top_row(row: Retained<WKWebView>) {
    change(|sites| sites.top_row.replace(row));
}

pub fn top_row() -> Option<Retained<WKWebView>> {
    read(|sites| sites.top_row.clone())
}

pub fn is_top_row(inner: &NSView) -> bool {
    top_row().is_some_and(|row| inner.isDescendantOf(&row))
}

pub fn app_name() -> String {
    read(|sites| Some(sites.name.clone())).unwrap_or_default()
}

pub fn turn(id: u32) -> Turn {
    read_site(id, |site| {
        site.attached.turn(input::last(id), Instant::now())
    })
    .unwrap_or(Turn::Skip)
}

pub fn stop_asking(id: u32) {
    read_site(id, |site| site.attached.stop_asking());
}

pub fn on_main(app: &AppHandle, act: impl FnOnce() + Send + 'static) {
    let _ = app.run_on_main_thread(act);
}

/// Acts on the tab in front for the top row, which also gives a silenced page its voice back.
pub fn on_active(app: &AppHandle, act: impl FnOnce(&WKWebView) + Send + 'static) {
    on_main(app, move || {
        if let Some(id) = read(|sites| Some(sites.tabs.active().id)) {
            read_site(id, |site| site.attached.start_over());
        }
        if let Some(webview) = active() {
            act(&webview);
        }
    });
}

pub fn go_home(webview: &WKWebView) {
    let home = read(|sites| Some(sites.home.to_string()));
    if let Some(url) = home.and_then(|home| NSURL::URLWithString(&NSString::from_str(&home))) {
        unsafe { webview.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}
