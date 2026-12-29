use std::{thread::sleep, time::Duration};

use objc2_app_kit::{NSApplication, NSEventModifierFlags as Keys, NSMenu};

use super::{
    check,
    driver::{Driver, js, main_thread},
    expect, opened,
};
use crate::zoom;

const HINT: &str = "Type an address, or stay on this page";

impl Driver {
    pub fn shortcuts(&self) {
        self.menu_bar();
        self.tab_keys();
        self.page_keys();
        self.address();
        self.finding();
        self.printing();
    }

    fn menu_bar(&self) {
        expect(
            "the menus are in the usual order",
            self.main(|_| titles(&main_menu())),
            "Islnd Check,File,Edit,View,History,Window",
        );
        let file = self.main(|_| {
            let file = main_menu().itemAtIndex(1).and_then(|item| item.submenu());
            file.map(|file| {
                file.update();
                states(&file)
            })
        });
        check(
            "the File menu",
            file.as_deref()
                == Some(
                    "New Tab,Open Address\u{2026},Close Tab,Close Window,Open in Browser,Print\u{2026}",
                ),
            file.unwrap_or_default(),
        );
        let history = self.main(|_| {
            let history = main_menu().itemAtIndex(4).and_then(|item| item.submenu());
            history.map(|history| {
                history.update();
                states(&history)
            })
        });
        expect(
            "what can't be used is disabled",
            history.unwrap_or_default(),
            "(Back),(Forward),Home",
        );
    }

    fn tab_keys(&self) {
        let front = || self.front().site.label().to_owned();
        for _ in 0..2 {
            self.key("t", 17, true);
            sleep(Duration::from_millis(300));
        }
        self.wait("Command-T opens tabs", || self.tab_ids().len() == 3);
        self.key("\u{1b}", 53, false);
        self.shortcut(48, Keys::Control);
        self.wait("Control-Tab goes round", || front() == "site-1");
        self.shortcut(48, Keys::Control | Keys::Shift);
        self.wait("Control-Shift-Tab goes back", || front() == "site-3");
        self.key("2", 19, true);
        self.wait("Command-2 shows the second", || front() == "site-2");
        self.key("9", 25, true);
        self.wait("Command-9 shows the last", || front() == "site-3");
        self.key("w", 13, true);
        self.wait("Command-W closes a tab", || self.tab_ids().len() == 2);
        self.key("w", 13, true);
        self.wait("and another", || self.tab_ids().len() == 1);
        self.focus_site();
    }

    fn page_keys(&self) {
        self.open("/two");
        self.key("[", 33, true);
        self.wait("Command-[ goes back", || self.title().starts_with("Home"));
        self.key("]", 30, true);
        self.wait("Command-] goes forward", || self.title() == "Second page");
        self.shortcut(4, Keys::Command | Keys::Shift);
        self.wait("Shift-Command-H goes home", || {
            self.title().starts_with("Home")
        });
        js(&self.site, "(document.title='Old',1)");
        self.key("r", 15, true);
        self.wait("Command-R reloads", || self.title().starts_with("Home"));
        js(
            &self.site,
            "(window.keys=[],addEventListener('keydown',e=>keys.push(e.key)),1)",
        );
        self.key("k", 40, true);
        self.key("b", 11, true);
        expect(
            "the page still gets its own shortcuts",
            js(&self.site, "keys.join()"),
            "k,b",
        );
        let zoomed = || self.main(|_| zoom::now()).to_string();
        self.key("=", 24, true);
        expect("Command-= zooms in", zoomed(), "1.15");
        self.shortcut(24, Keys::Command | Keys::Shift);
        expect("so does Command-+", zoomed(), "1.25");
        expect(
            "the page is larger",
            self.native(|page| unsafe { page.pageZoom() }).to_string(),
            "1.25",
        );
        self.key("-", 27, true);
        expect("Command-- zooms out", zoomed(), "1.15");
        self.key("0", 29, true);
        expect("Command-0 is the actual size", zoomed(), "1");
    }

    fn entry(&self) -> String {
        js(
            &self.toolbar,
            "[field.hidden?'hidden':entry.ariaLabel,document.activeElement===entry,entry.value.slice(entry.selectionStart,entry.selectionEnd),note.textContent].join('|')",
        )
    }

