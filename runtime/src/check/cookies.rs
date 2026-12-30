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
        self.unseen();
        self.in_other_windows();
        self.follows_its_switch();
        self.beside_the_shield();
    }

    pub fn cookies_hostile(&self) {
        self.change_record(|record| record.reject_cookies = true);
        sleep(Duration::from_millis(500));
        self.abused();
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
            ("and one to scroll first", "long", "long: rejected"),
            (
                "and one in another site's frame",
                "frame",
                "frame: frame-rejected",
            ),
            (
                "one that stays is pressed only once",
                "stays",
                "stays: rejected",
            ),
            (
                "a form that the page handles is left to it",
                "handled",
                "handled: pressed handled",
            ),
        ] {
            expect(name, self.banner(kind, 7), wanted);
        }
    }

    fn left_alone(&self) {
        for (name, kinds) in [
            (
                "a banner with no way to reject at once stays",
                &["only", "settings", "notice", "unknown"][..],
            ),
            (
                "what costs money or isn't about cookies stays",
                &["wall", "review", "post", "treatment"],
            ),
        ] {
            for kind in kinds {
                let seen = self.banner(kind, 4);
                expect(name, seen, &format!("{kind}: waiting"));
            }
        }
    }

    fn abused(&self) {
        let sent = POSTS.load(SeqCst);
        for (name, kinds) in [
            (
                "what says something else isn't pressed",
                &["lie", "login", "remove", "name", "file"][..],
            ),
            ("nor what can't be seen", &["behind", "covered"]),
            (
                "nor what only mentions cookies or asks for something else",
                &[
                    "invite", "council", "health", "files", "draft", "issues", "foreign",
                ],
            ),
            (
                "nor what people wrote or scripts take for an order",
                &["written", "orders", "swaps", "turned"],
            ),
            (
                "nor what stands for something else",
                &[
                    "label", "publish", "link", "slotted", "drawn", "base", "compose",
                ],
            ),
            (
                "a page that breaks the script hears nothing",
                &["broken", "replaced"],
            ),
        ] {
            for kind in kinds {
                let seen = self.banner(kind, 4);
                expect(name, seen, &format!("{kind}: waiting"));
            }
        }
        for kind in ["same", "form", "based", "table"] {
            let seen = self.banner(kind, 5);
            expect("a form is left", seen, &format!("{kind}: pressed"));
        }
        let more = POSTS.load(SeqCst) - sent;
        expect("and never sent", more.to_string(), "0");
        // The page before was answered, which counts for the whole site. This one starts anew.
        self.banner("only", 1);
        self.go("/cookies?turning");
        for _ in 0..4 {
            self.until(|| self.quiet_title() == "turning: 4");
        }
        sleep(Duration::from_secs(5));
        expect(
            "a page that loads again each time is answered three times",
            self.quiet_title(),
            "turning: 4",
        );
        self.banner("taken", 4);
        let sent = POSTS.load(SeqCst);
        self.click(&self.site, "go");
        self.wait("the page's other forms are still sent", || {
            POSTS.load(SeqCst) == sent + 1
        });
        expect(
            "being pressed gives a page no click",
            self.banner("grab", 5),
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
        let reached = "[typeof signInPlaces,typeof cookieRules,\
                       webkit.messageHandlers['islnd-cookies']].join(' ')";
        expect(
            "and can't reach what it holds",
            js(&self.site, reached),
            "undefined undefined ",
        );
    }

    fn in_other_windows(&self) {
        self.open("/ads");
        self.click(&self.site, "sized");
        self.until(|| self.popups().len() == 1);
        if let Some(popup) = self.popups().first() {
            expect(
                "a pop-up's banner is rejected",
                popup.banner("page", 5),
                "page: rejected",
            );
        }
        self.tidy();
        let tab = self.open_tab();
        expect(
            "and one in a new tab",
            tab.banner("page", 5),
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
