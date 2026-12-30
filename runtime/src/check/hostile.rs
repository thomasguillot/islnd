//! What pages must not be able to do through the ways they can reach the app.

use std::{thread::sleep, time::Duration};

use objc2::{ClassType, rc::Retained, runtime::Sel, sel};
use objc2_foundation::{NSURL, ns_string};
use objc2_web_kit::WKWebView;

use super::{
    check,
    downloads::files,
    driver::{Driver, js, replace_method},
    expect,
};
use crate::{links, private, site, text::text};

impl Driver {
    pub fn hostile(&self) {
        self.no_free_click();
        self.junk();
        self.outlived();
        self.unreadable();
        self.half_letters();
        self.closed_without_macos();
    }

    /// The page's own title, read without running anything in it, as that counts as a click.
    pub fn quiet_title(&self) -> String {
        self.native(|view| unsafe { view.title() }.map_or_else(String::new, |title| text(&title)))
    }

    fn quiet(&self, name: &str, wanted: &str) {
        self.until(|| self.quiet_title() == wanted);
        sleep(Duration::from_millis(700));
        let tabs = self.main(|_| site::tab_count().1);
        expect(
            name,
            format!("{}, {tabs} tab", self.quiet_title()),
            &format!("{wanted}, 1 tab"),
        );
    }

    pub fn go(&self, path: &str) {
        let home = self
            .main(|_| site::read(|sites| Some(sites.home.clone())))
            .unwrap();
        let url = home.join(path).unwrap();
        self.native(move |view| links::load(view, &url));
    }

    fn no_free_click(&self) {
        self.go("/listen");
        self.quiet(
            "a page that loads has no click",
            "denied told 0 kept false active 0 ever false",
        );
        self.change_record(|record| record.notifications = true);
        self.until(|| self.is_put(true) && self.quiet_title().starts_with("granted"));
        self.quiet(
            "nor one that hears of a change",
            "granted told 2 kept false active 0 ever false",
        );
        self.click(&self.site, "next");
        self.quiet(
            "a clicked link opens nothing more",
            "granted told 0 kept false active 0 ever false",
        );
        self.go("/two");
        self.until(|| self.quiet_title() == "Second page");
        self.change_record(|record| record.notifications = false);
        sleep(Duration::from_millis(600));
        self.native(|view| unsafe { drop(view.goBack()) });
        self.quiet(
            "a page that comes back hears what changed, without a click",
            "denied told 1 kept true active 0 ever false",
        );
    }

    fn junk(&self) {
        for on in [false, true] {
            let name = if on { "on" } else { "off" };
            self.change_record(|record| record.notifications = on);
            self.open("/notify");
            super::log(&format!("junk while {name}"));
            let sent = js(&self.site, "junk()");
            check(&format!("the page's junk, {name}"), sent != "0", sent);
            for frame in ["own", "other", "boxed"] {
                let sent = self.frame(frame, "junk");
                check(
                    &format!("the {frame} frame's junk, {name}"),
                    sent != "0",
                    sent,
                );
            }
            sleep(Duration::from_millis(500));
            expect("ends nothing", js(&self.site, "1+1"), "2");
        }
    }

