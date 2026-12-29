use std::cell::RefCell;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSAutoresizingMaskOptions;
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_web_kit::WKWebView;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl, Window,
    webview::{PermissionResponse, PlatformWebview, WebviewBuilder},
};

use crate::{
    delegate::Attached,
    shell::{Rect, Row, Tab, render_script, safari_user_agent, tab_title},
};

struct Site {
    id: u32,
    attached: Attached,
}

struct Sites {
    app: AppHandle,
    name: String,
    home: Url,
    open: Vec<Site>,
    active: u32,
}

thread_local! {
    static SITES: RefCell<Option<Sites>> = const { RefCell::new(None) };
}

pub fn start(app: &AppHandle, name: &str, home: &Url) {
    SITES.set(Some(Sites {
        app: app.clone(),
        name: name.to_owned(),
        home: home.clone(),
        open: Vec::new(),
        active: 0,
    }));
}

pub fn open(window: &Window, id: u32, url: &Url, area: Rect) -> tauri::Result<()> {
    let builder = WebviewBuilder::new(format!("site-{id}"), WebviewUrl::External(url.clone()))
        .user_agent(&safari_user_agent(safari_version().as_deref()))
        // Without a handler, wry grants the camera and microphone to every site.
        .on_permission_request(|_, _| PermissionResponse::Default)
        // Tauri's own handler would keep dropped files from the page.
        .disable_drag_drop_handler();
    let webview = window.add_child(
        common(builder),
        LogicalPosition::new(area.x, area.y),
        LogicalSize::new(area.width, area.height),
    )?;
    webview.with_webview(move |platform| {
        let webview = native(&platform);
        webview.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        let mtm = MainThreadMarker::from(&*webview);
        let attached = Attached::new(webview, mtm);
        SITES.with_borrow_mut(|sites| {
            if let Some(sites) = sites {
                sites.open.push(Site { id, attached });
                sites.active = id;
            }
        });
    })?;
    if let Some(toolbar) = window.get_webview("toolbar") {
        toolbar.with_webview(|platform| join_for_tab_key(&native(&platform)))?;
    }
    webview.show()?;
    webview.set_focus()
}

// Without this, the Tab key never leaves the page. Repeat it when another site is shown.
fn join_for_tab_key(toolbar: &WKWebView) {
    if let Some(site) = active() {
        unsafe {
            toolbar.setNextKeyView(Some(&site));
            site.setNextKeyView(Some(toolbar));
        }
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

pub fn active() -> Option<Retained<WKWebView>> {
    SITES.with_borrow(|sites| {
        let sites = sites.as_ref()?;
        let site = sites.open.iter().find(|site| site.id == sites.active)?;
        Some(site.attached.webview.clone())
    })
}

pub fn on_active(app: &AppHandle, act: impl FnOnce(&WKWebView) + Send + 'static) {
    let _ = app.run_on_main_thread(move || {
        if let Some(webview) = active() {
            act(&webview);
        }
    });
}

pub fn go_home(webview: &WKWebView) {
    let home = SITES.with_borrow(|sites| sites.as_ref().map(|sites| sites.home.to_string()));
    if let Some(url) = home.and_then(|home| NSURL::URLWithString(&NSString::from_str(&home))) {
        unsafe { webview.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}

pub fn push_row() {
    let row = SITES.with_borrow(|sites| {
        let sites = sites.as_ref()?;
        Some((sites.app.get_webview("toolbar")?, sites.row()?))
    });
    if let Some((toolbar, row)) = row {
        let _ = toolbar.eval(render_script(&row));
    }
}

impl Sites {
    fn row(&self) -> Option<Row> {
        let active = self.open.iter().find(|site| site.id == self.active)?;
        let webview = &active.attached.webview;
        Some(Row {
            tabs: self.open.iter().map(|site| self.tab(site)).collect(),
            can_go_back: unsafe { webview.canGoBack() },
            can_go_forward: unsafe { webview.canGoForward() },
            loading: unsafe { webview.isLoading() },
        })
    }

    fn tab(&self, site: &Site) -> Tab {
        let webview = &site.attached.webview;
        let title = unsafe { webview.title() }.map(|title| title.to_string());
        let host = unsafe { webview.URL() }
            .and_then(|url| url.host())
            .map(|host| host.to_string());
        Tab {
            id: site.id,
            title: tab_title(&title.unwrap_or_default(), host.as_deref(), &self.name),
            active: site.id == self.active,
        }
    }
}

fn safari_version() -> Option<String> {
    plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist")
        .ok()?
        .into_dictionary()?
        .remove("CFBundleShortVersionString")?
        .into_string()
}
