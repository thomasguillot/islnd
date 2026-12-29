//! Hiding, live settings, quitting, and what comes back afterwards.

use std::{fs, thread::sleep, time::Duration};

use islnd_core::{AppRecord, Paths, SessionState, Store};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Keys, NSEventType};

use super::{
    check,
    driver::{Driver, collect_text, js, main_thread},
    events::key_event,
    expect,
    tabs::NO_ANSWER,
};
use crate::{later::later, site, window};

impl Driver {
    pub fn set_tabs(&self, on: bool) {
        self.change_record(|record| record.tabs = on);
        self.until(|| self.main(move |_| site::tab_count().0) == on);
    }

    fn change_record(&self, change: impl FnOnce(&mut AppRecord)) {
        let (store, mut record) = stored();
        change(&mut record);
        store.save(&record).unwrap();
    }

    pub fn settings(&self) {
        let shown = "innerHeight+' '+document.querySelector('[data-command=new_tab]').hidden";
        self.open("/words");
        self.change_record(|record| record.toolbar = false);
        self.wait("the top row goes while the app runs", || {
            js(&self.toolbar, "innerHeight") == "28"
        });
        self.geometry("a row just hidden", 28.0);
        expect("the window buttons fit the strip", self.lights(), "true");
        self.key("f", 3, true);
        self.wait("Command-F brings it back for a while", || {
            js(&self.toolbar, "innerHeight+entry.ariaLabel") == "44Find on this page"
        });
        self.geometry("a row for the field", 44.0);
        self.key("\u{1b}", 53, false);
        self.wait("until Escape", || js(&self.toolbar, "innerHeight") == "28");
        self.change_record(|record| record.toolbar = true);
        self.wait("the row comes back", || {
            js(&self.toolbar, shown) == "44 false"
        });
        self.geometry("a row just shown", 44.0);
        expect("the window buttons fit the row", self.lights(), "true");

        self.key("t", 17, true);
        self.wait("a second tab", || self.tab_ids().len() == 2);
        self.set_tabs(false);
        self.wait("tabs off hides the button", || {
            js(&self.toolbar, shown) == "44 true"
        });
        expect("but keeps open tabs", self.tab_ids().len().to_string(), "2");
        self.key("t", 17, true);
        sleep(Duration::from_millis(400));
        expect("and opens no more", self.tab_ids().len().to_string(), "2");
        self.key("w", 13, true);
        self.wait("one page is left", || self.tab_ids().len() == 1);
        self.without_tabs();
        let (store, record) = stored();
        let file = store.file(&record.id);
        let good = fs::read(&file).unwrap();
        fs::write(&file, "{").unwrap();
        fs::write(file.with_extension("tmp"), "").unwrap();
        fs::remove_file(file.with_extension("tmp")).unwrap();
        sleep(Duration::from_millis(500));
        expect(
            "a damaged record changes nothing",
            js(&self.toolbar, shown),
            "44 true",
        );
        fs::write(&file, good).unwrap();
        self.set_tabs(true);
        self.wait("tabs come back", || js(&self.toolbar, shown) == "44 false");
    }

    pub fn lights(&self) -> String {
        self.main(|native| {
            use objc2_app_kit::NSWindowButton;
            let button = native
                .standardWindowButton(NSWindowButton::CloseButton)
                .unwrap();
            let frame = button.convertRect_toView(button.bounds(), None);
            let middle = native.frame().size.height - frame.origin.y - frame.size.height / 2.0;
            let row = if window::has_row() { 44.0 } else { 28.0 };
            let off = (middle - row / 2.0_f64).abs();
            if off <= 3.0 {
                "true".to_owned()
            } else {
                format!("{off} off")
            }
        })
    }

