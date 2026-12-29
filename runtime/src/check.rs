//! Debug builds only. With ISLND_CHECK set to a log file, the app serves the pages in
//! tests/fixtures on its own address, uses itself through real events, and quits.

use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering::SeqCst},
        mpsc::channel,
    },
    thread::{self, sleep},
    time::Duration,
};

use islnd_core::AppRecord;
use objc2::{
    ClassType, MainThreadMarker, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSApplication, NSButton, NSEvent, NSEventModifierFlags, NSEventType,
    NSPasteboard, NSPasteboardNameGeneral, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString, NSURL};
use tauri::{
    ActivationPolicy, App, AppHandle, LogicalSize, Manager, Webview, Window, Wry,
    utils::config::WindowConfig, webview::WebviewBuilder,
};

use crate::{input, shell::TOOLBAR_HEIGHT, site};

const COMMANDS: [&str; 7] = [
    "back",
    "forward",
    "reload",
    "home",
    "open_in_browser",
    "plugin:window|start_dragging",
    "plugin:window|close",
];

static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static UP: AtomicBool = AtomicBool::new(true);
static PORT: AtomicUsize = AtomicUsize::new(0);
static BY_NAME: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static CLIPBOARD: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());

fn log_file() -> Option<PathBuf> {
    env::var_os("ISLND_CHECK").map(PathBuf::from)
}

fn on() -> bool {
    log_file().is_some()
}

