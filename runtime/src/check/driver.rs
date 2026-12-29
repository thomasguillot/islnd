use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        atomic::{AtomicPtr, Ordering::SeqCst},
        mpsc::channel,
    },
    thread::sleep,
    time::{Duration, Instant},
};

use objc2::{
    ClassType, MainThreadMarker, ffi, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSButton, NSEvent, NSEventModifierFlags, NSEventType, NSOpenPanel, NSTextField,
    NSView, NSWindow,
};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags};
use objc2_foundation::{NSArray, NSPoint, NSProcessInfo, NSString, NSURL};
use objc2_web_kit::WKWebView;
use tauri::{AppHandle, Manager, Webview, Window};

use super::{check, server};
use crate::{geometry::TOOLBAR_HEIGHT, site};

static CHOSEN: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());

thread_local! {
    static WATCHED: RefCell<Vec<Weak<WKWebView>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub struct Driver {
    pub app: AppHandle,
    pub window: Window,
    pub toolbar: Webview,
    pub site: Webview,
    /// How far down the window the page starts.
    pub top: f64,
}

impl Driver {
    pub fn new(app: &AppHandle) -> Self {
        Self {
            app: app.clone(),
            window: app.get_window("main").unwrap(),
            toolbar: app.get_webview("toolbar").unwrap(),
            site: app
                .get_webview(&format!("site-{}", site::active_id().unwrap()))
                .unwrap(),
            top: TOOLBAR_HEIGHT,
        }
    }

    /// The same driver for the tab in front.
    pub fn front(&self) -> Self {
        let id = js(
            &self.toolbar,
            "document.querySelector('[data-active]')?.dataset.id??1",
        );
        self.tab(&id)
    }

    /// The title in the top row, which answers even while the page waits for an answer.
    pub fn front_title(&self) -> String {
        js(
            &self.toolbar,
            "(document.querySelector('[data-active] [role=tab]')??document.getElementById('title')).textContent",
        )
    }

    pub fn open_tab(&self) -> Self {
        let before = self.tab_ids().len();
        self.click_command("new_tab");
        self.until(|| {
            self.tab_ids().len() == before + 1 && self.front().title().starts_with("Home")
        });
        sleep(Duration::from_millis(300));
        self.front()
    }

    pub fn tab(&self, id: &str) -> Self {
        Self {
            site: self.app.get_webview(&format!("site-{id}")).unwrap(),
            ..self.clone()
        }
    }

    pub fn popups(&self) -> Vec<Self> {
        let mut labels: Vec<_> = self.app.windows().into_keys().collect();
        labels.retain(|label| label.starts_with("popup-"));
        labels.sort();
        let popups = labels.iter().filter_map(|label| {
            let window = self.app.get_window(label)?;
            let site = self.app.get_webview(&label.replacen("popup", "site", 1))?;
            Some(Self {
                window,
                site,
                top: 0.0,
                ..self.clone()
            })
        });
        popups.collect()
    }

    pub fn tab_ids(&self) -> Vec<String> {
        let ids = js(
            &self.toolbar,
            "[...document.querySelectorAll('.tab')].map(t=>t.dataset.id).join(' ')",
        );
        let ids: Vec<_> = ids.split_whitespace().map(ToOwned::to_owned).collect();
        if ids.is_empty() {
            vec!["1".into()]
        } else {
            ids
        }
    }

    pub fn open(&self, path: &str) {
        js(&self.site, &format!("(location.href='{path}',1)"));
        self.until(|| {
            js(
                &self.site,
                "location.pathname+location.search+document.readyState",
            ) == format!("{path}complete")
        });
        sleep(Duration::from_millis(200));
    }

    pub fn until(&self, done: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if done() {
                return true;
            }
            sleep(Duration::from_millis(100));
        }
        false
    }

    pub fn native<T: Send + 'static>(
        &self,
        act: impl FnOnce(&WKWebView) -> T + Send + 'static,
    ) -> T {
        let (send, receive) = channel();
        self.site
            .with_webview(move |platform| {
                let _ = send.send(act(&site::native(&platform)));
            })
            .unwrap();
        receive.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    pub fn process(&self) -> i32 {
        self.native(|webview| unsafe { msg_send![webview, _webProcessIdentifier] })
    }

    /// Remembers this webview without keeping it alive.
    pub fn watch(&self) {
        self.native(|webview| {
            WATCHED.with_borrow_mut(|all| all.push(Weak::from(webview)));
        });
    }

    pub fn still_alive(&self) -> usize {
        self.main(|_| {
            WATCHED.with_borrow(|all| all.iter().filter(|view| view.load().is_some()).count())
        })
    }

    pub fn press_in_sheet(&self, title: &'static str) {
        self.main(move |window| {
            if let Some(view) = window.attachedSheet().and_then(|sheet| sheet.contentView()) {
                press_button(&view, title);
            }
        });
    }

    /// Clicks with a modifier key or another button. The event never leaves the app.
    pub fn click_with(&self, id: &str, kinds: [NSEventType; 2], flags: NSEventModifierFlags) {
        let (x, y) = spot(&self.site, &format!("document.getElementById('{id}')"));
        for kind in kinds {
            self.mouse_with(kind, x, self.top + y, flags);
        }
    }

    pub fn wait(&self, name: &str, done: impl Fn() -> bool) {
        sleep(Duration::from_millis(100));
        let passed = self.until(done);
        let seen = format!(
            "{} | row {} | sheet {:?}",
            self.title(),
            self.row(),
            self.sheet()
        );
        check(name, passed, seen);
    }

    pub fn title(&self) -> String {
        js(&self.site, "document.title")
    }

    pub fn row(&self) -> String {
        js(
            &self.toolbar,
            "['back','forward','reload'].map(c=>document.querySelector(`[data-command=${c}]`).ariaDisabled==='true').join(' ')",
        )
    }

    pub fn failure(&self) -> String {
        js(
            &self.site,
            "document.querySelector('[role=alert]')?.textContent",
        )
    }

    pub fn set_server(&self, up: bool) {
        server::UP.store(up, SeqCst);
        sleep(Duration::from_millis(200));
    }

    pub fn main<T: Send + 'static>(&self, act: impl FnOnce(&NSWindow) -> T + Send + 'static) -> T {
        let (send, receive) = channel();
        let window = self.window.ns_window().unwrap() as usize;
        self.app
            .run_on_main_thread(move || {
                let _ = send.send(act(unsafe { &*(window as *const NSWindow) }));
            })
            .unwrap();
        receive.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    pub fn sheet(&self) -> String {
        self.main(|window| {
            let mut texts = Vec::new();
            if let Some(view) = window.attachedSheet().and_then(|sheet| sheet.contentView()) {
                collect_text(&view, &mut texts);
            }
            texts.join(" ")
        })
    }

    pub fn focus(&self) -> String {
        self.main(|window| {
            let site = site::active().unwrap();
            let responder = window.firstResponder().unwrap();
            match responder.downcast::<NSView>() {
                Ok(view) if view.isDescendantOf(&site) => "site".to_owned(),
                Ok(view) if view.class().name().to_string_lossy().contains("WebView") => {
                    "toolbar".to_owned()
                }
                _ => "window".to_owned(),
            }
        })
    }

    pub fn main_focus(&self, view: &Webview) {
        view.set_focus().unwrap();
        sleep(Duration::from_millis(150));
    }

    pub fn focus_site(&self) {
        self.main_focus(&self.site);
    }

    pub fn press_command(&self, command: &str) {
        self.main_focus(&self.toolbar);
        js(
            &self.toolbar,
            &format!("(document.querySelector('[data-command={command}]').focus(),1)"),
        );
        self.key(" ", 49, false);
    }

    pub fn click_command(&self, command: &str) {
        self.click_at(
            &self.toolbar,
            &format!("document.querySelector('[data-command={command}]')"),
            0.0,
        );
    }

    pub fn click(&self, view: &Webview, id: &str) {
        self.click_at(
            view,
            &format!("document.getElementById('{id}')"),
            if view.label() == "toolbar" {
                0.0
            } else {
                self.top
            },
        );
    }

    pub fn click_at(&self, view: &Webview, element: &str, top: f64) {
        let (x, y) = spot(view, element);
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            self.mouse(kind, x, top + y);
        }
    }

    pub fn mouse(&self, kind: NSEventType, x: f64, y: f64) {
        self.mouse_with(kind, x, y, NSEventModifierFlags::empty());
    }

    fn mouse_with(&self, kind: NSEventType, x: f64, y: f64, flags: NSEventModifierFlags) {
        self.main(move |window| {
            let height = window.contentView().unwrap().bounds().size.height;
            let event = mouse_event(window, kind, NSPoint::new(x, height - y), flags);
            NSApplication::sharedApplication(main_thread()).sendEvent(&event);
        });
        sleep(Duration::from_millis(60));
    }

    pub fn key(&self, text: &str, code: u16, command: bool) {
        let flags = if command {
            NSEventModifierFlags::Command
        } else {
            NSEventModifierFlags::empty()
        };
        // A menu item or a sheet that just changed takes a moment to accept keys.
        sleep(Duration::from_millis(500));
        self.send_key(text, code, flags);
    }

    /// A shortcut with Shift or Control, as the keyboard itself would make it. An event made by
    /// hand matches no such menu item.
    pub fn shortcut(&self, code: u16, flags: NSEventModifierFlags) {
        sleep(Duration::from_millis(500));
        self.main(move |_| {
            let event = CGEvent::new_keyboard_event(None, code, true).unwrap();
            CGEvent::set_flags(Some(&event), CGEventFlags(flags.0 as u64));
            let event = NSEvent::eventWithCGEvent(&event).unwrap();
            let app = NSApplication::sharedApplication(main_thread());
            app.mainMenu().unwrap().performKeyEquivalent(&event);
        });
        sleep(Duration::from_millis(80));
    }

    pub fn quick_key(&self, text: &str) {
        self.send_key(text, 0, NSEventModifierFlags::empty());
    }

    fn send_key(&self, text: &str, code: u16, flags: NSEventModifierFlags) {
        let text = text.to_owned();
        self.main(move |window| {
            let sheet = window.attachedSheet();
            let window = sheet.as_deref().unwrap_or(window);
            let text = NSString::from_str(&text);
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind,
                    NSPoint::new(0.0, 0.0),
                    flags,
                    NSProcessInfo::processInfo().systemUptime(),
                    window.windowNumber(),
                    None,
                    &text,
                    &text,
                    false,
                    code,
                )
                .unwrap();
                // Through the queue, because a text field looks at the event being handled.
                NSApplication::sharedApplication(main_thread()).postEvent_atStart(&event, false);
            }
        });
        sleep(Duration::from_millis(80));
    }
}

