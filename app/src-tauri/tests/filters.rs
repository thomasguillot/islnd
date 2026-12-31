use std::{
    cell::RefCell,
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    os::unix::fs::MetadataExt,
    path::Path,
    process::{Command, ExitStatus},
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use islnd_app::{Outcome, Problem, update, update_within};
use islnd_core::{AppRecord, Current, Filters, IconSource, Paths, Store};
use islnd_filters::{Limits, Problem as ListProblem, SIGN_IN, Source, convert};
use islnd_rules::look_up;
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};
use tempfile::TempDir;
use url::Url;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 24 * 60 * 60;
const OLD: u64 = 202_601_010_000;
const NEWER: u64 = 202_602_010_000;

#[derive(Default)]
struct Served {
    lists: HashMap<String, String>,
    asked: Vec<String>,
    delay: Duration,
}

struct Server {
    base: String,
    served: Arc<Mutex<Served>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let served: Arc<Mutex<Served>> = Arc::default();
        let shared = served.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let head: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                let path = head[0].split(' ').nth(1).unwrap().to_owned();
                let (body, delay) = {
                    let mut served = shared.lock().unwrap();
                    served.asked.push(path.clone());
                    (served.lists.get(&path).cloned(), served.delay)
                };
                thread::sleep(delay);
                let answer = match body {
                    Some(body) => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    ),
                    None => "HTTP/1.1 404 No\r\nContent-Length: 0\r\n\r\n".to_owned(),
                };
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        Self { base, served }
    }

    fn with_lists() -> Self {
        let server = Self::new();
        server.publish("easylist", OLD, "||ads.test^\n##.banner");
        server.publish("easyprivacy", OLD, "||tracker.test^");
        server
    }

    fn publish(&self, name: &str, version: u64, rules: &str) {
        let title = if name == "easylist" {
            "EasyList"
        } else {
            "EasyPrivacy"
        };
        let padding = "! padding\n".repeat(20_000);
        let list = format!(
            "[Adblock Plus 2.0]\n! Version: {version}\n! Title: {title}\n{rules}\n{padding}"
        );
        let mut served = self.served.lock().unwrap();
        served.lists.insert(format!("/{name}.txt"), list);
    }

    fn sources(&self) -> Vec<Source> {
        [("easylist", "EasyList"), ("easyprivacy", "EasyPrivacy")]
            .map(|(name, title)| Source {
                name,
                title,
                url: Url::parse(&format!("{}/{name}.txt", self.base)).unwrap(),
            })
            .to_vec()
    }

    // The names of the parts of what is published now, however names are made.
    fn ids(&self) -> Vec<String> {
        let served = self.served.lock().unwrap();
        let sources = self.sources();
        let lists: Vec<_> = sources
            .iter()
            .map(|source| {
                let text = served.lists[&format!("/{}.txt", source.name)].as_str();
                let version = text.lines().find_map(|l| l.strip_prefix("! Version: "));
                (source, version.unwrap().parse().unwrap(), text)
            })
            .collect();
        let parts = convert(&lists, SIGN_IN).unwrap();
        parts.into_iter().map(|part| part.id).collect()
    }

    fn asked(&self) -> usize {
        self.served.lock().unwrap().asked.len()
    }
}

// A compiled file's name and what changes when it is written again.
type Written = (String, u64, i64, i64);

struct Data {
    dir: TempDir,
    filters: Filters,
}

