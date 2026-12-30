use std::{thread::sleep, time::Duration};

use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSEventType};
use objc2_foundation::NSPoint;
use objc2_web_kit::WKFullscreenState;

use crate::site;

use super::{
    check,
    driver::{Driver, collect_text, js, main_thread},
    events::{key_event, mouse_event},
    expect,
};

const FILL: &str = "(text.onclick=()=>document.documentElement.requestFullscreen(),addEventListener('keydown',e=>e.preventDefault(),true),1)";

impl Driver {
    pub fn fullscreen(&self) {
        self.open("/tabs");
        // Whatever we run counts as a click for a few seconds, so the page waits longer.
        js(
            &self.site,
            "(setTimeout(()=>document.documentElement.requestFullscreen(),6000),1)",
        );
        sleep(Duration::from_millis(7500));
        expect("a script can't fill the screen", self.fills(), "false");
        js(&self.site, FILL);
        self.fill("a click lets a page fill the screen");
        self.wait("a notice says whose page it is", || {
            self.notice() == "127.0.0.1 is now full screen. Press Escape to leave."
        });
        sleep(Duration::from_millis(3200));
        expect("the notice goes after a while", self.notice(), "");
        self.point(200.0);
        expect("the pointer alone doesn't bring it back", self.notice(), "");
        self.point(0.0);
        self.wait("at the top edge it does", || !self.notice().is_empty());
        sleep(Duration::from_millis(3200));
        expect("for a while", self.notice(), "");
        self.escape();
        self.wait("Escape leaves, though the page stops the key", || {
            self.fills() == "false"
        });
        self.wait("the page is back in its window", || self.is_home());
        self.geometry("the page is back in its place", self.top);

        // Right after leaving, the web engine refuses to go back.
        sleep(Duration::from_secs(1));
        self.fill("it can fill the screen again");
        let process = self.process();
        unsafe { libc::kill(process, libc::SIGSTOP) };
        self.escape();
        self.wait("Escape also leaves a page that hangs", || {
            self.fills() == "false"
        });
        self.wait("and brings it back into its window", || self.is_home());
        self.wait("where it loads again", || self.title() == "Tabs");
        self.geometry("a page that hung", self.top);
        sleep(Duration::from_secs(1));
        js(&self.site, FILL);
        self.fill("and can fill the screen again");
        let port = js(&self.site, "location.port");
        js(
            &self.site,
            &format!("(location.href='http://localhost:{port}/two',1)"),
        );
        self.wait("another host doesn't keep the screen", || {
            self.fills() == "false" && self.title() == "Second page"
        });
        check("nor the notice", self.notice().is_empty(), self.notice());

        self.open("/tabs");
        js(&self.site, FILL);
        sleep(Duration::from_secs(1));
        let real = self.lose_address();
        self.fill("a page with an address we can't read may fill it");
        self.wait("and the notice says so", || {
            self.notice() == "Unknown address is now full screen. Press Escape to leave."
        });
        self.escape();
        self.until(|| self.fills() == "false" && self.is_home());
        self.find_address(real);
        self.click_command("home");
    }

    fn fill(&self, name: &str) {
        self.click(&self.site, "text");
        self.wait(name, || self.fills() == "true");
    }

    fn is_home(&self) -> bool {
        self.main(|window| {
            let place = site::active().and_then(|page| page.window());
            place.is_some_and(|place| *place == *window)
        })
    }

    fn fills(&self) -> String {
        let state = self.native(|page| unsafe { page.fullscreenState() });
        (state == WKFullscreenState::InFullscreen).to_string()
    }

    fn notice(&self) -> String {
        self.native(|page| {
            let mut texts = Vec::new();
            let above = page.window().and_then(|window| window.childWindows());
            for window in above.iter().flatten() {
                if let Some(view) = window.contentView() {
                    collect_text(&view, &mut texts);
                }
            }
            texts.join(" ")
        })
    }

    /// Moves the pointer this far below the top edge, for the app only.
    fn point(&self, below: f64) {
        self.native(move |page| {
            let window = page.window().unwrap();
            let place = NSPoint::new(300.0, window.frame().size.height - below);
            let keys = NSEventModifierFlags::empty();
            let event = mouse_event(&window, NSEventType::MouseMoved, place, keys);
            let app = NSApplication::sharedApplication(main_thread());
            app.postEvent_atStart(&event, false);
        });
        sleep(Duration::from_millis(300));
    }

    fn escape(&self) {
        self.native(|page| {
            let window = page.window().unwrap();
            let event = key_event(
                &window,
                NSEventType::KeyDown,
                "\u{1b}",
                53,
                NSEventModifierFlags::empty(),
            );
            let app = NSApplication::sharedApplication(main_thread());
            app.postEvent_atStart(&event, false);
        });
    }
}
