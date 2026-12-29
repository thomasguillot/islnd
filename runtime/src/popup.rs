use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSWindow, NSWindowStyleMask};
use objc2_foundation::NSSize;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use tauri::{AppHandle, Url, Window, WindowEvent, window::WindowBuilder};

use crate::{
    address, closing,
    geometry::{self, Rect},
    later::later,
    opening::{self, Source},
    screens,
    site::change,
};

const LIMIT: usize = 5;

pub fn open(
    opener: &WKWebView,
    url: &Url,
    configuration: Retained<WKWebViewConfiguration>,
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
) -> Option<(u32, Retained<WKWebView>)> {
    let (app, id) = change(|sites| {
        let popups = sites.open.iter().filter(|site| site.popup.is_some());
        if popups.count() >= LIMIT {
            return None;
        }
        sites.next_popup += 1;
        Some((sites.app.clone(), sites.next_popup))
    })?;
    let parent = opener.window()?;
    let frame = place(&parent, size, position)?;
    let window = make_window(&app, id, frame);
    let built = window.and_then(|window| {
        let area = geometry::rect(0.0, frame.width, frame.height);
        let source = Source::Page(url, configuration);
        opening::build(&window, id, Some(window.clone()), source, area).inspect_err(|_| {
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

fn make_window(app: &AppHandle, id: u32, frame: Rect) -> tauri::Result<Window> {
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
            later(0.0, move || closing::request(id));
        }
    });
    Ok(window)
}

fn place(
    parent: &NSWindow,
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
) -> Option<Rect> {
    const TITLE_BAR: f64 = 28.0;
    let mtm = MainThreadMarker::from(parent);
    let mut screen = match parent.screen() {
        Some(screen) => screens::from_top(screen.visibleFrame(), mtm),
        None => *screens::usable(mtm).first()?,
    };
    screen.height -= TITLE_BAR;
    let parent = screens::from_top(parent.frame(), mtm);
    Some(geometry::popup_frame(size, position, parent, screen))
}