impl Data {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let filters = Filters::new(&paths(dir.path()));
        Self { dir, filters }
    }

    fn files(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.filters.folder.join(folder)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn compiled(&self) -> Vec<Written> {
        let folder = self.filters.compiled();
        let written = |name: String| {
            let file = fs::metadata(folder.join(&name)).unwrap();
            (name, file.ino(), file.mtime(), file.mtime_nsec())
        };
        self.files("compiled").into_iter().map(written).collect()
    }

    fn holds_only(&self, ids: &[String]) -> bool {
        let files = self.files("compiled");
        files.len() == ids.len() && ids.iter().all(|id| files.iter().any(|f| f.ends_with(id)))
    }

    fn refresh(&self, server: &Server, now: u64) -> Outcome {
        self.refresh_from(&server.sources(), now)
    }

    fn refresh_from(&self, sources: &[Source], now: u64) -> Outcome {
        wait(|then| update(&self.filters, sources, now, then))
    }

    fn opens(&self, id: &str) -> bool {
        wait(|then| {
            look_up(&self.filters.compiled(), id, move |list| {
                then(list.is_some())
            })
        })
    }

    fn lists(&self) -> Vec<String> {
        self.filters.current().unwrap().lists
    }
}

fn paths(data: &Path) -> Paths {
    Paths {
        data: data.to_owned(),
        apps: data.join("Applications"),
    }
}

fn turn() {
    let until = NSDate::dateWithTimeIntervalSinceNow(0.01);
    NSRunLoop::currentRunLoop().runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &until);
}

fn wait<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
    let slot = Rc::new(RefCell::new(None));
    let filled = slot.clone();
    start(Box::new(move |value| *filled.borrow_mut() = Some(value)));
    let started = Instant::now();
    loop {
        if let Some(value) = slot.borrow_mut().take() {
            return value;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "no answer");
        turn();
    }
}

fn a_first_run_compiles_every_part() {
    let (server, data) = (Server::with_lists(), Data::new());
    assert_eq!(data.refresh(&server, NOW), Outcome::Updated);
    let current = data.filters.current().unwrap();
    assert_eq!((current.checked, &current.lists), (NOW, &server.ids()));
    assert!(current.lists.iter().all(|id| data.opens(id)));
    assert!(
        data.holds_only(&current.lists),
        "{:?}",
        data.files("compiled")
    );
    assert_eq!(data.files("new"), [""; 0]);
    assert_eq!(data.filters.tried(), Some(NOW));
    assert!(data.filters.lock().unwrap().is_some());
}

fn the_same_versions_only_note_the_check() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = data.compiled();
    assert_eq!(data.refresh(&server, NOW + 8 * DAY), Outcome::Current);
    assert_eq!(server.asked(), 4);
    let current = data.filters.current().unwrap();
    assert_eq!(
        (current.checked, current.lists),
        (NOW + 8 * DAY, server.ids())
    );
    assert_eq!(data.compiled(), before);
}

fn a_damaged_file_is_compiled_again() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let whole = data.compiled()[1].clone();
    let file = data.filters.compiled().join(&data.files("compiled")[0]);
    fs::write(file, "no rules").unwrap();
    assert_eq!(data.refresh(&server, NOW + 8 * DAY), Outcome::Updated);
    assert!(data.lists().iter().all(|id| data.opens(id)));
    // An app may be using it.
    assert_eq!(data.compiled()[1], whole);
}

// An app that can't open a part starts a refresh well before the week is over.
fn a_part_that_no_longer_opens_is_made_again_within_the_week() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let later = NOW + 2 * 60 * 60;
    assert_eq!(data.refresh(&server, later), Outcome::Current);
    assert_eq!(server.asked(), 2);
    assert_eq!(data.filters.tried(), Some(NOW));

    let compiled = data.filters.compiled();
    let files = data.files("compiled");
    fs::write(compiled.join(&files[0]), "no rules").unwrap();
    assert_eq!(data.refresh(&server, NOW + 60), Outcome::Current);
    assert_eq!(server.asked(), 2);
    assert_eq!(data.refresh(&server, later), Outcome::Updated);
    assert!(data.lists().iter().all(|id| data.opens(id)));

    fs::remove_file(compiled.join(&files[1])).unwrap();
    assert_eq!(data.refresh(&server, later + 2 * 60 * 60), Outcome::Updated);
    assert!(data.lists().iter().all(|id| data.opens(id)));
}

fn hashed(current: &Current) -> Vec<&String> {
    current.hashes.keys().collect()
}

