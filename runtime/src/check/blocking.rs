//! Blocking, with a small list, damaged files, and a program that stands in for islnd.

use std::{
    env, fs,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering::SeqCst},
        mpsc::channel,
    },
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use islnd_core::{AppRecord, Current, Filters};
use tauri::LogicalSize;

use super::{
    check,
    driver::{Driver, js},
    expect,
    restart::stored,
};

pub const RULES: &str = include_str!("../../tests/fixtures/rules.json");
const RULES_WITHOUT_ID: &str = include_str!("../../tests/fixtures/rules-without-id.json");
const BLOCKS_ALL: &str = r#"[{"action":{"type":"block"},"trigger":{"url-filter":".*"}}]"#;
const QUESTION: &str = "Ads and trackers are blocked in this app If a page doesn't work, turn this \
                        off. The page then loads again, and you can turn it back on in islnd.";
const WITH_ADS: &str = "ad,needed block";
const WITHOUT_ADS: &str = "needed none";
const DAMAGED: [&str; 6] = [
    "cut",
    "damaged-middle",
    "damaged-end",
    "later-middle",
    "later-end",
    "later-blocked",
];

static STARTED: OnceLock<Instant> = OnceLock::new();
static CHECKED: AtomicU64 = AtomicU64::new(1);

/// The runs after `blocking` go on with its data. The lists they need are damaged here.
pub fn prepare(record: AppRecord) -> AppRecord {
    let _ = STARTED.set(Instant::now());
    let part = env::var("ISLND_CHECK_ONLY").unwrap_or_default();
    let part = part.replace('_', "-");
    if !DAMAGED.contains(&&*part) {
        return record;
    }
    let file = file_of(&part);
    let mut bytes = fs::read(&file).unwrap();
    let size = bytes.len();
    match &*part {
        "cut" => bytes.truncate(size / 2),
        "later-blocked" => {}
        // Zeros where the compiled rules start, after their source, make a page hang. Other damage
        // makes it crash.
        "damaged-middle" | "later-middle" => {
            let start = many_rules().len();
            bytes[start..start + (size - start) / 40].fill(0);
        }
        _ => bytes[size * 95 / 100..].fill(0xff),
    }
    fs::write(file, bytes).unwrap();
    let _ = fs::remove_file(calls_file());
    let is_later = part.starts_with("later");
    name_lists(&[if is_later { "rules" } else { &part }]);
    AppRecord {
        blocking_asked: record.blocking_asked + 1,
        ..record
    }
}

fn filters() -> Filters {
    Filters::new(&crate::paths())
}

fn file_of(list: &str) -> PathBuf {
    let files = fs::read_dir(filters().compiled()).unwrap();
    let mut files = files.map(|file| file.unwrap().path());
    let is_it = |file: &PathBuf| file.to_string_lossy().ends_with(&format!("-{list}"));
    files.find(is_it).expect("a compiled list")
}

pub fn name_lists(names: &[&str]) {
    let lists = names.iter().map(ToString::to_string).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let checked = now.as_secs() + CHECKED.fetch_add(1, SeqCst);
    let current = Current {
        schema: 1,
        checked,
        lists,
        hashes: Default::default(),
    };
    filters().save(&current).unwrap();
}

/// Where the stand-in for islnd writes down how it was started.
fn calls_file() -> PathBuf {
    PathBuf::from(env::var_os("ISLND_PROGRAM").unwrap()).with_extension("calls")
}

pub fn calls() -> String {
    fs::read_to_string(calls_file()).unwrap_or_default()
}

/// The small list and many more hosts, so that a damaged part is more than a few bytes.
fn many_rules() -> String {
    let hosts = (0..3000).map(|n| {
        format!(
            "{{\"action\":{{\"type\":\"block\"}},\"trigger\":{{\"url-filter\":\"^https?://ads{n}\\\\.test/\"}}}},"
        )
    });
    RULES.replacen('[', &format!("[{}", hosts.collect::<String>()), 1)
}