fn spot(view: &Webview, element: &str) -> (f64, f64) {
    let spot = js(
        view,
        &format!(
            "(()=>{{const r={element}.getBoundingClientRect();return (r.x+24<r.right?r.x+16:r.x+5)+' '+(r.y+12)}})()"
        ),
    );
    let (x, y) = spot.split_once(' ').unwrap();
    (x.parse().unwrap(), y.parse().unwrap())
}

fn mouse_event(
    window: &NSWindow,
    kind: NSEventType,
    place: NSPoint,
    flags: NSEventModifierFlags,
) -> Retained<NSEvent> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        flags,
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    )
    .unwrap()
}

pub fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

pub fn js(view: &Webview, expression: &str) -> String {
    let (send, receive) = channel();
    let script =
        format!("(()=>{{try{{return String({expression})}}catch(e){{return 'ERR '+e}}}})()");
    view.eval_with_callback(script, move |answer| {
        let _ = send.send(answer);
    })
    .unwrap();
    let answer = receive
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    serde_json::from_str(&answer).unwrap_or(answer)
}

pub fn collect_text(view: &NSView, texts: &mut Vec<String>) {
    for child in view.subviews() {
        if let Some(field) = child.downcast_ref::<NSTextField>() {
            let text = field.stringValue().to_string();
            if !text.is_empty() {
                texts.push(text);
            }
        }
        collect_text(&child, texts);
    }
}