// Such a file can still open, and stop every page from loading.
fn a_file_with_a_byte_changed_is_made_again() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let current = data.filters.current().unwrap();
    assert_eq!(hashed(&current), current.lists.iter().collect::<Vec<_>>());
    let file = data.filters.compiled().join(&data.files("compiled")[0]);
    let other = data.compiled()[1].clone();
    let mut now = NOW;
    let places: [fn(usize) -> usize; 2] = [|length| length / 2, |length| length - 10];
    for (round, place) in places.into_iter().enumerate() {
        let mut bytes = fs::read(&file).unwrap();
        let at = place(bytes.len());
        bytes[at] ^= 1;
        fs::write(&file, &bytes).unwrap();
        let lately = data.filters.tried().unwrap() + 60;
        assert_eq!(data.refresh(&server, lately), Outcome::Current);
        now += 2 * 60 * 60;
        assert_eq!(data.refresh(&server, now), Outcome::Updated);
        assert_eq!(server.asked(), 4 + 2 * round);
        assert_ne!(fs::read(&file).unwrap(), bytes);
        assert!(data.lists().iter().all(|id| data.opens(id)));
        // An app may be using the other one.
        assert_eq!(data.compiled()[1], other);
        now += 2 * 60 * 60;
        assert_eq!(data.refresh(&server, now), Outcome::Current);
        assert_eq!(server.asked(), 4 + 2 * round);
    }
}

// As current.json was before. Nothing says whether such files are whole.
fn lists_saved_without_hashes_are_made_again_once() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = data.compiled();
    let old = Current {
        hashes: Default::default(),
        ..data.filters.current().unwrap()
    };
    data.filters.save(&old).unwrap();
    let later = NOW + 2 * 60 * 60;
    assert_eq!(data.refresh(&server, later), Outcome::Updated);
    assert_eq!(server.asked(), 4);
    assert!(
        data.compiled()
            .iter()
            .zip(&before)
            .all(|(new, old)| new != old)
    );
    let current = data.filters.current().unwrap();
    assert_eq!(hashed(&current), current.lists.iter().collect::<Vec<_>>());
    assert_eq!(data.refresh(&server, later + 2 * 60 * 60), Outcome::Current);
    assert_eq!(server.asked(), 4);
}

fn new_versions_replace_the_old_ones() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = data.compiled();
    server.publish("easylist", NEWER, "||ads.test^\n@@||ads.test/needed.js");
    assert_eq!(data.refresh(&server, NOW + 8 * DAY), Outcome::Updated);
    assert_eq!(data.lists(), server.ids());
    assert!(data.lists()[0].starts_with(&format!("easylist-{NEWER}-")));
    assert!(data.lists().iter().all(|id| data.opens(id)));
    assert!(
        data.holds_only(&server.ids()),
        "{:?}",
        data.files("compiled")
    );
    for file in data.compiled() {
        if let Some(old) = before.iter().find(|old| old.0 == file.0) {
            assert_eq!(&file, old);
        }
    }
}

fn kept(data: &Data) -> (Option<Current>, Vec<Written>) {
    (data.filters.current(), data.compiled())
}

fn a_list_that_fails_changes_nothing() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = kept(&data);
    server.publish("easylist", NEWER, "||ads.test^");
    server
        .served
        .lock()
        .unwrap()
        .lists
        .remove("/easyprivacy.txt");
    let later = NOW + 8 * DAY;
    assert_eq!(
        data.refresh(&server, later),
        Outcome::Failed(Problem::List(ListProblem::Status(404)))
    );
    assert_eq!(kept(&data), before);
    assert_eq!(data.filters.tried(), Some(later));
    assert!(data.filters.lock().unwrap().is_some());
}

