use std::{fs, path::PathBuf};

use islnd_core::{AppId, Detected, Error, Frame, Paths, SavedTab, SessionState};
use tempfile::TempDir;
use url::Url;

fn setup() -> (TempDir, Paths, AppId) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    (dir, paths, AppId::parse("abcdefgh").unwrap())
}

fn file(paths: &Paths) -> PathBuf {
    paths.data.join("state/abcdefgh.json")
}

fn write(paths: &Paths, json: &str) {
    fs::create_dir_all(paths.data.join("state")).unwrap();
    fs::write(file(paths), json).unwrap();
}

fn url(address: &str) -> Url {
    Url::parse(address).unwrap()
}

fn page(n: usize) -> Url {
    url(&format!("https://example.com/{n}"))
}

fn saved(url: Url) -> SavedTab {
    SavedTab {
        title: format!("Title of {}", url.path()),
        url,
    }
}

fn addresses(tabs: &[SavedTab]) -> Vec<Url> {
    tabs.iter().map(|tab| tab.url.clone()).collect()
}

fn frame() -> Frame {
    Frame {
        x: -100.0,
        y: 20.5,
        width: 1200.0,
        height: 800.0,
    }
}

fn state(tabs: Vec<Url>, active: usize) -> SessionState {
    SessionState {
        tabs: tabs.into_iter().map(saved).collect(),
        active,
        ..SessionState::default()
    }
}

fn restorable(tabs: &[&str], active: usize) -> (Vec<String>, usize) {
    let home = url("https://home.test/");
    let (tabs, active) = state(tabs.iter().map(|t| url(t)).collect(), active).restorable(&home);
    (tabs.iter().map(|tab| tab.url.to_string()).collect(), active)
}

#[test]
fn a_saved_state_loads_back_equal() {
    let (_dir, paths, id) = setup();
    let saved = SessionState {
        last_opened: Some(1_800_000_000),
        home: Some(url("https://mail.test/inbox")),
        frame: Some(frame()),
        detected: Detected {
            notifications: true,
            unread_count: true,
        },
        detected_for: Some("mail.test".into()),
        mac_refuses: true,
        told_refused: true,
        blocking_refused: Some(3),
        ..state(vec![page(1), page(2)], 1)
    };
    saved.save(&paths, &id).unwrap();
    assert_eq!(SessionState::load(&paths, &id), saved);
    assert_eq!(fs::read_dir(paths.data.join("state")).unwrap().count(), 1);
}

#[test]
fn another_host_forgets_what_was_detected() {
    let seen = Detected {
        notifications: true,
        unread_count: true,
    };
    let mut state = SessionState {
        detected: seen,
        ..SessionState::default()
    };
    state.move_to(&url("https://mail.test/inbox"));
    assert_eq!(state.detected, seen);
    let (same, other) = (url("https://mail.test/other"), url("https://chat.test/"));
    assert_eq!(state.detected_at(&same), seen);
    assert_eq!(state.detected_at(&other), Detected::default());
    state.move_to(&other);
    assert_eq!(state.detected, Detected::default());
    assert_eq!(state.detected_for.as_deref(), Some("chat.test"));
}

#[test]
fn a_new_address_opens_in_front_of_the_old_tabs_once() {
    let (old, new) = (url("https://old.test/"), url("https://old.test/new"));
    let mut state = state(vec![page(1), page(2)], 1);
    state.open_at(&old);
    assert_eq!(
        (addresses(&state.tabs), state.active),
        (vec![page(1), page(2)], 1)
    );

    // A change while the app is open leaves its tabs alone until the next start.
    state.move_to(&new);
    assert_eq!(state.active, 1);
    state.open_at(&new);
    let all = vec![new.clone(), page(1), page(2)];
    assert_eq!((addresses(&state.tabs), state.active), (all.clone(), 0));

    state.active = 2;
    state.open_at(&new);
    assert_eq!((addresses(&state.tabs), state.active), (all, 2));
}