    fn address(&self) {
        let home = js(&self.site, "location.href");
        self.key("l", 37, true);
        self.wait("Command-L shows the address, selected", || {
            self.entry() == format!("Address|true|{home}|")
        });
        expect("the keyboard is in the row", self.focus(), "toolbar");
        self.type_in_field("not an address");
        self.key("\r", 36, false);
        self.wait("anything else is refused in place", || {
            self.entry() == "Address|true|not an address|That isn't a web address."
        });
        self.hold("address");
        self.key("\u{1b}", 53, false);
        self.wait("Escape hides it", || self.entry().starts_with("hidden"));
        expect("and the page has the keyboard", self.focus(), "site");
        self.key("l", 37, true);
        self.click(&self.site, "text");
        self.wait("so does a click in the page", || {
            self.entry().starts_with("hidden") && self.focus() == "site"
        });
        self.key("t", 17, true);
        self.wait("a new tab opens at home, with an empty field", || {
            self.tab_ids().len() == 2
                && self.front().title().starts_with("Home")
                && self.entry() == "Address|true||"
                && js(&self.toolbar, "entry.placeholder") == HINT
        });
        expect("the keyboard stays in it", self.focus(), "toolbar");
        let two = home.trim_end_matches('/').to_owned() + "/two";
        self.type_in_field(&two);
        self.key("\r", 36, false);
        self.wait("Return goes there in the same tab", || {
            self.tab_ids().len() == 2 && self.front().title() == "Second page"
        });
        self.key("w", 13, true);
        self.wait("one tab again", || self.tab_ids().len() == 1);
        self.main(|_| {
            let file = main_menu().itemAtIndex(1).unwrap().submenu().unwrap();
            file.performActionForItemAtIndex(6);
        });
        self.wait("Open in Browser gets the page", || opened() == home);
    }

    fn type_in_field(&self, text: &str) {
        js(&self.toolbar, "(entry.value='',1)");
        for letter in text.chars() {
            let letter = letter.to_string();
            self.quick_key(&letter);
        }
        self.until(|| js(&self.toolbar, "entry.value") == text);
    }

    fn finding(&self) {
        self.open("/words");
        let selected = "getSelection().toString()+getSelection().anchorOffset";
        self.key("f", 3, true);
        self.wait("Command-F shows the field", || {
            self.entry() == "Find on this page|true||"
        });
        self.type_in_field("lagoon");
        self.wait("typing finds the first match", || {
            js(&self.site, selected) == "lagoon2"
        });
        self.key("\r", 36, false);
        self.wait("Return finds the next", || {
            js(&self.site, selected) == "lagoon19"
        });
        self.shortcut(5, Keys::Command | Keys::Shift);
        self.wait("Shift-Command-G goes back", || {
            js(&self.site, selected) == "lagoon2"
        });
        self.hold("find");
        self.type_in_field("volcano");
        self.wait("a word that isn't there", || {
            self.entry().ends_with("|Not found")
        });
        self.type_in_field("lagoon");
        self.wait("is replaced by one that is", || {
            self.entry().ends_with("||")
        });
        self.key("\u{1b}", 53, false);
        self.wait("Escape leaves the match selected", || {
            self.entry().starts_with("hidden") && js(&self.site, selected).starts_with("lagoon")
        });
        expect("in a page with the keyboard", self.focus(), "site");
        let before = js(&self.site, selected);
        self.key("g", 5, true);
        self.wait("Command-G works without the field", || {
            let now = js(&self.site, selected);
            now.starts_with("lagoon") && now != before
        });
    }

    fn printing(&self) {
        self.key("p", 35, true);
        self.wait("Command-P shows the print sheet", || {
            self.main(|window| window.attachedSheet().is_some())
        });
        self.main(|window| {
            if let Some(sheet) = window.attachedSheet() {
                window.endSheet_returnCode(&sheet, 0);
            }
        });
        self.wait("and it can be cancelled", || {
            self.main(|window| window.attachedSheet().is_none())
        });
    }
}

fn main_menu() -> objc2::rc::Retained<NSMenu> {
    NSApplication::sharedApplication(main_thread())
        .mainMenu()
        .unwrap()
}

fn titles(menu: &NSMenu) -> String {
    let titles: Vec<_> = menu
        .itemArray()
        .iter()
        .map(|item| item.title().to_string())
        .collect();
    titles.join(",")
}

/// The items, with those that can't be used in brackets.
fn states(menu: &NSMenu) -> String {
    let states: Vec<_> = menu
        .itemArray()
        .iter()
        .filter(|item| !item.isSeparatorItem())
        .map(|item| {
            if item.isEnabled() {
                item.title().to_string()
            } else {
                format!("({})", item.title())
            }
        })
        .collect();
    states.join(",")
}