impl Driver {
    pub fn compile(&self, name: &'static str, json: String) {
        let (send, receive) = channel();
        self.main(move |_| {
            islnd_rules::compile(&filters().compiled(), name, &json, move |done| {
                let _ = send.send(done);
            });
        });
        let done = receive.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(done, Ok(()));
    }

    pub fn has_shield(&self) -> bool {
        js(
            &self.toolbar,
            "document.querySelector('[data-command=ask_about_blocking]').hidden",
        ) == "false"
    }

    fn seen(&self) -> String {
        js(&self.site, "seen()")
    }

    fn reload(&self) {
        js(&self.site, "(document.title='Old',1)");
        self.click_command("reload");
        self.until(|| js(&self.site, "document.title+document.readyState") == "Adscomplete");
    }

    pub fn blocking(&self) {
        self.open("/ads");
        expect("without lists the page has ads", self.seen(), WITH_ADS);
        check("and there is no shield", !self.has_shield(), "");
        self.compile("rules", RULES.to_owned());
        self.compile("other", RULES_WITHOUT_ID.to_owned());
        for name in DAMAGED {
            let blocks_all = name == "later-blocked";
            let json = if blocks_all {
                BLOCKS_ALL.to_owned()
            } else {
                many_rules()
            };
            self.compile(name, json);
        }
        name_lists(&["rules"]);
        self.wait("lists that arrive show the shield", || self.has_shield());
        expect("the page stays as it is", self.seen(), WITH_ADS);
        self.reload();
        expect("until it loads again", self.seen(), WITHOUT_ADS);

        self.click(&self.site, "blank");
        self.wait("a tab from a link is covered", || {
            self.tab_ids().len() == 2 && self.front().seen() == WITHOUT_ADS
        });
        self.click(&self.front().site, "sized");
        self.wait("and a pop-up", || {
            self.popups().len() == 1 && self.popups()[0].seen() == WITHOUT_ADS
        });
        self.tidy();

        name_lists(&["other", "rules"]);
        sleep(Duration::from_millis(500));
        name_lists(&["rules"]);
        sleep(Duration::from_millis(500));
        self.reload();
        expect(
            "a list that stays while another goes still works",
            self.seen(),
            WITHOUT_ADS,
        );
        let held = self.main(|_| crate::blocking::lists().len());
        expect("and is there once", held.to_string(), "1");
        name_lists(&["nothing"]);
        sleep(Duration::from_millis(500));
        self.reload();
        check(
            "lists that don't open change nothing",
            self.has_shield(),
            "",
        );
        expect("in the pages either", self.seen(), WITHOUT_ADS);
        name_lists(&["rules"]);
        sleep(Duration::from_millis(500));

        self.shield();
        self.turned_off();
        self.fits();
        self.unsaved_work();
    }

    fn shield(&self) {
        let named = "(b=>[b.ariaLabel,b.title,b.localName].join('|'))(document.querySelector('[data-command=ask_about_blocking]'))";
        let label = "Ads and trackers are blocked";
        expect(
            "the shield says what it is",
            js(&self.toolbar, named),
            &format!("{label}|{label}|button"),
        );
        self.focus_site();
        let mut trail = Vec::new();
        for _ in 0..12 {
            self.key("\t", 48, false);
            if self.focus() == "toolbar" {
                trail.push(js(&self.toolbar, "document.activeElement.dataset.command"));
            }
        }
        let trail = trail.join(" ");
        let in_order = trail.contains("new_tab ask_about_blocking open_in_browser");
        check("the Tab key reaches it", in_order, trail);
        self.press_command("ask_about_blocking");
        self.wait("the keyboard opens its question", || {
            self.sheet() == QUESTION
        });
        self.key("\u{1b}", 53, false);
        self.wait("Escape keeps blocking", || self.sheet().is_empty());
        self.click_command("ask_about_blocking");
        self.wait("so does the mouse", || self.sheet() == QUESTION);
        self.key("\r", 36, false);
        self.wait("and Return keeps blocking", || self.sheet().is_empty());
        check("the shield stays", self.has_shield(), "");
        expect("nothing is noted", self.refusal(), "None");
    }

    fn refusal(&self) -> String {
        format!("{:?}", self.state().1.blocking_refused)
    }

