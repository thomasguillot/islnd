//! Quitting and shutting down while a question is up.

use std::{
    process::{Child, Command, Stdio},
    thread::sleep,
    time::Duration,
};

use super::{
    check,
    driver::{Driver, js},
    expect,
    tabs::NO_ANSWER,
};

/// Sends what macOS sends before it shuts down, and prints the answer.
const SHUT_DOWN: &str = "ObjC.import('Foundation');
const kinds = $.NSAppleEventDescriptor;
const event = kinds.appleEventWithEventClassEventIDTargetDescriptorReturnIDTransactionID(
    0x61657674, 0x71756974, kinds.descriptorWithProcessIdentifier(PID), -1, 0);
event.setAttributeDescriptorForKeyword(kinds.descriptorWithEnumCode(0x73687574), 0x7768793f);
const answer = event.sendEventWithOptionsTimeoutError(3, 30, null);
answer.isNil() ? 'none' : ObjC.unwrap(answer.description).includes('-128') ? 'stopped' : 'agreed'";

struct Request(Option<Child>);

impl Request {
    /// By the shutdown event or by Command-Q, which gives no answer.
    fn new(driver: &Driver, shuts_down: bool) -> Self {
        if !shuts_down {
            driver.quit();
            return Self(None);
        }
        let script = SHUT_DOWN.replace("PID", &std::process::id().to_string());
        let sender = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", &script])
            .stdout(Stdio::piped())
            .spawn();
        Self(Some(sender.unwrap()))
    }

    fn expect_waiting(&mut self, name: &str) {
        if let Some(sender) = &mut self.0 {
            let waits = sender.try_wait().unwrap().is_none();
            check(&format!("the shutdown waits, {name}"), waits, "");
        }
    }

    fn expect_stopped(self, name: &str) {
        if let Some(sender) = self.0 {
            let answer = sender.wait_with_output().unwrap().stdout;
            let answer = String::from_utf8_lossy(&answer).trim().to_owned();
            expect(
                &format!("Stay stops the shutdown, {name}"),
                answer,
                "stopped",
            );
        }
    }
}

impl Driver {
    /// The last thing in a run.
    pub fn ending(&self) {
        let unsaved = self.unsaved_tab();
        let page = self.open_tab();
        page.open("/tabs");
        for shuts_down in [false, true] {
            let ask = || Request::new(self, shuts_down);
            let how = if shuts_down { "shutdown" } else { "Command-Q" };
            for (button, text) in [
                ("confirm", "Sure?"),
                ("prompt", "Name?"),
                ("many", "several"),
            ] {
                let name = format!("{how} with {button}() up");
                self.show_tab(&page);
                page.click(&page.site, button);
                self.wait(&format!("{button}() is up"), || self.sheet().contains(text));
                sleep(Duration::from_millis(500));
                let mut request = ask();
                self.stay(&format!("{name} asks the unsaved page"), &mut request);
                request.expect_stopped(&name);
                self.show_tab(&page);
                sleep(Duration::from_millis(500));
                self.press_in_sheet("Cancel");
                self.press_in_sheet("Don't Allow");
                self.until(|| self.sheet().is_empty());
            }
            self.click_command("reload");
            sleep(Duration::from_millis(800));
            let id = unsaved.site.label().trim_start_matches("site-").to_owned();
            self.close_tab(&id);
            self.wait("closing asks", || self.sheet().starts_with("Leave"));
            let mut request = ask();
            sleep(Duration::from_millis(1500));
            self.stay(
                &format!("{how} leaves \"Leave this page?\" up"),
                &mut request,
            );
            request.expect_stopped("asked while closing");

            js(
                &unsaved.site,
                "(setTimeout(()=>{const start=Date.now();while(Date.now()-start<9000);},100),1)",
            );
            sleep(Duration::from_millis(300));
            self.close_tab(&id);
            self.wait("a busy page is asked about", || self.sheet() == NO_ANSWER);
            let mut request = ask();
            sleep(Duration::from_millis(1000));
            self.stay(&format!("{how} waits for the page itself"), &mut request);
            request.expect_stopped("asked while busy");

            self.show_tab(&page);
            js(
                &page.site,
                "(save.href='/file?name=one.txt&cut=1&wait=60000',1)",
            );
            page.click(&page.site, "save");
            sleep(Duration::from_millis(500));
            let request = ask();
            let asks = || self.app_question().starts_with("Quit while 1 file");
            self.wait(&format!("{how} asks about the file"), asks);
            let again = ask();
            sleep(Duration::from_millis(1500));
            check("asked twice, it still does", asks(), self.app_question());
            self.escape_app_question();
            sleep(Duration::from_millis(500));
            request.expect_stopped("asked about a file");
            again.expect_stopped("asked twice about a file");
            expect("and no question is left", self.app_question(), "");
            self.main(|_| crate::downloads::abandon());
            expect(
                "nothing is lost",
                js(&unsaved.site, "field.value") + " " + &self.tab_ids().len().to_string(),
                "a 3",
            );
        }
        for shuts_down in [false, true] {
            for open_before in [true, false] {
                self.used_meanwhile(&unsaved, &page, shuts_down, open_before);
            }
        }
        self.given_up();
        self.until(|| self.tab_ids().len() == 2);
        self.show_tab(&page);
        js(
            &page.site,
            "(setTimeout(()=>{for(;;)alert('Again')},300),1)",
        );
        self.wait("alerts without end", || self.sheet().ends_with("Again"));
        super::log("EXPECT the app quits now");
        self.quit();
        sleep(Duration::from_secs(8));
        check("the app quits", false, "still here");
    }

