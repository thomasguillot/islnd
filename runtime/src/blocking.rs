//! Has the web engine block ads and trackers, with the lists that islnd compiled.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
    thread,
    time::SystemTime,
};

use islnd_core::{AppRecord, Current, Filters, Paths};
use islnd_rules::{WKContentRuleList, look_up};
use objc2::rc::Retained;
use tauri::AppHandle;

use crate::{
    actions::{self, Action},
    border::guarded,
    later::later,
    pages, private,
    questions::{self, Question},
    row::{self, push_row},
    session, site,
    text::text,
    trial::{self, Verdict},
    watcher::watch,
    window,
};

pub type List = Retained<WKContentRuleList>;
type Then<T> = Box<dyn FnOnce(T)>;

const UPDATE: &str = "--update-filters";
/// How long the first page waits for the rules.
const PATIENCE: f64 = 1.0;
const FIRST_CHECK: f64 = 60.0;
const CHECK_EVERY: f64 = 60.0 * 60.0;
/// How long a page may take to arrive before the rules are suspected.
const SLOW_AFTER: f64 = 3.0;

struct Blocking {
    filters: Filters,
    on: bool,
    /// The record's `blocking_asked`, which a refusal is noted with.
    asked: u32,
    lists: Vec<List>,
    seen: Option<Current>,
    /// Counts the times the lists were looked for, so that a late answer changes nothing.
    turn: u32,
    has_called_islnd: bool,
}

thread_local! {
    static BLOCKING: RefCell<Option<Blocking>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Blocking) -> T) -> Option<T> {
    BLOCKING.with_borrow_mut(|blocking| blocking.as_mut().map(act))
}

pub fn start(app: &AppHandle, paths: &Paths, record: &AppRecord) {
    BLOCKING.set(Some(Blocking {
        filters: Filters::new(paths),
        on: session::blocks(record),
        asked: record.blocking_asked,
        lists: Vec::new(),
        seen: None,
        turn: 0,
        has_called_islnd: false,
    }));
    follow(app.clone(), Filters::new(paths));
    later(FIRST_CHECK, check_age);
}

/// Gets the rules ready, then goes on. Without them if that takes too long.
pub fn prepare(then: impl FnOnce() + 'static) {
    if with(|blocking| blocking.on) != Some(true) {
        return then();
    }
    let then = Rc::new(Cell::new(Some(then)));
    let go_on = move || then.take().into_iter().for_each(|then| then());
    later(PATIENCE, go_on.clone());
    look(go_on);
}

pub fn lists() -> Vec<List> {
    with(|blocking| blocking.lists.clone()).unwrap_or_default()
}

/// Whether rules really apply, not only whether they are wanted.
pub fn is_active() -> bool {
    with(|blocking| !blocking.lists.is_empty()) == Some(true)
}

/// Follows the person's setting.
pub fn switch(record: &AppRecord) {
    let on = session::blocks(record);
    let before = with(|blocking| {
        blocking.asked = record.blocking_asked;
        std::mem::replace(&mut blocking.on, on)
    });
    match (before, on) {
        (Some(false), true) => look(|| {}),
        (Some(true), false) => apply(Vec::new()),
        _ => {}
    }
}

/// Looks for the lists and uses them.
fn look(then: impl FnOnce() + 'static) {
    let Some((turn, folder)) = with(|blocking| {
        blocking.turn += 1;
        (blocking.turn, blocking.filters.compiled())
    }) else {
        return then();
    };
    find(
        read,
        move |name, then| look_up(&folder, name, |list| guarded((), || then(list))),
        move |lists| {
            if with(|blocking| blocking.on && blocking.turn == turn) == Some(true) {
                match lists {
                    Some(lists) if lists.is_empty() => {}
                    Some(lists) => apply(lists),
                    None => call_islnd(),
                }
            }
            then();
        },
    );
}

fn read() -> Vec<String> {
    let current = with(|blocking| {
        blocking.seen = blocking.filters.current();
        blocking.seen.clone()
    });
    current.flatten().map_or_else(Vec::new, |found| found.lists)
}

/// Opens every part or none. If one doesn't open, islnd may just have replaced the lists, so what
/// it names is read once more.
fn find<T: 'static>(
    read: impl Fn() -> Vec<String> + 'static,
    open: impl Fn(&str, Then<Option<T>>) + 'static,
    then: impl FnOnce(Option<Vec<T>>) + 'static,
) {
    let open = Rc::new(open);
    open_all(open.clone(), read().into_iter(), Vec::new(), move |lists| {
        if lists.is_some() {
            then(lists);
        } else {
            open_all(open, read().into_iter(), Vec::new(), then);
        }
    });
}