    /// A window of a page shares what the page started with, also once the page is gone.
    fn outlived(&self) {
        let tab = self.open_tab();
        tab.open("/tabs");
        tab.click(&tab.site, "sized");
        self.until(|| self.popups().len() == 1);
        let popup = self.popups()[0].clone();
        self.until(|| js(&popup.site, "location.pathname+document.readyState") == "/popupcomplete");
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 1);
        js(
            &popup.site,
            "(document.body.innerHTML='<button id=more>More</button>',more.onclick=()=>open('/child','','width=300,height=300'),1)",
        );
        popup.click(&popup.site, "more");
        self.wait("a window outlives its tab and opens another", || {
            self.popups().len() == 2
        });
        self.popups()[1].cannot_call("a window of a window without its tab");
        popup.cannot_call("the window before it");
        self.tidy();
    }

    /// Has the web engine name an address we can't read for every page.
    pub fn lose_address(&self) -> usize {
        unsafe extern "C-unwind" fn odd(_: *const WKWebView, _: Sel) -> *mut NSURL {
            let url = NSURL::URLWithString(ns_string!("https://xn--a-ba/")).unwrap();
            Retained::autorelease_ptr(url)
        }
        self.main(|_| unsafe {
            replace_method(WKWebView::class(), sel!(_committedURL), odd as *const ()) as usize
        })
    }

    pub fn find_address(&self, real: usize) {
        self.main(move |_| unsafe {
            replace_method(WKWebView::class(), sel!(_committedURL), real as *const ());
        });
    }

    /// The web engine takes some hosts that we can't read.
    fn unreadable(&self) {
        self.open("/tabs");
        self.click(&self.site, "sized");
        self.until(|| self.popups().len() == 1);
        let real = self.lose_address();
        js(&self.site, "(document.title='Bank',1)");
        js(&self.popups()[0].site, "(document.title='Bank',1)");
        let host = "document.getElementById('site').hidden+' '+document.getElementById('host').textContent";
        self.wait("an address we can't read is called unknown", || {
            js(&self.toolbar, host) == "false Unknown address"
        });
        self.wait("in a small window too", || {
            self.popups()[0].main(|window| window.title().to_string()) == "Unknown address"
        });
        self.find_address(real);
        self.tidy();
    }

    /// JavaScript text may hold half an emoji, which is no text to anyone else.
    fn half_letters(&self) {
        self.half_title();
        self.half_dialogs();
        self.half_download();
    }

    fn half_title(&self) {
        self.open("/tabs");
        js(&self.site, "(document.title='a\\ud800b',1)");
        // Not with wait(), whose note asks the page for its title, which wry can't take.
        self.until(|| self.front_title() == "a\u{fffd}b");
        expect(
            "half a letter in a title is replaced",
            self.front_title(),
            "a\u{fffd}b",
        );
        js(&self.site, "(document.title='Tabs',1)");
    }

    fn half_dialogs(&self) {
        for (call, wanted) in [
            ("alert('a\\ud800b')", "127.0.0.1 says a\u{fffd}b"),
            ("confirm('a\\udc00b')", "127.0.0.1 asks a\u{fffd}b"),
            (
                "prompt('a\\ud800b','c\\ud800d')",
                "127.0.0.1 asks a\u{fffd}b",
            ),
        ] {
            js(
                &self.site,
                &format!("(setTimeout(()=>{{window.said=JSON.stringify({call}??0)}},50),1)"),
            );
            self.wait(&format!("{call} asks"), || self.sheet().starts_with(wanted));
            self.press_in_sheet("OK");
            self.until(|| self.sheet().is_empty());
        }
        expect(
            "and the answer has it replaced",
            js(&self.site, "said"),
            "\"c\u{fffd}d\"",
        );
    }

    fn half_download(&self) {
        js(
            &self.site,
            "(save.href=URL.createObjectURL(new Blob(['x'])),save.download='a\\ud800b.txt',1)",
        );
        self.click(&self.site, "save");
        self.wait("a file name has it replaced", || {
            files().iter().any(|name| name == "a\u{fffd}b.txt")
        });
    }

    /// The way that is left when macOS can't ask a page about unsaved changes.
    fn closed_without_macos(&self) {
        self.main(|_| super::clipboard::write("mine"));
        let tab = self.open_tab();
        tab.open("/grab");
        self.main(|_| private::forget_leaving());
        self.close_tab(&self.tab_ids()[1]);
        self.wait("a page nobody used closes at once", || {
            self.tab_ids().len() == 1
        });
        expect(
            "and gets no click for it",
            self.main(|_| super::clipboard::read()),
            "mine",
        );
        let tab = self.open_tab();
        tab.open("/grab");
        tab.click(&tab.site, "text");
        self.main(|_| private::forget_leaving());
        self.key("w", 13, true);
        self.wait("one that was used asks", || {
            self.sheet().starts_with("Leave this page?")
        });
        sleep(Duration::from_millis(500));
        expect(
            "without opening a window",
            self.tab_ids().len().to_string(),
            "2",
        );
        self.press_in_sheet("Leave");
        self.wait("and goes", || self.tab_ids().len() == 1);
    }
}
