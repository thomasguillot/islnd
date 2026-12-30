use std::{thread::sleep, time::Duration};

use objc2_app_kit::{NSEventModifierFlags, NSEventType};

use super::{
    check,
    driver::{Driver, js},
    expect,
};
use crate::{private, site, unsaved};

const LEFT: [NSEventType; 2] = [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp];
const RUNS: usize = 5;
pub const NO_ANSWER: &str = "This page isn't responding. Changes may be lost.";

impl Driver {
    pub fn windows(&self) {
        self.scripts_alone();
        self.link_with_opener();
        self.one_per_click();
        self.background();
        self.new_tab_beside_the_old();
        self.keyboard_pattern();
        self.leaving();
        self.busy();
        self.frozen();
        self.memory();
        self.crash();
        self.forty();
    }

    fn count(&self) -> (usize, usize) {
        (self.tab_ids().len(), self.popups().len())
    }

    fn scripts_alone(&self) {
        self.open("/attack");
        sleep(Duration::from_secs(3));
        let opened = js(
            &self.site,
            "tries.filter(Boolean).length+' of '+tries.length",
        );
        check(
            "scripts, frames and timers open nothing",
            self.count() == (1, 0) && opened.starts_with("0 of"),
            format!("{:?} {opened}", self.count()),
        );
        expect("and replace nothing", self.title(), "Attack");
        self.click(&self.site, "text");
        sleep(Duration::from_secs(2));
        let (tabs, popups) = self.count();
        check(
            "one click gives all of them one window at most",
            tabs - 1 + popups <= 1,
            format!("{tabs} tabs, {popups} pop-ups"),
        );
        self.tidy();
        expect("the page is still there", self.title(), "Attack");
    }

    /// Closes everything but the first tab.
    pub fn tidy(&self) {
        for popup in self.popups() {
            popup.main(|window| window.performClose(None));
        }
        for id in self.tab_ids().into_iter().filter(|id| id != "1") {
            self.close_tab(&id);
        }
        self.until(|| self.count() == (1, 0));
    }

    pub fn close_tab(&self, id: &str) {
        js(
            &self.toolbar,
            &format!("(__TAURI_INTERNALS__.invoke('close_tab',{{id:{id}}}),1)"),
        );
    }

    fn link_with_opener(&self) {
        self.open("/tabs");
        let mut good = 0;
        for _ in 0..RUNS {
            js(&self.site, "(messages.length=0,1)");
            self.click(&self.site, "blank");
            self.until(|| self.tab_ids().len() == 2 && self.front().title() == "Child");
            let tab = self.front();
            let answered = self.until(|| js(&self.site, "messages.join()") == "child");
            let kept = js(&tab.site, "opener!==null&&opener.document.title") == "Tabs";
            let shown = tab.focus() == "site" && js(&tab.site, "innerWidth>300") == "true";
            js(&tab.site, "(window.close(),1)");
            let gone = self.until(|| self.count() == (1, 0));
            good += usize::from(answered && kept && shown && gone);
        }
        expect(
            "a new tab keeps its opener, and closes itself, every time",
            good.to_string(),
            &RUNS.to_string(),
        );
        self.click(&self.site, "apart");
        self.until(|| self.front().title() == "Child");
        expect(
            "rel=noopener is respected",
            js(&self.front().site, "String(window.opener)"),
            "null",
        );
        self.front().cannot_call("a tab opened by a page");
        self.tidy();
        expect("the page it came from stayed", self.title(), "Tabs");
    }

    fn one_per_click(&self) {
        self.click(&self.site, "twice");
        sleep(Duration::from_millis(1000));
        expect(
            "two windows for one click give one",
            js(&self.site, "pair.map(Boolean).join()"),
            "true,false",
        );
        expect("one tab", format!("{:?}", self.count()), "(2, 0)");
        self.tidy();
        js(&self.site, "(window.x=window.open('/child'),1)");
        sleep(Duration::from_millis(400));
        check(
            "a script right after gets nothing",
            self.count() == (1, 0),
            js(&self.site, "String(x)"),
        );
    }