    fn without_tabs(&self) {
        self.open("/words");
        let port = js(&self.site, "location.port");
        let seen = "[document.title,headers.referer,headers['sec-fetch-site'],headers['sec-fetch-mode'],opener].join(' ')";
        let shown = || (self.tab_ids().len(), self.popups().len());
        js(&self.site, "(blank.click(),1)");
        sleep(Duration::from_millis(500));
        expect(
            "a script can't open a link by itself",
            self.title(),
            "Words",
        );
        self.click(&self.site, "blank");
        self.wait("a link for a new tab loads here", || {
            self.title() == "Child"
        });
        expect(
            "with the context of a followed link",
            js(&self.site, seen),
            &format!("Child http://127.0.0.1:{port}/words same-origin navigate "),
        );
        check(
            "in the same window",
            shown() == (1, 0),
            format!("{:?}", shown()),
        );
        self.click_command("back");
        self.wait("Back returns", || self.title() == "Words");
        self.click(&self.site, "silent");
        self.wait("noreferrer loads here too", || self.title() == "Child");
        expect(
            "and stays without a referrer",
            js(&self.site, "String(headers.referer)"),
            "undefined",
        );
        self.click_command("back");
        self.wait("Back returns again", || self.title() == "Words");
        self.click(&self.site, "send");
        self.wait("a form for a new tab keeps its data in a window", || {
            shown() == (1, 1) && self.popups()[0].title() == "Child"
        });
        self.popups()[0].main(|window| window.performClose(None));
        self.wait("which closes", || self.popups().is_empty());
        self.open("/tabs");
        self.click(&self.site, "sized");
        self.wait("a sized window is still a pop-up", || shown() == (1, 1));
        self.click(&self.site, "twice");
        sleep(Duration::from_millis(1000));
        expect(
            "so is one without a size, once per click",
            js(
                &self.site,
                "pair.map(Boolean).join()+(pair[0].opener===window)",
            ),
            "true,falsetrue",
        );
        self.click(&self.site, "twice");
        self.wait("and another", || shown() == (1, 3));
        let places: Vec<_> = self
            .popups()
            .iter()
            .map(|popup| popup.main(|window| window.frame().origin))
            .collect();
        check(
            "beside the one before",
            places[1] != places[2],
            format!("{places:?}"),
        );
        expect("the page stays", self.title(), "Tabs");
        self.tidy();
    }

    pub fn hiding(&self) {
        let visible = || self.main(|window| window.isVisible());
        self.open("/two");
        self.key("w", 13, true);
        self.wait("Command-W on the last tab hides the window", || !visible());
        expect("and keeps the page", self.title(), "Second page");
        self.outside_events(|| {
            let app = NSApplication::sharedApplication(main_thread());
            let delegate = app.delegate().unwrap();
            let _: bool = unsafe {
                objc2::msg_send![&*delegate, applicationShouldHandleReopen: &*app, hasVisibleWindows: false]
            };
        });
        self.wait("opening the app again shows it", visible);
        expect("with the keyboard in the page", self.focus(), "site");
        self.shortcut(13, Keys::Command | Keys::Shift);
        self.wait("so does Shift-Command-W", || !visible());
        self.main(|_| window::show());
        self.wait("back again", visible);
    }

    /// What macOS calls arrives while Tauri isn't handling an event of its own.
    fn outside_events(&self, act: impl FnOnce() + Send + 'static) {
        self.main(|_| later(0.0, act));
    }

    /// The last thing in a run. Leaves three tabs for the next one to restore.
    pub fn quitting(&self) {
        self.open("/two");
        self.unsaved_tab();
        self.unsaved_tab();
        self.open_tab().open("/words");
        let quit = || {
            self.outside_events(|| {
                NSApplication::sharedApplication(main_thread()).terminate(None);
            });
        };
        let asking = || self.sheet().starts_with("Leave this page?");
        self.quit_from_alerts(&quit);
        self.wait("quitting goes on to the other pages", asking);
        self.press_in_sheet("Stay");
        self.wait("until one stays", || self.sheet().is_empty());
        sleep(Duration::from_millis(1500));
        self.close_tab(self.tab_ids().last().unwrap());
        self.press_in_sheet("OK");
        self.wait("no alert keeps a page from closing", || {
            self.sheet() == NO_ANSWER
        });
        self.press_when_ready("Close");
        self.wait("at last", || self.tab_ids().len() == 4);
        self.quit_while_loading(&quit);
        self.main(|native| {
            native.setFrame_display(
                objc2_foundation::NSRect::new(
                    objc2_foundation::NSPoint::new(60.0, 100.0),
                    objc2_foundation::NSSize::new(820.0, 560.0),
                ),
                true,
            );
            crate::zoom::set(1.25);
        });
        quit();
        self.wait("quitting asks the first page", asking);
        quit();
        sleep(Duration::from_millis(1000));
        check(
            "and once more leaves the question up",
            asking(),
            self.sheet(),
        );
        let first = self.front().site.label().to_owned();
        self.press_in_sheet("Leave");
        self.wait("then the second, in its own tab", || {
            asking() && self.front().site.label() != first
        });
        self.press_in_sheet("Stay");
        self.wait("Stay cancels", || self.sheet().is_empty());
        sleep(Duration::from_millis(1500));
        expect("and no tab is lost", self.tab_ids().len().to_string(), "4");
        let (_, record) = stored();
        let saved = SessionState::load(&paths(), &record.id);
        check(
            "changes are saved by themselves",
            saved.tabs.len() == 4 && saved.last_opened.is_some() && saved.zoom == 1.25,
            format!("{saved:?}"),
        );
        quit();
        self.wait("quitting asks again", asking);
        self.press_in_sheet("Leave");
        self.wait("both pages", asking);
        super::log("EXPECT the app quits now");
        self.press_in_sheet("Leave");
        sleep(Duration::from_secs(4));
        check("the app quits", false, "still here");
    }