fn press_button(view: &NSView, title: &str) {
    for child in view.subviews() {
        match child.downcast_ref::<NSButton>() {
            Some(button) if button.title().to_string() == title => {
                unsafe { button.performClick(None) };
            }
            _ => press_button(&child, title),
        }
    }
}

pub fn has_button(view: &NSView, title: &str) -> bool {
    view.subviews().iter().any(|child| {
        child
            .downcast_ref::<NSButton>()
            .is_some_and(|button| button.title().to_string() == title)
            || has_button(&child, title)
    })
}

impl Driver {
    /// A click with the middle button, which only CGEvent can set. Nothing is posted: the event
    /// goes straight to this app.
    pub fn middle_click(&self, id: &str) {
        let (x, y) = spot(&self.site, &format!("document.getElementById('{id}')"));
        let top = self.top;
        for kind in [NSEventType::OtherMouseDown, NSEventType::OtherMouseUp] {
            self.main(move |window| {
                let height = window.contentView().unwrap().bounds().size.height;
                let event = mouse_event(
                    window,
                    kind,
                    NSPoint::new(x, height - top - y),
                    NSEventModifierFlags::empty(),
                );
                let event = event.CGEvent().unwrap();
                CGEvent::set_integer_value_field(
                    Some(&event),
                    CGEventField::MouseEventButtonNumber,
                    2,
                );
                let event = NSEvent::eventWithCGEvent(&event).unwrap();
                NSApplication::sharedApplication(main_thread()).sendEvent(&event);
            });
            sleep(Duration::from_millis(60));
        }
    }

