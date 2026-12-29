use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSAutoresizingMaskOptions;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use tauri::{
    LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Window,
    webview::{PermissionResponse, WebviewBuilder},
};

use crate::{
    delegate::Attached,
    field,
    geometry::Rect,
    leaving::Stage,
    row::push_row,
    session,
    shell::safari_user_agent,
    site::{Site, change, common, native, read, show, view},
    window, zoom,
};

/// What a new web view starts with. One made for a page keeps its link to that page, and the
/// web engine loads the address itself, with everything a site expects of a followed link.
pub enum Source<'a> {
    Address(&'a Url),
    Page(&'a Url, Retained<WKWebViewConfiguration>),
}

/// A new tab for the person, with a field to go elsewhere.
pub fn open_home() {
    let home = read(|sites| sites.tabs_on.then(|| sites.home.clone()));
    if home.is_some_and(|home| open_tab(Source::Address(&home), false).is_some()) {
        field::offer_address();
    }
}

/// Makes the web view of a restored tab.
pub fn load(id: u32) {
    let found = read(|sites| {
        let tab = sites.tabs.all().iter().find(|tab| tab.id == id)?;
        Some((sites.app.get_window("main")?, tab.url.clone()))
    });
    let (Some((window, url)), Some(area)) = (found, window::tab_area()) else {
        return;
    };
    if let Err(e) = build(&window, id, None, Source::Address(&url), area) {
        eprintln!("can't load a tab: {e}");
    }
}

pub fn open_tab(source: Source, background: bool) -> Option<(u32, Retained<WKWebView>)> {
    let (Source::Address(url) | Source::Page(url, _)) = &source;
    let url = (*url).clone();
    let window = read(|sites| sites.app.get_window("main"))?;
    let area = window::tab_area()?;
    let before = read(|sites| Some(sites.tabs.active().id))?;
    let id = change(|sites| Some(sites.tabs.open(url, !background)))?;
    match build(&window, id, None, source, area) {
        Ok(webview) => {
            if background {
                webview.setHidden(true);
                push_row();
                session::note();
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
        .focused(false);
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
        unsafe { webview.setPageZoom(zoom::now()) };
        let mtm = MainThreadMarker::from(&*webview);
        let attached = Attached::new(webview, id, empty, mtm);
        change(|sites| {
            sites.open.push(Site {
                id,
                popup,
                stage: Stage::Open,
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