    fn background(&self) {
        self.click_with("plain", LEFT, NSEventModifierFlags::Command);
        self.until(|| self.tab_ids().len() == 2);
        expect(
            "Command-click stays on the page",
            self.front().title(),
            "Tabs",
        );
        expect("and opens one tab", format!("{:?}", self.count()), "(2, 0)");
        let tab = self.tab(&self.tab_ids()[1]);
        self.until(|| tab.title() == "Child");
        let seen = js(
            &tab.site,
            "[headers.referer,headers['sec-fetch-site'],headers['sec-fetch-mode'],headers['user-agent'].includes('Safari/')].join(' ')",
        );
        let port = js(&self.site, "location.port");
        expect(
            "with the request a link would send",
            seen,
            &format!("http://127.0.0.1:{port}/tabs same-origin navigate true"),
        );
        self.tidy();
        self.middle_click("plain");
        self.until(|| self.tab_ids().len() == 2);
        expect(
            "a middle click opens one tab",
            format!("{:?}", self.count()),
            "(2, 0)",
        );
        expect("and stays on the page", self.front().title(), "Tabs");
        self.tidy();
    }

    fn new_tab_beside_the_old(&self) {
        let first = self.front().title();
        self.click_command("new_tab");
        self.wait("New tab shows the address field beside the tabs", || {
            js(
                &self.toolbar,
                "[!field.hidden,...document.querySelectorAll('.tab')].map(t=>t===true||t.offsetWidth>80).join()",
            ) == "true,true,true"
        });
        self.click_at(&self.toolbar, "document.querySelector('[role=tab]')", 0.0);
        self.wait("a click on the old tab goes back to it", || {
            self.front().title() == first && js(&self.toolbar, "field.hidden") == "true"
        });
        self.click_command("new_tab");
        self.wait("a third tab opens", || self.tab_ids().len() == 3);
        self.close_tab(self.tab_ids().last().unwrap());
        self.wait(
            "closing another tab leaves the keyboard in the field",
            || {
                self.tab_ids().len() == 2
                    && js(&self.toolbar, "document.activeElement.id") == "entry"
            },
        );
        self.click_at(
            &self.toolbar,
            "document.querySelector('[data-active] .close')",
            0.0,
        );
        self.wait(
            "closing the new tab closes the field and shows the old one",
            || {
                self.tab_ids().len() == 1
                    && js(
                        &self.toolbar,
                        "[field.hidden,byId('title').offsetWidth>0].join()",
                    ) == "true,true"
                    && self.front().title() == first
            },
        );
        self.tidy();
    }

    fn keyboard_pattern(&self) {
        for _ in 0..3 {
            self.open_tab();
        }
        self.wait("New tab opens the app's page", || {
            self.tab_ids().len() == 4 && self.front().title().starts_with("Home")
        });
        let roles = js(
            &self.toolbar,
            "document.querySelector('#tabs').role+' '+[...document.querySelectorAll('[role=tab]')].map(t=>t.ariaSelected+t.tabIndex).join()",
        );
        expect(
            "tabs follow the pattern",
            roles,
            "tablist false-1,false-1,false-1,true0",
        );
        self.main_focus(&self.toolbar);
        js(
            &self.toolbar,
            "(document.querySelector('[role=tab][tabindex=\"0\"]').focus(),1)",
        );
        let place = "[...document.querySelectorAll('[role=tab]')].indexOf(document.activeElement)";
        self.key("\u{f703}", 124, false);
        expect(
            "Right goes round to the first tab",
            js(&self.toolbar, place),
            "0",
        );
        self.key("\u{f702}", 123, false);
        self.key("\u{f702}", 123, false);
        expect("Left goes back", js(&self.toolbar, place), "2");
        self.key("\u{f728}", 117, false);
        self.wait("Delete closes a tab", || self.tab_ids().len() == 3);
        expect(
            "and the keyboard stays on the tabs",
            js(&self.toolbar, place),
            "2",
        );
        self.key("\u{f729}", 115, false);
        self.key("\r", 36, false);
        self.wait("Return shows a tab", || self.front().title() == "Tabs");
        expect("and gives it the keyboard", self.focus(), "site");
        self.tidy();
    }

