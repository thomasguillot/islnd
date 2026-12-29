use std::{
    sync::{atomic::Ordering::SeqCst, mpsc::channel},
    thread::sleep,
    time::Duration,
};

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSButton, NSEvent, NSEventModifierFlags, NSEventType, NSTextField, NSView,
    NSWindow,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};
use tauri::{AppHandle, Webview, Window};

use super::{check, server};
use crate::{shell::TOOLBAR_HEIGHT, site};

#[derive(Clone)]
pub struct Driver {
    pub app: AppHandle,
    pub window: Window,
    pub toolbar: Webview,
    pub site: Webview,
}

impl Driver {
    pub fn wait(&self, name: &str, done: impl Fn() -> bool) {
        let passed = (0..60).any(|_| {
            sleep(Duration::from_millis(100));
            done()
        });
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
            TOOLBAR_HEIGHT,
        );
    }

    pub fn click_at(&self, view: &Webview, element: &str, top: f64) {
        let spot = js(
            view,
            &format!(
                "(()=>{{const r={element}.getBoundingClientRect();return (r.x+24<r.right?r.x+16:r.x+5)+' '+(r.y+12)}})()"
            ),
        );
        let (x, y) = spot.split_once(' ').unwrap();
        let (x, y): (f64, f64) = (x.parse().unwrap(), y.parse().unwrap());
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            self.mouse(kind, x, top + y);
        }
    }

    pub fn mouse(&self, kind: NSEventType, x: f64, y: f64) {
        self.main(move |window| {
            let height = window.contentView().unwrap().bounds().size.height;
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                NSPoint::new(x, height - y),
                NSEventModifierFlags::empty(),
                NSProcessInfo::processInfo().systemUptime(),
                window.windowNumber(),
                None,
                0,
                1,
                1.0,
            )
            .unwrap();
            NSApplication::sharedApplication(main_thread()).sendEvent(&event);
        });
        sleep(Duration::from_millis(60));
    }

    pub fn key(&self, text: &str, code: u16, command: bool) {
        // A menu item or a sheet that just changed takes a moment to accept keys.
        sleep(Duration::from_millis(500));
        let text = text.to_owned();
        self.main(move |window| {
            let sheet = window.attachedSheet();
            let window = sheet.as_deref().unwrap_or(window);
            let text = NSString::from_str(&text);
            let flags = if command {
                NSEventModifierFlags::Command
            } else {
                NSEventModifierFlags::empty()
            };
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
                NSApplication::sharedApplication(main_thread()).sendEvent(&event);
            }
        });
        sleep(Duration::from_millis(80));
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
        .recv_timeout(Duration::from_secs(8))
        .unwrap_or_default();
    serde_json::from_str(&answer).unwrap_or(answer)
}

fn collect_text(view: &NSView, texts: &mut Vec<String>) {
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

pub fn press_open(view: &NSView) {
    for child in view.subviews() {
        match child.downcast_ref::<NSButton>() {
            Some(button) if button.title().to_string() == "Open" => {
                unsafe { button.performClick(None) };
            }
            _ => press_open(&child),
        }
    }
}