fn open_all<T: 'static>(
    open: Rc<impl Fn(&str, Then<Option<T>>) + 'static>,
    mut names: std::vec::IntoIter<String>,
    mut opened: Vec<T>,
    then: impl FnOnce(Option<Vec<T>>) + 'static,
) {
    let Some(name) = names.next() else {
        return then(Some(opened));
    };
    let next = open.clone();
    open(
        &name,
        Box::new(move |list| match list {
            Some(list) => {
                opened.push(list);
                open_all(next, names, opened, Box::new(then) as Then<_>);
            }
            None => then(None),
        }),
    );
}

/// Has every page use these from its next load on.
fn apply(lists: Vec<List>) {
    let Some(old) = with(|blocking| std::mem::replace(&mut blocking.lists, lists.clone())) else {
        return;
    };
    // The web engine tells lists apart by name alone, so a new one takes the place of its
    // namesake and must not be removed with it.
    let names: Vec<_> = lists.iter().map(name).collect();
    for controller in pages::controllers() {
        for list in &lists {
            unsafe { controller.addContentRuleList(list) };
        }
        for list in old.iter().filter(|list| !names.contains(&name(list))) {
            unsafe { controller.removeContentRuleList(list) };
        }
    }
    push_row();
}

fn name(list: &List) -> String {
    let name = unsafe { list.identifier() };
    text(&name)
}

fn follow(app: AppHandle, filters: Filters) {
    thread::spawn(move || {
        let result = std::fs::create_dir_all(&filters.folder).and_then(|()| {
            watch(&filters.folder, || {
                if let Some(current) = filters.current() {
                    site::on_main(&app, move || noticed(&current));
                }
            })
        });
        if let Err(e) = result {
            eprintln!("can't follow the block lists: {e}");
        }
    });
}

fn noticed(current: &Current) {
    let is_new = with(|blocking| blocking.on && blocking.seen.as_ref() != Some(current));
    if is_new == Some(true) {
        look(|| {});
    }
}

/// Goes on without the rules, as a page fails with them. Says whether there were any.
pub fn give_up() -> bool {
    let had_any = is_active();
    if had_any {
        apply(Vec::new());
        call_islnd();
    }
    had_any
}

/// Keeps an eye on a load. A damaged list can stop one for good, and the web engine may neither
/// report that nor count the page as loading.
pub fn watch_load(site: u32, load: u32) {
    let lists = lists();
    if !lists.is_empty() {
        later(SLOW_AFTER, move || suspect(site, load, lists));
    }
}

/// Finds out whether these rules keep a page from arriving, and if so loads it without them.
fn suspect(site: u32, load: u32, lists: Vec<List>) {
    let arriving = move || site::read_site(site, |site| site.attached.arriving(load)).flatten();
    let Some(request) = arriving() else { return };
    trial::run(&lists.clone(), &request, move |verdict| {
        if verdict == Verdict::Passed {
            return;
        }
        // Newer ones may have come meanwhile.
        if self::lists() == lists {
            give_up();
        }
        let Some(view) = arriving().and_then(|_| site::view(site)) else {
            return;
        };
        // A page on its way may have a program of its own. If not, the one that hangs is that of
        // the page on screen, which then comes back like after a crash.
        if verdict == Verdict::Hangs && !private::end_arriving(&view) {
            site::read_site(site, |site| site.attached.forgive());
            private::end_process(&view);
        } else {
            site::read_site(site, |site| site.attached.load_again());
        }
    });
}

/// Once per start at most, as islnd may not be able to help.
fn call_islnd() {
    if with(|blocking| std::mem::replace(&mut blocking.has_called_islnd, true)) == Some(false) {
        refresh(true);
    }
}

// islnd does this itself while it is open.
fn check_age() {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_secs());
    refresh(with(|blocking| blocking.on && blocking.filters.is_due(now)) == Some(true));
    later(CHECK_EVERY, check_age);
}

fn refresh(due: bool) {
    if let Some(mut islnd) = launch(due, islnd()) {
        thread::spawn(move || islnd.wait());
    }
}

