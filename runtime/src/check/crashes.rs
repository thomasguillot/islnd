//! Pages whose program ends, by their own doing or ours, with healthy rules on.

use std::{
    sync::atomic::Ordering::SeqCst,
    thread::sleep,
    time::{Duration, Instant},
};

use objc2_app_kit::NSApplication;
use objc2_web_kit::WKWebView;

use super::{
    blocking::{RULES, calls, name_lists},
    check,
    driver::{Driver, has_button, js, main_thread},
    expect, log,
    server::POSTS,
};

use crate::links;

const STOPPED: &str = "This page stopped working.";
const SEND: &str = "Send this form again? This page is the answer to something you sent. Loading it \
                    again sends it a second time, for example an order.";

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
        self.page_that_asks_on_and_on();
        self.quitting_with_the_question_up();
    }

    /// The last thing in a run.
    fn quitting_with_the_question_up(&self) {
        self.ordered();
        self.click_command("reload");
        self.asks_to_send("Reload before quitting");
        log("EXPECT the app quits now, as the page has nothing to lose");
        self.outside_events(|| {
            NSApplication::sharedApplication(main_thread()).terminate(None);
        });
        for _ in 0..40 {
            sleep(Duration::from_millis(100));
            if posts() != "1" {
                check("no form is sent", false, posts());
            }
        }
        check("the app quits", false, self.sheet());
    }

    pub fn crashes_and_history(&self) {
        self.start_blocking();
        self.form_and_moves();
        self.back_from_our_page();
        self.ordinary_page_behind_a_form();
    }

    fn end_program(&self) {
        let before = self.process();
        self.native(crate::private::end_process);
        let ended = self.until(|| self.process() != before);
        check("the page's program ends", ended, before);
    }

    fn has_stopped(&self) -> bool {
        js(&self.site, "document.querySelector('p')?.textContent") == STOPPED
    }

    fn asks_to_send(&self, name: &str) {
        let before = posts();
        self.wait(&format!("{name} asks before sending"), || {
            self.sheet() == SEND
        });
        expect("and sends nothing meanwhile", posts(), &before);
    }

    fn doesnt_send(&self, name: &str) {
        let before = posts();
        self.asks_to_send(name);
        self.press_in_sheet("Don't Send");
        self.until(|| self.sheet().is_empty());
        // Long enough for a form that is sent all the same.
        sleep(Duration::from_millis(300));
        expect("nor after a no", posts(), &before);
    }

    fn sends_again(&self, name: &str) {
        self.asks_to_send(name);
        // The button works after a moment.
        self.until(|| {
            self.press_in_sheet("Send Again");
            self.sheet().is_empty()
        });
        self.wait("a yes sends it once more", || {
            posts() == "2" && self.front().title() == "Thank you"
        });
        sleep(Duration::from_millis(500));
        expect("and only once", posts(), "2");
    }

    /// Says no to each form on the way.
    fn back_to_order(&self, tab: &Self) {
        for _ in 0..3 {
            self.click_command("back");
            self.until(|| self.sheet() == SEND || tab.title() == "Order");
            if tab.title() == "Order" {
                break;
            }
            self.press_in_sheet("Don't Send");
            self.until(|| self.sheet().is_empty());
        }
        expect("Back leads to the form", tab.title(), "Order");
        expect("without sending it", posts(), "1");
    }

    fn close_front(&self) {
        self.close_tab(self.tab_ids().last().unwrap());
        let closed = self.until(|| {
            if self.sheet().starts_with("Leave this page?") {
                self.press_in_sheet("Leave");
            }
            self.tab_ids().len() == 1
        });
        check("the tab closes", closed, self.sheet());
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
        let answer = format!("{} {}", tab.title(), posts());
        expect("a form is sent and answered", answer, "Thank you 1");
        tab
    }

    fn form_on_screen(&self) {
        let tab = self.ordered();
        tab.end_program();
        self.doesnt_send("a crashed answer to a form");
        self.wait("which leaves our page", || tab.has_stopped());
        tab.click_at(&tab.site, "document.querySelector('button')", tab.top);
        self.wait("its button opens the address", || {
            tab.title() == "Thank you"
        });
        expect("without the form", posts(), "1");
        self.close_front();

        self.ordered().end_program();
        self.sends_again("another one");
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
        self.doesnt_send("a form sent to its own page");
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
        expect("still in memory, it needs no form", posts(), "1");
        tab.end_program();
        self.doesnt_send("a crash there");
        self.close_front();

        let tab = self.ordered();
        js(&tab.site, "(location.href='/two',1)");
        self.until(|| tab.title() == "Second page");
        tab.end_program();
        self.until(|| tab.title() == "Second page");
        js(&tab.site, "(history.back(),1)");
        self.doesnt_send("history.back() after a crash");
        expect("and the page stays", tab.title(), "Second page");
        self.back_to_order(&tab);
        self.close_front();
    }

    fn form_and_turning_off(&self) {
        let tab = self.ordered();
        js(&tab.site, "(window.same=1)");
        self.turn_off();
        self.doesnt_send("turning blocking off");
        expect(
            "the page stays",
            js(&tab.site, "document.title+window.same"),
            "Thank you1",
        );
        self.click_command("reload");
        self.sends_again("the ordinary Reload");
        self.close_front();
        self.ask_again();
        self.wait("blocking is on again", || self.has_shield());
    }

    fn page_that_asks_on_and_on(&self) {
        let tab = self.ordered();
        js(&tab.site, "(location.href='/two',1)");
        self.until(|| tab.title() == "Second page");
        tab.end_program();
        self.until(|| tab.title() == "Second page");
        for _ in 0..5 {
            js(&tab.site, "(history.back(),1)");
            self.until(|| self.sheet() == SEND);
            if self.can_stop() {
                break;
            }
            self.press_in_sheet("Don't Send");
            self.until(|| self.sheet().is_empty());
        }
        check("one that goes on can be stopped", self.can_stop(), "");
        self.press_in_sheet("Don't let this page ask again");
        self.press_in_sheet("Don't Send");
        self.until(|| self.sheet().is_empty());
        js(&tab.site, "(history.back(),1)");
        sleep(Duration::from_millis(500));
        expect("and then says nothing", self.sheet(), "");
        self.click_command("back");
        self.asks_to_send("the person's own Back still");
        self.close_front();
        expect("closing the tab is a no", posts(), "1");
    }

    fn can_stop(&self) -> bool {
        self.main(|window| {
            let view = window.attachedSheet().and_then(|sheet| sheet.contentView());
            view.is_some_and(|view| has_button(&view, "Don't let this page ask again"))
        })
    }
}

