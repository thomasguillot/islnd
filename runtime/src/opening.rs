use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSAutoresizingMaskOptions;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use tauri::{
    LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Window,
    webview::{PermissionResponse, WebviewBuilder},
};

use crate::{
    delegate::Attached,
    geometry::{self, Rect},
    row::push_row,
    shell::safari_user_agent,
    site::{Site, change, common, native, read, show, view},
};

/// What a new web view starts with. One made for a page keeps its link to that page, and the
/// web engine loads the address itself, with everything a site expects of a followed link.
pub enum Source<'a> {
    Address(&'a Url),
    Page(&'a Url, Retained<WKWebViewConfiguration>),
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

pub fn tab_area(window: &Window) -> tauri::Result<Rect> {
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let toolbar = read(|sites| Some(sites.toolbar)).unwrap_or(true);
    Ok(geometry::layout(size.width, size.height, toolbar).site)
}

pub fn build(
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

fn safari_version() -> Option<String> {
    plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist")
        .ok()?
        .into_dictionary()?
        .remove("CFBundleShortVersionString")?
        .into_string()
}