// As on a full disk, after the new files have been moved in.
fn a_save_that_fails_leaves_no_new_files() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = kept(&data);
    server.publish("easylist", NEWER, "||ads.test^");
    server.publish("easyprivacy", NEWER, "||tracker.test^");
    let current = data.filters.folder.join("current.json");
    let locked = |flag: &str| {
        let mut chflags = Command::new("/usr/bin/chflags");
        assert!(chflags.arg(flag).arg(&current).status().unwrap().success());
    };
    locked("uchg");
    let outcome = data.refresh(&server, NOW + 8 * DAY);
    locked("nouchg");
    assert!(
        matches!(outcome, Outcome::Failed(Problem::NotSaved(_))),
        "{outcome:?}"
    );
    assert_eq!(kept(&data), before);
}

fn files_no_list_names_go_when_a_run_fails() {
    let (server, data) = (Server::new(), Data::new());
    let compiled = data.filters.compiled();
    fs::create_dir_all(&compiled).unwrap();
    fs::write(compiled.join("ContentRuleList-left-over"), "x").unwrap();
    assert!(matches!(data.refresh(&server, NOW), Outcome::Failed(_)));
    assert_eq!(data.files("compiled"), [""; 0]);
}

// What a program that was killed while writing current.json or the last try leaves.
fn temporary_files_are_cleared() {
    let (server, data) = (Server::with_lists(), Data::new());
    fs::create_dir_all(&data.filters.folder).unwrap();
    fs::write(data.filters.folder.join(".tmpAb12Cd"), "half").unwrap();
    assert_eq!(data.refresh(&server, NOW), Outcome::Updated);
    assert_eq!(
        data.files(""),
        ["compiled", "current.json", "lock", "tried"]
    );
}

fn an_older_list_is_refused() {
    let (server, data) = (Server::with_lists(), Data::new());
    server.publish("easylist", NEWER, "||ads.test^");
    data.refresh(&server, NOW);
    server.publish("easylist", OLD, "||ads.test^");
    assert_eq!(
        data.refresh(&server, NOW + 8 * DAY),
        Outcome::Failed(Problem::List(ListProblem::Older))
    );
}

fn a_part_that_does_not_compile_changes_nothing() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = kept(&data);
    server.publish("easylist", NEWER, "||ads.test^");
    server.publish("easyprivacy", NEWER, "||tracker.test^");
    let name = data.files("compiled")[1].replace(&data.lists()[1], &server.ids()[1]);
    let outcome = wait(|then| {
        update(&data.filters, &server.sources(), NOW + 8 * DAY, then);
        // WebKit can't put its file where a folder with something in it is.
        let in_the_way = data.filters.folder.join("new").join(name);
        fs::create_dir_all(in_the_way.join("full")).unwrap();
    });
    assert!(
        matches!(outcome, Outcome::Failed(Problem::NotCompiled(_))),
        "{outcome:?}"
    );
    assert_eq!(kept(&data), before);
    assert_eq!(data.files("new"), [""; 0]);
    assert_eq!(data.filters.tried(), Some(NOW + 8 * DAY));
}

// As on a full disk, where WebKit can report success for a file that is cut short.
fn a_part_that_does_not_open_changes_nothing() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    let before = kept(&data);
    server.publish("easylist", NEWER, "||ads.test^");
    let many: String = (0..5000).map(|n| format!("||site{n}.test^\n")).collect();
    server.publish("easyprivacy", NEWER, &many);
    let outcome = Rc::new(RefCell::new(None));
    let told = outcome.clone();
    update(
        &data.filters,
        &server.sources(),
        NOW + 8 * DAY,
        move |end| {
            *told.borrow_mut() = Some(end);
        },
    );
    let staged = data.filters.folder.join("new");
    let mut damaged = false;
    let started = Instant::now();
    while outcome.borrow().is_none() {
        assert!(started.elapsed() < Duration::from_secs(30), "no answer");
        turn();
        if let Some(first) = data.files("new").iter().find(|f| f.contains("easylist"))
            && !damaged
        {
            fs::remove_file(staged.join(first)).unwrap();
            fs::write(staged.join(first), "cut short").unwrap();
            damaged = true;
        }
    }
    assert!(damaged);
    let outcome = outcome.take().unwrap();
    assert!(
        matches!(outcome, Outcome::Failed(Problem::NotCompiled(_))),
        "{outcome:?}"
    );
    assert_eq!(kept(&data), before);
    assert_eq!(data.files("new"), [""; 0]);
    assert!(data.lists().iter().all(|id| data.opens(id)));
}