    /// The other tabs can be used while one page's question is up.
    fn used_meanwhile(&self, unsaved: &Self, page: &Self, shuts_down: bool, open_before: bool) {
        let open = || {
            let tab = self.open_tab();
            tab.open("/unsaved?once-typed");
            tab
        };
        let asks = |tab: &Self| {
            self.sheet().starts_with("Leave this page?")
                && self.front().site.label() == tab.site.label()
        };
        let how = if shuts_down { "shutdown" } else { "Command-Q" };
        let which = if open_before { "an open" } else { "a new" };
        let before = open_before.then(open);
        // The page in front is asked first, and has nothing to say yet.
        self.show_tab(before.as_ref().unwrap_or(page));
        let request = Request::new(self, shuts_down);
        self.wait(&format!("{how} asks the unsaved page"), || asks(unsaved));
        let tab = before.unwrap_or_else(open);
        self.show_tab(&tab);
        self.until(|| self.sheet().is_empty());
        sleep(Duration::from_millis(400));
        tab.click(&tab.site, "field");
        self.type_straight("b", 11);
        self.wait(&format!("something is typed in {which} tab"), || {
            // Macs that capitalize words by themselves do so here.
            js(&tab.site, "field.value.toLowerCase()") == "b"
        });
        self.show_tab(unsaved);
        self.wait("the question is back", || asks(unsaved));
        self.press_in_sheet("Leave");
        self.wait(&format!("{how} asks {which} tab too"), || asks(&tab));
        self.press_in_sheet("Stay");
        request.expect_stopped("asked about a tab used meanwhile");
        self.until(|| self.sheet().is_empty());
        self.close_tab(tab.site.label().trim_start_matches("site-"));
        self.wait("closing it asks", || asks(&tab));
        self.press_in_sheet("Leave");
        self.until(|| self.tab_ids().len() == 3);
    }

    /// macOS stops waiting while the question is still up.
    fn given_up(&self) {
        let request = Request::new(self, true);
        let asks = || self.sheet().starts_with("Leave this page?");
        self.wait("a shutdown asks", asks);
        self.main(|_| crate::quit::give_up());
        request.expect_stopped("which macOS gave up");
        check("the question is still there", asks(), self.sheet());
        self.press_in_sheet("Leave");
        self.wait("and closes only its page", || self.tab_ids().len() == 2);
    }

    fn show_tab(&self, tab: &Self) {
        let id = tab.site.label().trim_start_matches("site-").to_owned();
        js(
            &self.toolbar,
            &format!("(__TAURI_INTERNALS__.invoke('select_tab',{{id:{id}}}),1)"),
        );
        self.until(|| self.front().site.label() == tab.site.label());
    }

    fn stay(&self, name: &str, request: &mut Request) {
        sleep(Duration::from_millis(1000));
        self.wait(name, || self.sheet().starts_with("Leave this page?"));
        request.expect_waiting(name);
        self.press_in_sheet("Stay");
        self.until(|| self.sheet().is_empty());
    }
}
