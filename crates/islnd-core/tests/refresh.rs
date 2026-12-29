use std::{
    cell::Cell,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::Duration,
};

use islnd_core::{
    AppRecord, Error, IconSource, Paths, Refreshed, Running, Store, SystemRunning, Template,
    create, find_installed, installed_version, refresh, update,
};
use tempfile::TempDir;
use url::Url;

const ICON: &[u8] = b"icns\0\0\0\x08";

struct Fake(bool);

impl Running for Fake {
    fn is_running(&self, _: &str) -> bool {
        self.0
    }
}

// Closed when first asked, open from then on.
#[derive(Default)]
struct OpensLater(Cell<u32>);

impl Running for OpensLater {
    fn is_running(&self, _: &str) -> bool {
        self.0.replace(self.0.get() + 1) > 0
    }
}

struct Setup {
    dir: TempDir,
    paths: Paths,
    template: Template,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    fs::copy("/usr/bin/true", &runtime).unwrap();
    let presets = dir.path().join("presets");
    fs::create_dir(&presets).unwrap();
    for slug in ["gmail", "docs"] {
        fs::write(presets.join(format!("{slug}.icns")), ICON).unwrap();
    }
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let template = Template {
        runtime,
        presets,
        version: "1.0.0".into(),
    };
    Setup {
        dir,
        paths,
        template,
    }
}

impl Setup {
    fn create(&self, record: &AppRecord) -> Result<PathBuf, Error> {
        create(record, &self.template, &self.paths)
    }

    fn update(&self, record: &AppRecord, running: &dyn Running) -> Result<PathBuf, Error> {
        update(record, &self.template, &self.paths, running)
    }

    fn refresh(&self, record: &AppRecord, running: &dyn Running) -> Result<Refreshed, Error> {
        refresh(record, &self.template, &self.paths, running)
    }

    fn stored(&self, record: &AppRecord) -> AppRecord {
        Store::new(&self.paths).load(&record.id).unwrap()
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.paths.apps)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn state(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut all = snapshot(&self.paths.apps);
        all.extend(snapshot(&self.paths.data));
        all
    }
}

fn snapshot(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    if fs::symlink_metadata(path).unwrap().is_file() {
        return vec![(path.into(), fs::read(path).unwrap())];
    }
    let mut children: Vec<_> = fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    children.sort();
    let mut all = vec![(path.into(), Vec::new())];
    all.extend(children.iter().flat_map(|child| snapshot(child)));
    all
}

fn record(name: &str) -> AppRecord {
    let url = Url::parse("https://mail.google.com/").unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

fn bundle_id(app: &Path) -> String {
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).unwrap();
    info.as_dictionary().unwrap()["CFBundleIdentifier"]
        .as_string()
        .unwrap()
        .to_owned()
}

fn chflags(flag: &str, path: &Path) {
    let status = Command::new("/usr/bin/chflags")
        .args(["-R", flag])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

struct Unlock<'a>(&'a Path);

impl Drop for Unlock<'_> {
    fn drop(&mut self) {
        chflags("nouchg", self.0);
    }
}

// What a restore or a migration does: the same bundle under a new file number.
fn restore(app: &Path) {
    let held = app.with_extension("restoring");
    fs::rename(app, &held).unwrap();
    let status = Command::new("/bin/cp")
        .arg("-R")
        .args([held.as_path(), app])
        .status()
        .unwrap();
    assert!(status.success());
    fs::remove_dir_all(held).unwrap();
}

