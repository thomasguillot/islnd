//! Notifications and the unread count, with a stand-in for macOS's notification center.

use std::{sync::Mutex, thread::sleep, time::Duration};

use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationDidBecomeActiveNotification,
    NSRunningApplication,
};
use objc2_foundation::{NSNotificationCenter, ns_string};
use objc2_web_kit::WKWebsiteDataStore;

use super::{
    check,
    driver::{Driver, js, main_thread},
    expect, opened,
    restart::stored,
};
use crate::{
    center::{Center, Then},
    notifications::Mac,
    notifier,
};

const SHEET: &str = "macOS is blocking notifications from Islnd Check \
                     Allow them in System Settings, under Notifications.";

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MAC: Mutex<Mac> = Mutex::new(Mac::NotAsked);

/// Writes down what it is asked, and says what the check wants macOS to say.
pub struct StandIn;

impl StandIn {
    fn note(&self, call: String) {
        CALLS.lock().unwrap().push(call);
    }
}

impl Center for StandIn {
    fn status(&self, then: Then) {
        let mac = *MAC.lock().unwrap();
        std::thread::spawn(move || then(mac));
    }

    fn ask(&self, then: Then) {
        self.note("ask".to_owned());
        *MAC.lock().unwrap() = Mac::Allowed;
        self.status(then);
    }

    fn show(&self, key: &str, title: &str, host: Option<&str>, body: &str) {
        self.note(format!("show|{key}|{title}|{}|{body}", host.unwrap_or("-")));
    }

    fn remove(&self, key: &str) {
        self.note(format!("remove|{key}"));
    }

    fn remove_all(&self) {
        self.note("remove all".to_owned());
    }
}

/// Set before the app starts, for a run that continues the one before.
pub fn refuse() {
    *MAC.lock().unwrap() = Mac::Refused;
}

fn calls() -> Vec<String> {
    CALLS.lock().unwrap().clone()
}

/// The key and what follows of the last notification shown with this title.
fn shown(title: &str) -> Option<(String, String)> {
    calls().iter().rev().find_map(|call| {
        let (key, rest) = call.strip_prefix("show|")?.split_once('|')?;
        let rest = rest.strip_prefix(title)?.strip_prefix('|')?;
        Some((key.to_owned(), rest.to_owned()))
    })
}

fn count(title: &str) -> usize {
    let wanted = format!("|{title}|");
    calls().iter().filter(|call| call.contains(&wanted)).count()
}

impl Driver {
    pub fn notifications(&self) {
        expect(
            "old notifications go at the start",
            calls().join(","),
            "remove all",
        );
        self.allowed_by_the_setting();
        self.the_page();
        self.the_frames();
        self.clicks();
        self.flood();
        self.switched();
        self.commands();
        self.refused();
    }

    fn set_notifications(&self, on: bool) {
        self.change_record(|record| record.notifications = on);
        self.until(|| self.main(|_| notifier::is_on()) == on);
        sleep(Duration::from_millis(300));
    }

    fn mac_says(&self, mac: Mac) {
        *MAC.lock().unwrap() = mac;
        self.main(|_| unsafe {
            NSNotificationCenter::defaultCenter().postNotificationName_object(
                NSApplicationDidBecomeActiveNotification,
                Some(&NSApplication::sharedApplication(main_thread())),
            );
        });
        sleep(Duration::from_millis(400));
    }

    /// Has a frame do something, and gives back the last thing it said.
    pub fn frame(&self, name: &str, act: &str) -> String {
        js(
            &self.site,
            &format!("(said.{name}.length=0,tell({name},'{act}'),1)"),
        );
        self.until(|| js(&self.site, &format!("said.{name}.length")) != "0");
        js(&self.site, &format!("said.{name}.at(-1)"))
    }

    /// Whether the app is active decides when macOS is asked, so this has to be real. Another app
    /// can come in between at any time.
    pub fn is_put(&self, in_front: bool) -> bool {
        self.main(move |_| {
            let app = NSApplication::sharedApplication(main_thread());
            if app.isActive() == in_front {
                return true;
            }
            if in_front {
                #[allow(deprecated)]
                app.activateIgnoringOtherApps(true);
            } else {
                let finder = NSRunningApplication::runningApplicationsWithBundleIdentifier(
                    ns_string!("com.apple.finder"),
                );
                for finder in &finder {
                    finder.activateWithOptions(NSApplicationActivationOptions::empty());
                }
            }
            false
        })
    }

