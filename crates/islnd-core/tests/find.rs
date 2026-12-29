use std::fs;

use islnd_core::{AppRecord, IconSource, Paths, find_all_installed, find_installed};
use plist::{Dictionary, Value};

fn record(name: &str) -> AppRecord {
    let url = "https://example.com/".parse().unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

fn bundle(paths: &Paths, name: &str, bundle_id: &str) {
    let contents = paths.apps.join(format!("{name}.app/Contents"));
    fs::create_dir_all(&contents).unwrap();
    let mut info = Dictionary::new();
    info.insert("CFBundleIdentifier".into(), bundle_id.into());
    Value::Dictionary(info)
        .to_file_xml(contents.join("Info.plist"))
        .unwrap();
}

#[test]
fn finding_many_apps_agrees_with_finding_each() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let records: Vec<_> = ["Named", "Missing", "Copied", "Moved"]
        .into_iter()
        .map(record)
        .collect();
    let [named, missing, copied, moved] = &records[..] else {
        unreachable!()
    };
    bundle(&paths, "Named", &named.id.bundle_id());
    bundle(&paths, "Unrelated", "com.example.other");
    // Two bundles of one app and no record of which was installed.
    bundle(&paths, "Copied", &copied.id.bundle_id());
    bundle(&paths, "Copied 2", &copied.id.bundle_id());
    // Renamed, and so no longer adopted.
    bundle(&paths, "Elsewhere", &moved.id.bundle_id());

    let found = find_all_installed(&records, &paths);

    let each: Vec<_> = records.iter().map(|r| find_installed(r, &paths)).collect();
    assert_eq!(found, each);
    assert_eq!(found[0], Some(paths.apps.join("Named.app")));
    assert_eq!(find_installed(missing, &paths), None);
    assert_eq!(found[1..], [None, None, None]);
}

#[test]
fn nothing_is_installed_without_an_apps_folder() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    assert_eq!(find_all_installed(&[record("Mail")], &paths), [None]);
}
