//! Pages whose program ends, by their own doing or ours, with healthy rules on.

use std::{
    sync::atomic::Ordering::SeqCst,
    thread::sleep,
    time::{Duration, Instant},
};

use super::{
    blocking::{RULES, calls, name_lists},
    check,
    driver::{Driver, js},
    expect,
    server::POSTS,
};

const STOPPED: &str = "This page stopped working.";

impl Driver {
    fn start_blocking(&self) {
        self.compile("rules", RULES.to_owned());
        name_lists(&["rules"]);
        self.wait("blocking is on", || self.has_shield());
    }

    pub fn crashes(&self) {
        self.start_blocking();
        self.by_itself("/crash", "a page that crashes by itself");
        self.by_itself("/crash-frame", "a page with a frame that crashes");
        self.abandoned();
        self.form_on_screen();
        self.form_elsewhere();
        self.form_on_its_way();
        self.form_and_history();
        self.form_and_turning_off();
    }

    pub fn crashes_and_history(&self) {
        self.start_blocking();
        self.form_and_moves();
        self.back_from_our_page();
    }

    fn end_program(&self) {
        self.native(crate::private::end_process);
        sleep(Duration::from_millis(1500));
    }

    fn has_stopped(&self) -> bool {
        js(&self.site, "document.querySelector('p')?.textContent") == STOPPED
    }

    fn close_front(&self) {
        self.close_tab(self.tab_ids().last().unwrap());
        self.until(|| self.tab_ids().len() == 1);
    }

    fn by_itself(&self, path: &str, name: &str) {
        let tab = self.open_tab();
        js(&tab.site, &format!("(location.href='{path}',1)"));
        let started = Instant::now();
        // macOS takes seconds to write down each crash.
        let stopped = (0..4).any(|_| self.until(|| tab.has_stopped()));
        check(
            &format!("{name} is called stopped"),
            stopped,
            format!("{:?}", started.elapsed()),
        );
        check("which leaves the shield", self.has_shield(), "");
        expect("and islnd alone", calls(), "");
        self.close_front();
    }

    fn abandoned(&self) {
        let tab = self.open_tab();
        tab.open("/two");
        js(&tab.site, "(location.href='/slower',1)");
        sleep(Duration::from_millis(500));
        js(&tab.site, "(window.stop(),1)");
        sleep(Duration::from_millis(300));
        tab.end_program();
        self.wait("after a stopped load, the page on screen returns", || {
            tab.title() == "Second page"
        });
        js(&tab.site, "(location.href='/slower',1)");
        sleep(Duration::from_millis(300));
        js(&tab.site, "(location.href='/words',1)");
        self.wait("a load that replaces another arrives", || {
            tab.title() == "Words"
        });
        self.close_front();

        let tab = self.unsaved_tab();
        js(&tab.site, "(location.href='/words',1)");
        self.until(|| !self.sheet().is_empty());
        self.press_in_sheet("Stay");
        self.until(|| self.sheet().is_empty());
        tab.end_program();
        self.wait("after Stay, the page on screen returns", || {
            tab.title() == "Unsaved"
        });
        self.close_front();
    }

    /// A tab with the answer to a form that was sent once.
    fn ordered(&self) -> Self {
        let tab = self.open_tab();
        tab.open("/order");
        POSTS.store(0, SeqCst);
        tab.click(&tab.site, "buy");
        self.until(|| tab.title() == "Thank you");
        expect("a form is sent", posts(), "1");
        tab
    }

    fn form_on_screen(&self) {
        let tab = self.ordered();
        tab.end_program();
        self.wait("a crashed answer to a form says so", || tab.has_stopped());
        expect("and isn't asked for again", posts(), "1");
        tab.click_at(&tab.site, "document.querySelector('button')", tab.top);
        self.wait("its button opens the address", || {
            tab.title() == "Thank you"
        });
        expect("without the form", posts(), "1");
        self.close_front();
    }

    fn form_elsewhere(&self) {
        let tab = self.open_tab();
        tab.open("/order");
        POSTS.store(0, SeqCst);
        tab.click(&tab.site, "next");
        self.until(|| tab.title() == "Second page");
        tab.end_program();
        self.wait("a page a form led to returns as usual", || {
            tab.title() == "Second page"
        });
        expect("with nothing sent", posts(), "1");
        self.close_front();

        let tab = self.open_tab();
        tab.open("/order");
        POSTS.store(0, SeqCst);
        tab.click(&tab.site, "here");
        self.until(|| posts() == "1" && js(&tab.site, "location.hash") == "#here");
        tab.end_program();
        self.wait("a form sent to its own page is noticed", || {
            tab.has_stopped()
        });
        expect("and not sent again", posts(), "1");
        self.close_front();
    }

    fn form_on_its_way(&self) {
        let tab = self.open_tab();
        tab.open("/order");
        POSTS.store(0, SeqCst);
        tab.click(&tab.site, "wait");
        sleep(Duration::from_millis(500));
        tab.end_program();
        self.wait("a crash with a form on its way says so", || {
            tab.has_stopped()
        });
        expect("and the form was sent once", posts(), "1");
        tab.click_at(&tab.site, "document.querySelector('button')", tab.top);
        self.wait("its button opens the page with the form", || {
            tab.title() == "Order"
        });
        expect("still once", posts(), "1");
        self.close_front();
    }

