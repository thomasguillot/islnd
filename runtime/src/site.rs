use std::{cell::RefCell, time::Instant};

use islnd_core::{Closed, TabList};
use objc2::{MainThreadMarker, msg_send, rc::Retained, runtime::NSObjectProtocol, sel};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSSize, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl, Window,
    WindowEvent,
    webview::{PermissionResponse, PlatformWebview, WebviewBuilder},
    window::WindowBuilder,
};

use crate::{
    address,
    delegate::Attached,
    dialogs::Turn,
    downloads, input,
    later::later,
    links, questions,
    shell::{self, Rect, Row, Tab, render_script, safari_user_agent, tab_title},
};

// Tabs count up from 1.
const FIRST_POPUP: u32 = 1 << 31;
const POPUP_LIMIT: usize = 5;

/// A web view, as a tab of the main window or in a small window of its own.
struct Site {
    id: u32,
    popup: Option<Window>,
    closing: bool,
    attached: Attached,
    webview: Webview,
}

struct Sites {
    app: AppHandle,
    name: String,
    home: Url,
    toolbar: bool,
    tabs: TabList,
    open: Vec<Site>,
    next_popup: u32,
}

/// What a new web view starts with. One made for a page keeps its link to that page, and the
/// web engine loads the address itself, with everything a site expects of a followed link.
pub enum Source<'a> {
    Address(&'a Url),
    Page(&'a Url, Retained<WKWebViewConfiguration>),
}

thread_local! {
    static SITES: RefCell<Option<Sites>> = const { RefCell::new(None) };
}

fn read<T>(act: impl FnOnce(&Sites) -> Option<T>) -> Option<T> {
    SITES.with_borrow(|sites| act(sites.as_ref()?))
}

fn change<T>(act: impl FnOnce(&mut Sites) -> Option<T>) -> Option<T> {
    SITES.with_borrow_mut(|sites| act(sites.as_mut()?))
}

fn read_site<T>(id: u32, act: impl FnOnce(&Site) -> T) -> Option<T> {
    read(|sites| sites.open.iter().find(|site| site.id == id).map(act))
}

fn change_site<T>(id: u32, act: impl FnOnce(&mut Site) -> T) -> Option<T> {
    change(|sites| sites.open.iter_mut().find(|site| site.id == id).map(act))
}

pub fn start(window: &Window, name: &str, home: &Url, toolbar: bool) -> tauri::Result<()> {
    let tabs = TabList::new(home.clone());
    let first = tabs.active().id;
    SITES.set(Some(Sites {
        app: window.app_handle().clone(),
        name: name.to_owned(),
        home: home.clone(),
        toolbar,
        tabs,
        open: Vec::new(),
        next_popup: FIRST_POPUP,
    }));
    window.on_window_event(|event| {
        if let WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed = event {
            close_popups();
        }
    });
    build(
        window,
        first,
        None,
        Source::Address(home),
        tab_area(window)?,
    )?;
    show(first);
    Ok(())
}

pub fn open_home() {
    if let Some(home) = read(|sites| Some(sites.home.clone())) {
        open_tab(Source::Address(&home), false);
    }
}

pub fn open_tab(source: Source, background: bool) -> Option<(u32, Retained<WKWebView>)> {
    let (Source::Address(url) | Source::Page(url, _)) = &source;
    let url = (*url).clone();
    let window = read(|sites| sites.app.get_window("main"))?;
    let area = tab_area(&window).ok()?;
    let before = read(|sites| Some(sites.tabs.active().id))?;
    let id = change(|sites| Some(sites.tabs.open(url, !background)))?;
    match build(&window, id, None, source, area) {
        Ok(webview) => {
            if background {
                webview.setHidden(true);
                push_row();
            } else {
                show(id);
            }
            Some((id, webview))
        }
        Err(e) => {
            eprintln!("can't open a tab: {e}");
            change(|sites| {
                sites.tabs.close(id);
                Some(sites.tabs.select(before))
            });
            None
        }
    }
}

pub fn open_popup(
    opener: &WKWebView,
    url: &Url,
    configuration: Retained<WKWebViewConfiguration>,
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
) -> Option<(u32, Retained<WKWebView>)> {
    let (app, id) = change(|sites| {
        let popups = sites.open.iter().filter(|site| site.popup.is_some());
        if popups.count() >= POPUP_LIMIT {
            return None;
        }
        sites.next_popup += 1;
        Some((sites.app.clone(), sites.next_popup))
    })?;
    let parent = opener.window()?;
    let frame = popup_place(&parent, size, position)?;
    let window = popup_window(&app, id, frame);
    let built = window.and_then(|window| {
        let area = shell::rect(0.0, frame.width, frame.height);
        let source = Source::Page(url, configuration);
        build(&window, id, Some(window.clone()), source, area).inspect_err(|_| {
            let _ = window.destroy();
        })
    });
    match built {
        Ok(webview) => {
            if let Some(window) = webview.window() {
                window.makeFirstResponder(Some(&webview));
            }
            Some((id, webview))
        }
        Err(e) => {
            eprintln!("can't open a pop-up: {e}");
            None
        }
    }
}

fn popup_window(app: &AppHandle, id: u32, frame: Rect) -> tauri::Result<Window> {
    let builder = WindowBuilder::new(app, format!("popup-{id}"))
        .title(address::window_title(None))
        .inner_size(frame.width, frame.height)
        .position(frame.x, frame.y);
    #[cfg(debug_assertions)]
    let builder = crate::check::adapt_popup(builder);
    let window = builder.build()?;
    // Tauri lays the page under the title bar, which hides part of the size a page asked for.
    let native: Retained<NSWindow> =
        unsafe { Retained::retain(window.ns_window()?.cast()) }.expect("the window is alive");
    native.setStyleMask(native.styleMask() & !NSWindowStyleMask::FullSizeContentView);
    native.setContentSize(NSSize::new(frame.width, frame.height));
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            later(0.0, move || request_close(id));
        }
    });
    Ok(window)
}

