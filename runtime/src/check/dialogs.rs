use std::{thread::sleep, time::Duration};

use super::{
    check,
    driver::{Driver, js},
    expect,
};

impl Driver {
    pub fn dialogs(&self) {
        self.open("/tabs");
        self.answers();
        self.long_text();
        self.too_many();
        self.other_tabs();
        self.frames();
    }

    fn answers(&self) {
        self.click(&self.site, "confirm");
        self.wait("confirm() asks", || self.sheet() == "127.0.0.1 asks Sure?");
        self.key("\r", 36, false);
        self.wait("Return is OK", || {
            js(&self.site, "answers.join()") == "true"
        });
        self.click(&self.site, "confirm");
        self.wait("it asks again", || !self.sheet().is_empty());
        self.key("\u{1b}", 53, false);
        self.wait("Escape is Cancel", || {
            js(&self.site, "answers.join()") == "true,false"
        });
        self.click(&self.site, "prompt");
        self.wait("prompt() asks", || self.sheet().contains("Name?"));
        self.key("K", 40, false);
        self.key("\r", 36, false);
        self.wait("and gives back what was typed", || {
            js(&self.site, "answers.at(-1)") == "K"
        });
        self.click(&self.site, "prompt");
        self.wait("prompt() asks again", || self.sheet().contains("Name?"));
        self.press_in_sheet("Cancel");
        self.wait("Cancel gives nothing", || {
            js(&self.site, "String(answers.at(-1))") == "null"
        });
        js(&self.site, "(answers.length=0,1)");
    }

    fn long_text(&self) {
        js(
            &self.site,
            "(document.getElementById('prompt').onclick=()=>answers.push(prompt('Read all of this.\\n'.repeat(300),'yes')),1)",
        );
        self.click(&self.site, "prompt");
        self.wait("a long question comes up", || !self.sheet().is_empty());
        let height = self.main(|window| {
            window
                .attachedSheet()
                .map_or(0.0, |sheet| sheet.frame().size.height)
        });
        check("and leaves its buttons in reach", height < 500.0, height);
        self.hold("long-question");
        self.press_in_sheet("OK");
        self.wait("with a field below it", || {
            js(&self.site, "answers.at(-1)") == "yes"
        });
        js(&self.site, "(answers.length=0,1)");
        self.click_command("reload");
        sleep(Duration::from_millis(800));
    }

    fn too_many(&self) {
        self.click(&self.site, "ask");
        for number in 1..=4 {
            let wanted = format!("127.0.0.1 says Number {number}");
            self.wait(&format!("alert {number}"), || {
                self.sheet().starts_with(&wanted)
            });
            let offered = self.has_button("Don't let this page ask again");
            expect(
                &format!("offer to stop at {number}"),
                offered.to_string(),
                &(number > 3).to_string(),
            );
            if number > 3 {
                self.press_in_sheet("Don't let this page ask again");
            }
            self.press_in_sheet("OK");
        }
        self.wait("the rest stays away", || {
            js(&self.site, "answers.length") == "8"
        });
        self.click(&self.site, "confirm");
        self.wait("so do new ones", || js(&self.site, "answers.length") == "9");
        self.click_command("reload");
        sleep(Duration::from_millis(800));
        self.click(&self.site, "confirm");
        self.wait("until the person reloads", || !self.sheet().is_empty());
        self.press_in_sheet("OK");
        sleep(Duration::from_millis(500));
    }

    fn has_button(&self, title: &'static str) -> bool {
        self.main(move |window| {
            let view = window.attachedSheet().and_then(|sheet| sheet.contentView());
            view.is_some_and(|view| super::driver::has_button(&view, title))
        })
    }

    fn other_tabs(&self) {
        js(
            &self.site,
            "(setTimeout(()=>answers.push(confirm('From behind?')),1500),1)",
        );
        let tab = self.open_tab();
        sleep(Duration::from_millis(2500));
        expect("a tab behind waits to ask", self.sheet(), "");
        expect("the tab in front works", js(&tab.site, "1+1"), "2");
        js(
            &self.toolbar,
            "(__TAURI_INTERNALS__.invoke('select_tab',{id:1}),1)",
        );
        self.wait("it asks once shown", || {
            self.sheet().contains("From behind?")
        });
        self.click_at(
            &self.toolbar,
            "document.querySelectorAll('[role=tab]')[1]",
            0.0,
        );
        self.wait("another tab can be chosen meanwhile", || {
            self.sheet().is_empty() && self.front_title().starts_with("Home")
        });
        self.click_at(&self.toolbar, "document.querySelector('[role=tab]')", 0.0);
        self.wait("and the question comes back", || {
            self.sheet().contains("From behind?")
        });
        self.press_in_sheet("OK");
        self.wait("with its answer", || {
            js(&self.site, "answers.at(-1)") == "true"
        });
        js(&tab.site, "(setTimeout(()=>confirm('Never seen'),300),1)");
        sleep(Duration::from_millis(900));
        self.close_tab(&self.tab_ids()[1]);
        self.wait("a tab with a question waiting can close", || {
            self.tab_ids().len() == 1
        });
    }

    fn frames(&self) {
        js(
            &self.site,
            "(()=>{const f=document.createElement('iframe');f.sandbox='allow-scripts allow-modals';f.srcdoc='<script>confirm(\"Boxed\")<\\/script>';document.body.append(f);return 1})()",
        );
        self.until(|| !self.sheet().is_empty());
        let sheet = self.sheet();
        check(
            "a frame without a host is not given the page's name",
            sheet.starts_with("An embedded page asks") || sheet.is_empty(),
            sheet,
        );
        self.press_in_sheet("OK");
        sleep(Duration::from_millis(500));
        self.click(&self.site, "confirm");
        self.wait("the app can quit with a question open", || {
            !self.sheet().is_empty()
        });
    }
}
