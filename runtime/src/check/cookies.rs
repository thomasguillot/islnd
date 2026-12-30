//! Cookie banners in the page, in a frame, without a way to reject and unknown ones, and pages that
//! look for the script or try to use it.

use std::{sync::atomic::Ordering::SeqCst, thread::sleep, time::Duration};

use super::{
    blocking::{RULES, name_lists},
    check,
    downloads::files,
    driver::{Driver, js},
    expect,
    server::POSTS,
};

impl Driver {
    pub fn cookies(&self) {
        self.change_record(|record| record.reject_cookies = true);
        sleep(Duration::from_millis(500));
        self.rejected();
        self.left_alone();
        self.abused();
        self.unseen();
        self.in_other_windows();
        self.follows_its_switch();
        self.beside_the_shield();
    }

    /// What a page says of its banner after some time, read without running anything in it.
    fn banner(&self, kind: &str, seconds: u64) -> String {
        self.go(&format!("/cookies?{kind}"));
        let ready = format!("{kind}: ");
        self.until(|| self.quiet_title().starts_with(&ready));
        sleep(Duration::from_secs(seconds));
        self.quiet_title()
    }

    fn rejected(&self) {
        for (name, kind, wanted) in [
            ("a banner is rejected", "page", "page: rejected"),
            ("one that comes later too", "late", "late: rejected"),
            (
                "and one in another site's frame",
                "frame",
                "frame: frame-rejected",
            ),
            (
                "choices are turned off, then saved",
                "choices",
                "choices: opened ads-off saved",
            ),
        ] {
            expect(name, self.banner(kind, 6), wanted);
        }
    }

    fn left_alone(&self) {
        for (name, kind) in [
            ("a banner that can only be accepted stays", "only"),
            ("so does one that only says OK", "notice"),
            ("and one islnd doesn't know", "unknown"),
        ] {
            expect(name, self.banner(kind, 8), &format!("{kind}: waiting"));
        }
    }

    fn abused(&self) {
        let sent = POSTS.load(SeqCst);
        for (name, kind) in [
            ("a button that says it accepts isn't pressed", "lie"),
            ("nor is one in a frame of the page", "inside"),
            ("nor a link to another page", "link"),
            ("nor a form for another site", "form"),
            ("nor a field for files", "file"),
            ("a banner that breaks the script hears nothing", "broken"),
            ("nor does a page that does", "replaced"),
        ] {
            expect(name, self.banner(kind, 6), &format!("{kind}: waiting"));
        }
        let more = POSTS.load(SeqCst) - sent;
        expect("no form was sent", more.to_string(), "0");
        expect(
            "a page that loads again each time isn't answered for good",
            self.banner("again", 12),
            "again: 4",
        );
        expect(
            "being pressed gives a page no click",
            self.banner("grab", 4),
            "grab: trusted false active false window false",
        );
        let opened = (self.tab_ids().len(), self.popups().len(), files().len());
        expect(
            "and no window, tab, file or question",
            format!("{opened:?} {}", self.sheet()),
            "(1, 0, 0) ",
        );
    }

    fn unseen(&self) {
        expect(
            "a page without a banner sees nothing of the script",
            self.banner("spy", 8),
            "spy: nothing",
        );
        self.cannot_call("a page that looks for it");
        let reached = "[typeof signInPlaces,typeof frameRules,typeof pageRules,\
                       webkit.messageHandlers['islnd-cookies']].join(' ')";
        expect(
            "and can't reach what it holds",
            js(&self.site, reached),
            "undefined undefined undefined ",
        );
    }

    fn in_other_windows(&self) {
        self.open("/ads");
        self.click(&self.site, "sized");
        self.until(|| self.popups().len() == 1);
        if let Some(popup) = self.popups().first() {
            expect(
                "a pop-up's banner is rejected",
                popup.banner("page", 4),
                "page: rejected",
            );
        }
        self.tidy();
        let tab = self.open_tab();
        expect(
            "and one in a new tab",
            tab.banner("page", 4),
            "page: rejected",
        );
        self.tidy();
    }

    fn follows_its_switch(&self) {
        self.banner("only", 1);
        self.change_record(|record| record.reject_cookies = false);
        sleep(Duration::from_secs(1));
        expect(
            "switching it off leaves the page as it is",
            self.quiet_title(),
            "only: waiting",
        );
        expect(
            "from the next page on, banners stay",
            self.banner("page", 5),
            "page: waiting",
        );
        self.change_record(|record| record.notifications = true);
        sleep(Duration::from_secs(1));
        self.change_record(|record| record.notifications = false);
        sleep(Duration::from_secs(1));
        expect(
            "also after another switch",
            self.banner("page", 5),
            "page: waiting",
        );
        self.change_record(|record| record.reject_cookies = true);
        sleep(Duration::from_secs(1));
        expect(
            "an open page isn't touched when it is on again",
            self.quiet_title(),
            "page: waiting",
        );
        expect("the next one is", self.banner("page", 5), "page: rejected");
    }

    fn beside_the_shield(&self) {
        self.compile("rules", RULES.to_owned());
        name_lists(&["rules"]);
        self.wait("ads are blocked as well", || self.has_shield());
        expect(
            "and banners are still rejected",
            self.banner("frame", 5),
            "frame: frame-rejected",
        );
        self.turn_off();
        self.until(|| !self.has_shield());
        check("the shield is turned off", !self.has_shield(), "");
        expect(
            "banners are rejected without it",
            self.banner("page", 5),
            "page: rejected",
        );
    }
}