fn a_download_over_the_limit_fails() {
    let (server, data) = (Server::with_lists(), Data::new());
    let limits = Limits {
        time: Duration::from_secs(10),
        bytes: 1000,
    };
    let outcome = wait(|then| {
        update_within(&data.filters, &server.sources(), &limits, NOW, then);
    });
    assert_eq!(
        outcome,
        Outcome::Failed(Problem::List(ListProblem::TooLarge))
    );
    assert_eq!(data.filters.current(), None);
}

fn nothing_to_download_saves_nothing() {
    let data = Data::new();
    assert!(matches!(data.refresh_from(&[], NOW), Outcome::Failed(_)));
    assert_eq!(data.filters.current(), None);
}

fn only_one_refreshes_at_a_time() {
    let (server, data) = (Server::with_lists(), Data::new());
    let second = Rc::new(RefCell::new(None));
    let first = wait(|then| {
        update(&data.filters, &server.sources(), NOW, then);
        let told = second.clone();
        update(&data.filters, &server.sources(), NOW, move |outcome| {
            *told.borrow_mut() = Some(outcome);
        });
    });
    assert_eq!(second.take(), Some(Outcome::Busy));
    assert_eq!(first, Outcome::Updated);
    assert_eq!(server.asked(), 2);
}

fn one_that_is_no_longer_due_does_nothing() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    assert_eq!(data.refresh(&server, NOW + 60), Outcome::Current);
    assert_eq!(server.asked(), 2);
    assert_eq!(data.filters.tried(), Some(NOW));
    assert_eq!(data.filters.current().unwrap().checked, NOW);
}

fn a_run_that_was_killed_is_cleared_up() {
    let (server, data) = (Server::with_lists(), Data::new());
    data.refresh(&server, NOW);
    server.publish("easylist", NEWER, "||ads.test^");
    // As it is after compiling and moving one file, before current.json.
    let file = data.files("compiled")[0].clone();
    let moved = file.replace(&data.lists()[0], &server.ids()[0]);
    let compiled = data.filters.compiled();
    fs::copy(compiled.join(&file), compiled.join(&moved)).unwrap();
    fs::create_dir_all(data.filters.folder.join("new")).unwrap();
    fs::write(data.filters.folder.join("new").join(&moved), "half").unwrap();
    assert_eq!(data.refresh(&server, NOW + 8 * DAY), Outcome::Updated);
    assert_eq!(data.lists(), server.ids());
    assert!(data.lists().iter().all(|id| data.opens(id)));
    assert!(
        data.holds_only(&server.ids()),
        "{:?}",
        data.files("compiled")
    );
    assert_eq!(data.files("new"), [""; 0]);
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn an_app(data: &Data) {
    let url = Url::parse("https://example.com/").unwrap();
    let record = AppRecord::new("Blocks", url, IconSource::Preset("gmail".to_owned())).unwrap();
    Store::new(&paths(data.dir.path())).save(&record).unwrap();
}

// The built program, with test folders. `meanwhile` is asked while it runs.
fn program(data: &Data, server: &Server, meanwhile: impl Fn(i32)) -> ExitStatus {
    let mut child = Command::new(env!("CARGO_BIN_EXE_islnd"))
        .arg("--update-filters")
        .env("ISLND_DATA", data.dir.path())
        .env("ISLND_FILTERS", &server.base)
        .env_remove("ISLND_APPS")
        .spawn()
        .unwrap();
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if started.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            panic!("islnd --update-filters didn't end");
        }
        meanwhile(child.id() as i32);
        turn();
    }
}

