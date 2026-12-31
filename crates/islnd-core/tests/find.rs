use std::{
    fs,
    path::{Path, PathBuf},
};

use islnd_core::{AppRecord, IconSource, Installed, Paths, installed, installed_all};
use plist::{Dictionary, Value};
use tempfile::TempDir;

const PARTS: [&str; 3] = [
    "Contents/Info.plist",
    "Contents/MacOS/islnd-runtime",
    "Contents/Resources/icon.icns",
];

fn record(name: &str) -> AppRecord {
    let url = "https://example.com/".parse().unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

fn paths() -> (TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    (dir, paths)
}

fn bundle(paths: &Paths, name: &str, bundle_id: &str) -> PathBuf {
    let app = paths.apps.join(format!("{name}.app"));
    for part in PARTS {
        let part = app.join(part);
        fs::create_dir_all(part.parent().unwrap()).unwrap();
        fs::write(part, "x").unwrap();
    }
    let mut info = Dictionary::new();
    info.insert("CFBundleIdentifier".into(), bundle_id.into());
    Value::Dictionary(info)
        .to_file_xml(app.join(PARTS[0]))
        .unwrap();
    app
}

// What install notes: the file number of the bundle it put in place.
fn note(paths: &Paths, record: &AppRecord, app: &Path) {
    use std::os::unix::fs::MetadataExt;
    let list = paths.data.join("installed");
    fs::create_dir_all(&list).unwrap();
    let number = fs::metadata(app).unwrap().ino();
    fs::write(
        list.join(format!("{}.json", record.id.as_str())),
        format!("[{number}]"),
    )
    .unwrap();
}

#[test]
fn finding_many_apps_agrees_with_finding_each() {
    let (_dir, paths) = paths();
    let records: Vec<_> = ["Named", "Missing", "Copied", "Moved"]
        .into_iter()
        .map(record)
        .collect();
    let [named, _, copied, moved] = &records[..] else {
        unreachable!()
    };
    bundle(&paths, "Named", &named.id.bundle_id());
    bundle(&paths, "Unrelated", "com.example.other");
    // Two bundles of one app and no record of which was installed.
    bundle(&paths, "Copied", &copied.id.bundle_id());
    bundle(&paths, "Copied 2", &copied.id.bundle_id());
    // Renamed, and so no longer adopted.
    bundle(&paths, "Elsewhere", &moved.id.bundle_id());

    let found = installed_all(&records, &paths);

    let each: Vec<_> = records.iter().map(|r| installed(r, &paths)).collect();
    assert_eq!(found, each);
    assert_eq!(found[0], Installed::Whole(paths.apps.join("Named.app")));
    assert_eq!(
        found[1..],
        [Installed::Missing, Installed::Missing, Installed::Missing]
    );
}

#[test]
fn nothing_is_installed_without_an_apps_folder() {
    let (_dir, paths) = paths();
    assert_eq!(
        installed_all(&[record("Mail")], &paths),
        [Installed::Missing]
    );
}

#[test]
fn a_bundle_with_a_part_missing_empty_or_not_a_file_is_broken() {
    for part in PARTS {
        for damage in ["missing", "empty", "folder", "link"] {
            let (dir, paths) = paths();
            let record = record("Mail");
            let app = bundle(&paths, "Mail", &record.id.bundle_id());
            note(&paths, &record, &app);
            let file = app.join(part);
            let elsewhere = dir.path().join("elsewhere");
            fs::copy(&file, &elsewhere).unwrap();
            fs::remove_file(&file).unwrap();
            match damage {
                "empty" => fs::write(&file, "").unwrap(),
                "folder" => fs::create_dir(&file).unwrap(),
                "link" => std::os::unix::fs::symlink(&elsewhere, &file).unwrap(),
                _ => {}
            }

            assert_eq!(
                installed(&record, &paths),
                Installed::Broken(app),
                "{part} {damage}"
            );
        }
    }
}

#[test]
fn an_unreadable_bundle_is_ours_only_when_its_number_was_noted() {
    let (_dir, paths) = paths();
    let record = record("Mail");
    let app = bundle(&paths, "Mail", &record.id.bundle_id());
    fs::write(app.join(PARTS[0]), "not a plist").unwrap();
    assert_eq!(installed(&record, &paths), Installed::Missing);

    note(&paths, &record, &app);
    assert_eq!(installed(&record, &paths), Installed::Broken(app.clone()));

    // Still found by its number under another name.
    let renamed = paths.apps.join("Other.app");
    fs::rename(&app, &renamed).unwrap();
    assert_eq!(installed(&record, &paths), Installed::Broken(renamed));
}

#[test]
fn a_noted_bundle_that_says_it_is_another_app_is_not_ours() {
    let (_dir, paths) = paths();
    let record = record("Mail");
    let app = bundle(&paths, "Mail", "com.example.mail");
    note(&paths, &record, &app);
    assert_eq!(installed(&record, &paths), Installed::Missing);
}
