use std::fs;

use islnd_core::{AppId, AppRecord, Error, IconSource, Paths, Store, check_design_color};
use tempfile::TempDir;
use url::Url;

fn setup() -> (TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let store = Store::new(&paths);
    (dir, store)
}

fn record(name: &str) -> AppRecord {
    let url = Url::parse("https://mail.google.com/").unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

fn files(dir: &TempDir) -> Vec<String> {
    fs::read_dir(dir.path().join("data/apps"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn a_saved_record_loads_back_equal() {
    let (_dir, store) = setup();
    let mut saved = record("Mail");
    saved.icon = IconSource::Custom;
    saved.toolbar = false;
    saved.tabs = false;
    saved.notifications = true;
    saved.unread_count = true;
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.id).unwrap(), saved);
}

#[test]
fn saving_twice_leaves_one_file() {
    let (dir, store) = setup();
    let mut saved = record("Mail");
    store.save(&saved).unwrap();
    saved.name = "Work".into();
    store.save(&saved).unwrap();
    assert_eq!(files(&dir), [format!("{}.json", saved.id.as_str())]);
    assert_eq!(store.load(&saved.id).unwrap().name, "Work");
}

#[test]
fn a_refused_save_keeps_the_previous_record() {
    let (dir, store) = setup();
    let original = record("Mail");
    store.save(&original).unwrap();
    let mut changed = original.clone();
    changed.name = "a/b".into();
    assert!(matches!(store.save(&changed), Err(Error::InvalidName(_))));
    assert_eq!(store.load(&original.id).unwrap(), original);
    assert_eq!(store.list(), [original]);
    assert_eq!(files(&dir).len(), 1);
}

#[test]
fn list_is_empty_before_the_first_save() {
    let (_dir, store) = setup();
    assert!(store.list().is_empty());
}

#[test]
fn list_is_sorted_by_name() {
    let (_dir, store) = setup();
    for name in ["docs", "Calendar", "Mail"] {
        store.save(&record(name)).unwrap();
    }
    let names: Vec<_> = store.list().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["Calendar", "docs", "Mail"]);
}

#[test]
fn list_skips_a_truncated_file() {
    let (dir, store) = setup();
    let good = record("Mail");
    store.save(&good).unwrap();
    let bad = AppId::parse("abcd2345").unwrap();
    fs::write(dir.path().join("data/apps/abcd2345.json"), "{\"schema\":1,").unwrap();
    assert_eq!(store.list(), [good]);
    assert!(matches!(store.load(&bad), Err(Error::Format(_))));
}

#[test]
fn a_missing_record_is_an_io_error() {
    let (_dir, store) = setup();
    assert!(matches!(store.load(&AppId::random()), Err(Error::Io(_))));
}

#[test]
fn unknown_fields_are_ignored_and_switches_take_defaults() {
    let (dir, store) = setup();
    fs::create_dir_all(dir.path().join("data/apps")).unwrap();
    fs::write(
        dir.path().join("data/apps/abcd2345.json"),
        r#"{"schema":1,"id":"abcd2345","name":"Mail","url":"https://mail.google.com/",
            "icon":{"preset":"gmail"},"color":"red"}"#,
    )
    .unwrap();
    let loaded = store.load(&AppId::parse("abcd2345").unwrap()).unwrap();
    assert!(loaded.toolbar);
    assert!(loaded.tabs);
    assert!(!loaded.notifications);
    assert!(!loaded.unread_count);
    assert_eq!(loaded.icon, IconSource::Preset("gmail".into()));
}

#[test]
fn a_record_must_match_its_file_name() {
    let (dir, store) = setup();
    let saved = record("Mail");
    store.save(&saved).unwrap();
    let apps = dir.path().join("data/apps");
    fs::rename(
        apps.join(format!("{}.json", saved.id.as_str())),
        apps.join("abcd2345.json"),
    )
    .unwrap();
    let other = AppId::parse("abcd2345").unwrap();
    assert!(matches!(store.load(&other), Err(Error::Format(_))));
    assert!(store.list().is_empty());
}

#[test]
fn invalid_records_are_not_loaded() {
    let (dir, store) = setup();
    let good = record("Docs");
    store.save(&good).unwrap();
    let id = AppId::parse("abcd2345").unwrap();
    let path = dir.path().join("data/apps/abcd2345.json");
    let valid = serde_json::json!({
        "schema": 1,
        "id": "abcd2345",
        "name": "Mail",
        "url": "https://mail.google.com/",
        "icon": {"preset": "gmail"},
    });
    let load_with = |field: &str, value: serde_json::Value| {
        let mut json = valid.clone();
        json[field] = value;
        fs::write(&path, json.to_string()).unwrap();
        store.load(&id)
    };

    assert!(load_with("schema", 1.into()).is_ok());
    for name in ["", "a/b", ".hidden", " Mail "] {
        let result = load_with("name", name.into());
        assert!(matches!(result, Err(Error::InvalidName(_))), "{name:?}");
    }
    for url in [
        "file:///etc/passwd",
        "http://example.com/",
        "javascript:alert(1)",
        "https://user:pw@example.com/",
        "https://gmail/",
        "https://localhost./",
        "https://1234/",
        "https://0x7f.1/",
        "gmail",
    ] {
        let result = load_with("url", url.into());
        assert!(matches!(result, Err(Error::InvalidAddress(_))), "{url:?}");
    }
    for url in ["http://localhost:3000/", "http://news.test/"] {
        assert!(load_with("url", url.into()).is_ok(), "{url:?}");
    }
    let preset = load_with("icon", serde_json::json!({"preset": "../x"}));
    assert!(matches!(preset, Err(Error::Format(_))));
    assert_eq!(store.list(), [good]);
}

