use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::Duration,
};

use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSString, NSUserDefaults};

use crate::private;

use super::{
    OPENED, check,
    driver::{Driver, js, main_thread},
    expect, opened,
};

impl Driver {
    pub fn downloads(&self) {
        self.open("/tabs");
        self.same_name_twice();
        self.data_of_its_own();
        self.new_tab_download();
        self.failures();
        for is_named in [true, false] {
            super::log(&format!("the web engine names the frame: {is_named}"));
            self.main(move |_| private::name_frames(is_named));
            for file in files() {
                fs::remove_file(folder().join(file)).unwrap();
            }
            self.started_by_the_page();
            self.started_by_another_site();
        }
        self.main(|_| private::name_frames(true));
        self.allowed_for_another_site();
        self.open("/tabs");
        self.several();
        self.upload();
    }

    /// Clicks on the page itself, which then does this.
    fn press(&self, act: &str) {
        js(&self.site, &format!("(act=()=>{{{act}}},1)"));
        self.click(&self.site, "press");
    }

    fn saves(&self, name: &str, file: &str) {
        self.wait(name, || files().iter().any(|saved| saved == file));
        expect("without a question", self.sheet(), "");
    }

    /// Mail and documents often send a file through another of their hosts.
    fn started_by_the_page(&self) {
        self.open("/doors");
        for (act, file, name) in [
            (
                "inFrame('mail.txt')",
                "mail.txt",
                "a file from another host, in a frame of the page",
            ),
            (
                "tell(own,'link','own.txt')",
                "own.txt",
                "one that a frame of the page's own site links to",
            ),
            (
                "tell(own,'self','own-self.txt')",
                "own-self.txt",
                "one that such a frame goes to",
            ),
            (
                "inTab(file('tab.txt'))",
                "tab.txt",
                "one from another host, in a new tab",
            ),
            (
                "byForm('form.txt')",
                "form.txt",
                "one that a form asks for in a frame",
            ),
            (
                "location='/file?name=here.txt'",
                "here.txt",
                "one in place of the page",
            ),
            (
                "open('').location='/file?name=window.txt'",
                "window.txt",
                "one of the page's own in an empty window",
            ),
            (
                "open('').location=file('window-2.txt')",
                "window-2.txt",
                "one from another host in an empty window",
            ),
        ] {
            self.press(act);
            self.saves(name, file);
        }
        self.tidy();
        self.press("inTab(`${elsewhere}/hop?/file?name=hop.txt`)");
        self.saves("one that the page in a new tab goes on to", "hop.txt");
        self.close_tab(&self.tab_ids()[1]);
        self.until(|| self.tab_ids().len() == 1);
    }

    fn started_by_another_site(&self) {
        for what in [
            "link", "self", "nested", "top", "tab", "noopener", "window", "inside", "form",
            "formtab", "toplink", "replace",
        ] {
            self.open("/doors");
            let file = format!("evil-{what}.txt");
            self.press(&format!("setTimeout(tell,300,other,'{what}','{file}')"));
            self.wait(
                &format!("a click on the page is none for another site's frame: {what}"),
                || self.asking().sheet() == "Allow localhost to download files?",
            );
            self.asking().press_in_sheet("Don't Allow");
            self.until(|| self.asking().sheet().is_empty());
            self.tidy();
            self.wait("Don't Allow leaves the page as it was", || {
                self.sheet().is_empty() && self.tab_ids().len() == 1 && self.title() == "Doors"
            });
            check(
                "and nothing is saved",
                !files().contains(&file),
                files().join(", "),
            );
            self.click_command("reload");
            sleep(Duration::from_millis(500));
        }
    }

    /// The small window with a question, or else the main one.
    fn asking(&self) -> Self {
        let mut windows = self.popups().into_iter();
        let asking = windows.find(|window| !window.sheet().is_empty());
        asking.unwrap_or_else(|| self.clone())
    }

    fn allowed_for_another_site(&self) {
        self.open("/doors");
        self.press("setTimeout(tell,300,other,'link','evil.txt')");
        self.until(|| !self.sheet().is_empty());
        self.press_when_ready("Allow");
        self.wait("Allow saves it", || {
            files().contains(&"evil.txt".to_owned())
        });
        js(&self.site, "(inFrame('after.txt'),1)");
        self.saves("and the page still has its click", "after.txt");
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
        self.wait("the file is marked while it loads", || {
            fs::read_dir(folder()).unwrap().flatten().any(|entry| {
                let path = entry.path();
                let hidden = entry.file_name().to_string_lossy().starts_with(".islnd-");
                hidden && quarantine(&path).contains("Islnd Check")
            })
        });
        self.click(&self.site, "save");
        self.wait("twice at once", || self.line() == "Downloading same 2.txt");
        self.expect_files("both are saved", "same 2.txt, same 3.txt, same.txt");
        self.wait("the row says that too", || {
            self.line() == "Saved same 2.txt [Show]"
        });
        self.click(&self.site, "save");
        self.expect_files(
            "a third skips the taken name",
            "same 2.txt, same 3.txt, same 4.txt, same.txt",
        );
        let texts = ["same.txt", "same 2.txt", "same 3.txt"]
            .map(|name| fs::read_to_string(folder().join(name)).unwrap());
        expect(
            "nothing was overwritten",
            texts.join(" "),
            "abcdef abcdef mine",
        );
        let flag = quarantine(&folder().join("same.txt"));
        check(
            "the file is in quarantine",
            flag.contains("Islnd Check"),
            flag,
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

    fn expect_files(&self, name: &str, wanted: &str) {
        self.until(|| files().join(", ") == wanted);
        expect(name, files().join(", "), wanted);
    }

    fn data_of_its_own(&self) {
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
        self.main(|_| {
            let left = folder().join(".islnd-left.download");
            fs::write(&left, "half").unwrap();
            let paths = [left, folder().join("same.txt")]
                .map(|path| NSString::from_str(&path.to_string_lossy()));
            unsafe {
                NSUserDefaults::standardUserDefaults().setObject_forKey(
                    Some(&NSArray::from_retained_slice(&paths)),
                    &NSString::from_str(crate::downloads::UNFINISHED),
                );
            }
            crate::downloads::tidy();
        });
        check(
            "what a crash left goes at the next start, and nothing else",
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
        self.click(&self.site, "file");
        let opened = self.until(|| self.panel_open());
        check("a file field opens the panel", opened, "");
        self.cancel_panel();
    }
}

impl Driver {
    fn panel_open(&self) -> bool {
        self.main(|_| {
            NSApplication::sharedApplication(main_thread())
                .modalWindow()
                .is_some()
        })
    }

    fn cancel_panel(&self) {
        self.main(|_| NSApplication::sharedApplication(main_thread()).abortModal());
        self.until(|| !self.panel_open());
    }
}

fn quarantine(file: &Path) -> String {
    let output = Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn folder() -> PathBuf {
    env::var_os("ISLND_DOWNLOADS").unwrap().into()
}

pub fn files() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