#[test]
fn create_installs_the_app_and_saves_the_record() {
    let s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    assert_eq!(app, s.paths.apps.join("Mail.app"));
    assert_eq!(s.stored(&record), record);
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn a_taken_name_writes_no_record() {
    let s = setup();
    s.create(&record("Mail")).unwrap();
    let second = record("Mail");
    let error = s.create(&second).unwrap_err();
    assert_eq!(
        error.to_string(),
        "There's already an app called Mail. Choose another name."
    );
    assert_eq!(Store::new(&s.paths).list().len(), 1);
}

#[test]
fn a_record_that_cannot_be_saved_leaves_no_app_behind() {
    let s = setup();
    fs::create_dir_all(&s.paths.data).unwrap();
    fs::write(s.paths.data.join("apps"), "in the way").unwrap();
    let record = record("Mail");
    assert!(matches!(s.create(&record), Err(Error::Io(_))));
    assert_eq!(s.entries(), [""; 0]);
    assert_eq!(find_installed(&record, &s.paths), None);
}

#[test]
fn a_failed_save_never_removes_an_app_that_was_already_there() {
    let s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    fs::remove_dir_all(s.paths.data.join("apps")).unwrap();
    fs::write(s.paths.data.join("apps"), "in the way").unwrap();
    assert!(s.create(&record).is_err());
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn an_address_or_switch_change_only_saves_even_while_running() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.create(&record).unwrap();
    let before = snapshot(&s.paths.apps);
    record.url = "https://docs.google.com/".parse().unwrap();
    record.toolbar = false;
    record.notifications = true;
    record.unread_count = true;
    assert_eq!(s.update(&record, &Fake(true)).unwrap(), app);
    assert_eq!(s.stored(&record), record);
    assert_eq!(snapshot(&s.paths.apps), before);
}

#[test]
fn a_name_or_icon_change_is_refused_while_running() {
    let s = setup();
    let mut renamed = record("Mail");
    s.create(&renamed).unwrap();
    let mut new_icon = renamed.clone();
    renamed.name = "Work".into();
    new_icon.icon = IconSource::Preset("docs".into());
    let before = s.state();
    for record in [renamed, new_icon] {
        let opens_later = OpensLater::default();
        for running in [&Fake(true) as &dyn Running, &opens_later] {
            assert!(matches!(s.update(&record, running), Err(Error::Running)));
            assert_eq!(s.state(), before);
        }
    }
}

#[test]
fn renaming_moves_the_app_and_saves_the_record() {
    let s = setup();
    let mut record = record("Mail");
    s.create(&record).unwrap();
    record.name = "Work".into();
    let app = s.update(&record, &Fake(false)).unwrap();
    assert_eq!(app, s.paths.apps.join("Work.app"));
    assert_eq!(s.entries(), ["Work.app"]);
    assert_eq!(bundle_id(&app), record.id.bundle_id());
    assert_eq!(s.stored(&record), record);
}

#[test]
fn renaming_straight_after_a_restore_replaces_the_app() {
    let s = setup();
    let mut record = record("Mail");
    restore(&s.create(&record).unwrap());
    record.name = "Work".into();
    s.update(&record, &Fake(false)).unwrap();
    assert_eq!(s.entries(), ["Work.app"]);
}

#[test]
fn renaming_a_deleted_app_does_not_bring_it_back() {
    let s = setup();
    let original = record("Mail");
    fs::remove_dir_all(s.create(&original).unwrap()).unwrap();
    let mut record = original.clone();
    record.name = "Work".into();
    let error = s.update(&record, &Fake(false)).unwrap_err();
    assert_eq!(error.to_string(), "Mail isn't installed.");
    assert_eq!(s.entries(), [""; 0]);
    assert_eq!(s.stored(&record), original);
}

#[test]
fn a_rename_is_saved_when_the_old_app_cannot_be_removed() {
    let s = setup();
    let _unlock = Unlock(s.dir.path());
    let mut record = record("Mail");
    let app = s.create(&record).unwrap();
    chflags("uchg", &app.join("Contents/Resources/icon.icns"));
    record.name = "Work".into();
    let result = s.update(&record, &Fake(false));
    assert!(
        matches!(result, Err(Error::NotRemoved { .. })),
        "{result:?}"
    );
    assert_eq!(s.stored(&record), record);
}

#[test]
fn refresh_waits_while_the_app_is_running() {
    let mut s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    s.template.version = "2.0.0".into();
    let before = s.state();
    let opens_later = OpensLater::default();
    for running in [&Fake(true) as &dyn Running, &opens_later] {
        assert_eq!(s.refresh(&record, running).unwrap(), Refreshed::Deferred);
        assert_eq!(s.state(), before);
    }
}

#[test]
fn refresh_leaves_a_current_app_alone() {
    let s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    let before = s.state();
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Current
    );
    assert_eq!(s.state(), before);
}

#[test]
fn refresh_updates_an_old_app_and_keeps_its_bundle_id() {
    let mut s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    s.template.version = "2.0.0".into();
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Updated
    );
    assert_eq!(installed_version(&app), Some("2.0.0".into()));
    assert_eq!(bundle_id(&app), record.id.bundle_id());
    assert_eq!(s.entries(), ["Mail.app"]);
}

#[test]
fn refresh_never_reinstalls_a_deleted_app() {
    let mut s = setup();
    let record = record("Mail");
    fs::remove_dir_all(s.create(&record).unwrap()).unwrap();
    s.template.version = "2.0.0".into();
    let error = s.refresh(&record, &Fake(false)).unwrap_err();
    assert_eq!(error.to_string(), "Mail isn't installed.");
    assert_eq!(s.entries(), [""; 0]);
}

#[test]
fn refresh_goes_by_the_stored_record() {
    let mut s = setup();
    let stale = record("Mail");
    s.create(&stale).unwrap();
    let mut record = stale.clone();
    record.name = "Work".into();
    s.update(&record, &Fake(false)).unwrap();
    s.template.version = "2.0.0".into();
    assert_eq!(s.refresh(&stale, &Fake(false)).unwrap(), Refreshed::Updated);
    assert_eq!(s.entries(), ["Work.app"]);
}

#[test]
fn a_second_operation_on_a_record_waits_for_the_first() {
    let s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    let lock = s
        .paths
        .data
        .join(format!("locks/{}.lock", record.id.as_str()));
    let operations: [&(dyn Fn() + Sync); 3] = [
        &|| {
            let _ = create(&record, &s.template, &s.paths);
        },
        &|| {
            update(&record, &s.template, &s.paths, &Fake(false)).unwrap();
        },
        &|| {
            refresh(&record, &s.template, &s.paths, &Fake(false)).unwrap();
        },
    ];
    for operation in operations {
        let held = File::open(&lock).unwrap();
        held.lock().unwrap();
        let (done, finished) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(move || {
                operation();
                done.send(()).unwrap();
            });
            let early = finished.recv_timeout(Duration::from_millis(500));
            drop(held);
            assert!(early.is_err(), "ran while the record was locked");
        });
    }
    assert!(lock.is_file());
}

#[test]
fn an_app_that_was_never_launched_is_not_running() {
    let id = record("Mail").id.bundle_id();
    assert!(!SystemRunning.is_running(&id));
}