fn log(line: &str) {
    let path = log_file().expect("only called during a check");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

fn check(name: &str, passed: bool, seen: impl std::fmt::Display) {
    let verdict = if passed { "PASS" } else { "FAIL" };
    let seen = seen.to_string();
    let seen = seen.lines().next().unwrap_or_default();
    log(&format!("{verdict} {name}: {seen}"));
}

fn expect(name: &str, seen: String, wanted: &str) {
    check(name, seen == wanted, seen);
}

pub fn intercepted(url: &NSURL) -> bool {
    if on() {
        let url = url.absoluteString().unwrap().to_string();
        OPENED.lock().unwrap().push(url);
    }
    on()
}

pub fn adapt(builder: WebviewBuilder<Wry>) -> WebviewBuilder<Wry> {
    if on() {
        builder.focused(false).accept_first_mouse(true)
    } else {
        builder
    }
}

pub fn adapt_window(app: &mut App, config: WindowConfig) -> WindowConfig {
    if !on() {
        return config;
    }
    app.set_activation_policy(ActivationPolicy::Accessory);
    WindowConfig {
        width: 640.0,
        height: 440.0,
        x: Some(20.0),
        y: Some(60.0),
        focus: false,
        ..config
    }
}

pub fn prepare(record: &AppRecord) {
    if on() {
        PORT.store(record.url.port().unwrap().into(), SeqCst);
        use_private_clipboard();
        let first = listen();
        thread::spawn(move || serve(first));
    }
}

fn listen() -> TcpListener {
    let listener = TcpListener::bind(("127.0.0.1", PORT.load(SeqCst) as u16)).unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}

fn serve(first: TcpListener) {
    let mut listener = Some(first);
    loop {
        if !UP.load(SeqCst) {
            listener = None;
        } else if listener.is_none() {
            listener = Some(listen());
        }
        match listener.as_ref().map(TcpListener::accept) {
            Some(Ok((stream, _))) => {
                thread::spawn(move || {
                    let _ = answer(stream);
                });
            }
            _ => sleep(Duration::from_millis(5)),
        }
    }
}

fn answer(mut stream: std::net::TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    while lines
        .next()
        .transpose()?
        .is_some_and(|line| !line.is_empty())
    {}
    let page = match request.split(' ').nth(1) {
        Some("/") => include_str!("../tests/fixtures/home.html"),
        Some("/two") => include_str!("../tests/fixtures/two.html"),
        Some("/frame") => include_str!("../tests/fixtures/frame.html"),
        _ => "",
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )
}

// WebKit asks for the general pasteboard by name, so both ways in are covered. The user's
// own clipboard is never read or changed.
fn use_private_clipboard() {
    unsafe extern "C-unwind" fn general(_: *const AnyClass, _: Sel) -> *mut AnyObject {
        CLIPBOARD.load(SeqCst)
    }
    unsafe extern "C-unwind" fn named(
        class: *const AnyClass,
        selector: Sel,
        name: *const NSString,
    ) -> *mut AnyObject {
        let general = unsafe { NSPasteboardNameGeneral };
        if unsafe { name.as_ref() }.is_some_and(|name| *name == *general) {
            return CLIPBOARD.load(SeqCst);
        }
        type Named =
            unsafe extern "C-unwind" fn(*const AnyClass, Sel, *const NSString) -> *mut AnyObject;
        let original: Named = unsafe { std::mem::transmute(BY_NAME.load(SeqCst)) };
        unsafe { original(class, selector, name) }
    }
    let class = NSPasteboard::class();
    let board: Retained<NSPasteboard> = unsafe { msg_send![class, pasteboardWithUniqueName] };
    CLIPBOARD.store(Retained::into_raw(board).cast(), SeqCst);
    let by_name = class
        .class_method(sel!(pasteboardWithName:))
        .unwrap()
        .implementation();
    BY_NAME.store(by_name as *mut (), SeqCst);
    for (selector, replacement) in [
        (sel!(generalPasteboard), general as *const ()),
        (sel!(pasteboardWithName:), named as *const ()),
    ] {
        unsafe {
            let method = ffi::class_getClassMethod(class, selector).cast_mut();
            let replacement = std::mem::transmute::<*const (), Imp>(replacement);
            ffi::method_setImplementation(method, replacement);
        }
    }
}

#[derive(Clone)]
struct Driver {
    app: AppHandle,
    window: Window,
    toolbar: Webview,
    site: Webview,
}

pub fn start(app: &App) {
    if !on() {
        return;
    }
    let driver = Driver {
        app: app.handle().clone(),
        window: app.get_window("main").unwrap(),
        toolbar: app.get_webview("toolbar").unwrap(),
        site: app.get_webview("site-1").unwrap(),
    };
    thread::spawn(move || {
        let run = std::panic::AssertUnwindSafe(|| {
            driver.wait("the first page", || driver.title().starts_with("Home"));
            if env::var_os("ISLND_CHECK_STRIP").is_some() {
                driver.strip();
            } else {
                driver.everything();
            }
        });
        let result = std::panic::catch_unwind(run);
        check("the run finished", result.is_ok(), "");
        driver.app.exit(0);
    });
}

impl Driver {
    fn everything(&self) {
        self.loading();
        self.isolation();
        self.history();
        self.clipboard();
        self.links();
        self.offline();
        self.keyboard();
        self.resizing();
        self.pictures();
    }

    fn strip(&self) {
        let seen = js(
            &self.toolbar,
            "innerHeight+' '+document.querySelector('header').offsetHeight",
        );
        expect("a hidden top row leaves an empty strip", seen, "28 0");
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
            "document.querySelector('#tabs li').textContent",
        );
        expect("the title is plain text", tab, title);
        let children = js(
            &self.toolbar,
            "document.querySelectorAll('#tabs li *').length",
        );
        expect("the title adds no elements", children, "0");
    }

    fn isolation(&self) {
        for view in [&self.site, &self.toolbar] {
            js(view, "(window.answers={},1)");
        }
        let calls = serde_json::to_string(&COMMANDS).unwrap();
        js(
            &self.site,
            &format!(
                "({calls}.forEach(c=>__TAURI_INTERNALS__.invoke(c).then(()=>answers[c]='ALLOWED',\
                 e=>answers[c]=String(e))),1)"
            ),
        );
        sleep(Duration::from_millis(800));
        for command in COMMANDS {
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
        self.click(&self.site, "blank");
        self.wait("a link for a new tab opens here", || {
            self.title() == "Second page"
        });
        js(
            &self.site,
            "(window.w=window.open('file:///etc/hosts'),window.v=window.open('about:blank'),1)",
        );
        sleep(Duration::from_millis(300));
        expect(
            "other new windows are refused",
            js(&self.site, "w+' '+v+' '+document.title"),
            "null null Second page",
        );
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
        self.main(|_| input::take());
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
        self.main(|window| press_open(&window.attachedSheet().unwrap().contentView().unwrap()));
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
                "document.querySelector('#tabs li').textContent",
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
        let complete = trail.contains(&COMMANDS[1..5].join(" ")) && trail.ends_with("site");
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

    fn geometry(&self, name: &str, top: f64) {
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

    fn pictures(&self) {
        let Some(signal) = env::var_os("ISLND_CHECK_HOLD").map(PathBuf::from) else {
            return;
        };
        self.click(&self.site, "two");
        self.mouse(NSEventType::MouseMoved, 400.0, 20.0);
        for name in ["NSAppearanceNameAqua", "NSAppearanceNameDarkAqua"] {
            self.main(move |_| {
                let look = NSAppearance::appearanceNamed(&NSString::from_str(name));
                NSApplication::sharedApplication(main_thread()).setAppearance(look.as_deref());
            });
            sleep(Duration::from_millis(500));
            log(&format!("READY {name}"));
            for _ in 0..600 {
                if fs::remove_file(&signal).is_ok() {
                    break;
                }
                sleep(Duration::from_millis(100));
            }
        }
    }

    fn wait(&self, name: &str, done: impl Fn() -> bool) {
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

    fn title(&self) -> String {
        js(&self.site, "document.title")
    }

    fn row(&self) -> String {
        js(
            &self.toolbar,
            "['back','forward','reload'].map(c=>document.querySelector(`[data-command=${c}]`).ariaDisabled==='true').join(' ')",
        )
    }

    fn failure(&self) -> String {
        js(
            &self.site,
            "document.querySelector('[role=alert]')?.textContent",
        )
    }

    fn set_server(&self, up: bool) {
        UP.store(up, SeqCst);
        sleep(Duration::from_millis(200));
    }

    fn main<T: Send + 'static>(&self, act: impl FnOnce(&NSWindow) -> T + Send + 'static) -> T {
        let (send, receive) = channel();
        let window = self.window.ns_window().unwrap() as usize;
        self.app
            .run_on_main_thread(move || {
                let _ = send.send(act(unsafe { &*(window as *const NSWindow) }));
            })
            .unwrap();
        receive.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    fn sheet(&self) -> String {
        self.main(|window| {
            let mut texts = Vec::new();
            if let Some(view) = window.attachedSheet().and_then(|sheet| sheet.contentView()) {
                collect_text(&view, &mut texts);
            }
            texts.join(" ")
        })
    }

    fn focus(&self) -> String {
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

    fn main_focus(&self, view: &Webview) {
        view.set_focus().unwrap();
        sleep(Duration::from_millis(150));
    }

    fn focus_site(&self) {
        self.main_focus(&self.site);
    }

    fn press_command(&self, command: &str) {
        self.main_focus(&self.toolbar);
        js(
            &self.toolbar,
            &format!("(document.querySelector('[data-command={command}]').focus(),1)"),
        );
        self.key(" ", 49, false);
    }

    fn click_command(&self, command: &str) {
        self.click_at(
            &self.toolbar,
            &format!("document.querySelector('[data-command={command}]')"),
            0.0,
        );
    }

    fn click(&self, view: &Webview, id: &str) {
        self.click_at(
            view,
            &format!("document.getElementById('{id}')"),
            TOOLBAR_HEIGHT,
        );
    }

    fn click_at(&self, view: &Webview, element: &str, top: f64) {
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

    fn mouse(&self, kind: NSEventType, x: f64, y: f64) {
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

    fn key(&self, text: &str, code: u16, command: bool) {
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

const MESSAGE: &str = "Can't reach 127.0.0.1. Check your connection, then reload.";

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

fn opened() -> String {
    OPENED.lock().unwrap().join(" ")
}

fn js(view: &Webview, expression: &str) -> String {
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

fn press_open(view: &NSView) {
    for child in view.subviews() {
        match child.downcast_ref::<NSButton>() {
            Some(button) if button.title().to_string() == "Open" => {
                unsafe { button.performClick(None) };
            }
            _ => press_open(&child),
        }
    }
}
