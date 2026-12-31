use islnd_core::log_error;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSFont, NSFontAttributeName, NSStringDrawing, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSDictionary, NSSize, NSString};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use tauri::{AppHandle, Url, Window, WindowEvent, window::WindowBuilder};

use crate::{
    address, closing,
    geometry::{self, Rect},
    later::later,
    links,
    opening::{self, Source},
    screens,
    site::{self, change},
};

const LIMIT: usize = 5;
// The title is centered, so the window buttons take their room on both sides.
const BESIDE_TITLE: f64 = 80.0;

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
            log_error("can't open a pop-up", &e);
            None
        }
    }
}

/// Puts the host in the title bar, as much of it as fits.
pub fn name(id: u32) {
    let Some(view) = site::view(id) else { return };
    let Some(window) = view.window() else { return };
    let room = window.frame().size.width - 2.0 * BESIDE_TITLE;
    let font = NSFont::titleBarFontOfSize(0.0);
    // SAFETY: a constant that the framework provides.
    let attributes = NSDictionary::from_retained_objects(
        &[unsafe { NSFontAttributeName }],
        &[font.into_super().into_super()],
    );
    if links::is_unknown(&view) {
        return window.setTitle(&NSString::from_str(address::UNKNOWN));
    }
    let title = address::window_title(links::page(&view).as_ref(), |title| {
        let title = NSString::from_str(title);
        // SAFETY: the one attribute has a value of its kind, a font.
        unsafe { title.sizeWithAttributes(Some(&attributes)) }.width <= room
    });
    window.setTitle(&NSString::from_str(&title));
}

fn make_window(app: &AppHandle, id: u32, frame: Rect) -> tauri::Result<Window> {
    let builder = WindowBuilder::new(app, format!("popup-{id}"))
        .title(address::window_title(None, |_| true))
        .inner_size(frame.width, frame.height)
        .position(frame.x, frame.y);
    #[cfg(debug_assertions)]
    let builder = crate::check::adapt_popup(builder);
    let window = builder.build()?;
    // Tauri lays the page under the title bar, which hides part of the size a page asked for.
    let native: Retained<NSWindow> =
        // SAFETY: Tauri gives the window's own NSWindow, which is alive.
        unsafe { Retained::retain(window.ns_window()?.cast()) }.expect("the window is alive");
    native.setStyleMask(native.styleMask() & !NSWindowStyleMask::FullSizeContentView);
    native.setContentSize(NSSize::new(frame.width, frame.height));
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            later(0.0, move || closing::request(id));
        }
        WindowEvent::Resized(_) => later(0.0, move || name(id)),
        _ => {}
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
    let others: Vec<_> = site::popup_windows()
        .iter()
        .map(|window| screens::from_top(window.frame(), mtm))
        .collect();
    Some(geometry::popup_frame(
        size, position, parent, screen, &others,
    ))
}
