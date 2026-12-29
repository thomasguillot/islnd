use std::{env, sync::mpsc::channel, thread::sleep, time::Duration};

use objc2_app_kit::{NSAppearance, NSApplication, NSEventType};
use objc2_foundation::NSString;
use tauri::LogicalSize;

use super::{
    OPENED, check,
    driver::{Driver, js, main_thread},
    expect, opened,
};
use crate::{command_names::COMMANDS, geometry::TOOLBAR_HEIGHT, input, site};

const BUILT_IN: [&str; 2] = ["plugin:window|start_dragging", "plugin:window|close"];
const MESSAGE: &str = "Can't reach 127.0.0.1. Check your connection, then reload.";

impl Driver {
    pub fn everything(&self) {
        self.loading();
        self.isolation();
        self.history();
        self.clipboard();
        self.links();
        self.offline();
        self.keyboard();
        self.resizing();
    }

    pub fn strip(&self) {
        let seen = js(
            &self.toolbar,
            "innerHeight+' '+document.querySelector('header').offsetHeight",
        );
        expect("a hidden top row leaves a strip", seen, "28 28");
        let shown = "[...document.querySelectorAll('header p,button,nav,#line')].filter(e=>e.offsetWidth).map(e=>e.textContent.trim()).join()";
        expect("with nothing in it", js(&self.toolbar, shown), "");
        let port = js(&self.site, "location.port");
        js(
            &self.site,
            &format!("(location.href='http://localhost:{port}/two',1)"),
        );
        self.wait("but another site is still named", || {
            js(&self.toolbar, shown).ends_with("localhost")
        });
        self.hold("strip");
        self.geometry("strip", 28.0);
    }

    fn loading(&self) {
        let title = "Home <img src=x onerror=document.title=1> page";
        expect("the page loads", self.title(), title);
        let agent = js(&self.site, "navigator.userAgent");
        check(
            "Safari user agent",
            agent.contains("Safari/605.1.15"),
            agent,
        );
        self.wait("the row shows the page", || self.row() == "true true false");
        let tab = js(
            &self.toolbar,
            "document.getElementById('title').textContent",
        );
        expect("the title is plain text", tab, title);
        let children = js(
            &self.toolbar,
            "document.querySelectorAll('#title *').length",
        );
        expect("the title adds no elements", children, "0");
    }

    fn isolation(&self) {
        let commands: Vec<_> = COMMANDS.iter().chain(&BUILT_IN).copied().collect();
        for view in [&self.site, &self.toolbar] {
            js(view, "(window.answers={},1)");
        }
        let calls = serde_json::to_string(&commands).unwrap();
        js(
            &self.site,
            &format!(
                "({calls}.forEach(c=>__TAURI_INTERNALS__.invoke(c).then(()=>answers[c]='ALLOWED',\
                 e=>answers[c]=String(e))),1)"
            ),
        );
        sleep(Duration::from_millis(800));
        for command in commands {
            let answer = js(&self.site, &format!("answers['{command}']"));
            let refused = answer.contains("not allowed");
            check(&format!("a site can't call {command}"), refused, answer);
        }

        js(
            &self.site,
            "(location.href='tauri://localhost/index.html',1)",
        );
        js(&self.site, "(location.href='file:///etc/hosts',1)");
        js(&self.toolbar, "(location.href=\"http://127.0.0.1/\",1)");
        js(
            &self.toolbar,
            "(location.href='tauri://localhost/style.css',1)",
        );
        sleep(Duration::from_millis(500));
        let site = js(&self.site, "location.href");
        check(
            "a site can't open internal pages",
            site.starts_with("http://127"),
            site,
        );
        let toolbar = js(&self.toolbar, "location.href");
        expect(
            "the top row stays on its page",
            toolbar.trim_end_matches('/').to_owned(),
            "tauri://localhost",
        );
    }

