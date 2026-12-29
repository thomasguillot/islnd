use std::{env, fs, path::PathBuf, process::Command, thread::sleep, time::Duration};

use super::{
    OPENED, check,
    driver::{Driver, js},
    expect, opened,
};

impl Driver {
    pub fn downloads(&self) {
        self.open("/tabs");
        self.same_name_twice();
        self.hostile_name();
        self.new_tab_download();
        self.failures();
        self.several();
        self.upload();
    }

    fn line(&self) -> String {
        js(
            &self.toolbar,
            "(d=>d.hidden?'':document.getElementById('download-status').textContent+(document.getElementById('show-download').hidden?'':' [Show]'))(document.getElementById('download'))",
        )
    }

    fn same_name_twice(&self) {
        fs::write(folder().join("same 3.txt"), "mine").unwrap();
        self.click(&self.site, "save");
        self.wait("the row says so", || self.line() == "Downloading same.txt");
        self.click(&self.site, "save");
        self.wait("twice at once", || self.line() == "Downloading same 2.txt");
        self.hold("downloading");
        self.wait("both are saved", || {
            files() == ["same 2.txt", "same 3.txt", "same.txt"]
        });
        self.wait("the row says that too", || {
            self.line() == "Saved same 2.txt [Show]"
        });
        self.click(&self.site, "save");
        self.wait("a third skips the taken name", || {
            files() == ["same 2.txt", "same 3.txt", "same 4.txt", "same.txt"]
        });
        let texts = ["same.txt", "same 2.txt", "same 3.txt"]
            .map(|name| fs::read_to_string(folder().join(name)).unwrap());
        expect(
            "nothing was overwritten",
            texts.join(" "),
            "abcdef abcdef mine",
        );
        let flag = Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(folder().join("same.txt"))
            .output()
            .unwrap();
        check(
            "the file is in quarantine",
            String::from_utf8_lossy(&flag.stdout).contains("Islnd Check"),
            String::from_utf8_lossy(&flag.stdout),
        );
        self.wait("the row names it", || {
            self.line().starts_with("Saved same 4.txt")
        });
        OPENED.lock().unwrap().clear();
        self.click_at(
            &self.toolbar,
            "document.getElementById('show-download')",
            0.0,
        );
        self.wait("Show goes to the file", || {
            opened().ends_with("/same%204.txt")
        });
    }

    fn hostile_name(&self) {
        let before = files().len();
        js(
            &self.site,
            "(document.getElementById('save').href='/file?name=..%2F..%2F.%2Fphoto%E2%80%AEgnp.command',1)",
        );
        self.click(&self.site, "save");
        self.wait("a hostile name is cleaned", || files().len() == before + 1);
        let name = files().into_iter().find(|name| name.contains("photo"));
        expect(
            "and stays in the folder",
            name.unwrap_or_default(),
            "_.._._photognp.command",
        );
        self.wait("the row shows its real type", || {
            self.line().ends_with("photognp.command [Show]")
        });
        self.click(&self.site, "data");
        self.wait("a page can save data of its own", || {
            files().contains(&"table.csv".to_owned())
        });
    }

    fn new_tab_download(&self) {
        self.click(&self.site, "attached");
        self.wait("a file in a new tab is saved without asking", || {
            files().contains(&"report.txt".to_owned())
        });
        self.wait("and its empty tab goes away", || self.tab_ids().len() == 1);
        expect("no question", self.sheet(), "");
    }

    fn failures(&self) {
        let before = files();
        for (query, name) in [
            ("name=cut.txt&cut=1", "a broken download"),
            ("name=gone.txt&status=404+Not+Found", "a missing file"),
        ] {
            js(
                &self.site,
                &format!("(document.getElementById('save').href='/file?{query}',1)"),
            );
            self.click(&self.site, "save");
            self.wait(&format!("{name} is reported"), || {
                self.line().starts_with("Couldn't download")
            });
        }
        check(
            "and leaves nothing behind",
            files() == before,
            files().join(", "),
        );
    }

    fn several(&self) {
        let before = files().len();
        self.click(&self.site, "many");
        self.wait("more than one per click asks", || {
            self.sheet() == "Allow 127.0.0.1 to download several files?"
        });
        sleep(Duration::from_millis(400));
        expect("after the first", (files().len() - before).to_string(), "1");
        sleep(Duration::from_millis(400));
        self.press_in_sheet("Allow");
        self.wait("Allow lets the rest through", || {
            files().len() == before + 4
        });
        js(&self.site, "(many.onclick(),1)");
        self.wait("and is remembered", || files().len() == before + 8);
        expect("without asking again", self.sheet(), "");
    }

    fn upload(&self) {
        let file = folder().join("same.txt");
        self.click(&self.site, "file");
        let opened = self.until(|| self.panel_open());
        check("a file field opens the panel", opened, "");
        self.cancel_panel();
        self.answer_panels_with(file);
        self.click(&self.site, "file");
        self.wait("the page gets the file", || {
            js(&self.site, "document.getElementById('file').files[0]?.name") == "same.txt"
        });
    }
}

fn folder() -> PathBuf {
    env::var_os("ISLND_DOWNLOADS").unwrap().into()
}

fn files() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
