use std::{cell::RefCell, time::Instant};

use islnd_core::{AppRecord, SavedTab, SessionState, TabList, Unread};
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow};
use objc2_web_kit::WKWebView;
use tauri::{
    AppHandle, Url, Webview, Window,
    webview::{PlatformWebview, WebviewBuilder},
};

use crate::{
    delegate::Attached, dialogs::Turn, field, fullscreen, input, leaving::Stage, links, opening,
    permission, questions, row::push_row, session, window,
};

// Tabs count up from 1.
const FIRST_POPUP: u32 = 1 << 31;

/// A web view, as a tab of the main window or in a small window of its own.
pub struct Site {
    pub id: u32,
    pub popup: Option<Window>,
    pub stage: Stage,
    pub unread: Unread,
    /// Its page was there before the app's address changed, so it says nothing about the new one.
    pub is_from_before: bool,
    pub attached: Attached,
    pub webview: Webview,
}

pub struct Sites {
    pub app: AppHandle,
    pub top_row: Option<Retained<WKWebView>>,
    pub name: String,
    pub home: Url,
    /// Whether the top row and new tabs are wanted. Open tabs stay when that changes.
    pub toolbar: bool,
    pub tabs_on: bool,
    /// Whether the icon in the Dock shows the unread count.
    pub unread_on: bool,
    pub zoom: f64,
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

pub fn start(app: &AppHandle, record: &AppRecord, saved: &SessionState) {
    let (mut pages, mut active) = saved.restorable(&record.url);
    if !record.tabs {
        pages = vec![pages.swap_remove(active)];
        active = 0;
    }
    let urls = pages.iter().map(|page| page.url.clone()).collect();
    let mut tabs =
        TabList::restore(urls, active).unwrap_or_else(|| TabList::new(record.url.clone()));
    let ids: Vec<_> = tabs.all().iter().map(|tab| tab.id).collect();
    for (id, page) in ids.into_iter().zip(pages) {
        if !page.title.is_empty() {
            tabs.set_title(id, page.title);
        }
    }
    SITES.set(Some(Sites {
        app: app.clone(),
        top_row: None,
        name: record.name.clone(),
        home: record.url.clone(),
        toolbar: record.toolbar,
        tabs_on: record.tabs,
        unread_on: record.unread_count,
        zoom: saved.zoom,
        tabs,
        open: Vec::new(),
        next_popup: FIRST_POPUP,
    }));
}

pub fn show_first() {
    active_id().into_iter().for_each(show);
}

/// The pages worth coming back to, and which of them is in front.
pub fn saved_tabs() -> Option<(Vec<SavedTab>, usize)> {
    read(|sites| {
        let front = sites.tabs.active().id;
        let mut active = 0;
        let mut saved = Vec::new();
        for tab in sites.tabs.all() {
            if matches!(tab.url.scheme(), "http" | "https") {
                if tab.id == front {
                    active = saved.len();
                }
                saved.push(SavedTab {
                    url: tab.url.clone(),
                    title: tab.title.clone(),
                });
            }
        }
        Some((saved, active))
    })
}

/// Brings a tab to the front and gives it the keyboard.
pub fn show(id: u32) {
    field::close(false);
    change(|sites| Some(sites.tabs.select(id)));
    show_active(true);
    session::note();
}

pub fn step(by: i32) {
    change(|sites| Some(sites.tabs.step(by)))
        .into_iter()
        .for_each(show);
}

pub fn show_at(index: usize) {
    read(|sites| Some(sites.tabs.all().get(index)?.id))
        .into_iter()
        .for_each(show);
}

/// Shows the tab that is in front, and loads it if it was restored and not seen yet.
pub fn show_active(focus: bool) {
    if let Some(id) = active_id().filter(|id| view(*id).is_none()) {
        opening::load(id);
    }
    let Some((active, views)) = read(|sites| {
        let tabs = sites.open.iter().filter(|site| site.popup.is_none());
        let views: Vec<_> = tabs
            .map(|site| (site.id, site.attached.webview.clone()))
            .collect();
        Some((sites.tabs.active().id, views))
    }) else {
        return;
    };
    fullscreen::leave_behind(active);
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
            // SAFETY: called on the main thread. Neither view keeps the other, and macOS forgets
            // one that goes.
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
    // SAFETY: Tauri gives its own WKWebView, which is alive.
    unsafe { Retained::retain(platform.inner().cast()) }.expect("the webview is alive")
}

pub fn view(id: u32) -> Option<Retained<WKWebView>> {
    read_site(id, |site| site.attached.webview.clone())
}

pub fn active_id() -> Option<u32> {
    read(|sites| Some(sites.tabs.active().id))
}

pub fn active() -> Option<Retained<WKWebView>> {
    view(active_id()?)
}

pub fn id_of(view: &WKWebView) -> Option<u32> {
    read(|sites| {
        let mut open = sites.open.iter();
        let site = open.find(|site| *site.attached.webview == *view)?;
        Some(site.id)
    })
}

/// Every page there is, pop-ups too.
pub fn views() -> Vec<(u32, Retained<WKWebView>)> {
    let views = read(|sites| {
        let views = sites.open.iter();
        Some(
            views
                .map(|site| (site.id, site.attached.webview.clone()))
                .collect(),
        )
    });
    views.unwrap_or_default()
}

pub fn tab_views() -> Vec<Retained<WKWebView>> {
    let views = read(|sites| {
        let tabs = sites.open.iter().filter(|site| site.popup.is_none());
        Some(tabs.map(|site| site.attached.webview.clone()).collect())
    });
    views.unwrap_or_default()
}

/// Whether new tabs are wanted, and how many there are.
pub fn tab_count() -> (bool, usize) {
    read(|sites| Some((sites.tabs_on, sites.tabs.all().len()))).unwrap_or_default()
}

/// Every page there is to ask before quitting, the one in front first.
pub fn open_ids() -> Vec<u32> {
    let ids = read(|sites| {
        let front = sites.tabs.active().id;
        let mut ids: Vec<_> = sites.open.iter().map(|site| site.id).collect();
        ids.sort_by_key(|id| *id != front);
        Some(ids)
    });
    ids.unwrap_or_default()
}

pub fn is_popup(id: u32) -> bool {
    read_site(id, |site| site.popup.is_some()) == Some(true)
}

/// The window a page belongs to, also while it is in none.
pub fn home_window(view: &WKWebView) -> Option<Retained<NSWindow>> {
    let popup = read(|sites| {
        let mut open = sites.open.iter();
        let site = open.find(|site| *site.attached.webview == *view)?;
        Some(site.popup.clone())
    })?;
    match popup {
        // SAFETY: Tauri gives the window's own NSWindow, which is alive, or an error.
        Some(popup) => unsafe { Retained::retain(popup.ns_window().ok()?.cast()) },
        None => window::native(),
    }
}

pub fn popup_windows() -> Vec<Retained<NSWindow>> {
    let windows = read(|sites| {
        let popups = sites.open.iter().filter(|site| site.popup.is_some());
        Some(
            popups
                .filter_map(|site| site.attached.webview.window())
                .collect(),
        )
    });
    windows.unwrap_or_default()
}

/// The pop-up in this window.
pub fn popup_in(window: &NSWindow) -> Option<u32> {
    read(|sites| {
        let mut popups = sites.open.iter().filter(|site| site.popup.is_some());
        let popup = popups.find(|site| {
            let place = site.attached.webview.window();
            place.is_some_and(|place| *place == *window)
        });
        popup.map(|site| site.id)
    })
}

/// The site a native view belongs to.
pub fn owner(inner: &NSView) -> Option<(u32, Retained<WKWebView>)> {
    read(|sites| {
        let mut open = sites.open.iter();
        let site = open.find(|site| inner.isDescendantOf(&site.attached.webview))?;
        Some((site.id, site.attached.webview.clone()))
    })
}

/// The window of a tab in front or of a pop-up, unless it is hidden.
pub fn window_if_shown(id: u32) -> Option<Retained<NSWindow>> {
    let shown = read(|sites| {
        let site = sites.open.iter().find(|site| site.id == id)?;
        Some(site.popup.is_some() || sites.tabs.active().id == id)
    })?;
    let window = view(id).filter(|_| shown)?.window()?;
    (window.isVisible() || window.isMiniaturized()).then_some(window)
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
        if let Some(id) = active_id() {
            read_site(id, |site| site.attached.start_over());
            permission::start_over(id);
        }
        if let Some(webview) = active() {
            act(&webview);
        }
    });
}

pub fn go_home(webview: &WKWebView) {
    if let Some(home) = read(|sites| Some(sites.home.clone())) {
        links::load(webview, &home);
    }
}