fn the_program_refreshes_without_a_window() {
    let (server, data) = (Server::with_lists(), Data::new());
    an_app(&data);
    server.served.lock().unwrap().delay = Duration::from_millis(500);
    // A window needs an app that macOS knows, and only such an app is in the Dock.
    let shown = |process| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process);
        let policy = app.map(|app| app.activationPolicy());
        assert!(
            policy.is_none_or(|p| p == NSApplicationActivationPolicy::Prohibited),
            "{policy:?}"
        );
    };
    // islnd being open doesn't keep it from refreshing.
    let open = fs::File::create(data.dir.path().join("islnd.lock")).unwrap();
    open.lock().unwrap();
    let before = now();
    assert_eq!(program(&data, &server, shown).code(), Some(0));
    let current = data.filters.current().unwrap();
    assert!(current.checked >= before);
    assert_eq!(current.lists, server.ids());
    assert!(current.lists.iter().all(|id| data.opens(id)));
    assert_eq!(server.asked(), 2);

    assert_eq!(program(&data, &server, |_| {}).code(), Some(0));
    assert_eq!(server.asked(), 2);
}

fn the_program_makes_a_damaged_part_again() {
    let (server, data) = (Server::with_lists(), Data::new());
    an_app(&data);
    assert_eq!(program(&data, &server, |_| {}).code(), Some(0));
    data.filters.note_try(now() - 2 * 60 * 60).unwrap();
    let file = data.filters.compiled().join(&data.files("compiled")[0]);
    fs::write(file, "no rules").unwrap();
    assert_eq!(program(&data, &server, |_| {}).code(), Some(0));
    assert_eq!(server.asked(), 4);
    assert!(data.lists().iter().all(|id| data.opens(id)));
}

// As when WebKit never answers: the program ends itself, and its turn with it.
fn the_program_ends_when_its_time_is_up() {
    let (server, data) = (Server::with_lists(), Data::new());
    an_app(&data);
    server.served.lock().unwrap().delay = Duration::from_secs(8);
    let started = Instant::now();
    let status = Command::new(env!("CARGO_BIN_EXE_islnd"))
        .arg("--update-filters")
        .env("ISLND_DATA", data.dir.path())
        .env("ISLND_FILTERS", &server.base)
        .env("ISLND_FILTERS_SECONDS", "1")
        .env_remove("ISLND_APPS")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(started.elapsed() < Duration::from_secs(6));
    assert!(data.filters.lock().unwrap().is_some());
    assert_eq!(data.filters.current(), None);
}

fn the_program_leaves_at_once_when_no_app_blocks() {
    let (server, data) = (Server::with_lists(), Data::new());
    assert_eq!(program(&data, &server, |_| {}).code(), Some(0));
    assert_eq!(server.asked(), 0);
    assert_eq!(data.filters.tried(), None);
}

fn the_program_leaves_it_to_whoever_is_at_it() {
    let (server, data) = (Server::with_lists(), Data::new());
    an_app(&data);
    let _turn = data.filters.lock().unwrap().unwrap();
    assert_eq!(program(&data, &server, |_| {}).code(), Some(0));
    assert_eq!(server.asked(), 0);
}

fn the_program_leaves_the_real_lists_alone_in_test_folders() {
    let data = Data::new();
    an_app(&data);
    // Held, so that nothing could be fetched either way.
    let _turn = data.filters.lock().unwrap().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_islnd"))
        .arg("--update-filters")
        .env("ISLND_DATA", data.dir.path())
        .env_remove("ISLND_FILTERS")
        .env_remove("ISLND_APPS")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("ISLND_FILTERS"), "{said:?}");
    assert_eq!(said.lines().count(), 1, "{said:?}");
}

fn the_program_says_when_it_failed() {
    let (server, data) = (Server::new(), Data::new());
    an_app(&data);
    assert_eq!(program(&data, &server, |_| {}).code(), Some(1));
    assert_eq!(server.asked(), 1);
    assert_eq!(data.filters.current(), None);
}

