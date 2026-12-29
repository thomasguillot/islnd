use std::{
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread::sleep,
    time::Duration,
};

use objc2::{
    ClassType,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};

use super::{
    driver::{Driver, js, replace_method},
    expect,
};

static STILL: AtomicBool = AtomicBool::new(false);

const MOVING: &str = "tabs.getAnimations({subtree:true}).length";

impl Driver {
    /// Pretends that "Reduce motion" is switched on while the app runs. The Mac's own setting
    /// stays as it is.
    pub fn still(&self) {
        self.main(|_| replace_setting());
        self.set_still(false);
        self.open("/two");
        self.open_tab().open("/words");
        let slides = |number: &str| {
            js(
                &self.toolbar,
                &format!(
                    "(window.slides=[],new MutationObserver(()=>slides.push({MOVING})).observe(tabs,{{subtree:true,attributes:true,attributeFilter:['data-active']}}),1)"
                ),
            );
            self.key(number, 18, true);
            sleep(Duration::from_millis(400));
            js(&self.toolbar, "Math.max(...slides)")
        };
        expect("the pill slides", slides("1"), "1");
        self.set_still(true);
        expect(
            "the setting applies while the app runs",
            self.is_still(),
            "true",
        );
        expect("and the pill is there at once", slides("2"), "0");
        self.key("f", 3, true);
        let moving = "document.getAnimations().length+' '+[...document.querySelectorAll('*')].filter(e=>parseFloat(getComputedStyle(e).transitionDuration)).length";
        expect("so is the field", js(&self.toolbar, moving), "0 0");
        self.key("\u{1b}", 53, false);
        let port = js(&self.site, "location.port");
        js(
            &self.front().site,
            &format!("(location.href='http://127.0.0.1:{port}/slow',1)"),
        );
        sleep(Duration::from_millis(1000));
        let line = "(l=>[l.hidden,l.offsetWidth===innerWidth,getComputedStyle(l).transform].join(' '))(document.getElementById('line'))";
        expect(
            "loading shows as a whole line that keeps still",
            js(&self.toolbar, line),
            "false true none",
        );
        self.set_still(false);
        expect("and back again", self.is_still(), "false");
        self.tidy();
    }

    fn is_still(&self) -> String {
        js(&self.toolbar, "document.body.matches('.still')")
    }

    fn set_still(&self, still: bool) {
        STILL.store(still, SeqCst);
        self.main(|_| {
            let center = NSWorkspace::sharedWorkspace().notificationCenter();
            unsafe {
                let name = NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification;
                center.postNotificationName_object(name, None);
            }
        });
        sleep(Duration::from_millis(300));
    }
}

fn replace_setting() {
    unsafe extern "C-unwind" fn setting(_: *const AnyObject, _: Sel) -> bool {
        STILL.load(SeqCst)
    }
    let selector = sel!(accessibilityDisplayShouldReduceMotion);
    unsafe { replace_method(NSWorkspace::class(), selector, setting as *const ()) };
}