    fn quit_while_loading(&self, quit: &dyn Fn()) {
        let tab = self.open_tab();
        tab.open("/tabs");
        for name in ["one", "two"] {
            js(
                &tab.site,
                &format!("(save.href='/file?name={name}.txt&cut=1&wait=60000',1)"),
            );
            tab.click(&tab.site, "save");
            sleep(Duration::from_millis(500));
        }
        quit();
        self.wait("quitting names the files on their way", || {
            self.app_question()
                == "Quit while 2 files are downloading? What is missing won't be saved."
        });
        self.main(|_| {
            let app = NSApplication::sharedApplication(main_thread());
            let window = app.modalWindow().unwrap();
            let event = key_event(&window, NSEventType::KeyDown, "\u{1b}", 53, Keys::empty());
            app.postEvent_atStart(&event, false);
        });
        self.wait("Escape calls it off", || self.app_question().is_empty());
        expect("and no page is asked", self.sheet(), "");
        self.main(|_| crate::downloads::abandon());
        self.close_tab(&self.tab_ids()[4]);
        self.until(|| self.tab_ids().len() == 4);
    }

    fn app_question(&self) -> String {
        self.main(|_| {
            let window = NSApplication::sharedApplication(main_thread()).modalWindow();
            let mut texts = Vec::new();
            if let Some(view) = window.and_then(|window| window.contentView()) {
                collect_text(&view, &mut texts);
            }
            texts.join(" ")
        })
    }

    /// Leaves the quitting on its way.
    fn quit_from_alerts(&self, quit: &dyn Fn()) {
        let tab = self.unsaved_tab();
        js(&tab.site, "(setTimeout(()=>{for(;;)alert('Again')},300),1)");
        self.wait("a page puts up alerts without end", || {
            self.sheet().ends_with("Again")
        });
        quit();
        sleep(Duration::from_millis(500));
        check(
            "its alert waits for an answer",
            self.sheet().ends_with("Again"),
            self.sheet(),
        );
        quit();
        self.wait("quitting again leads to a clear choice", || {
            self.sheet() == NO_ANSWER
        });
        self.press_in_sheet("Wait");
        self.wait("again after Wait", || self.sheet() == NO_ANSWER);
        self.press_when_ready("Close");
    }

    pub fn restored(&self) {
        self.wait("four tabs are back", || self.tab_ids().len() == 4);
        let titles = js(
            &self.toolbar,
            "[...document.querySelectorAll('[role=tab]')].map(t=>t.textContent).join()",
        );
        expect(
            "with their titles",
            titles,
            "Second page,Unsaved,Unsaved,Words",
        );
        let loaded = self.main(|_| site::open_ids().len());
        expect("only the one in front is loaded", loaded.to_string(), "1");
        let frame = self.main(|_| window::frame()).unwrap();
        expect(
            "the window is as large as it was",
            format!("{} {}", frame.width, frame.height),
            "820 560",
        );
        let screens = self.main(|_| crate::screens::usable(main_thread()));
        let whole = screens.iter().any(|screen| {
            frame.x >= screen.x
                && frame.y >= screen.y
                && frame.x + frame.width <= screen.x + screen.width
                && frame.y + frame.height <= screen.y + screen.height
        });
        check("and whole on a screen", whole, format!("{frame:?}"));
        expect(
            "with its zoom",
            self.main(|_| crate::zoom::now()).to_string(),
            "1.25",
        );
        self.key("1", 18, true);
        self.wait("a restored tab loads when shown", || {
            self.main(|_| site::open_ids().len()) == 2
                && js(&self.front().site, "document.title") == "Second page"
        });
        self.main(|_| crate::zoom::set(1.0));
        self.key("w", 13, true);
        self.wait("closing it loads the restored tab next to it", || {
            self.tab_ids().len() == 3 && js(&self.front().site, "document.title") == "Unsaved"
        });
    }
}

fn paths() -> Paths {
    crate::paths()
}

fn stored() -> (Store, AppRecord) {
    let store = Store::new(&paths());
    let id = objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .and_then(|id| islnd_core::AppId::from_bundle_id(&id.to_string()))
        .unwrap();
    let record = store.load(&id).unwrap();
    (store, record)
}