    fn come_forward(&self, in_front: bool) {
        let done = self.until(|| self.is_put(in_front));
        let name = if in_front { "in front" } else { "behind" };
        check(&format!("the app is {name}"), done, "");
    }

    fn log_of(&self) -> String {
        js(&self.site, "log.join()")
    }

    fn click_shown(&self, key: &str) {
        let key = key.to_owned();
        self.main(move |_| notifier::clicked(&key));
    }

    fn allowed_by_the_setting(&self) {
        self.open("/notify");
        let (_, state) = self.state();
        expect(
            "nothing is detected yet",
            state.detected.notifications.to_string(),
            "false",
        );
        for act in ["read", "ask", "show"] {
            self.frame("other", act);
        }
        sleep(Duration::from_millis(300));
        expect(
            "nor by a frame of another site",
            self.state().1.detected.notifications.to_string(),
            "false",
        );
        expect(
            "off means denied",
            js(&self.site, "Notification.permission"),
            "denied",
        );
        self.wait("reading that is noted", || {
            self.state().1.detected.notifications
        });
        js(&self.site, "(notify('Off'),1)");
        self.wait("and none is shown", || self.log_of() == "Off error");
        expect("nor is macOS asked", calls().join(","), "remove all");
        js(
            &self.site,
            "(window.state='',navigator.permissions.query({name:'notifications'}).then(s=>{state=s;s.onchange=()=>log.push('now '+s.state)}),log.length=0,1)",
        );
        self.come_forward(false);
        self.set_notifications(true);
        sleep(Duration::from_millis(2000));
        expect(
            "macOS isn't asked behind another app",
            calls().join(","),
            "remove all",
        );
        self.come_forward(true);
        sleep(Duration::from_millis(300));
        expect(
            "on means not asked yet",
            js(&self.site, "Notification.permission"),
            "default",
        );
        expect(
            "and macOS isn't asked at once",
            calls().join(","),
            "remove all",
        );
        self.wait("but after a second", || {
            self.is_put(true) && js(&self.site, "Notification.permission") == "granted"
        });
        expect("once", calls().join(","), "remove all,ask");
        expect(
            "the page hears of each change",
            self.log_of(),
            "now prompt,now granted",
        );
        js(&self.site, "(log.length=0,1)");
    }

    fn the_page(&self) {
        js(
            &self.site,
            "(notify('Lunch\\u0007?',{body:'At\\nnoon',tag:'t'}),1)",
        );
        self.wait("the page's own is shown without a host", || {
            shown("Lunch?").is_some_and(|(_, rest)| rest == "-|At\nnoon")
        });
        self.wait("and it hears so", || self.log_of() == "Lunch\u{7}? show");
        js(&self.site, "(log.length=0,notify('Dinner?',{tag:'t'}),1)");
        self.wait("the same tag", || shown("Dinner?").is_some());
        expect(
            "replaces it",
            shown("Dinner?").unwrap().0,
            &shown("Lunch?").unwrap().0,
        );
        js(&self.site, "(log.length=0,window.gone=notify('Gone'),1)");
        self.wait("one", || self.log_of() == "Gone show");
        js(&self.site, "(gone.close(),gone.close(),1)");
        let key = shown("Gone").unwrap().0;
        self.wait("close() takes it back, once", || {
            calls()
                .iter()
                .filter(|call| **call == format!("remove|{key}"))
                .count()
                == 1
        });
        expect("and says so", self.log_of(), "Gone show,Gone close");
        js(
            &self.site,
            "(log.length=0,notify('x'.repeat(199)+'😀😀',{body:'😀'.repeat(3000)}),1)",
        );
        self.wait("a long one is cut between letters", || {
            shown(&format!("{}😀", "x".repeat(199)))
                .is_some_and(|(_, rest)| rest.chars().count() == 1002)
        });
        js(
            &self.site,
            "(log.length=0,notify('\\u200b \\u2800',{body:'\\u202eeman\\u2028\\u200b'}),1)",
        );
        self.wait("one without a title is named after the site", || {
            shown("127.0.0.1").is_some_and(|(_, rest)| rest == "-|eman")
        });
        for bad in [
            "'a'.repeat(1e6)",
            "'{\"kind\":\"run\"}'",
            "{kind:'show',page:1,id:1,title:'Object',body:'',tag:''}",
            "JSON.stringify({kind:'show',page:1,id:1,title:'More',body:'',tag:'',host:'a.com'})",
        ] {
            js(
                &self.site,
                &format!(
                    "(window.a='',webkit.messageHandlers.islndNotifications.postMessage({bad}).then(r=>a=String(r),e=>a='threw '+e),1)"
                ),
            );
            self.until(|| !js(&self.site, "a").is_empty());
            expect(&format!("{bad} is refused"), js(&self.site, "a"), "false");
        }
        js(&self.site, "(log.length=0,1)");
    }