    pub fn panel_open(&self) -> bool {
        self.main(|_| {
            NSApplication::sharedApplication(main_thread())
                .modalWindow()
                .is_some()
        })
    }

    pub fn cancel_panel(&self) {
        self.main(|_| NSApplication::sharedApplication(main_thread()).abortModal());
        self.until(|| !self.panel_open());
    }

    /// From here on every open panel answers with this file, without showing.
    pub fn answer_panels_with(&self, file: PathBuf) {
        unsafe extern "C-unwind" fn run(_: *const AnyObject, _: Sel) -> isize {
            1
        }
        unsafe extern "C-unwind" fn urls(_: *const AnyObject, _: Sel) -> *mut AnyObject {
            CHOSEN.load(SeqCst)
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        let chosen = NSArray::from_retained_slice(&[url]);
        CHOSEN.store(Retained::into_raw(chosen).cast(), SeqCst);
        self.main(|_| {
            for (selector, replacement) in [
                (sel!(runModal), run as *const ()),
                (sel!(URLs), urls as *const ()),
            ] {
                unsafe {
                    let method = ffi::class_getInstanceMethod(NSOpenPanel::class(), selector);
                    let replacement = std::mem::transmute::<*const (), Imp>(replacement);
                    ffi::method_setImplementation(method.cast_mut(), replacement);
                }
            }
        });
    }

    /// Waits for a picture to be taken, when someone asked for one.
    pub fn hold(&self, name: &str) {
        let Some(signal) = std::env::var_os("ISLND_CHECK_HOLD").map(PathBuf::from) else {
            return;
        };
        super::log(&format!("READY {name}"));
        for _ in 0..600 {
            if std::fs::remove_file(&signal).is_ok() {
                break;
            }
            sleep(Duration::from_millis(100));
        }
    }
}