    fn form_and_history(&self) {
        let tab = self.ordered();
        js(&tab.site, "(location.href='/two',1)");
        self.until(|| tab.title() == "Second page");
        tab.end_program();
        self.wait("the page after it returns as usual", || {
            tab.title() == "Second page"
        });
        self.close_front();

        let tab = self.ordered();
        js(&tab.site, "(location.href='/two',1)");
        self.until(|| tab.title() == "Second page");
        js(&tab.site, "(history.back(),1)");
        self.until(|| tab.title() == "Thank you");
        let before = posts();
        tab.end_program();
        self.wait(
            "reached through the history it is a form's answer too",
            || tab.has_stopped(),
        );
        expect("so it isn't asked for either", posts(), &before);
        self.close_front();
    }

    fn form_and_turning_off(&self) {
        let tab = self.ordered();
        js(&tab.site, "(window.same=1)");
        self.turn_off();
        self.until(|| !self.has_shield());
        sleep(Duration::from_millis(1000));
        expect(
            "turning blocking off leaves a form's answer",
            format!(
                "{} {}",
                js(&tab.site, "document.title+window.same"),
                posts()
            ),
            "Thank you1 1",
        );
        self.click_command("reload");
        self.wait("the ordinary Reload sends it again, as before", || {
            posts() == "2" && tab.title() == "Thank you"
        });
        tab.end_program();
        self.wait("and what it brings is still a form's answer", || {
            tab.has_stopped()
        });
        expect("which a crash doesn't send", posts(), "2");
        self.close_front();
    }
}

impl Driver {
    fn form_and_moves(&self) {
        for (name, act) in [
            ("a jump", "location.hash='a'"),
            ("pushState", "history.pushState({},'','/pushed')"),
            ("replaceState", "history.replaceState({},'','/replaced')"),
        ] {
            let moved = || {
                let tab = self.ordered();
                js(&tab.site, &format!("({act},window.same=1)"));
                sleep(Duration::from_millis(300));
                tab
            };
            let tab = moved();
            tab.end_program();
            self.wait(&format!("after {name} a crash still says so"), || {
                tab.has_stopped()
            });
            expect("with one form sent", posts(), "1");
            self.click_command("back");
            self.wait("Back once leads to the form", || tab.title() == "Order");
            expect("without sending it", posts(), "1");
            self.close_front();

            let tab = moved();
            js(&tab.site, "(location.href='/two',1)");
            self.until(|| tab.title() == "Second page");
            js(&tab.site, "(history.back(),1)");
            self.until(|| tab.title() == "Thank you");
            let before = posts();
            tab.end_program();
            self.wait(&format!("also back at the place {name} made"), || {
                tab.has_stopped()
            });
            expect("with none sent by the crash", posts(), &before);
            self.close_front();

            let tab = moved();
            self.until(|| self.has_shield());
            self.turn_off();
            self.until(|| !self.has_shield());
            sleep(Duration::from_millis(1000));
            expect(
                &format!("after {name} turning blocking off leaves the page"),
                format!(
                    "{} {}",
                    js(&tab.site, "document.title+window.same"),
                    posts()
                ),
                "Thank you1 1",
            );
            self.close_front();
            self.ask_again();
        }
    }

    fn back_from_our_page(&self) {
        let tab = self.ordered();
        tab.end_program();
        self.until(|| tab.has_stopped());
        self.click_command("back");
        self.wait("Back once from our page leads to the form", || {
            tab.title() == "Order"
        });
        expect("which isn't sent", posts(), "1");
        self.click_command("forward");
        self.wait("Forward opens our page or its address", || {
            tab.has_stopped() || tab.title() == "Thank you"
        });
        expect("still without the form", posts(), "1");
        self.close_front();

        let tab = self.ordered();
        tab.end_program();
        self.until(|| tab.has_stopped());
        tab.click_at(&tab.site, "document.querySelector('button')", tab.top);
        self.until(|| tab.title() == "Thank you");
        self.click_command("back");
        self.wait("so does Back after our button", || tab.title() == "Order");
        expect("without sending either", posts(), "1");
        self.close_front();

        let tab = self.open_tab();
        tab.open("/two");
        tab.end_program();
        self.until(|| tab.title() == "Second page");
        tab.end_program();
        self.until(|| tab.has_stopped());
        self.click_command("back");
        self.wait("Back once leaves an ordinary page that crashed", || {
            tab.title().starts_with("Home")
        });
        self.close_front();

        let tab = self.open_tab();
        tab.end_program();
        self.until(|| tab.title().starts_with("Home"));
        tab.end_program();
        self.until(|| tab.has_stopped());
        sleep(Duration::from_millis(300));
        expect(
            "with nothing before it, Back is off",
            self.row(),
            "true true false",
        );
        self.close_front();
    }
}

fn posts() -> String {
    POSTS.load(SeqCst).to_string()
}