impl Driver {
    fn form_and_moves(&self) {
        let moved = |act: &str, end: &'static str| {
            let tab = self.ordered();
            js(&tab.site, &format!("({act},window.same=1)"));
            let is_there = move |view: &WKWebView| {
                links::page(view).is_some_and(|url| url.as_str().ends_with(end))
            };
            self.until(|| tab.native(is_there));
            tab
        };
        // This makes the web engine forget the form, so there is nothing to ask.
        let tab = moved("history.replaceState({},'','/replaced')", "/replaced");
        tab.end_program();
        self.wait("after replaceState a crash loads the new address", || {
            js(&tab.site, "document.readyState+typeof same") == "completeundefined"
        });
        expect("without the form", posts(), "1");
        self.close_front();
        for (name, act, end) in [
            ("a jump", "location.hash='a'", "#a"),
            ("pushState", "history.pushState({},'','/pushed')", "/pushed"),
        ] {
            let moved = || moved(act, end);
            let tab = moved();
            tab.end_program();
            self.doesnt_send(&format!("after {name} a crash"));
            self.wait("which leaves our page", || tab.has_stopped());
            self.back_to_order(&tab);
            self.close_front();

            let tab = moved();
            js(&tab.site, "(location.href='/two',1)");
            self.until(|| tab.title() == "Second page");
            js(&tab.site, "(history.back(),1)");
            self.until(|| tab.title() == "Thank you");
            tab.end_program();
            self.doesnt_send(&format!("a crash back at the place {name} made"));
            self.close_front();

            let tab = moved();
            self.until(|| self.has_shield());
            self.turn_off();
            self.doesnt_send(&format!("after {name} turning blocking off"));
            expect(
                "the page stays",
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
        self.doesnt_send("a crash");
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
        self.doesnt_send("a crash");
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

impl Driver {
    fn ordinary_page_behind_a_form(&self) {
        for (name, act) in [
            ("Back", ""),
            ("history.back()", "history.back()"),
            ("go(-2)", "history.go(-2)"),
        ] {
            let tab = self.ordered();
            if act.contains("-2") {
                js(&tab.site, "(location.hash='a',1)");
                let length =
                    || tab.native(|view| unsafe { view.backForwardList().backList().count() });
                self.until(|| length() == 3);
            }
            if act.is_empty() {
                self.click_command("back");
            } else {
                js(&tab.site, &format!("({act},1)"));
            }
            self.until(|| tab.title() == "Order");
            tab.end_program();
            self.wait(&format!("after {name} the page before returns"), || {
                tab.title() == "Order"
            });
            js(&tab.site, "(window.same=1)");
            self.turn_off();
            self.wait("and loads again without blocking", || {
                js(&tab.site, "document.title+window.same") == "Orderundefined"
            });
            expect("with one form sent", posts(), "1");
            self.close_front();
            self.ask_again();
            self.until(|| self.has_shield());
        }
    }
}

fn posts() -> String {
    POSTS.load(SeqCst).to_string()
}