    fn history(&self) {
        expect(
            "nothing to go back to at first",
            self.row(),
            "true true false",
        );
        self.click(&self.site, "two");
        self.wait("a clicked link opens", || self.title() == "Second page");
        self.wait("back is on after a link", || {
            self.row() == "false true false"
        });
        self.click_command("back");
        self.wait("Back works by mouse", || self.title().starts_with("Home"));
        self.wait("forward is on after going back", || {
            self.row() == "true false false"
        });
        expect("the page keeps the keyboard", self.focus(), "site");
        self.press_command("forward");
        self.wait("Forward works by keyboard", || {
            self.title() == "Second page"
        });
        self.wait("forward is off at the end", || {
            self.row() == "false true false"
        });
        expect(
            "a used-up button keeps its place",
            js(&self.toolbar, "document.activeElement.dataset.command"),
            "forward",
        );
        self.press_command("home");
        self.wait("Home works", || self.title().starts_with("Home"));
        js(
            &self.site,
            "(history.pushState({},'','/pushed'),history.back(),1)",
        );
        self.wait("history inside a page counts", || {
            self.row() == "false false false"
        });
        self.press_command("home");
        self.wait("Home works again", || {
            js(&self.site, "location.pathname") == "/"
        });
        self.press_command("home");
        self.wait("home again", || self.title().starts_with("Home"));
        self.click(&self.site, "two");
        self.wait("the second page", || self.title() == "Second page");
        self.click_command("open_in_browser");
        self.wait("Open in browser gets the page", || {
            opened().ends_with("/two")
        });
        self.press_command("home");
        self.wait("back home", || self.title().starts_with("Home"));
        self.focus_site();
    }

    fn clipboard(&self) {
        self.focus_site();
        js(&self.site, "(text.focus(),text.select(),1)");
        self.key("c", 8, true);
        sleep(Duration::from_millis(200));
        js(&self.site, "(password.focus(),1)");
        self.key("v", 9, true);
        self.wait("copy, then paste into a password field", || {
            js(&self.site, "password.value") == "from the clipboard"
        });
    }

    fn links(&self) {
        OPENED.lock().unwrap().clear();
        self.main(|_| input::take(1, input::Use::Question));
        js(
            &self.site,
            "(location.href='mailto:quiet@example.com',window.open('mailto:quiet@example.com'),1)",
        );
        sleep(Duration::from_millis(500));
        expect("no question without a click", self.sheet(), "");

        self.click(&self.site, "again");
        self.wait("a click may ask", || !self.sheet().is_empty());
        expect(
            "the question",
            self.sheet(),
            "Open this link in another app? 127.0.0.1 wants to open a \"mailto\" link.",
        );
        js(&self.site, "(location.href='mailto:more@example.com',1)");
        sleep(Duration::from_millis(400));
        expect(
            "one question at a time",
            self.main(|window| window.sheets().len()).to_string(),
            "1",
        );
        self.key("\r", 36, false);
        self.wait("Return cancels", || self.sheet().is_empty());
        js(&self.site, "(location.href='mailto:more@example.com',1)");
        sleep(Duration::from_millis(600));
        expect("no second question for one click", self.sheet(), "");

        self.click(&self.site, "mail");
        self.wait("a new click may ask again", || !self.sheet().is_empty());
        self.key("\u{1b}", 53, false);
        self.wait("Escape cancels", || self.sheet().is_empty());
        expect("nothing opened after Cancel", opened(), "");

        self.click(&self.site, "mail");
        self.wait("a third click may ask", || !self.sheet().is_empty());
        self.press_in_sheet("Open");
        sleep(Duration::from_millis(100));
        expect("Open waits half a second", opened(), "");
        sleep(Duration::from_millis(600));
        self.press_in_sheet("Open");
        self.wait("Open opens the link", || opened() == "mailto:a@example.com");

        self.click(&self.site, "frame");
        self.wait("a frame may ask", || !self.sheet().is_empty());
        let question = self.sheet();
        let named = question.contains("localhost wants to open a \"zoommtg\" link");
        check("the question names the frame that asked", named, question);
        self.key("\r", 36, false);
        self.wait("the frame's question closes", || self.sheet().is_empty());
        sleep(Duration::from_millis(500));
    }

    fn offline(&self) {
        self.set_server(false);
        let length = js(&self.site, "history.length");
        self.click_command("reload");
        self.wait("the message shows when the server is gone", || {
            self.failure() == MESSAGE
        });
        self.wait("the tab shows the host", || {
            js(
                &self.toolbar,
                "document.getElementById('title').textContent",
            ) == "127.0.0.1"
        });
        self.click_command("reload");
        sleep(Duration::from_millis(1000));
        expect("a second failure shows it again", self.failure(), MESSAGE);
        expect(
            "failures don't fill the history",
            js(&self.site, "history.length"),
            &length,
        );
        self.set_server(true);
        self.click_command("reload");
        self.wait("Reload recovers", || self.title().starts_with("Home"));

        self.set_server(false);
        self.click(&self.site, "two");
        self.wait("a link that can't be reached shows it", || {
            self.failure() == MESSAGE
        });
        expect(
            "at the link's address",
            js(&self.site, "location.pathname"),
            "/two",
        );
        self.set_server(true);
        self.click_command("reload");
        self.wait("Reload opens the link", || self.title() == "Second page");
        self.click_command("back");
        self.wait("Back still works after a failure", || {
            self.title().starts_with("Home")
        });
    }