// Counted from the top left of the first screen, as pages do. AppKit counts from its bottom.
fn popup_place(
    parent: &NSWindow,
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
) -> Option<Rect> {
    const TITLE_BAR: f64 = 28.0;
    let mtm = MainThreadMarker::from(parent);
    let first = objc2_app_kit::NSScreen::screens(mtm).firstObject()?;
    let height = first.frame().size.height;
    let screen = parent.screen().unwrap_or(first).visibleFrame();
    let flip = |frame: objc2_foundation::NSRect| Rect {
        x: frame.origin.x,
        y: height - frame.origin.y - frame.size.height,
        width: frame.size.width,
        height: frame.size.height,
    };
    let mut screen = flip(screen);
    screen.height -= TITLE_BAR;
    Some(shell::popup_frame(
        size,
        position,
        flip(parent.frame()),
        screen,
    ))
}

fn tab_area(window: &Window) -> tauri::Result<Rect> {
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let toolbar = read(|sites| Some(sites.toolbar)).unwrap_or(true);
    Ok(shell::layout(size.width, size.height, toolbar).site)
}

fn build(
    window: &Window,
    id: u32,
    popup: Option<Window>,
    source: Source,
    area: Rect,
) -> tauri::Result<Retained<WKWebView>> {
    let blank = Url::parse("about:blank").expect("a valid address");
    let (url, empty, configuration) = match source {
        Source::Address(url) => (url.clone(), false, None),
        Source::Page(url, configuration) => (blank.clone(), *url != blank, Some(configuration)),
    };
    let mut builder = WebviewBuilder::new(format!("site-{id}"), WebviewUrl::External(url))
        .user_agent(&safari_user_agent(safari_version().as_deref()))
        // Without a handler, wry grants the camera and microphone to every site.
        .on_permission_request(|_, _| PermissionResponse::Default)
        // Tauri's own handler would keep dropped files from the page.
        .disable_drag_drop_handler()
        .focused(id == 1);
    if let Some(configuration) = configuration {
        builder = builder.with_webview_configuration(configuration);
    }
    let webview = window.add_child(
        common(builder),
        LogicalPosition::new(area.x, area.y),
        LogicalSize::new(area.width, area.height),
    )?;
    let child = webview.clone();
    webview.with_webview(move |platform| {
        let webview = native(&platform);
        webview.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        let preferences = unsafe { webview.configuration().preferences() };
        unsafe { preferences.setJavaScriptCanOpenWindowsAutomatically(false) };
        let mtm = MainThreadMarker::from(&*webview);
        let attached = Attached::new(webview, id, empty, mtm);
        change(|sites| {
            sites.open.push(Site {
                id,
                popup,
                closing: false,
                attached,
                webview: child,
            });
            Some(())
        });
    })?;
    view(id).ok_or(tauri::Error::WebviewNotFound)
}

/// Brings a tab to the front and gives it the keyboard.
pub fn show(id: u32) {
    change(|sites| Some(sites.tabs.select(id)));
    show_active(true);
}

fn show_active(focus: bool) {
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
        if let Some(toolbar) = toolbar() {
            unsafe {
                toolbar.setNextKeyView(Some(view));
                view.setNextKeyView(Some(&toolbar));
            }
        }
    }
    questions::refresh();
    push_row();
}

/// Closes a tab or pop-up, unless its page wants to ask first.
pub fn request_close(id: u32) {
    let last = read(|sites| {
        let tab = sites.tabs.all().iter().any(|tab| tab.id == id);
        Some(tab && sites.tabs.all().len() == 1)
    });
    let Some(view) = view(id) else { return };
    if last == Some(true) {
        return;
    }
    change_site(id, |site| site.closing = true);
    // Not public, but the only way to run the page's own check before it goes.
    if view.respondsToSelector(sel!(_tryClose)) {
        let now: bool = unsafe { msg_send![&view, _tryClose] };
        if !now {
            return;
        }
    }
    close(id);
}