    fn the_frames(&self) {
        expect(
            "a frame of the same site may",
            self.frame("own", "ask"),
            "granted",
        );
        expect("and does", self.frame("own", "show"), "show");
        expect(
            "as the site itself",
            shown("From a frame")
                .map(|(_, rest)| rest)
                .unwrap_or_default(),
            "-|Buy",
        );
        for frame in ["other", "boxed"] {
            expect(
                &format!("the {frame} frame may not"),
                self.frame(frame, "ask"),
                "denied",
            );
            expect(
                &format!("the {frame} frame's fails"),
                self.frame(frame, "show"),
                "error",
            );
            expect(
                &format!("the {frame} frame can't force it"),
                self.frame(frame, "force"),
                "false",
            );
        }
        expect("so nothing is shown", count("Forced").to_string(), "0");
        expect("nor taken", count("From a frame").to_string(), "1");
    }

    fn clicks(&self) {
        js(&self.site, "(notify('Click'),1)");
        self.wait("one to click", || self.log_of() == "Click show");
        let key = shown("Click").unwrap().0;
        let tab = self.open_tab();
        js(&self.site, "(rested=false,log.length=0,1)");
        sleep(Duration::from_secs(7));
        self.click_shown(&key);
        self.wait("a click runs onclick once, as the person's own", || {
            self.log_of() == "Click click true true"
        });
        self.wait("and opens one tab", || self.tab_ids().len() == 3);
        sleep(Duration::from_millis(500));
        expect("not two", self.tab_ids().len().to_string(), "3");
        expect("which is in front", self.front().title(), "Second page");
        let opened = self.front().id();
        self.close_tab(&opened);
        self.until(|| self.tab_ids().len() == 2);
        self.select(&tab);
        let (frame, _) = shown("From a frame").unwrap();
        js(&self.site, "(said.own.length=0,1)");
        self.click_shown(&frame);
        self.wait("a click reaches the frame", || {
            js(&self.site, "said.own.join()") == "click"
        });
        sleep(Duration::from_millis(500));
        expect("in its own tab", self.front().title(), "Notify");
        expect(
            "and the page around it can't use the window",
            self.tab_ids().len().to_string(),
            "2",
        );
        expect(
            "the page hears nothing of it",
            self.log_of(),
            "Click click true true",
        );

        self.open("/two");
        self.select(&tab);
        js(
            &self.site,
            "(window.heard=0,addEventListener('islnd-notifications',()=>{heard++;window.open('/child')}),1)",
        );
        self.click_shown(&key);
        self.wait("after the page went, only its tab comes", || {
            self.front().title() == "Second page"
        });
        sleep(Duration::from_millis(500));
        expect(
            "with nothing for the new page",
            format!("{} {}", js(&self.site, "heard"), self.tab_ids().len()),
            "0 2",
        );
        tab.open("/notify");
        js(&tab.site, "(notify('Tab'),1)");
        self.wait("one from a second tab", || shown("Tab").is_some());
        let key = shown("Tab").unwrap().0;
        self.close_tab(&tab.id());
        self.until(|| self.tab_ids().len() == 1);
        self.main(|_| crate::window::hide());
        self.click_shown(&key);
        self.wait("after its tab closed, the app comes", || {
            self.main(|window| window.isVisible())
        });
        self.open("/notify");
    }