fn the_program_says_in_one_line_why_it_refused_a_list() {
    let slow: String = (0..9_000).map(|n| format!("/a{n}*b*c.js\n")).collect();
    let odd = "||a.test/$domain=xn--\u{e9}$script,domain=a.test\n".repeat(20_000);
    let large = "||ads.test^\n".repeat(1_000_000);
    for (rules, why) in [
        (slow, "take WebKit too long"),
        (odd, "take WebKit too long"),
        (large, "too large"),
    ] {
        let (server, data) = (Server::with_lists(), Data::new());
        an_app(&data);
        server.publish("easylist", NEWER, &rules);
        let output = Command::new(env!("CARGO_BIN_EXE_islnd"))
            .arg("--update-filters")
            .env("ISLND_DATA", data.dir.path())
            .env("ISLND_FILTERS", &server.base)
            .env_remove("ISLND_APPS")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(said.contains(why), "{said:?}");
        assert_eq!(said.lines().count(), 1, "{said:?}");
        assert_eq!(data.filters.current(), None);
    }
}

// WebKit answers on the main thread, which the usual test runner doesn't give a test.
fn main() {
    let tests: [(&str, fn()); 27] = [
        (
            "a first run compiles every part",
            a_first_run_compiles_every_part,
        ),
        (
            "the same versions only note the check",
            the_same_versions_only_note_the_check,
        ),
        (
            "a damaged file is compiled again",
            a_damaged_file_is_compiled_again,
        ),
        (
            "a part that no longer opens is made again",
            a_part_that_no_longer_opens_is_made_again_within_the_week,
        ),
        (
            "a file with a byte changed is made again",
            a_file_with_a_byte_changed_is_made_again,
        ),
        (
            "lists saved without hashes are made again once",
            lists_saved_without_hashes_are_made_again_once,
        ),
        (
            "new versions replace the old ones",
            new_versions_replace_the_old_ones,
        ),
        (
            "a list that fails changes nothing",
            a_list_that_fails_changes_nothing,
        ),
        (
            "a save that fails leaves no new files",
            a_save_that_fails_leaves_no_new_files,
        ),
        (
            "files no list names go when a run fails",
            files_no_list_names_go_when_a_run_fails,
        ),
        ("temporary files are cleared", temporary_files_are_cleared),
        ("an older list is refused", an_older_list_is_refused),
        (
            "a part that does not compile changes nothing",
            a_part_that_does_not_compile_changes_nothing,
        ),
        (
            "a part that does not open changes nothing",
            a_part_that_does_not_open_changes_nothing,
        ),
        (
            "a download over the limit fails",
            a_download_over_the_limit_fails,
        ),
        (
            "nothing to download saves nothing",
            nothing_to_download_saves_nothing,
        ),
        ("only one refreshes at a time", only_one_refreshes_at_a_time),
        (
            "one that is no longer due does nothing",
            one_that_is_no_longer_due_does_nothing,
        ),
        (
            "a run that was killed is cleared up",
            a_run_that_was_killed_is_cleared_up,
        ),
        (
            "the program refreshes without a window",
            the_program_refreshes_without_a_window,
        ),
        (
            "the program makes a damaged part again",
            the_program_makes_a_damaged_part_again,
        ),
        (
            "the program ends when its time is up",
            the_program_ends_when_its_time_is_up,
        ),
        (
            "the program leaves at once when no app blocks",
            the_program_leaves_at_once_when_no_app_blocks,
        ),
        (
            "the program leaves it to whoever is at it",
            the_program_leaves_it_to_whoever_is_at_it,
        ),
        (
            "the program leaves the real lists alone in test folders",
            the_program_leaves_the_real_lists_alone_in_test_folders,
        ),
        (
            "the program says when it failed",
            the_program_says_when_it_failed,
        ),
        (
            "the program says in one line why it refused a list",
            the_program_says_in_one_line_why_it_refused_a_list,
        ),
    ];
    let wanted = env::args().nth(1).filter(|arg| !arg.starts_with('-'));
    for (name, test) in tests {
        if wanted.as_ref().is_none_or(|wanted| name.contains(wanted)) {
            test();
            println!("test {name} ... ok");
        }
    }
}
