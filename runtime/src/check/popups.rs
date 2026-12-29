use std::{thread::sleep, time::Duration};

use super::{
    check,
    driver::{Driver, js},
    expect,
};

impl Driver {
    pub fn small_windows(&self) {
        self.open("/tabs");
        self.sign_in();
        self.written_by_opener();
        self.limits();
        self.other_site();
        self.without_opener();
        self.long_host();
    }

    fn long_host(&self) {
        self.open("/tabs");
        let port = js(&self.site, "location.port");
        js(
            &self.site,
            &format!(
                "(sized.onclick=()=>{{window.popup=window.open('http://accounts.google.com.signin-verify.test:{port}/child','','width=320,height=240')}},1)"
            ),
        );
        self.click(&self.site, "sized");
        self.until(|| self.popups().len() == 1 && self.popups()[0].title() == "Child");
        let popup = self.popups()[0].clone();
        self.wait("a small window shows the end of its host", || {
            let title = window_title(&popup);
            title.starts_with('…') && title.ends_with(".signin-verify.test")
        });
        popup.main(|window| {
            window.setContentSize(objc2_foundation::NSSize::new(600.0, 240.0));
        });
        self.wait("and all of it once there is room", || {
            window_title(&popup) == "accounts.google.com.signin-verify.test"
        });
        self.tidy();
    }

