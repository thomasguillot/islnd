use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::{OnceLock, atomic::Ordering::SeqCst, mpsc::channel},
    thread::sleep,
    time::{Duration, Instant},
};

use objc2::{
    ClassType, MainThreadMarker, ffi, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyClass, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSButton, NSTextField, NSView, NSWindow};
use objc2_web_kit::WKWebView;
use tauri::{AppHandle, Manager, Webview, Window};

use super::{check, expect, server};
use crate::{geometry::TOOLBAR_HEIGHT, site, window};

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

/// While the person uses another app during a check, no window of ours has the keyboard. The menus
/// need one to know what they act on. A sheet that is named too early never takes the keyboard.
fn stand_in_as_key_window() {
    type Answer = unsafe extern "C-unwind" fn(*const NSApplication, Sel) -> *mut NSWindow;
    static REAL: OnceLock<Answer> = OnceLock::new();
    unsafe extern "C-unwind" fn main(app: *const NSApplication, selector: Sel) -> *mut NSWindow {
        if unsafe { (*app).isActive() } {
            return REAL
                .get()
                .map_or(null_mut(), |real| unsafe { real(app, selector) });
        }
        let window = window::native().map(|window| window.attachedSheet().unwrap_or(window));
        window.map_or(null_mut(), Retained::autorelease_ptr)
    }
    let real =
        unsafe { replace_method(NSApplication::class(), sel!(keyWindow), main as *const ()) };
    let _ = REAL.set(unsafe { std::mem::transmute::<Imp, Answer>(real) });
}

impl Driver {
    pub fn new(app: &AppHandle) -> Self {
        stand_in_as_key_window();
        // macOS now and then takes a click on the top row for the start of moving the window.
        window::native().unwrap().setMovable(false);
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
        let opened = self.until(|| {
            self.tab_ids().len() == before + 1 && self.front().title().starts_with("Home")
        });
        if !opened {
            check("a new tab opens", false, self.tab_ids().join(" "));
        }
        self.key("\u{1b}", 53, false);
        self.until(|| js(&self.toolbar, "field.hidden") == "true");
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
        // Tauri's own way needs a window, which a page has none of on its way to full screen.
        let id = self
            .site
            .label()
            .trim_start_matches("site-")
            .parse()
            .unwrap();
        self.main(move |_| act(&site::view(id).unwrap()))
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

    /// For a button that only works after a moment.
    pub fn press_when_ready(&self, title: &'static str) {
        sleep(Duration::from_millis(600));
        self.press_in_sheet(title);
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

    pub fn cannot_call(&self, name: &str) {
        js(
            &self.site,
            "(window.a=[],__TAURI_INTERNALS__.invoke('home').then(()=>a.push('ALLOWED'),()=>{}),\
             ['ipc://localhost/home','tauri://localhost/index.html'].forEach(u=>fetch(u,{method:'POST'}).then(()=>a.push('reached '+u),()=>a.push('closed'))),1)",
        );
        self.until(|| js(&self.site, "a.length") == "2");
        sleep(Duration::from_millis(300));
        expect(
            &format!("{name} has no way to call commands"),
            js(&self.site, "a+' '+typeof webkit.messageHandlers.ipc"),
            "closed,closed undefined",
        );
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
}

/// Has every object of a class answer with a function of ours. Gives back the one before.
///
/// # Safety
/// The function must take and return what the method does.
pub unsafe fn replace_method(class: &AnyClass, selector: Sel, with: *const ()) -> Imp {
    unsafe {
        let method = ffi::class_getInstanceMethod(class, selector);
        let with = std::mem::transmute::<*const (), Imp>(with);
        ffi::method_setImplementation(method.cast_mut(), with).unwrap()
    }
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
