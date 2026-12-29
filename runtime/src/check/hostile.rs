//! What pages must not be able to do through the ways they can reach the app.

use std::{thread::sleep, time::Duration};

use super::{
    check,
    driver::{Driver, js},
    expect,
};

impl Driver {
    pub fn hostile(&self) {
        self.junk();
        self.outlived();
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