    pub fn turn_off(&self) {
        self.click_command("ask_about_blocking");
        self.until(|| self.sheet() == QUESTION);
        self.press_in_sheet("Turn Off for This App");
    }

    fn turned_off(&self) {
        self.turn_off();
        self.wait("turned off, the page loads with its ads", || {
            self.seen() == WITH_ADS
        });
        check("the shield goes", !self.has_shield(), "");
        expect(
            "it is noted at once",
            self.refusal(),
            &format!("Some({})", stored().1.blocking_asked),
        );
        expect(
            "the keyboard goes to the next button",
            format!(
                "{} {}",
                self.focus(),
                js(&self.toolbar, "document.activeElement.dataset.command")
            ),
            "toolbar open_in_browser",
        );
        self.change_record(|record| record.unread_count = !record.unread_count);
        sleep(Duration::from_millis(500));
        check(
            "another setting doesn't bring it back",
            !self.has_shield(),
            "",
        );
        self.ask_again();
        self.wait("turned on in islnd, it is back", || self.has_shield());
        self.reload();
        expect("and blocks", self.seen(), WITHOUT_ADS);
        self.change_record(|record| record.blocking = false);
        self.wait("off in islnd, it goes", || !self.has_shield());
        self.change_record(|record| record.blocking = true);
        self.wait("and comes back", || self.has_shield());
    }

    pub fn ask_again(&self) {
        self.change_record(|record| record.blocking_asked += 1);
    }

    /// With everything the row can hold, at the smallest size.
    fn fits(&self) {
        let port = js(&self.site, "location.port");
        self.window
            .set_size(LogicalSize::new(640.0, 320.0))
            .unwrap();
        let fits = "[innerWidth,byId('site').hidden,download.hidden,byId('host').offsetWidth>20,\
            [...document.querySelectorAll('header button, #host, #download')].filter(e=>e.offsetWidth&&!e.closest('.tab'))\
            .every((e,i,all)=>{const r=e.getBoundingClientRect(),n=all[i+1]?.getBoundingClientRect();return r.left>=0&&r.right<=innerWidth&&(!n||e.contains(all[i+1])||r.right<=n.left)})].join(' ')";
        for tabs in [1, 2] {
            if tabs == 2 {
                self.open_tab();
            }
            let front = self.front();
            js(
                &front.site,
                &format!(
                    "(location.href='http://a-rather-long-name.of-a-site.test:{port}/tabs',1)"
                ),
            );
            self.until(|| {
                js(&front.site, "location.hostname+document.title").ends_with("testTabs")
            });
            js(
                &front.site,
                "(save.href='/file?name=a-rather-long-name-of-a-file.txt&wait=1',1)",
            );
            front.click(&front.site, "save");
            self.until(|| js(&self.toolbar, "byId('show-download').hidden") == "false");
            check("the shield is there", self.has_shield(), "");
            expect(
                &format!("the row holds all at the smallest size, tabs: {tabs}"),
                js(&self.toolbar, fits),
                "640 false false true true",
            );
        }
        self.tidy();
        self.keeps_its_name(&port);
        self.window
            .set_size(LogicalSize::new(640.0, 440.0))
            .unwrap();
    }

    /// Beside the host of another site, with many tabs.
    fn keeps_its_name(&self, port: &str) {
        self.window
            .set_size(LogicalSize::new(1000.0, 440.0))
            .unwrap();
        for _ in 0..5 {
            self.open_tab();
        }
        let front = self.front();
        js(
            &front.site,
            &format!("(location.href='http://accounts.of-a-site.test:{port}/tabs',1)"),
        );
        let shown = "[byId('host').textContent,byId('host').scrollWidth<=byId('host').clientWidth,\
            document.querySelector('[data-active] [role=tab]').offsetWidth>=80].join(' ')";
        self.wait("the tab in front keeps room for its name", || {
            js(&self.toolbar, shown).trim() == "accounts.of-a-site.test true true"
        });
        self.tidy();
    }