    fn leaving(&self) {
        self.unsaved_tab();
        let id = self.tab_ids()[1].clone();
        self.close_tab(&id);
        self.wait("closing asks first", || {
            self.sheet().starts_with("Leave this page?")
        });
        expect(
            "the question",
            self.sheet(),
            "Leave this page? 127.0.0.1 may not have saved your changes.",
        );
        sleep(Duration::from_millis(1500));
        self.press_in_sheet("Stay");
        sleep(Duration::from_millis(1500));
        expect("Stay keeps the tab", self.tab_ids().len().to_string(), "2");
        js(
            &self.toolbar,
            "(__TAURI_INTERNALS__.invoke('select_tab',{id:1}),1)",
        );
        self.until(|| self.front_title() == "Tabs");
        self.close_tab(&id);
        self.wait("a tab in the background comes forward to ask", || {
            self.front_title() == "Unsaved" && !self.sheet().is_empty()
        });
        self.press_in_sheet("Leave");
        self.wait("Leave closes it", || self.tab_ids().len() == 1);

        let tab = self.unsaved_tab();
        self.click_command("home");
        self.wait("so does going elsewhere", || !self.sheet().is_empty());
        self.press_in_sheet("Leave");
        self.wait("and it goes", || tab.title().starts_with("Home"));
        self.main_focus(&tab.site);
        tab.native(|webview| unsafe {
            webview.evaluateJavaScript_completionHandler(
                &objc2_foundation::NSString::from_str("while(true){}"),
                None,
            );
        });
        sleep(Duration::from_millis(500));
        expect("a page hangs", js(&tab.site, "1"), "");
        self.close_tab(&self.tab_ids()[1]);
        self.wait("a page that hangs says so", || self.sheet() == NO_ANSWER);
        self.press_in_sheet("Wait");
        sleep(Duration::from_millis(1000));
        expect("Wait gives it time", self.sheet(), "");
        self.wait("and asks again", || self.sheet() == NO_ANSWER);
        self.press_when_ready("Close");
        self.wait("Close closes it", || self.tab_ids().len() == 1);
    }

    fn busy(&self) {
        let tab = self.unsaved_tab();
        js(
            &tab.site,
            "(setTimeout(()=>{const start=Date.now();while(Date.now()-start<6000);},100),1)",
        );
        sleep(Duration::from_millis(300));
        let id = self.tab_ids()[1].clone();
        self.close_tab(&id);
        self.close_tab(&id);
        self.wait("a busy page isn't closed unasked", || {
            self.sheet() == NO_ANSWER
        });
        self.wait("and asks for itself once it can", || {
            self.sheet().starts_with("Leave this page?")
        });
        self.close_tab(&id);
        sleep(Duration::from_millis(500));
        self.press_in_sheet("Stay");
        sleep(Duration::from_millis(1500));
        expect("closing it three times asks once", self.sheet(), "");
        expect("and Stay holds", self.tab_ids().len().to_string(), "2");
        js(&tab.site, "(setTimeout(()=>alert('First'),100),1)");
        self.wait("an alert comes up", || self.sheet().ends_with("First"));
        self.close_tab(&id);
        sleep(Duration::from_millis(3500));
        check(
            "closing the page lets it be answered",
            self.sheet().ends_with("First"),
            self.sheet(),
        );
        self.press_in_sheet("OK");
        self.wait("and then asks again", || {
            self.sheet().starts_with("Leave this page?")
        });
        self.press_in_sheet("Leave");
        self.wait("and Leave closes it", || self.tab_ids().len() == 1);
    }