#[test]
fn a_record_from_a_newer_islnd_says_so_whatever_else_it_holds() {
    let (_dir, store) = setup();
    let good = record("Mail");
    store.save(&good).unwrap();
    let file = store.file(&good.id);
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for (key, value) in [
        ("name", "Mail".into()),
        ("name", serde_json::json!({ "en": "Mail" })),
        ("url", "gemini://mail.test/".into()),
        ("icon", 7.into()),
    ] {
        let mut newer = saved.clone();
        newer["schema"] = 2.into();
        newer[key] = value;
        fs::write(&file, newer.to_string()).unwrap();
        let error = store.load(&good.id).unwrap_err();
        assert!(matches!(error, Error::NewerVersion), "{key}: {error}");
        assert_eq!(
            error.to_string(),
            "This app was made with a newer islnd. Update islnd."
        );
    }
    let mut newer = good;
    newer.schema = 2;
    assert!(matches!(store.save(&newer), Err(Error::NewerVersion)));
}

#[test]
fn a_path_to_a_custom_icon_is_never_saved() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let store = Store::new(&paths);
    let mut record = record("Mail");
    record.icon = IconSource::File("/tmp/icon.icns".into());
    assert!(matches!(store.save(&record), Err(Error::Io(_))));
    assert!(!paths.data.exists());
}

#[test]
fn every_record_is_returned_with_how_it_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let store = Store::new(&paths);
    assert!(store.load_all().unwrap().is_empty());
    let good = record("Mail");
    store.save(&good).unwrap();
    let bad = AppId::parse("aaaaaaaa").unwrap();
    fs::write(store.file(&bad), "{").unwrap();
    fs::write(paths.data.join("apps/notes.txt"), "").unwrap();
    let all = store.load_all().unwrap();
    assert_eq!(all.len(), 2);
    for (id, loaded) in all {
        if id == bad {
            assert!(matches!(loaded, Err(Error::Format(_))));
        } else {
            assert_eq!(loaded.unwrap(), good);
        }
    }
    assert_eq!(store.list(), [good]);
}

#[test]
fn a_record_without_an_icon_design_still_loads() {
    let (dir, store) = setup();
    let saved = record("Mail");
    store.save(&saved).unwrap();
    let file = dir
        .path()
        .join(format!("data/apps/{}.json", saved.id.as_str()));
    assert!(!fs::read_to_string(file).unwrap().contains("icon_design"));
    assert_eq!(store.load(&saved.id).unwrap().icon_design, None);
}

#[test]
fn a_custom_icon_keeps_its_design_up_to_4_kb() {
    let (_dir, store) = setup();
    let mut saved = record("Mail");
    saved.icon = IconSource::Custom;
    // With its quotes, this is exactly 4096 bytes.
    saved.icon_design = Some("a".repeat(4094).into());
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.id).unwrap(), saved);

    let mut larger = saved.clone();
    larger.icon_design = Some("a".repeat(4095).into());
    assert!(matches!(store.save(&larger), Err(Error::DesignTooLarge)));
    assert_eq!(store.load(&saved.id).unwrap(), saved);
}

#[test]
fn a_preset_icon_has_no_design() {
    let (_dir, store) = setup();
    let mut saved = record("Mail");
    saved.icon_design = Some("a".repeat(5000).into());
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.id).unwrap().icon_design, None);
}

#[test]
fn a_design_that_could_not_be_read_back_is_refused() {
    let (_dir, store) = setup();
    let mut saved = record("Mail");
    saved.icon = IconSource::Custom;
    let nested =
        |depth| (0..depth).fold(serde_json::json!(1), |inner, _| serde_json::json!([inner]));
    saved.icon_design = Some(nested(100));
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.id).unwrap(), saved);

    let mut deep = saved.clone();
    deep.icon_design = Some(nested(127));
    assert!(matches!(store.save(&deep), Err(Error::UnreadableDesign)));
    assert_eq!(store.load(&saved.id).unwrap(), saved);

    saved.icon_design = Some(serde_json::Value::Null);
    store.save(&saved).unwrap();
    assert_eq!(store.load(&saved.id).unwrap().icon_design, None);
}

#[test]
fn a_design_color_is_a_name_or_six_hex_digits() {
    for color in ["red", "graphite", "#000000", "#a1b2c3"] {
        assert!(check_design_color(&serde_json::json!({ "color": color })).is_ok());
    }
    assert!(check_design_color(&serde_json::json!({ "kind": "picture" })).is_ok());
    let wrong = [
        serde_json::json!("#fff"),
        serde_json::json!("#A1B2C3"),
        serde_json::json!("a1b2c3"),
        serde_json::json!("#a1b2c3 "),
        serde_json::json!("#a1b2c3\"/>"),
        serde_json::json!("url(#tile)"),
        serde_json::json!(""),
        serde_json::json!(7),
        serde_json::Value::Null,
    ];
    for color in wrong {
        let design = serde_json::json!({ "color": color });
        assert!(
            matches!(check_design_color(&design), Err(Error::UnreadableDesign)),
            "{design}"
        );
    }
}