    fn unsaved_work(&self) {
        let tab = self.unsaved_tab();
        self.turn_off();
        self.wait("unsaved work is still asked about", || {
            self.sheet().starts_with("Leave this page?")
        });
        self.press_in_sheet("Stay");
        self.until(|| self.sheet().is_empty());
        expect("and stays", js(&tab.site, "field.value"), "a");
        check("without the shield", !self.has_shield(), "");
        self.close_tab(&self.tab_ids()[1]);
        self.press_in_sheet("Leave");
        self.until(|| self.tab_ids().len() == 1);
        self.open("/");
    }

    /// Follows `blocking` with the same data.
    pub fn still_off(&self) {
        self.open("/ads");
        expect("still off after a restart", self.seen(), WITH_ADS);
        check("without the shield", !self.has_shield(), "");
        self.ask_again();
        self.wait("until it is turned on in islnd", || self.has_shield());
        expect("islnd isn't started", calls(), "");
        self.open("/");
    }

    fn opened_without(&self, limit: u64) {
        let took = STARTED.get().unwrap().elapsed();
        check(
            &format!("the first page is there within {limit} s"),
            took < Duration::from_secs(limit),
            format!("{took:?}"),
        );
        check("without the shield", !self.has_shield(), "");
        self.wait("and asks islnd for new lists", || !calls().is_empty());
        self.open("/ads");
        expect("pages load", self.seen(), WITH_ADS);
        name_lists(&["nothing"]);
        sleep(Duration::from_millis(500));
        expect("islnd is asked once", calls(), "--update-filters\n");
        name_lists(&["rules"]);
        self.wait("new lists are used", || self.has_shield());
        self.reload();
        expect("and block", self.seen(), WITHOUT_ADS);
        self.open("/");
    }

    pub fn cut(&self) {
        self.opened_without(2);
    }

    pub fn damaged(&self) {
        self.opened_without(8);
    }

    /// The lists turn bad while the app is open, and the next page would get a program of its own.
    pub fn damaged_later(&self, list: &str) {
        let port = js(&self.site, "location.port");
        self.wait("blocking works at first", || self.has_shield());
        name_lists(&[list]);
        sleep(Duration::from_millis(500));
        let started = Instant::now();
        js(
            &self.site,
            &format!("(location.href='http://fine.test:{port}/ads',1)"),
        );
        let arrived = self.until(|| js(&self.site, "location.hostname") == "fine.test")
            || self.until(|| js(&self.site, "location.hostname") == "fine.test");
        check(
            "a page that didn't arrive loads without the rules",
            arrived,
            format!("{:?}", started.elapsed()),
        );
        check("and the shield goes", !self.has_shield(), "");
        expect("islnd is asked", calls(), "--update-filters\n");
        self.click_command("home");
        self.until(|| self.title().starts_with("Home"));
    }

    pub fn signing_in_blocking(&self) {
        self.compile("rules", RULES.to_owned());
        self.compile("without-id", RULES_WITHOUT_ID.to_owned());
        name_lists(&["rules"]);
        self.wait("blocking is on", || self.has_shield());
        self.signing_in();
        check("and stays on", self.has_shield(), "");
        name_lists(&["without-id"]);
        sleep(Duration::from_millis(500));
        let port = js(&self.site, "location.port");
        for (tabs, how, shop) in [
            (true, "with tabs", "new-shop.test"),
            (false, "without tabs", "newer-shop.test"),
        ] {
            self.set_tabs(tabs);
            self.go_to(&format!("http://{shop}:{port}/shop"), "Shop");
            self.click(&self.site, "popup");
            self.click(&self.site, "unsized");
            self.click(&self.site, "redirect");
            sleep(Duration::from_millis(1500));
            expect(
                &format!("without its rule signing in fails {how}"),
                format!(
                    "{}, {} tabs, {} pop-ups",
                    js(
                        &self.site,
                        "document.title+' '+state.textContent+' '+typeof signIn"
                    ),
                    self.tab_ids().len(),
                    self.popups().len()
                ),
                "Shop signed out undefined, 1 tabs, 0 pop-ups",
            );
        }
        self.set_tabs(true);
    }
}
