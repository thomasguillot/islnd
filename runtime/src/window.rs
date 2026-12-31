//! The main window. It hides when closed, and the app keeps running.

use std::{cell::RefCell, ptr::NonNull};

use block2::RcBlock;
use islnd_core::Frame;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSView, NSViewFrameDidChangeNotification, NSWindow,
    NSWindowDidExitFullScreenNotification, NSWindowDidMoveNotification,
    NSWindowDidResizeNotification, NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSPoint, NSRect, NSSize,
};
use tauri::{
    App, LogicalPosition, LogicalSize, TitleBarStyle, Url, WebviewUrl, Window, WindowEvent,
    utils::config::WindowConfig,
    webview::{PageLoadEvent, WebviewBuilder},
    window::WindowBuilder,
};

use crate::{
    field,
    geometry::{self, Rect, WINDOW_MIN, layout},
    lights, notifier, questions,
    row::push_row,
    screens, session,
    site::{self, read},
};

const SIZE: (f64, f64) = (1000.0, 680.0);

struct Main {
    window: Retained<NSWindow>,
    hides_after_full_screen: bool,
}

thread_local! {
    static MAIN: RefCell<Option<Main>> = const { RefCell::new(None) };
}

/// Builds the window with its top row. The tabs come after.
pub fn build(app: &mut App, name: &str, saved: Option<Frame>) -> tauri::Result<Window> {
    let mtm = MainThreadMarker::new().expect("windows are made on the main thread");
    let frame = saved.and_then(|saved| {
        let saved = Rect {
            x: saved.x,
            y: saved.y,
            width: saved.width,
            height: saved.height,
        };
        geometry::restored_frame(saved, &screens::usable(mtm))
    });
    let config = WindowConfig {
        label: "main".to_owned(),
        title: name.to_owned(),
        width: frame.map_or(SIZE.0, |frame| frame.width),
        height: frame.map_or(SIZE.1, |frame| frame.height),
        x: frame.map(|frame| frame.x),
        y: frame.map(|frame| frame.y),
        min_width: Some(WINDOW_MIN.0),
        min_height: Some(WINDOW_MIN.1),
        title_bar_style: TitleBarStyle::Overlay,
        hidden_title: true,
        ..WindowConfig::default()
    };
    #[cfg(debug_assertions)]
    let config = crate::check::adapt_window(app, config);
    let window = WindowBuilder::from_config(app, &config)?.build()?;
    window.on_window_event(|event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            hide();
        }
    });
    let native: Retained<NSWindow> =
        // SAFETY: Tauri gives the window's own NSWindow, which is alive.
        unsafe { Retained::retain(window.ns_window()?.cast()) }.expect("the window is alive");
    NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    follow(&native);
    MAIN.set(Some(Main {
        window: native,
        hides_after_full_screen: false,
    }));
    add_top_row(&window, &config)?;
    arrange();
    Ok(window)
}

fn add_top_row(window: &Window, config: &WindowConfig) -> tauri::Result<()> {
    let place = layout(config.width, config.height, has_row()).toolbar;
    let builder = WebviewBuilder::new("toolbar", WebviewUrl::App("index.html".into()))
        .on_navigation(is_top_row)
        .on_page_load(|_, page| {
            if page.event() == PageLoadEvent::Finished {
                push_row();
            }
        });
    let row = window.add_child(
        site::common(builder),
        LogicalPosition::new(place.x, place.y),
        LogicalSize::new(place.width, place.height),
    )?;
    row.with_webview(|platform| {
        let view = site::native(&platform);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        site::keep_top_row(view);
    })
}

fn is_top_row(url: &Url) -> bool {
    // Tauri serves index.html at the bare address.
    matches!(url.as_str(), "tauri://localhost" | "tauri://localhost/")
}

fn follow(window: &NSWindow) {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: constants that the framework provides.
    let names = unsafe {
        [
            NSWindowDidResizeNotification,
            NSWindowDidMoveNotification,
            NSWindowDidExitFullScreenNotification,
        ]
    };
    for name in names {
        observe(&center, name, window, move || {
            place_lights();
            // SAFETY: as above.
            if *name == *unsafe { NSWindowDidExitFullScreenNotification } && take_hiding() {
                hide();
            }
            session::note();
        });
    }
    for view in lights::moved_with(window) {
        // SAFETY: as above.
        let name = unsafe { NSViewFrameDidChangeNotification };
        observe(&center, name, &view, place_lights);
    }
}