#[test]
fn a_state_without_a_home_goes_by_the_host_it_saw_last() {
    let new = url("https://new.test/");
    for (seen, expected) in [
        (Some("old.test"), vec![new.clone(), page(1)]),
        (Some("new.test"), vec![page(1)]),
        (None, vec![page(1)]),
    ] {
        let mut state = state(vec![page(1)], 0);
        state.detected_for = seen.map(str::to_owned);
        state.open_at(&new);
        assert_eq!(addresses(&state.tabs), expected, "{seen:?}");
        assert_eq!(state.active, 0);
    }
}

#[test]
fn a_new_address_that_is_open_already_comes_to_the_front() {
    let mut state = state(vec![page(1), page(2)], 0);
    state.open_at(&page(1));
    state.open_at(&page(2));
    assert_eq!(
        (addresses(&state.tabs), state.active),
        (vec![page(1), page(2)], 1)
    );
}

#[test]
fn the_default_is_empty_with_the_current_schema() {
    let default = SessionState::default();
    assert_eq!(default.schema, 1);
    assert_eq!(default.last_opened, None);
    assert_eq!(default.home, None);
    assert_eq!(default.frame, None);
    assert!(default.tabs.is_empty());
    assert_eq!(default.active, 0);
    assert_eq!(default.detected, Detected::default());
    assert!(!default.mac_refuses);
    assert!(!default.told_refused);
    assert_eq!(default.blocking_refused, None);
}

#[test]
fn a_missing_file_loads_as_the_default() {
    let (_dir, paths, id) = setup();
    assert_eq!(SessionState::load(&paths, &id), SessionState::default());
}