    /// The web engine gives up on a page that can't answer, also after Stay.
    fn frozen(&self) {
        let tab = self.unsaved_tab();
        let id = self.tab_ids()[1].clone();
        self.close_tab(&id);
        self.wait("a page asks before it closes", || !self.sheet().is_empty());
        let process = tab.process();
        unsafe { libc::kill(process, libc::SIGSTOP) };
        self.press_in_sheet("Stay");
        sleep(Duration::from_millis(2500));
        expect(
            "Stay holds for a frozen page",
            self.tab_ids().len().to_string(),
            "2",
        );
        unsafe { libc::kill(process, libc::SIGCONT) };
        sleep(Duration::from_millis(1500));
        expect(
            "and once it wakes up",
            self.tab_ids().len().to_string(),
            "2",
        );
        expect(
            "no private call is missing",
            self.main(|_| private::missing().join(", ")),
            "",
        );
        tab.native(|page| unsaved::ask(site::active_id().unwrap(), page));
        self.wait("a page is asked without the web engine's help too", || {
            self.sheet().starts_with("Leave this page?")
        });
        self.press_in_sheet("Stay");
        self.until(|| self.sheet().is_empty());
        self.close_tab(&id);
        self.wait("closing asks once more", || !self.sheet().is_empty());
        self.press_in_sheet("Leave");
        self.wait("and Leave still works", || self.tab_ids().len() == 1);
    }

    pub fn unsaved_tab(&self) -> Self {
        let tab = self.open_tab();
        tab.open("/unsaved");
        tab.click(&tab.site, "field");
        self.key("a", 0, false);
        self.wait("something is typed", || js(&tab.site, "field.value") == "a");
        tab
    }

    fn memory(&self) {
        for _ in 0..3 {
            let tab = self.open_tab();
            tab.watch();
            self.tidy();
        }
        self.click(&self.site, "blank");
        self.until(|| self.front().title() == "Child");
        self.front().watch();
        self.tidy();
        self.until(|| self.still_alive() == 0);
        expect("closed tabs are freed", self.still_alive().to_string(), "0");
    }

    fn crash(&self) {
        let before = self.process();
        unsafe { libc::kill(before, libc::SIGKILL) };
        self.wait("a crashed page comes back by itself", || {
            self.process() != before && self.title() == "Tabs"
        });
        unsafe { libc::kill(self.process(), libc::SIGKILL) };
        self.wait("the second time it says so", || {
            js(&self.site, "document.querySelector('p')?.textContent")
                == "This page stopped working."
        });
        expect(
            "with a way back",
            js(&self.site, "document.querySelector('button').textContent"),
            "Reload",
        );
        self.click_at(&self.site, "document.querySelector('button')", self.top);
        self.wait("Reload brings it back", || self.title() == "Tabs");
    }

    fn forty(&self) {
        for _ in 0..39 {
            js(&self.toolbar, "(__TAURI_INTERNALS__.invoke('new_tab'),1)");
        }
        self.wait("40 tabs", || self.tab_ids().len() == 40);
        self.key("\u{1b}", 53, false);
        self.until(|| self.front().title().starts_with("Home"));
        let seen = js(
            &self.toolbar,
            "(()=>{const t=document.querySelector('#tabs'),a=document.querySelector('[data-active]').getBoundingClientRect(),b=t.getBoundingClientRect(),o=document.querySelector('[data-command=open_in_browser]').getBoundingClientRect();return [t.scrollWidth>t.clientWidth,a.left>=b.left-1&&a.right<=b.right+1,o.right<=innerWidth,Math.min(...[...document.querySelectorAll('.tab')].map(t=>t.offsetWidth))].join(' ')})()",
        );
        expect(
            "they shrink, scroll, and show the one in front",
            seen,
            "true true true 90",
        );
        self.tidy();
        expect("and close again", self.tab_ids().len().to_string(), "1");
        expect("back on the first page", self.title(), "Tabs");
    }
}
