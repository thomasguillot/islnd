use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use islnd_core::{
    AppId, AppRecord, Error, IconSource, Paths, Running, SiteData, Store, Template, Trash, change,
    clear_unplaced_builds, create, delete, lock_app, unrecorded,
};
use tempfile::TempDir;

struct Closed;

impl Running for Closed {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        false
    }
}

struct Bin(PathBuf);

impl Trash for Bin {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        fs::rename(path, &self.0)?;
        Ok(())
    }
}

fn setup() -> (TempDir, Paths, Template) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    fs::copy("/usr/bin/true", &runtime).unwrap();
    let presets = dir.path().join("presets");
    fs::create_dir(&presets).unwrap();
    fs::write(presets.join("gmail.icns"), b"icns\0\0\0\x08").unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let template = Template {
        runtime,
        presets,
        version: "1.0.0".into(),
        hash: Some("a1".into()),
        macos: 26,
    };
    (dir, paths, template)
}

fn app(paths: &Paths, template: &Template, name: &str) -> (AppRecord, PathBuf) {
    let url = "https://mail.google.com/".parse().unwrap();
    let record = AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap();
    let (app, record) = create(&record, template, paths).unwrap();
    (record, app)
}

fn staging(paths: &Paths, id: &AppId, parts: &[&str]) -> PathBuf {
    let folder = paths.apps.join(format!(".islnd-{}-abc", id.as_str()));
    for part in parts {
        fs::create_dir_all(folder.join(part).join("Contents")).unwrap();
    }
    folder
}

#[test]
fn only_builds_that_belong_to_no_app_and_no_one_are_cleared() {
    let (_dir, paths, template) = setup();
    let (recorded, _) = app(&paths, &template, "Mail");
    let kept = staging(&paths, &recorded.id, &["build.app"]);
    let orphan = staging(&paths, &AppId::random(), &["build.app"]);
    let with_old = staging(&paths, &AppId::random(), &["build.app", "out.app"]);
    let busy_id = AppId::random();
    let busy = staging(&paths, &busy_id, &["build.app"]);
    let _turn = lock_app(&busy_id, &paths).unwrap();

    clear_unplaced_builds(&paths);

    assert!(!orphan.exists());
    assert!(!with_old.join("build.app").exists());
    assert!(with_old.join("out.app").is_dir());
    assert!(kept.join("build.app").is_dir());
    assert!(busy.join("build.app").is_dir());
}

#[test]
fn an_app_without_a_record_is_found_by_its_number_and_can_be_deleted() {
    let (dir, paths, template) = setup();
    let (record, bundle) = app(&paths, &template, "Mail");
    let (_, _) = app(&paths, &template, "Work");
    assert_eq!(unrecorded(&paths), []);
    fs::remove_file(Store::new(&paths).file(&record.id)).unwrap();
    assert_eq!(unrecorded(&paths), [(record.id.clone(), bundle.clone())]);

    {
        // Being made, so its record may be on the way.
        let _turn = lock_app(&record.id, &paths).unwrap();
        assert_eq!(unrecorded(&paths), []);
    }

    let data = SiteData {
        library: dir.path().join("Library"),
        temporary: dir.path().join("C"),
    };
    let trashed = dir.path().join("trashed");
    delete(
        &record.id,
        &data,
        &paths,
        &Closed,
        &Bin(trashed.clone()),
        false,
    )
    .unwrap();
    assert!(trashed.is_dir());
    assert_eq!(unrecorded(&paths), []);
}

#[test]
fn a_broken_app_is_deleted_to_the_trash() {
    let (dir, paths, template) = setup();
    let (record, bundle) = app(&paths, &template, "Mail");
    fs::write(bundle.join("Contents/Info.plist"), "not a plist").unwrap();
    let data = SiteData {
        library: dir.path().join("Library"),
        temporary: dir.path().join("C"),
    };
    let trashed = dir.path().join("trashed");

    let left = delete(
        &record.id,
        &data,
        &paths,
        &Closed,
        &Bin(trashed.clone()),
        false,
    );

    assert_eq!(left.unwrap(), Vec::<PathBuf>::new());
    assert!(trashed.is_dir() && !bundle.exists());
}

#[test]
fn a_change_is_made_to_what_is_stored_when_its_turn_comes() {
    let (_dir, paths, template) = setup();
    let (record, _) = app(&paths, &template, "Mail");
    let turn = lock_app(&record.id, &paths).unwrap();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| {
            change(&record.id, &template, &paths, &Closed, |stored| {
                stored.toolbar = false;
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        let mut other = record.clone();
        other.tabs = false;
        Store::new(&paths).save(&other).unwrap();
        drop(turn);
        let (_, saved) = waiting.join().unwrap().unwrap();
        assert!(!saved.toolbar && !saved.tabs);
    });
}

#[test]
fn a_change_to_an_app_that_vanished_while_waiting_says_it_was_not_found() {
    let (_dir, paths, template) = setup();
    let (record, _) = app(&paths, &template, "Mail");
    let turn: File = lock_app(&record.id, &paths).unwrap();
    std::thread::scope(|scope| {
        let waiting =
            scope.spawn(|| change(&record.id, &template, &paths, &Closed, |_| {}).unwrap_err());
        std::thread::sleep(std::time::Duration::from_millis(200));
        fs::remove_file(Store::new(&paths).file(&record.id)).unwrap();
        drop(turn);
        let error = waiting.join().unwrap();
        assert!(matches!(error, Error::RecordGone), "{error}");
    });
}
