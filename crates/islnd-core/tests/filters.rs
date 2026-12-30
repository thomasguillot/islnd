use std::fs;

use islnd_core::{
    AppRecord, Current, Error, Filters, IconSource, Paths, SessionState, Store, wants_filters,
};
use tempfile::TempDir;

const NOW: u64 = 1_800_000_000;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

fn setup() -> (TempDir, Paths, Filters) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let filters = Filters::new(&paths);
    (dir, paths, filters)
}

fn checked(checked: u64) -> Current {
    Current {
        schema: 1,
        checked,
        lists: vec!["easylist-0".into(), "easyprivacy-12".into()],
        hashes: [("easylist-0".into(), "ab12".into())].into(),
    }
}

// The lists, with the files their names promise.
fn keep(filters: &Filters, current: &Current) {
    filters.save(current).unwrap();
    fs::create_dir_all(filters.compiled()).unwrap();
    for id in &current.lists {
        fs::write(filters.compiled().join(format!("ContentRuleList-{id}")), "").unwrap();
    }
}

fn write(filters: &Filters, json: &str) {
    fs::create_dir_all(&filters.folder).unwrap();
    fs::write(filters.folder.join("current.json"), json).unwrap();
}

#[test]
fn everything_is_kept_in_the_filters_folder() {
    let (_dir, paths, filters) = setup();
    assert_eq!(filters.folder, paths.data.join("filters"));
    assert_eq!(filters.compiled().parent(), Some(filters.folder.as_path()));
    assert!(!paths.data.exists());
}

#[test]
fn saved_lists_and_tries_read_back() {
    let (_dir, _paths, filters) = setup();
    assert_eq!(filters.current(), None);
    assert_eq!(filters.tried(), None);
    filters.save(&checked(NOW)).unwrap();
    filters.note_try(NOW + 1).unwrap();
    assert_eq!(filters.current(), Some(checked(NOW)));
    assert_eq!(filters.tried(), Some(NOW + 1));
}

#[test]
fn a_damaged_or_newer_file_is_no_lists() {
    let (_dir, _paths, filters) = setup();
    for json in [
        r#"{"schema":1,"checked":5,"lists":["a"#,
        r#"{"schema":2,"checked":5,"lists":["a"]}"#,
        r#"{"checked":5,"lists":["a"]}"#,
        r#"{"schema":1,"checked":5,"lists":["a","../b"]}"#,
        r#"{"schema":1,"checked":5,"lists":["A"]}"#,
        r#"{"schema":1,"checked":5,"lists":["a.b"]}"#,
        r#"{"schema":1,"checked":5,"lists":["é"]}"#,
        r#"{"schema":1,"checked":5,"lists":[""]}"#,
        r#"{"schema":1,"checked":5,"lists":[]}"#,
    ] {
        write(&filters, json);
        assert_eq!(filters.current(), None, "{json}");
    }
}