    fn select(&self, tab: &Self) {
        let id = tab.id();
        js(
            &self.toolbar,
            &format!("(__TAURI_INTERNALS__.invoke('select_tab',{{id:{id}}}),1)"),
        );
        self.until(|| self.front().site.label() == tab.site.label());
    }

    fn id(&self) -> String {
        self.site.label().trim_start_matches("site-").to_owned()
    }

    fn flood(&self) {
        let tab = self.open_tab();
        tab.open("/notify");
        js(
            &tab.site,
            "(Array.from({length:5000},(_,i)=>notify('Flood',{tag:'f'+i})),1)",
        );
        self.wait("of 5,000 at once", || js(&tab.site, "log.length") == "5000");
        expect("ten are shown", count("Flood").to_string(), "10");
        expect(
            "and the rest hear so",
            js(&tab.site, "log.filter(l=>l==='Flood error').length"),
            "4990",
        );
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 1);
    }

    fn switched(&self) {
        expect(
            "the page may",
            js(&self.site, "Notification.permission"),
            "granted",
        );
        expect("and the frame", self.frame("own", "read"), "granted");
        js(&self.site, "(window.same=1)");
        self.set_notifications(false);
        expect(
            "off is denied at once",
            js(&self.site, "Notification.permission+same"),
            "denied1",
        );
        expect("in the frame too", self.frame("own", "read"), "denied");
        expect("and by itself", self.frame("own", "force"), "false");
        expect("so nothing shows", count("Forced").to_string(), "0");
        self.set_notifications(true);
        self.wait("on is granted again", || {
            js(&self.site, "Notification.permission+same") == "granted1"
        });
        expect(
            "in the frame too, after that",
            self.frame("own", "read"),
            "granted",
        );
        expect(
            "but not in the sandbox",
            self.frame("boxed", "read"),
            "denied",
        );
        expect("nor on another site", self.frame("other", "read"), "denied");
        expect(
            "macOS isn't asked again",
            calls()
                .iter()
                .filter(|call| *call == "ask")
                .count()
                .to_string(),
            "1",
        );
        self.set_notifications(false);
        self.open("/notify");
        expect(
            "a new page starts with it",
            js(&self.site, "Notification.permission"),
            "denied",
        );
        self.set_notifications(true);
        let scripts = self.native(|view| unsafe {
            let scripts = view.configuration().userContentController().userScripts();
            let ours = scripts
                .iter()
                .filter(|script| script.source().to_string().contains("islndNotifications"));
            (scripts.len(), ours.count())
        });
        check(
            "Tauri's scripts stay beside ours",
            scripts.0 > 2 && scripts.1 == 1,
            format!("{scripts:?}"),
        );
    }

    fn commands(&self) {
        let kept = self.native(|view| unsafe {
            let store = view.configuration().websiteDataStore();
            store == WKWebsiteDataStore::defaultDataStore(main_thread()) && store.isPersistent()
        });
        expect("the session is kept as before", kept.to_string(), "true");
        expect(
            "a page can reach one handler",
            js(
                &self.site,
                "['ipc','islndNotifications','islnd','external'].filter(n=>webkit.messageHandlers[n]).join()",
            ),
            "islndNotifications",
        );
        expect(
            "a frame no more than that",
            self.frame("other", "command"),
            "undefined undefined",
        );
    }

    fn refused(&self) {
        self.come_forward(true);
        expect("no sheet so far", self.sheet(), "");
        self.mac_says(Mac::Refused);
        expect(
            "macOS refuses",
            js(&self.site, "Notification.permission"),
            "denied",
        );
        self.wait("which is said", || {
            self.is_put(true) && self.sheet() == SHEET
        });
        check("and noted", self.state().1.mac_refuses, "");
        self.press_when_ready("Open System Settings");
        self.wait("its button opens the settings of this app", || {
            opened()
                == format!(
                    "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={}",
                    self.state().0.id.bundle_id()
                )
        });
        self.mac_says(Mac::Refused);
        expect("it is said once", self.sheet(), "");
        self.mac_says(Mac::Allowed);
        expect(
            "macOS allows it again",
            js(&self.site, "Notification.permission"),
            "granted",
        );
        check("which is noted too", !self.state().1.mac_refuses, "");
        self.mac_says(Mac::Refused);
        self.wait("a new refusal is said again", || {
            self.is_put(true) && self.sheet() == SHEET
        });
        self.press_in_sheet("Not Now");
        self.until(|| self.sheet().is_empty());
    }

    /// Follows a run of `notifications` with the same data.
    pub fn still_refused(&self) {
        self.come_forward(true);
        self.open("/notify");
        expect(
            "still denied after a restart",
            js(&self.site, "Notification.permission"),
            "denied",
        );
        sleep(Duration::from_secs(3));
        expect("without saying it again", self.sheet(), "");
        self.set_notifications(false);
        self.set_notifications(true);
        self.wait("off and on says it again", || {
            self.is_put(true) && self.sheet() == SHEET
        });
        self.press_in_sheet("Not Now");
        self.until(|| self.sheet().is_empty());
    }

    pub fn unread(&self) {
        let badge = || {
            self.main(|_| {
                let label = NSApplication::sharedApplication(main_thread())
                    .dockTile()
                    .badgeLabel();
                label.map_or("none".to_owned(), |label| label.to_string())
            })
        };
        let title = |driver: &Self, title: &str, wanted: &str| {
            js(&driver.site, &format!("(document.title='{title}',1)"));
            sleep(Duration::from_millis(400));
            expect(&format!("\"{title}\" gives"), badge(), wanted);
        };
        self.open("/two");
        title(self, "Report (3) - Google Docs", "none");
        check(
            "nothing is detected yet",
            !self.state().1.detected.unread_count,
            "",
        );
        title(self, "Inbox (3)", "none");
        self.wait("a count is noted while off", || {
            self.state().1.detected.unread_count
        });
        self.set_unread(true);
        self.wait("on shows it", || badge() == "3");
        title(self, "Lunch?", "3");
        title(self, "Inbox", "none");
        title(self, "Inbox (3)", "3");
        title(self, &format!("Inbox (1234){}", " - x".repeat(100)), "999+");
        title(self, "Inbox (3)", "3");
        let tab = self.open_tab();
        title(&tab, "(5) Chat", "5");
        self.set_unread(false);
        self.wait("off clears it", || badge() == "none");
        self.set_unread(true);
        self.wait("and on brings it back", || badge() == "5");
        self.close_tab(&self.tab_ids()[1]);
        self.wait("a closed tab doesn't count", || badge() == "3");
        self.awake();
        self.open("/two");
        title(self, "Inbox", "none");
        self.set_unread(false);
        self.moved();
    }

    fn moved(&self) {
        let seen = || self.state().1.detected.unread_count;
        self.change_record(|record| record.url.set_host(Some("localhost")).unwrap());
        self.wait("another host forgets what was detected", || !seen());
        js(&self.site, "(document.title='Inbox (4)',1)");
        sleep(Duration::from_millis(400));
        check("a page from before says nothing about it", !seen(), "");
        self.open("/notify");
        self.open("/two");
        js(&self.site, "(document.title='Inbox (4)',1)");
        self.wait("one that loads after it does", seen);
        self.change_record(|record| record.url.set_host(Some("127.0.0.1")).unwrap());
        self.until(|| !seen());
        self.open("/");
    }

    fn set_unread(&self, on: bool) {
        self.change_record(|record| record.unread_count = on);
    }

    fn awake(&self) {
        let policy = |driver: &Self| {
            driver.native(|view| unsafe {
                view.configuration()
                    .preferences()
                    .inactiveSchedulingPolicy()
                    .0
            })
        };
        let tab = self.open_tab();
        check(
            "new pages stay awake in the background",
            policy(&tab) == 2,
            policy(&tab),
        );
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 1);
    }

    pub fn state(&self) -> (islnd_core::AppRecord, islnd_core::SessionState) {
        let (_, record) = stored();
        let state = islnd_core::SessionState::load(&crate::paths(), &record.id);
        (record, state)
    }
}
