//! Clicks and keys, made inside the app and sent to nothing else.

use std::{thread::sleep, time::Duration};

use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSTextInputClient, NSTextView,
    NSWindow,
};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags};
use objc2_foundation::{NSPoint, NSProcessInfo, NSRange, NSString};
use tauri::Webview;

use super::driver::{Driver, js, main_thread};

impl Driver {
    /// Clicks with a modifier key or another button. The event never leaves the app.
    pub fn click_with(&self, id: &str, kinds: [NSEventType; 2], flags: NSEventModifierFlags) {
        let (x, y) = spot(&self.site, &format!("document.getElementById('{id}')"));
        for kind in kinds {
            self.mouse_with(kind, x, self.top + y, flags);
        }
    }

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
            // While the person uses another app, a sheet takes neither Return nor letters.
            let away = !window.isKeyWindow();
            if let Some(button) = window.defaultButtonCell().filter(|_| away && text == "\r") {
                return unsafe { button.performClick(None) };
            }
            let field = window.firstResponder();
            let field = field.and_then(|field| field.downcast::<NSTextView>().ok());
            if let Some(field) = field.filter(|_| away) {
                let end = NSRange::new(isize::MAX as usize, 0);
                return unsafe {
                    field.insertText_replacementRange(&NSString::from_str(&text), end);
                };
            }
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = key_event(window, kind, &text, code, flags);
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

pub fn mouse_event(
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

pub fn key_event(
    window: &NSWindow,
    kind: NSEventType,
    text: &str,
    code: u16,
    flags: NSEventModifierFlags,
) -> Retained<NSEvent> {
    let text = NSString::from_str(text);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::ZERO,
        flags,
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        &text,
        &text,
        false,
        code,
    )
    .unwrap()
}