// The apps read the same file, and need no more than the names.
#[test]
fn lists_without_readable_hashes_are_still_read() {
    let (_dir, _paths, filters) = setup();
    for hashes in [
        "",
        r#","hashes":null"#,
        r#","hashes":5"#,
        r#","hashes":{"a":5}"#,
    ] {
        write(
            &filters,
            &format!(r#"{{"schema":1,"checked":5,"lists":["a"]{hashes}}}"#),
        );
        let current = filters.current().expect(hashes);
        assert_eq!(current.lists, ["a"]);
        assert!(current.hashes.is_empty(), "{hashes}");
    }
}

#[test]
fn a_bad_name_is_not_saved_over_good_lists() {
    let (_dir, _paths, filters) = setup();
    filters.save(&checked(NOW)).unwrap();
    for name in ["../../x", "a/b", "A", ""] {
        let bad = Current {
            lists: vec!["easylist-0".into(), name.into()],
            ..checked(NOW + 1)
        };
        assert!(
            matches!(filters.save(&bad), Err(Error::Format(_))),
            "{name:?}"
        );
        assert_eq!(filters.current(), Some(checked(NOW)), "{name:?}");
    }
}

#[test]
fn an_empty_list_of_lists_is_tried_again_after_an_hour() {
    let (_dir, _paths, filters) = setup();
    let empty = Current {
        lists: Vec::new(),
        ..checked(NOW)
    };
    assert!(matches!(filters.save(&empty), Err(Error::Format(_))));
    fs::create_dir_all(&filters.folder).unwrap();
    let json = serde_json::to_vec(&empty).unwrap();
    fs::write(filters.folder.join("current.json"), json).unwrap();
    assert!(filters.is_due(NOW));
    filters.note_try(NOW).unwrap();
    assert!(!filters.is_due(NOW + 59 * MINUTE));
    assert!(filters.is_due(NOW + 61 * MINUTE));
}

#[test]
fn lists_are_due_after_a_week_and_not_tried_too_often() {
    let cases: [(Option<u64>, Option<u64>, bool); 11] = [
        (None, None, true),
        (None, Some(59 * MINUTE), false),
        (None, Some(61 * MINUTE), true),
        (Some(6 * DAY), None, false),
        (Some(7 * DAY), None, true),
        (Some(8 * DAY), None, true),
        (Some(8 * DAY), Some(5 * HOUR), false),
        (Some(8 * DAY), Some(7 * HOUR), true),
        (Some(8 * DAY), Some(61 * MINUTE), false),
        (Some(6 * DAY), Some(7 * HOUR), false),
        (Some(8 * DAY), Some(6 * HOUR), true),
    ];
    for (age, since, due) in cases {
        let (_dir, _paths, filters) = setup();
        if let Some(age) = age {
            keep(&filters, &checked(NOW - age));
        }
        if let Some(since) = since {
            filters.note_try(NOW - since).unwrap();
        }
        assert_eq!(filters.is_due(NOW), due, "{age:?} {since:?}");
    }
}

#[test]
fn lists_with_a_missing_file_count_as_none() {
    let (_dir, _paths, filters) = setup();
    keep(&filters, &checked(NOW));
    filters.note_try(NOW).unwrap();
    assert!(!filters.is_due(NOW + 61 * MINUTE));
    fs::remove_file(filters.compiled().join("ContentRuleList-easyprivacy-12")).unwrap();
    assert!(!filters.is_due(NOW + 59 * MINUTE));
    assert!(filters.is_due(NOW + 61 * MINUTE));
    fs::remove_dir_all(filters.compiled()).unwrap();
    assert!(filters.is_due(NOW + 61 * MINUTE));
}

#[test]
fn times_in_the_future_do_not_hold_back_a_refresh() {
    let (_dir, _paths, filters) = setup();
    filters.save(&checked(NOW + DAY)).unwrap();
    assert!(filters.is_due(NOW));
    filters.note_try(NOW + DAY).unwrap();
    assert!(filters.is_due(NOW));
}

#[test]
fn only_one_holds_the_lock() {
    let (_dir, _paths, filters) = setup();
    let first = filters.lock().unwrap();
    assert!(first.is_some());
    assert!(filters.lock().unwrap().is_none());
    drop(first);
    assert!(filters.lock().unwrap().is_some());
}

#[test]
fn filters_are_wanted_while_an_app_blocks() {
    let (_dir, paths, _filters) = setup();
    assert!(!wants_filters(&paths));
    let store = Store::new(&paths);
    let record = |name: &str| {
        let url = "https://mail.google.com/".parse().unwrap();
        AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
    };
    let mut off = record("Off");
    off.blocking = false;
    store.save(&off).unwrap();
    let refused = record("Refused");
    store.save(&refused).unwrap();
    let state = SessionState {
        blocking_refused: Some(0),
        ..SessionState::default()
    };
    state.save(&paths, &refused.id).unwrap();
    fs::write(paths.data.join("apps/abcdefgh.json"), "{").unwrap();
    assert!(!wants_filters(&paths));

    store.save(&record("Blocks")).unwrap();
    assert!(wants_filters(&paths));
}