fn launch(due: bool, islnd: Option<PathBuf>) -> Option<Child> {
    let program = islnd.filter(|_| due)?;
    Command::new(program)
        .arg(UPDATE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .inspect_err(|e| eprintln!("can't start islnd: {e}"))
        .ok()
}

#[cfg(debug_assertions)]
fn islnd() -> Option<PathBuf> {
    std::env::var_os("ISLND_PROGRAM").map(PathBuf::from)
}

#[cfg(not(debug_assertions))]
fn islnd() -> Option<PathBuf> {
    use objc2_foundation::{NSBundle, ns_string};

    let id = ns_string!("com.thomasguillot.islnd");
    let app =
        objc2_app_kit::NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(id)?;
    let bundle = NSBundle::bundleWithURL(&app)?;
    let is_islnd = bundle.bundleIdentifier().is_some_and(|found| *found == *id);
    let program = bundle.executablePath().filter(|_| is_islnd)?;
    Some(text(&program).into())
}

/// The shield in the top row was pressed.
pub fn ask() {
    let front = site::active_id().filter(|site| is_active() && !questions::waiting(*site));
    let Some(site) = front else { return };
    let question = Question {
        title: "Ads and trackers are blocked in this app".to_owned(),
        text: "If a page doesn't work, turn this off. The page then loads again, and you can turn \
               it back on in islnd."
            .to_owned(),
        buttons: ["Keep Blocking", "Turn Off for This App"],
        ..Question::default()
    };
    questions::ask(site, question, |answer| {
        if answer.button == Some(1) {
            turn_off();
        }
    });
}

fn turn_off() {
    let Some(asked) = with(|blocking| {
        blocking.on = false;
        blocking.asked
    }) else {
        return;
    };
    session::keep(|state| state.blocking_refused = Some(asked));
    apply(Vec::new());
    if let Some(page) = site::active() {
        actions::on_page(Action::Reload, &page);
    }
    // The shield is gone, and with it the place of the keyboard.
    if let (Some(window), Some(row)) = (window::native(), site::top_row()) {
        window.makeFirstResponder(Some(&row));
    }
    row::run("focusButton", &"open_in_browser");
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        fs,
        os::unix::fs::PermissionsExt,
    };

    use super::*;

    /// What is found when `current.json` names these, one after the other, and these don't open.
    fn found(named: &[&[&str]], broken: &[&str]) -> (Option<Vec<String>>, usize) {
        let named: Vec<Vec<String>> = named
            .iter()
            .map(|names| names.iter().map(ToString::to_string).collect())
            .collect();
        let broken: Vec<String> = broken.iter().map(ToString::to_string).collect();
        let reads = Rc::new(Cell::new(0));
        let result = Rc::new(RefCell::new(None));
        let (counted, slot) = (reads.clone(), result.clone());
        find(
            move || {
                counted.set(counted.get() + 1);
                named[(counted.get() - 1).min(named.len() - 1)].clone()
            },
            move |name, then| then((!broken.contains(&name.to_owned())).then(|| name.to_owned())),
            move |found| *slot.borrow_mut() = Some(found),
        );
        (result.take().expect("an answer"), reads.get())
    }

    fn all(names: &[&str]) -> Option<Vec<String>> {
        Some(names.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn all_parts_open_in_order() {
        assert_eq!(found(&[&["a", "b"]], &[]), (all(&["a", "b"]), 1));
        assert_eq!(found(&[&[]], &[]), (all(&[]), 1));
    }

    #[test]
    fn a_part_that_does_not_open_is_looked_for_once_more() {
        let replaced: &[&[&str]] = &[&["a1", "b1"], &["a2", "b1"]];
        assert_eq!(found(replaced, &["a1"]), (all(&["a2", "b1"]), 2));
        assert_eq!(found(&[&["a", "b"]], &["b"]), (None, 2));
    }

    #[test]
    fn nothing_starts_unless_the_lists_are_due_and_islnd_is_there() {
        assert!(launch(false, Some("/usr/bin/true".into())).is_none());
        assert!(launch(true, None).is_none());
        assert!(launch(true, Some("/nothing/here".into())).is_none());
    }

    #[test]
    fn islnd_only_gets_the_word_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("islnd");
        let said = "#!/bin/sh\necho \"$# $1\" > \"$0.said\"\n";
        fs::write(&program, said).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = launch(true, Some(program)).unwrap();
        child.wait().unwrap();
        let said = fs::read_to_string(dir.path().join("islnd.said")).unwrap();
        assert_eq!(said, "1 --update-filters\n");
    }

    #[test]
    fn the_rules_of_the_checks_come_from_their_list() {
        use islnd_filters::{SignIn, convert, sources};

        let list = include_str!("../tests/fixtures/ads.txt");
        let rules = |sign_in: &[SignIn]| {
            let parts = convert(&[(&sources()[0], 202612292214, list)], sign_in).unwrap();
            parts[0].json.clone()
        };
        let committed = include_str!("../tests/fixtures/rules.json");
        assert_eq!(rules(&[SignIn::Host("id.test")]), committed.trim_end());
        let committed = include_str!("../tests/fixtures/rules-without-id.json");
        assert_eq!(rules(&[]), committed.trim_end());
    }
}