    fn without_opener(&self) {
        let opener = self.open_tab();
        opener.open("/tabs");
        opener.click(&opener.site, "blank");
        self.until(|| self.tab_ids().len() == 3 && self.front().title() == "Child");
        let tab = self.front();
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 2);
        js(
            &tab.site,
            "(window.a='',__TAURI_INTERNALS__.invoke('home').then(()=>a='ALLOWED',e=>a='refused '+e),1)",
        );
        sleep(Duration::from_millis(800));
        let answer = js(&tab.site, "a+' '+document.title+' '+opener");
        check(
            "a tab outlives its opener, still without commands",
            answer.ends_with("Child null") && !answer.contains("ALLOWED"),
            answer,
        );
        self.tidy();
    }

    fn sign_in(&self) {
        self.click(&self.site, "sized");
        self.wait("a sized window is a pop-up", || {
            self.popups().len() == 1 && self.popups()[0].title() == "accounts.example.com"
        });
        let popup = self.popups()[0].clone();
        let headers = js(&popup.site, "headers.referer+' '+headers['sec-fetch-site']");
        check(
            "it carries the request context",
            headers.ends_with("/tabs same-origin"),
            headers,
        );
        js(
            &popup.site,
            "(window.a='',__TAURI_INTERNALS__.invoke('home').then(()=>a='ALLOWED',e=>a=String(e)),1)",
        );
        self.until(|| !js(&popup.site, "a").is_empty());
        let answer = js(&popup.site, "a");
        check(
            "it can't call commands",
            answer.contains("not allowed"),
            answer,
        );
        js(&popup.site, "(document.cookie='from=popup',1)");
        let cookie = js(&self.site, "document.cookie");
        check("it shares the login", cookie.contains("from=popup"), cookie);
        self.hold("popup");

        js(&popup.site, "(window.x=window.open('/child'),1)");
        sleep(Duration::from_millis(500));
        expect(
            "it opens nothing by itself",
            format!("{} {}", self.tab_ids().len(), self.popups().len()),
            "1 1",
        );
        popup.click(&popup.site, "link");
        self.wait("a link in it opens a tab in the main window", || {
            self.tab_ids().len() == 2 && self.front().title() == "Child"
        });
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 1);

        popup.watch();
        popup.click(&popup.site, "done");
        self.wait("it closes itself", || self.popups().is_empty());
        expect(
            "after reporting back",
            js(&self.site, "messages.join()+' '+popup.closed"),
            "hello,signed in true",
        );
        self.until(|| self.still_alive() == 0);
        expect("and is freed", self.still_alive().to_string(), "0");
        expect("one window is left", self.app_windows().to_string(), "1");
    }

    fn app_windows(&self) -> usize {
        self.main(|_| {
            let app = objc2_app_kit::NSApplication::sharedApplication(super::driver::main_thread());
            app.windows()
                .iter()
                .filter(|window| window.isVisible())
                .count()
        })
    }

    fn written_by_opener(&self) {
        let mut kept = 0;
        for _ in 0..3 {
            self.click(&self.site, "empty");
            self.until(|| self.popups().len() == 1);
            sleep(Duration::from_millis(500));
            let popup = self.popups()[0].clone();
            let text = js(
                &popup.site,
                "document.getElementById('written')?.textContent",
            );
            let title = window_title(&popup);
            popup.main(|window| window.performClose(None));
            self.until(|| self.popups().is_empty());
            let told = js(&self.site, "popup.closed") == "true";
            kept += usize::from(text == "Written by the opener" && title == "127.0.0.1" && told);
        }
        expect(
            "what the opener writes stays, named after the opener's site, every time",
            kept.to_string(),
            "3",
        );
        js(
            &self.site,
            "(empty.onclick=()=>{window.popup=window.open()},1)",
        );
        self.click(&self.site, "empty");
        self.wait("an empty window says it has no site", || {
            self.popups().len() == 1 && window_title(&self.popups()[0]) == "about:blank"
        });
        self.tidy();
    }

    fn limits(&self) {
        for _ in 0..7 {
            self.click(&self.site, "sized");
            sleep(Duration::from_millis(500));
        }
        expect("five pop-ups at most", self.popups().len().to_string(), "5");
        expect(
            "the sixth is refused",
            js(&self.site, "String(popup)"),
            "null",
        );
        self.tidy();
    }

    fn other_site(&self) {
        let port = js(&self.site, "location.port");
        let shown = "document.getElementById('site').hidden+' '+document.getElementById('insecure').hidden+' '+document.getElementById('host').textContent";
        expect(
            "the app's own site is quiet",
            js(&self.toolbar, shown),
            "true true ",
        );
        for (host, wanted) in [
            ("localhost", "false true localhost"),
            ("islnd-check.test", "false true islnd-check.test"),
        ] {
            js(
                &self.site,
                &format!("(location.href='http://{host}:{port}/two',1)"),
            );
            self.wait(&format!("{host} is named"), || {
                js(&self.site, "location.hostname+document.readyState") == format!("{host}complete")
                    && js(&self.toolbar, shown) == wanted
            });
        }
        js(
            &self.site,
            "(document.title='A very long title. '.repeat(40),1)",
        );
        sleep(Duration::from_millis(400));
        self.wait("a long title arrives", || {
            self.front_title().starts_with("A very long title.")
        });
        let fits = "(()=>{const h=document.getElementById('host'),r=h.getBoundingClientRect();return h.scrollWidth<=h.clientWidth&&r.right<innerWidth&&r.width>20})()";
        expect(
            "a long title leaves room for it",
            js(&self.toolbar, fits),
            "true",
        );
        self.hold("other-site");
        js(
            &self.site,
            &format!("(location.href='http://localhost:{port}/slow',1)"),
        );
        sleep(Duration::from_millis(1200));
        expect(
            "a page still loading can't lend its name to the one on screen",
            js(&self.toolbar, shown),
            "false true islnd-check.test",
        );
        let line = "(l=>l.hidden+' '+l.offsetHeight+' '+(getComputedStyle(l).backgroundColor===getComputedStyle(document.getElementById('site')).color))(document.getElementById('line'))";
        expect(
            "a line shows it is loading",
            js(&self.toolbar, line),
            "false 2 true",
        );
        self.click_command("home");
        self.wait("and it goes away at home", || {
            js(&self.toolbar, shown) == "true true "
        });
        self.wait("so does the line", || {
            js(&self.toolbar, line).starts_with("true")
        });
    }
}

fn window_title(popup: &Driver) -> String {
    popup.main(|window| window.title().to_string())
}
