//! What pages must not be able to do through the ways they can reach the app.

use std::{thread::sleep, time::Duration};

use super::{
    check,
    driver::{Driver, js},
    expect,
};
use crate::{links, site};

impl Driver {
    pub fn hostile(&self) {
        self.no_free_click();
        self.junk();
        self.outlived();
    }

    /// The page's own title, read without running anything in it, as that counts as a click.
    fn quiet_title(&self) -> String {
        self.native(|view| unsafe { view.title() }.map_or_else(String::new, |t| t.to_string()))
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

    fn go(&self, path: &str) {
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
}
