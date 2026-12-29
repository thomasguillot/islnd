use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio, exit},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use dispatch2::{DispatchQueue, MainThreadBound};
use islnd_core::{Current, Filters, Paths, wants_filters};
use islnd_filters::{Limits, Part, SIGN_IN, Source, check, convert, fetch, sources};
use islnd_rules::{compile, look_up};
use objc2::MainThreadMarker;
use objc2_foundation::NSRunLoop;
use tauri::{AppHandle, Manager, Runtime};
use thiserror::Error;
#[cfg(debug_assertions)]
use url::Url;

const UPDATE: &str = "--update-filters";
const LONGEST_RUN: Duration = Duration::from_secs(3 * 60);
const PAUSE: Duration = Duration::from_secs(60 * 60);
// Parts are compiled here first, so that a run that fails touches nothing in use.
const STAGING: &str = "new";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Updated,
    Current,
    Busy,
    Failed(Problem),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Problem {
    #[error(transparent)]
    List(#[from] islnd_filters::Problem),
    #[error("WebKit can't compile the rules: {0}")]
    NotCompiled(String),
    #[error("the lists can't be saved: {0}")]
    NotSaved(String),
}

struct Refresh {
    filters: Filters,
    now: u64,
    // Holds the lock until the refresh is over.
    turn: File,
    then: Box<dyn FnOnce(Outcome)>,
}

impl Refresh {
    fn staging(&self) -> PathBuf {
        self.filters.folder.join(STAGING)
    }

    fn start(self, sources: Vec<Source>, limits: Limits, mtm: MainThreadMarker) {
        if let Err(e) = discard(&self.staging()) {
            return self.end(not_saved(e));
        }
        if let Err(e) = self.filters.note_try(self.now) {
            return self.end(not_saved(e));
        }
        let before = self.filters.current().map(|current| current.lists);
        let now = self.now;
        let refresh = MainThreadBound::new(self, mtm);
        thread::spawn(move || {
            let parts = download(&sources, &limits, &before.unwrap_or_default(), now);
            DispatchQueue::main().exec_async(move || {
                let mtm = MainThreadMarker::new().expect("this is the main queue");
                let refresh = refresh.into_inner(mtm);
                match parts {
                    Ok(parts) => refresh.install(parts),
                    Err(e) => refresh.end(Outcome::Failed(e.into())),
                }
            });
        });
    }

    // A part's name changes with its content. So one that opens is left alone, as an app may be
    // using it.
    fn install(self, parts: Vec<Part>) {
        let ids: Vec<String> = parts.iter().map(|part| part.id.clone()).collect();
        not_open(
            self.filters.compiled(),
            ids.clone().into_iter(),
            Vec::new(),
            move |missing| {
                let listed = self.filters.current().is_some_and(|c| c.lists == ids);
                if missing.is_empty() {
                    let outcome = if listed {
                        Outcome::Current
                    } else {
                        Outcome::Updated
                    };
                    return self.save(ids, outcome);
                }
                let mut parts = parts;
                parts.retain(|part| missing.contains(&part.id));
                self.compile(parts.into_iter(), ids, missing);
            },
        );
    }

    fn compile(self, mut parts: std::vec::IntoIter<Part>, ids: Vec<String>, staged: Vec<String>) {
        let Some(part) = parts.next() else {
            return self.check_and_place(ids, staged);
        };
        compile(
            &self.staging(),
            &part.id,
            &part.json,
            move |compiled| match compiled {
                Ok(()) => self.compile(parts, ids, staged),
                Err(e) => self.end(Outcome::Failed(Problem::NotCompiled(e))),
            },
        );
    }

    // On a full disk WebKit can report success for a file that is cut short, so each one has
    // to open before the old lists go.
    fn check_and_place(self, ids: Vec<String>, staged: Vec<String>) {
        not_open(
            self.staging(),
            staged.into_iter(),
            Vec::new(),
            move |damaged| {
                if !damaged.is_empty() {
                    let why = "a compiled part doesn't open".to_owned();
                    return self.end(Outcome::Failed(Problem::NotCompiled(why)));
                }
                match self.put_in_place() {
                    Ok(()) => self.save(ids, Outcome::Updated),
                    Err(e) => self.end(not_saved(e)),
                }
            },
        );
    }

    fn put_in_place(&self) -> io::Result<()> {
        let compiled = self.filters.compiled();
        fs::create_dir_all(&compiled)?;
        for file in fs::read_dir(self.staging())? {
            let file = file?;
            // current.json is flushed to disk, and what it names has to be there too.
            File::open(file.path())?.sync_all()?;
            fs::rename(file.path(), compiled.join(file.file_name()))?;
        }
        Ok(())
    }

    fn save(self, ids: Vec<String>, outcome: Outcome) {
        let current = Current {
            schema: 1,
            checked: self.now,
            lists: ids,
        };
        if let Err(e) = self.filters.save(&current) {
            return self.end(not_saved(e));
        }
        self.end(outcome);
    }

    // After a run that failed as much as after one that worked, as each set takes tens of MB.
    fn remove_unnamed(&self) {
        let named = match self.filters.current() {
            Some(current) => current.lists,
            None if !self.filters.folder.join("current.json").exists() => Vec::new(),
            // It may be a newer islnd's, so what it names isn't known.
            None => return,
        };
        remove_others(&self.filters.compiled(), &named);
    }

    fn end(self, outcome: Outcome) {
        self.remove_unnamed();
        if let Err(e) = discard(&self.staging()) {
            eprintln!("Couldn't clear up after the block lists: {e}");
        }
        drop(self.turn);
        (self.then)(outcome);
    }
}

pub fn update(
    filters: &Filters,
    sources: &[Source],
    now: u64,
    then: impl FnOnce(Outcome) + 'static,
) {
    update_within(filters, sources, &Limits::default(), now, then);
}

/// Only on the main thread, which `then` runs on too. It has to keep its run loop going.
pub fn update_within(
    filters: &Filters,
    sources: &[Source],
    limits: &Limits,
    now: u64,
    then: impl FnOnce(Outcome) + 'static,
) {
    let mtm = MainThreadMarker::new().expect("rules are compiled on the main thread");
    let turn = match filters.lock() {
        Ok(Some(turn)) => turn,
        Ok(None) => return then(Outcome::Busy),
        Err(e) => return then(not_saved(e)),
    };
    remove_temporary(&filters.folder);
    let refresh = Refresh {
        filters: Filters {
            folder: filters.folder.clone(),
        },
        now,
        turn,
        then: Box::new(then),
    };
    let (sources, limits) = (sources.to_vec(), *limits);
    // Asked with the lock held, as someone else may have refreshed while this one got here.
    if filters.is_due(now) {
        return refresh.start(sources, limits, mtm);
    }
    // Not due, but an app may have found a part that no longer opens.
    let Some(current) = filters.current().filter(|_| !filters.tried_lately(now)) else {
        return refresh.end(Outcome::Current);
    };
    not_open(
        filters.compiled(),
        current.lists.into_iter(),
        Vec::new(),
        move |damaged| {
            if damaged.is_empty() {
                refresh.end(Outcome::Current);
            } else {
                refresh.start(sources, limits, mtm);
            }
        },
    );
}

fn download(
    sources: &[Source],
    limits: &Limits,
    before: &[String],
    now: u64,
) -> Result<Vec<Part>, islnd_filters::Problem> {
    let mut lists = Vec::new();
    for source in sources {
        let text = fetch(source, limits)?;
        let version = check(source, &text, version_in(before, source.name), now)?;
        lists.push((source, version, text));
    }
    let lists: Vec<_> = lists
        .iter()
        .map(|(source, version, text)| (*source, *version, text.as_str()))
        .collect();
    convert(&lists, SIGN_IN)
}

fn version_in(ids: &[String], name: &str) -> Option<u64> {
    let of = |id: &String| {
        let rest = id.strip_prefix(name)?.strip_prefix('-')?;
        rest.split('-').next()?.parse().ok()
    };
    ids.iter().filter_map(of).max()
}

/// Gives the parts that are missing or damaged.
fn not_open(
    folder: PathBuf,
    mut ids: std::vec::IntoIter<String>,
    mut found: Vec<String>,
    then: impl FnOnce(Vec<String>) + 'static,
) {
    let Some(id) = ids.next() else {
        return then(found);
    };
    look_up(&folder.clone(), &id.clone(), move |list| {
        if list.is_none() {
            found.push(id);
        }
        not_open(folder, ids, found, then);
    });
}

fn discard(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// WebKit's file names end in the part's name.
fn remove_others(compiled: &Path, ids: &[String]) {
    let Ok(files) = fs::read_dir(compiled) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if !ids.iter().any(|id| name.ends_with(id.as_str()))
            && let Err(e) = fs::remove_file(file.path())
        {
            eprintln!("Couldn't remove old block lists: {e}");
        }
    }
}

// What a run that was killed while writing a file leaves. Only with the lock held.
fn remove_temporary(folder: &Path) {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    for file in files.filter(|file| file.file_name().to_string_lossy().starts_with(".tmp")) {
        if let Err(e) = fs::remove_file(file.path()) {
            eprintln!("Couldn't remove a temporary file of the block lists: {e}");
        }
    }
}

fn not_saved(e: impl std::fmt::Display) -> Outcome {
    Outcome::Failed(Problem::NotSaved(e.to_string()))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

// None for test folders without test lists, which must not reach the real ones.
fn lists() -> Option<Vec<Source>> {
    #[cfg(debug_assertions)]
    {
        let base = std::env::var("ISLND_FILTERS").ok();
        let lists = choose(std::env::var_os("ISLND_DATA").is_some(), base.as_deref());
        if lists.is_none() {
            eprintln!("Not refreshing the block lists: ISLND_DATA is set and ISLND_FILTERS isn't.");
        }
        lists
    }
    #[cfg(not(debug_assertions))]
    Some(sources().to_vec())
}

#[cfg(debug_assertions)]
fn choose(test_folders: bool, base: Option<&str>) -> Option<Vec<Source>> {
    match base {
        Some(base) => Some(lists_at(base).expect("ISLND_FILTERS must be http://127.0.0.1")),
        None => (!test_folders).then(|| sources().to_vec()),
    }
}

#[cfg(debug_assertions)]
fn lists_at(base: &str) -> Option<Vec<Source>> {
    let base = Url::parse(base).ok()?;
    if base.scheme() != "http" || base.host_str() != Some("127.0.0.1") {
        return None;
    }
    let local = |source: Source| {
        let url = base.join(&format!("{}.txt", source.name)).ok()?;
        Some(Source { url, ..source })
    };
    sources().into_iter().map(local).collect()
}

/// Refreshes the lists without a window and never returns, if that is what this process is for.
pub fn run_if_asked(paths: &Paths) {
    if std::env::args_os()
        .nth(1)
        .is_none_or(|first| first != UPDATE)
    {
        return;
    }
    let filters = Filters::new(paths);
    if !wants_filters(paths) {
        exit(0);
    }
    let Some(sources) = lists() else {
        exit(0);
    };
    thread::spawn(|| {
        thread::sleep(longest_run());
        eprintln!("The block lists weren't updated in time.");
        exit(1);
    });
    update(&filters, &sources, now(), |outcome| match outcome {
        Outcome::Failed(problem) => {
            log(&problem);
            exit(1);
        }
        _ => exit(0),
    });
    loop {
        NSRunLoop::currentRunLoop().run();
        // It comes back at once while nothing is waiting for it.
        thread::sleep(Duration::from_millis(10));
    }
}

struct Wake(Sender<()>);

/// What `check_soon` wakes from now on.
pub fn wakes<R: Runtime>(app: &impl Manager<R>) -> Receiver<()> {
    let (wake, woken) = mpsc::channel();
    app.manage(Wake(wake));
    woken
}

pub fn check_soon<R: Runtime>(app: &AppHandle<R>) {
    if let Some(wake) = app.try_state::<Wake>() {
        let _ = wake.0.send(());
    }
}

/// Starts islnd's program to refresh the lists: now, every hour and whenever it is woken. So
/// the window never waits for WebKit, and the memory it takes to compile is given back.
pub fn keep_fresh<R: Runtime>(app: &AppHandle<R>) {
    let woken = wakes(app);
    thread::spawn(move || match std::env::current_exe() {
        Ok(islnd) => every(PAUSE, &woken, || refresh_apart(&islnd)),
        Err(e) => eprintln!("The block lists can't be refreshed: {e}"),
    });
}

// Waiting for it means there is never a second one, and no zombie is left. It goes on by
// itself if islnd quits.
fn refresh_apart(islnd: &Path) {
    let status = Command::new(islnd)
        .arg(UPDATE)
        .stdin(Stdio::null())
        .status();
    if let Err(e) = status {
        eprintln!("The block lists can't be refreshed: {e}");
    }
}

fn every(pause: Duration, woken: &Receiver<()>, mut look: impl FnMut()) {
    loop {
        look();
        if let Err(RecvTimeoutError::Disconnected) = woken.recv_timeout(pause) {
            return;
        }
    }
}

fn longest_run() -> Duration {
    #[cfg(debug_assertions)]
    if let Ok(seconds) = std::env::var("ISLND_FILTERS_SECONDS")
        && let Ok(seconds) = seconds.parse()
    {
        return Duration::from_secs(seconds);
    }
    LONGEST_RUN
}

fn log(problem: &Problem) {
    eprintln!("The block lists weren't updated: {problem}");
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn test_folders_without_test_lists_fetch_nothing() {
        let urls = |lists: Option<Vec<Source>>| {
            lists.map(|lists| lists[0].url.host_str().unwrap().to_owned())
        };
        let local = Some("http://127.0.0.1:81");
        assert_eq!(urls(choose(true, None)), None);
        assert_eq!(urls(choose(true, local)), Some("127.0.0.1".to_owned()));
        assert_eq!(urls(choose(false, local)), Some("127.0.0.1".to_owned()));
        assert_eq!(urls(choose(false, None)), Some("easylist.to".to_owned()));
    }

    #[test]
    fn test_lists_are_only_taken_from_this_mac() {
        let urls = lists_at("http://127.0.0.1:81").unwrap();
        let urls: Vec<String> = urls.iter().map(|source| source.url.to_string()).collect();
        assert_eq!(
            urls,
            [
                "http://127.0.0.1:81/easylist.txt",
                "http://127.0.0.1:81/easyprivacy.txt"
            ]
        );
        for base in [
            "",
            "127.0.0.1:81",
            "https://127.0.0.1:81",
            "http://localhost:81",
            "http://127.0.0.1.example.com",
            "http://127.0.0.1@example.com",
            "http://example.com",
        ] {
            assert_eq!(lists_at(base), None, "{base}");
        }
    }

    fn looks(woken: Receiver<()>, pause: Duration) -> Receiver<()> {
        let (look, looked) = mpsc::channel();
        thread::spawn(move || {
            every(pause, &woken, || {
                let _ = look.send(());
            });
        });
        looked
    }

    #[test]
    fn it_looks_at_the_start_and_when_woken() {
        let (wake, woken) = mpsc::channel();
        let looked = looks(woken, Duration::from_secs(3600));
        let soon = Duration::from_secs(5);
        looked.recv_timeout(soon).unwrap();
        assert!(looked.recv_timeout(Duration::from_millis(50)).is_err());
        wake.send(()).unwrap();
        looked.recv_timeout(soon).unwrap();
        drop(wake);
        assert_eq!(
            looked.recv_timeout(soon),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    // Stands in for islnd's program, and notes when it starts, with what, and when it ends.
    fn program(folder: &Path, takes: &str) -> PathBuf {
        let program = folder.join("islnd");
        let log = folder.join("log");
        let script = format!(
            "#!/bin/sh\necho \"start $*\" >> '{0}'\nsleep {takes}\necho end >> '{0}'\n",
            log.display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        program
    }

    #[test]
    fn a_refresh_that_takes_long_is_waited_for_before_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let islnd = program(folder.path(), "0.5");
        let (wake, woken) = mpsc::channel();
        let keeper = thread::spawn(move || {
            every(Duration::from_secs(3600), &woken, || refresh_apart(&islnd));
        });
        // Apps made while the first one is still running.
        for _ in 0..3 {
            thread::sleep(Duration::from_millis(20));
            wake.send(()).unwrap();
        }
        drop(wake);
        keeper.join().unwrap();
        let log = fs::read_to_string(folder.path().join("log")).unwrap();
        let lines: Vec<&str> = log.lines().collect();
        assert!(lines.len() >= 4, "{log}");
        for run in lines.chunks(2) {
            assert_eq!(run, ["start --update-filters", "end"], "{log}");
        }
    }

    #[test]
    fn it_looks_again_after_a_while() {
        let (_wake, woken) = mpsc::channel();
        let looked = looks(woken, Duration::from_millis(10));
        for _ in 0..3 {
            looked.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    }
}