// What is observed lives as long as the app, so nothing has to be removed.
fn observe(
    center: &NSNotificationCenter,
    name: &'static NSNotificationName,
    object: &AnyObject,
    act: impl Fn() + 'static,
) {
    let changed = RcBlock::new(move |_: NonNull<NSNotification>| act());
    // SAFETY: with no queue the block runs where the notification is posted, which for windows and
    // views is the main thread.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), Some(object), None, &changed);
    }
}

fn place_lights() {
    if let Some(window) = native() {
        lights::place(&window, has_row());
    }
}

fn take_hiding() -> bool {
    MAIN.with_borrow_mut(|main| {
        main.as_mut()
            .is_some_and(|main| std::mem::take(&mut main.hides_after_full_screen))
    })
}

pub fn native() -> Option<Retained<NSWindow>> {
    MAIN.with_borrow(|main| main.as_ref().map(|main| main.window.clone()))
}

/// Whether the full top row is there, by choice or because a field needs it.
pub fn has_row() -> bool {
    field::is_open() || read(|sites| Some(sites.toolbar)).unwrap_or(true)
}

/// Where a tab goes.
pub fn tab_area() -> Option<Rect> {
    let size = native()?.contentView()?.bounds().size;
    Some(layout(size.width, size.height, has_row()).site)
}

/// Fits the top row and the tabs into the window after the row came or went.
pub fn arrange() {
    let Some(content) = native().and_then(|window| window.contentView()) else {
        return;
    };
    let size = content.bounds().size;
    let layout = layout(size.width, size.height, has_row());
    if let Some(row) = site::top_row() {
        put(&row, layout.toolbar, &content);
    }
    for tab in site::tab_views() {
        put(&tab, layout.site, &content);
    }
    place_lights();
}

// The web engine moves a page that fills the screen into a window of its own.
fn put(view: &NSView, place: Rect, content: &NSView) {
    // SAFETY: called on the main thread, and the view above is retained.
    let Some(parent) = (unsafe { view.superview() }).filter(|_| view.isDescendantOf(content))
    else {
        return;
    };
    let y = if parent.isFlipped() {
        place.y
    } else {
        parent.bounds().size.height - place.y - place.height
    };
    let size = NSSize::new(place.width, place.height);
    view.setFrame(NSRect::new(NSPoint::new(place.x, y), size));
}

pub fn is_shown() -> bool {
    native().is_some_and(|window| window.isVisible() || window.isMiniaturized())
}

pub fn show() {
    let Some(window) = native() else { return };
    if window.isMiniaturized() {
        window.deminiaturize(None);
    }
    window.makeKeyAndOrderFront(None);
    questions::refresh();
    notifier::follow_up();
}

pub fn hide() {
    let Some(window) = native() else { return };
    // Hiding it at once would leave an empty screen behind.
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        MAIN.with_borrow_mut(|main| {
            if let Some(main) = main {
                main.hides_after_full_screen = true;
            }
        });
        window.toggleFullScreen(None);
    } else {
        field::close(false);
        window.orderOut(None);
    }
}

pub fn activate(mtm: MainThreadMarker) {
    #[cfg(debug_assertions)]
    if crate::check::on() {
        return;
    }
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

/// Shows the window and, in the main one, the tab that a page is in.
pub fn bring_forward(id: u32) {
    MainThreadMarker::new().into_iter().for_each(activate);
    if site::is_popup(id) {
        if let Some(window) = site::view(id).and_then(|view| view.window()) {
            window.makeKeyAndOrderFront(None);
        }
    } else {
        show();
        site::show(id);
    }
}

/// Nothing while the window fills the screen, so the size before that is kept.
pub fn frame() -> Option<Frame> {
    let window = native()?;
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return None;
    }
    let frame = screens::from_top(window.frame(), MainThreadMarker::from(&*window));
    Some(Frame {
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_row_only_shows_its_own_page() {
        assert!(is_top_row(&"tauri://localhost".parse().unwrap()));
        for url in [
            "tauri://localhost/other.html",
            "tauri://evil/",
            "https://localhost/",
            "file:///index.html",
            "about:blank",
        ] {
            assert!(!is_top_row(&url.parse().unwrap()), "{url}");
        }
    }
}