pub fn is_closing(id: u32) -> bool {
    read_site(id, |site| site.closing) == Some(true)
}

pub fn keep_open(id: u32) {
    change_site(id, |site| site.closing = false);
}

/// Closes a tab or pop-up now. The last tab stays.
pub fn close(id: u32) {
    let Some(site) = change(|sites| {
        let index = sites.open.iter().position(|site| site.id == id)?;
        if sites.open[index].popup.is_none() && sites.tabs.close(id) == Closed::LastOne {
            sites.open[index].closing = false;
            return None;
        }
        Some(sites.open.remove(index))
    }) else {
        return;
    };
    let on_top_row = toolbar().is_some_and(|toolbar| {
        let responder = toolbar.window().and_then(|window| window.firstResponder());
        let view = responder.and_then(|responder| responder.downcast::<NSView>().ok());
        view.is_some_and(|view| view.isDescendantOf(&toolbar))
    });
    questions::forget(id);
    input::forget(id);
    drop(site.attached);
    let closed = site.webview.close();
    match site.popup {
        Some(window) => {
            let _ = window.destroy();
        }
        None => show_active(!on_top_row),
    }
    if let Err(e) = closed {
        eprintln!("can't close: {e}");
    }
}

fn close_popups() {
    let popups = read(|sites| {
        let popups = sites.open.iter().filter(|site| site.popup.is_some());
        Some(popups.map(|site| site.id).collect::<Vec<_>>())
    });
    for id in popups.unwrap_or_default() {
        close(id);
    }
}

/// Closes a window that only opened to start a download.
pub fn close_if_empty(id: u32) {
    if read_site(id, |site| site.attached.is_empty()) == Some(true) {
        close(id);
    }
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

fn view(id: u32) -> Option<Retained<WKWebView>> {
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

fn toolbar() -> Option<Retained<WKWebView>> {
    let toolbar = read(|sites| sites.app.get_webview("toolbar"))?;
    let (send, receive) = std::sync::mpsc::channel();
    toolbar
        .with_webview(move |platform| {
            let _ = send.send(Retained::into_raw(native(&platform)) as usize);
        })
        .ok()?;
    let toolbar = receive.try_recv().ok()?;
    unsafe { Retained::from_raw(toolbar as *mut WKWebView) }
}

pub fn is_top_row(inner: &NSView) -> bool {
    toolbar().is_some_and(|toolbar| inner.isDescendantOf(&toolbar))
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

/// Shows what changed in a page: in the title bar of a pop-up, or in the top row.
pub fn changed(id: u32) {
    let popup = read_site(id, |site| {
        Some((site.popup.clone()?, links::page(&site.attached.webview)))
    });
    match popup.flatten() {
        Some((window, url)) => {
            let _ = window.set_title(&address::window_title(url.as_ref()));
        }
        None => push_row(),
    }
}

pub fn push_row() {
    let row = change(|sites| {
        sites.note_pages();
        Some((sites.app.get_webview("toolbar")?, sites.row()?))
    });
    if let Some((toolbar, row)) = row {
        let _ = toolbar.eval(render_script(&row));
    }
}

impl Sites {
    fn note_pages(&mut self) {
        for site in self.open.iter().filter(|site| site.popup.is_none()) {
            let webview = &site.attached.webview;
            let url = links::page(webview);
            let title = unsafe { webview.title() }.map(|title| title.to_string());
            let host = url.as_ref().and_then(Url::host_str);
            let title = tab_title(&title.unwrap_or_default(), host, &self.name);
            self.tabs.set_title(site.id, title);
            if let Some(url) = url {
                self.tabs.set_url(site.id, url);
            }
        }
    }

    fn name_to_show(&self, site: &Site) -> Option<address::Shown> {
        let page = links::page(&site.attached.webview);
        // A tab the person opened has nothing on screen until its page arrives.
        if page.is_none() && !site.attached.is_empty() {
            return None;
        }
        address::shown(page.as_ref(), &self.home)
    }

    fn row(&self) -> Option<Row> {
        let active = self.tabs.active().id;
        let site = self.open.iter().find(|site| site.id == active)?;
        let webview = &site.attached.webview;
        let tabs = self.tabs.all().iter().map(|tab| Tab {
            id: tab.id,
            title: tab.title.clone(),
            active: tab.id == active,
        });
        Some(Row {
            tabs: tabs.collect(),
            can_go_back: unsafe { webview.canGoBack() },
            can_go_forward: unsafe { webview.canGoForward() },
            loading: unsafe { webview.isLoading() },
            progress: unsafe { webview.estimatedProgress() },
            site: self.name_to_show(site),
            download: downloads::line(),
        })
    }
}

fn safari_version() -> Option<String> {
    plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist")
        .ok()?
        .into_dictionary()?
        .remove("CFBundleShortVersionString")?
        .into_string()
}