#[test]
fn a_truncated_file_loads_as_the_default_and_can_be_replaced() {
    let (_dir, paths, id) = setup();
    write(&paths, r#"{"schema":1,"tabs":["https://exa"#);
    assert_eq!(SessionState::load(&paths, &id), SessionState::default());
    state(vec![page(1)], 0).save(&paths, &id).unwrap();
    assert_eq!(addresses(&SessionState::load(&paths, &id).tabs), [page(1)]);
}

#[test]
fn a_newer_file_loads_as_the_default_and_is_kept() {
    for json in [
        r#"{"schema":2,"last_opened":5,"frame":null,"tabs":[],"active":0}"#,
        r#"{"schema":7,"windows":[]}"#,
    ] {
        let (_dir, paths, id) = setup();
        write(&paths, json);
        assert_eq!(SessionState::load(&paths, &id), SessionState::default());
        let saved = state(vec![page(1)], 0).save(&paths, &id);
        assert!(matches!(saved, Err(Error::Format(_))), "{saved:?}");
        assert_eq!(fs::read_to_string(file(&paths)).unwrap(), json);
    }
}

#[test]
fn an_unreadable_file_is_not_replaced() {
    let (_dir, paths, id) = setup();
    fs::create_dir_all(file(&paths)).unwrap();
    assert!(matches!(
        state(vec![page(1)], 0).save(&paths, &id),
        Err(Error::Io(_))
    ));
}

#[test]
fn a_bad_frame_is_dropped_without_the_rest() {
    let bad = [
        (f64::NAN, 0.0, 800.0, 600.0),
        (0.0, f64::INFINITY, 800.0, 600.0),
        (0.0, 0.0, f64::NEG_INFINITY, 600.0),
        (0.0, 0.0, 800.0, f64::NAN),
        (0.0, 0.0, 199.0, 600.0),
        (0.0, 0.0, 800.0, 20001.0),
    ];
    for (x, y, width, height) in bad {
        let (_dir, paths, id) = setup();
        let saved = SessionState {
            frame: Some(Frame {
                x,
                y,
                width,
                height,
            }),
            ..state(vec![page(1)], 0)
        };
        saved.save(&paths, &id).unwrap();
        let loaded = SessionState::load(&paths, &id);
        assert_eq!(loaded.frame, None, "{x} {y} {width} {height}");
        assert_eq!(addresses(&loaded.tabs), [page(1)]);
    }
}

#[test]
fn a_bad_frame_in_the_file_is_dropped_without_the_rest() {
    for frame in [
        r#"{"x":0,"y":0,"width":10,"height":600}"#,
        r#"{"x":0,"y":0,"width":800,"height":1e9}"#,
        r#"{"x":null,"y":0,"width":800,"height":600}"#,
        r#"{"x":0}"#,
        r#""big""#,
    ] {
        let (_dir, paths, id) = setup();
        write(
            &paths,
            &format!(
                r#"{{"schema":1,"last_opened":5,"frame":{frame},"tabs":[{{"url":"https://example.com/1"}}],"active":0}}"#
            ),
        );
        let loaded = SessionState::load(&paths, &id);
        assert_eq!(loaded.frame, None, "{frame}");
        assert_eq!(loaded.last_opened, Some(5));
        assert_eq!(addresses(&loaded.tabs), [page(1)]);
    }
}

#[test]
fn the_smallest_and_largest_sizes_are_kept() {
    let (_dir, paths, id) = setup();
    let saved = SessionState {
        frame: Some(Frame {
            width: 200.0,
            height: 20000.0,
            ..frame()
        }),
        ..SessionState::default()
    };
    saved.save(&paths, &id).unwrap();
    assert_eq!(SessionState::load(&paths, &id).frame, saved.frame);
}

#[test]
fn addresses_are_saved_without_credentials() {
    let (_dir, paths, id) = setup();
    state(
        vec![
            url("https://me:secret@example.com/1"),
            url("https://me@example.com/2"),
        ],
        0,
    )
    .save(&paths, &id)
    .unwrap();
    let written = fs::read_to_string(file(&paths)).unwrap();
    assert!(!written.contains("secret") && !written.contains("me@"));
    assert_eq!(
        addresses(&SessionState::load(&paths, &id).tabs),
        [page(1), page(2)]
    );
}

#[test]
fn restored_addresses_carry_no_credentials() {
    assert_eq!(
        restorable(&["http://me:secret@example.test/"], 0).0,
        ["http://example.test/"]
    );
}

#[test]
fn only_web_addresses_are_restored() {
    let (tabs, _) = restorable(
        &[
            "about:blank",
            "http://a.test/",
            "file:///etc/passwd",
            "data:text/html,x",
            "https://b.test/",
            "javascript:alert(1)",
        ],
        0,
    );
    assert_eq!(tabs, ["http://a.test/", "https://b.test/"]);
}

#[test]
fn the_same_page_stays_active_when_earlier_ones_are_dropped() {
    let tabs = [
        "about:blank",
        "https://a.test/",
        "about:blank",
        "https://b.test/",
    ];
    assert_eq!(restorable(&tabs, 3).1, 1);
}

#[test]
fn the_first_page_is_active_when_the_active_one_is_dropped() {
    let tabs = ["https://a.test/", "https://b.test/", "about:blank"];
    assert_eq!(restorable(&tabs, 2).1, 0);
    assert_eq!(restorable(&tabs, 99).1, 0);
}

#[test]
fn the_home_address_is_used_when_nothing_is_left() {
    let home = vec!["https://home.test/".to_owned()];
    assert_eq!(restorable(&[], 3), (home.clone(), 0));
    assert_eq!(restorable(&["about:blank"], 0), (home, 0));
}

#[test]
fn a_new_address_comes_on_top_of_two_hundred_tabs() {
    let (old, new) = (url("https://old.test/"), url("https://new.test/"));
    let all: Vec<Url> = (0..200).map(page).collect();
    let mut state = state(all.clone(), 199);
    state.open_at(&old);
    for _ in 0..2 {
        state.open_at(&new);
        let (tabs, active) = state.restorable(&new);
        assert_eq!((tabs.len(), active), (201, 0));
        assert_eq!(addresses(&tabs)[1..], all);
        state.tabs = tabs;
    }
}

#[test]
fn two_hundred_tabs_are_kept_and_the_active_one_is_among_them() {
    let home = url("https://home.test/");
    let all: Vec<Url> = (0..500).map(page).collect();
    for (active, first) in [(0, 0), (200, 0), (201, 1), (350, 150), (499, 299)] {
        let (tabs, kept) = state(all.clone(), active).restorable(&home);
        assert_eq!(addresses(&tabs), all[first..first + 201], "{active}");
        assert_eq!(tabs[kept], saved(page(active)));
    }
}

fn load_tabs(tabs_and_active: &str) -> SessionState {
    let (_dir, paths, id) = setup();
    let saved = r#"{"x":-100,"y":20.5,"width":1200,"height":800}"#;
    write(
        &paths,
        &format!(r#"{{"schema":1,"last_opened":5,"frame":{saved},{tabs_and_active}}}"#),
    );
    let loaded = SessionState::load(&paths, &id);
    assert_eq!(loaded.last_opened, Some(5), "{tabs_and_active}");
    assert_eq!(loaded.frame, Some(frame()), "{tabs_and_active}");
    loaded
}

const MIXED: &str =
    r#""tabs":["nonsense",{"url":"https://example.com/1"},7,{"url":"https://example.com/2"},null]"#;

#[test]
fn unreadable_tabs_are_dropped_and_the_same_page_stays_active() {
    for (active, expected) in [(1, 0), (3, 1), (0, 0), (2, 0), (4, 0)] {
        let loaded = load_tabs(&format!(r#"{MIXED},"active":{active}"#));
        assert_eq!(addresses(&loaded.tabs), [page(1), page(2)]);
        assert_eq!(loaded.active, expected, "{active}");
    }
}

#[test]
fn a_missing_or_negative_active_tab_is_the_first() {
    for active in ["", r#","active":-1"#, r#","active":null"#] {
        let loaded = load_tabs(&format!(
            r#""tabs":[{{"url":"https://example.com/1"}},{{"url":"https://example.com/2"}}]{active}"#
        ));
        assert_eq!(addresses(&loaded.tabs), [page(1), page(2)]);
        assert_eq!(loaded.active, 0, "{active}");
    }
}

#[test]
fn a_tab_without_a_title_is_kept() {
    let loaded = load_tabs(r#""tabs":[{"url":"https://example.com/1"}],"active":0"#);
    assert_eq!(loaded.tabs[0].title, "");
}

#[test]
fn the_zoom_is_kept_within_limits() {
    let (_dir, paths, id) = setup();
    assert_eq!(SessionState::default().zoom, 1.0);
    for (zoom, expected) in [
        (0.5, 0.5),
        (1.25, 1.25),
        (3.0, 3.0),
        (0.49, 1.0),
        (3.01, 1.0),
        (f64::NAN, 1.0),
    ] {
        let state = SessionState {
            zoom,
            ..SessionState::default()
        };
        state.save(&paths, &id).unwrap();
        assert_eq!(SessionState::load(&paths, &id).zoom, expected, "{zoom}");
    }
    for zoom in ["", r#","zoom":"big""#, r#","zoom":null"#, r#","zoom":9"#] {
        assert_eq!(load_tabs(&format!(r#""tabs":[]{zoom}"#)).zoom, 1.0);
    }
}

#[test]
fn a_state_from_before_detection_has_nothing_detected() {
    let mut loaded =
        load_tabs(r#""tabs":[{"url":"https://example.com/1"}],"active":0,"zoom":1.25"#);
    assert_eq!(loaded.home, None);
    assert_eq!(loaded.detected, Detected::default());
    assert!(!loaded.mac_refuses);
    assert!(!loaded.told_refused);
    assert_eq!(loaded.blocking_refused, None);
    loaded.open_at(&url("https://home.test/"));
    assert_eq!(addresses(&loaded.tabs), [page(1)]);
}

#[test]
fn damaged_answers_are_dropped_without_the_rest() {
    for damaged in [
        r#""detected":"yes""#,
        r#""detected":null"#,
        r#""detected":{"notifications":true,"unread_count":7}"#,
        r#""mac_refuses":"yes","told_refused":1,"blocking_refused":-1"#,
        r#""blocking_refused":4294967296"#,
        r#""home":"mail""#,
    ] {
        let loaded = load_tabs(&format!(
            r#""tabs":[{{"url":"https://example.com/1"}}],"active":0,{damaged}"#
        ));
        assert_eq!(loaded.detected, Detected::default(), "{damaged}");
        assert!(!loaded.mac_refuses, "{damaged}");
        assert!(!loaded.told_refused, "{damaged}");
        assert_eq!(loaded.blocking_refused, None, "{damaged}");
        assert_eq!(addresses(&loaded.tabs), [page(1)], "{damaged}");
    }
}