    fn keyboard(&self) {
        self.focus_site();
        js(&self.site, "(password.focus(),1)");
        let mut trail = Vec::new();
        for _ in 0..10 {
            self.key("\t", 48, false);
            let place = self.focus();
            trail.push(match place.as_str() {
                "toolbar" => js(&self.toolbar, "document.activeElement.dataset.command"),
                _ => place,
            });
        }
        let trail = trail.join(" ");
        let complete = trail.contains("forward reload home new_tab open_in_browser")
            && trail.ends_with("site");
        check("Tab goes through the top row and back", complete, trail);
        self.focus_site();
    }

    fn resizing(&self) {
        for (width, height) in [(900.0, 600.0), (500.0, 340.0), (640.0, 440.0)] {
            self.window
                .set_size(LogicalSize::new(width, height))
                .unwrap();
            sleep(Duration::from_millis(300));
            self.geometry(&format!("{width} x {height}"), TOOLBAR_HEIGHT);
        }
    }

    pub fn geometry(&self, name: &str, top: f64) {
        let frames = [&self.toolbar, &self.site].map(|view| {
            let (send, receive) = channel();
            view.with_webview(move |platform| {
                let view = site::native(&platform);
                let parent = unsafe { view.superview() }.unwrap();
                let (outer, frame) = (parent.bounds().size, view.frame());
                let y = if parent.isFlipped() {
                    frame.origin.y
                } else {
                    outer.height - frame.origin.y - frame.size.height
                };
                let gaps = (
                    outer.width - frame.size.width,
                    outer.height - y - frame.size.height,
                );
                send.send((y, frame.size.height, gaps)).unwrap();
            })
            .unwrap();
            receive.recv_timeout(Duration::from_secs(5)).unwrap()
        });
        let [
            (bar_y, bar_height, (bar_right, _)),
            (site_y, _, (site_right, bottom)),
        ] = frames;
        let fits = (bar_y, bar_height, bar_right) == (0.0, top, 0.0)
            && (site_y, site_right, bottom) == (top, 0.0, 0.0);
        check(&format!("no gaps at {name}"), fits, format!("{frames:?}"));
    }

    pub fn pictures(&self) {
        self.window
            .set_size(LogicalSize::new(1000.0, 680.0))
            .unwrap();
        sleep(Duration::from_millis(500));
        for (tab, title) in [("1", "Inbox"), ("2", "Quarterly report"), ("3", "Settings")] {
            let tab = if tab == "1" {
                self.clone()
            } else {
                self.open_tab()
            };
            tab.open("/two");
            js(&tab.site, &format!("(document.title='{title}',1)"));
            sleep(Duration::from_millis(300));
        }
        js(
            &self.toolbar,
            "(__TAURI_INTERNALS__.invoke('select_tab',{id:2}),1)",
        );
        self.until(|| self.front_title() == "Quarterly report");
        self.mouse(NSEventType::MouseMoved, 700.0, 300.0);
        for (name, look) in [
            ("light", "NSAppearanceNameAqua"),
            ("dark", "NSAppearanceNameDarkAqua"),
        ] {
            self.main(move |_| {
                let look = NSAppearance::appearanceNamed(&NSString::from_str(look));
                NSApplication::sharedApplication(main_thread()).setAppearance(look.as_deref());
            });
            sleep(Duration::from_millis(500));
            self.hold(name);
        }
    }

    /// Needs a server with a certificate nobody vouches for, on the port in ISLND_CHECK_TLS.
    pub fn certificate(&self) {
        let port = env::var("ISLND_CHECK_TLS").unwrap();
        js(
            &self.site,
            &format!("(location.href='https://localhost:{port}/',1)"),
        );
        let message = "This connection isn't private. localhost has a problem with its certificate, so the page wasn't opened.";
        self.wait("a bad certificate has its own message", || {
            self.failure() == message
        });
        expect(
            "with no way around it",
            js(&self.site, "document.querySelectorAll('a,button').length"),
            "0",
        );
        self.click_command("reload");
        sleep(Duration::from_millis(800));
        expect("not even Reload", self.failure(), message);
        self.click_command("back");
        self.wait("Back leaves it", || self.title().starts_with("Home"));
    }

    pub fn plain_http(&self) {
        expect(
            "a .test page loads over plain http",
            js(
                &self.site,
                "location.protocol+location.hostname+isSecureContext",
            ),
            "http:islnd-check.testfalse",
        );
        let hidden = js(&self.toolbar, "document.getElementById('site').hidden");
        expect("and is not marked", hidden, "true");
    }
}
