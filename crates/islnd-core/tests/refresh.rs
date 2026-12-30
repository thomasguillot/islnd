mod common;

use std::{
    cell::Cell,
    fs::{self, File},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::mpsc,
    thread,
    time::{Duration, SystemTime},
};

use common::processes;
use islnd_core::{
    AppRecord, Error, IconSource, Paths, Refreshed, Running, Store, SystemRunning, Template,
    create, find_installed, hold_open, installed_version, refresh, update,
};
use tempfile::TempDir;
use url::Url;

const ICON: &[u8] = b"icns\0\0\0\x08";

struct Fake(bool);

impl Running for Fake {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        self.0
    }
}

// Closed when first asked, open from then on.
#[derive(Default)]
struct OpensLater(Cell<u32>);

impl Running for OpensLater {
    fn is_running(&self, _: &str, _: &Path) -> bool {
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
        fs::write(presets.join(format!("{slug}-classic.icns")), CLASSIC_ICON).unwrap();
    }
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
    Setup {
        dir,
        paths,
        template,
    }
}

impl Setup {
    fn create(&self, record: &AppRecord) -> Result<PathBuf, Error> {
        create(record, &self.template, &self.paths).map(|(app, _)| app)
    }

    fn update(&self, record: &AppRecord, running: &dyn Running) -> Result<PathBuf, Error> {
        update(record, &self.template, &self.paths, running).map(|(app, _)| app)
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
    record.tabs = false;
    record.notifications = true;
    record.unread_count = true;
    assert_eq!(s.update(&record, &Fake(true)).unwrap(), app);
    assert_eq!(s.stored(&record), record);
    assert_eq!(snapshot(&s.paths.apps), before);
}

#[test]
fn each_app_keeps_its_own_choice_of_tabs() {
    let mut s = setup();
    let mut mail = record("Work Gmail");
    mail.tabs = false;
    let docs = record("Docs");
    let mail_app = s.create(&mail).unwrap();
    s.create(&docs).unwrap();
    let both = |s: &Setup| (s.stored(&mail).tabs, s.stored(&docs).tabs);
    assert_eq!(both(&s), (false, true));

    // Turning them on and off again only saves, even while the apps are open.
    let before = snapshot(&s.paths.apps);
    for tabs in [true, false] {
        let mut changed = mail.clone();
        changed.tabs = tabs;
        s.update(&changed, &Fake(true)).unwrap();
        assert_eq!(both(&s), (tabs, true));
    }
    assert_eq!(snapshot(&s.paths.apps), before);

    let mut renamed = mail.clone();
    renamed.name = "Mail".into();
    assert_ne!(s.update(&renamed, &Fake(false)).unwrap(), mail_app);
    assert_eq!(both(&s), (false, true));

    s.template.version = "2.0.0".into();
    for record in [&mail, &docs] {
        assert_eq!(s.refresh(record, &Fake(false)).unwrap(), Refreshed::Updated);
    }
    assert_eq!(both(&s), (false, true));
}

#[test]
fn a_name_or_icon_change_is_refused_while_running() {
    let s = setup();
    let mut renamed = record("Mail");
    s.create(&renamed).unwrap();
    let mut new_icon = renamed.clone();
    renamed.name = "Work".into();
    new_icon.icon = IconSource::Preset("docs".into());
    drop(hold_open(&renamed.id, &s.paths, Duration::ZERO).unwrap());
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
fn an_app_that_holds_its_open_lock_is_not_replaced() {
    let mut s = setup();
    let mut record = record("Mail");
    s.create(&record).unwrap();
    let held = hold_open(&record.id, &s.paths, Duration::ZERO).unwrap();
    s.template.version = "2.0.0".into();
    let refreshed = s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(refreshed, Refreshed::Deferred);
    record.tabs = false;
    s.update(&record, &Fake(false)).unwrap();
    record.name = "Work".into();
    let renamed = s.update(&record, &Fake(false));
    assert!(matches!(renamed, Err(Error::Running)));
    assert_eq!(s.entries(), ["Mail.app"]);
    drop(held);
    s.update(&record, &Fake(false)).unwrap();
    assert_eq!(s.entries(), ["Work.app"]);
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
    drop(hold_open(&record.id, &s.paths, Duration::ZERO).unwrap());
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
fn refresh_has_nothing_waiting_for_an_open_app_that_is_current() {
    let s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    assert_eq!(s.refresh(&record, &Fake(true)).unwrap(), Refreshed::Current);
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
fn refresh_brings_another_program_of_the_same_version() {
    let mut s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    let program = app.join("Contents/MacOS/islnd-runtime");
    let before = fs::read(&program).unwrap();
    fs::copy("/usr/bin/false", &s.template.runtime).unwrap();
    s.template.hash = Some("b2".into());
    let refresh = || s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(
        s.refresh(&record, &Fake(true)).unwrap(),
        Refreshed::Deferred
    );
    assert_eq!(refresh(), Refreshed::Updated);
    assert_ne!(fs::read(&program).unwrap(), before);
    assert_eq!(bundle_id(&app), record.id.bundle_id());
    assert_eq!(refresh(), Refreshed::Current);
}

#[test]
fn a_damaged_program_never_takes_the_place_of_a_working_app() {
    let mut s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    let before = snapshot(&s.paths.apps);
    s.template.hash = Some("b2".into());
    let whole = fs::read(&s.template.runtime).unwrap();
    let mut changed = whole.clone();
    let middle = whole.len() / 2;
    changed[middle..middle + 4096].fill(0xff);
    for damaged in [&[][..], &whole[..middle], &changed] {
        fs::write(&s.template.runtime, damaged).unwrap();
        let result = s.refresh(&record, &Fake(false));
        assert!(matches!(result, Err(Error::Tool { .. })), "{result:?}");
        assert_eq!(snapshot(&s.paths.apps), before);
    }
    fs::write(&s.template.runtime, whole).unwrap();
    let refreshed = s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(refreshed, Refreshed::Updated);
}

#[test]
fn refresh_updates_an_app_without_a_hash_once() {
    let mut s = setup();
    let record = record("Mail");
    let hash = s.template.hash.take();
    s.create(&record).unwrap();
    s.template.hash = hash;
    let refresh = || s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(refresh(), Refreshed::Updated);
    assert_eq!(refresh(), Refreshed::Current);
}

#[test]
fn refresh_rebuilds_an_app_built_before_the_current_format() {
    let s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    let file = app.join("Contents/Info.plist");
    for old in [None, Some(1)] {
        let mut info = plist::Value::from_file(&file)
            .unwrap()
            .into_dictionary()
            .unwrap();
        info.remove("IslndFormat");
        info.remove("NSAppTransportSecurity");
        if let Some(format) = old {
            info.insert("IslndFormat".into(), format.into());
        }
        plist::Value::Dictionary(info).to_file_xml(&file).unwrap();
        assert_eq!(
            s.refresh(&record, &Fake(false)).unwrap(),
            Refreshed::Updated,
            "{old:?}"
        );
        let info = plist::Value::from_file(&file).unwrap();
        assert!(
            info.as_dictionary()
                .unwrap()
                .contains_key("NSAppTransportSecurity")
        );
        assert_eq!(
            s.refresh(&record, &Fake(false)).unwrap(),
            Refreshed::Current
        );
    }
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
    let _turn = processes();
    let s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    assert!(!SystemRunning.is_running(&record.id.bundle_id(), &app));
}

const OTHER_ICON: &[u8] = b"icns\0\0\0\x09!";

impl Setup {
    fn custom(&self, name: &str) -> (AppRecord, PathBuf) {
        let source = self.dir.path().join("mine.icns");
        fs::write(&source, ICON).unwrap();
        let mut record = record(name);
        record.icon = IconSource::File(source.clone());
        (record, source)
    }

    fn copy_of(&self, record: &AppRecord) -> PathBuf {
        self.paths
            .data
            .join(format!("icons/{}.icns", record.id.as_str()))
    }

    fn icons(&self) -> usize {
        fs::read_dir(self.paths.data.join("icons")).map_or(0, Iterator::count)
    }
}

fn bundled_icon(app: &Path) -> Vec<u8> {
    fs::read(app.join("Contents/Resources/icon.icns")).unwrap()
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn create_keeps_a_copy_of_a_custom_icon() {
    let s = setup();
    let (record, _) = s.custom("Mail");
    let app = s.create(&record).unwrap();
    let copy = s.copy_of(&record);
    assert_eq!(fs::read(&copy).unwrap(), ICON);
    assert_eq!(s.stored(&record).icon, IconSource::Custom);
    assert_eq!(bundled_icon(&app), ICON);
    assert_eq!(s.icons(), 1);
}

#[test]
fn a_failed_create_keeps_no_icon() {
    let s = setup();
    s.create(&record("Mail")).unwrap();
    let (taken, _) = s.custom("Mail");
    assert!(matches!(s.create(&taken), Err(Error::NameTaken(_))));
    assert_eq!(s.icons(), 0);

    let apps = s.paths.data.join("apps");
    let (unsaved, _) = s.custom("Work");
    set_mode(&apps, 0o500);
    let result = s.create(&unsaved);
    set_mode(&apps, 0o755);
    assert!(matches!(result, Err(Error::Io(_))), "{result:?}");
    assert_eq!(s.icons(), 0);
    assert_eq!(s.entries(), ["Mail.app"]);
}

#[test]
fn refresh_and_rename_work_after_the_original_icon_is_deleted() {
    let mut s = setup();
    let (record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    fs::remove_file(source).unwrap();
    s.template.version = "2.0.0".into();
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Updated
    );
    let mut renamed = s.stored(&record);
    renamed.name = "Work".into();
    let app = s.update(&renamed, &Fake(false)).unwrap();
    assert_eq!(bundled_icon(&app), ICON);
    assert_eq!(s.stored(&record), renamed);
}

#[test]
fn an_unchanged_custom_icon_only_saves_even_while_running() {
    let s = setup();
    let (mut record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    let before = (snapshot(&s.paths.apps), s.stored(&record).icon);

    record.toolbar = false;
    s.update(&record, &Fake(true)).unwrap();
    assert_eq!(s.stored(&record).icon, before.1);

    fs::remove_file(source).unwrap();
    let mut stored = s.stored(&record);
    stored.notifications = true;
    s.update(&stored, &Fake(true)).unwrap();
    assert_eq!(s.stored(&record), stored);
    assert_eq!(snapshot(&s.paths.apps), before.0);
    assert_eq!(fs::read(s.copy_of(&record)).unwrap(), ICON);
}

#[test]
fn new_contents_at_the_original_path_are_a_new_icon() {
    let s = setup();
    let (record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    fs::write(source, OTHER_ICON).unwrap();
    assert!(matches!(
        s.update(&record, &Fake(true)),
        Err(Error::Running)
    ));
    let app = s.update(&record, &Fake(false)).unwrap();
    assert_eq!(bundled_icon(&app), OTHER_ICON);
    assert_eq!(fs::read(s.copy_of(&record)).unwrap(), OTHER_ICON);
    assert_eq!(s.icons(), 1);
}

#[test]
fn a_failed_update_keeps_the_previous_icon() {
    let s = setup();
    let (record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    s.create(&self::record("Work")).unwrap();
    let stored = s.stored(&record);
    fs::write(&source, OTHER_ICON).unwrap();
    let preset = IconSource::Preset("docs".into());

    let mut taken = record.clone();
    taken.name = "Work".into();
    for icon in [record.icon.clone(), preset.clone()] {
        taken.icon = icon;
        assert!(matches!(
            s.update(&taken, &Fake(false)),
            Err(Error::NameTaken(_))
        ));
    }

    let apps = s.paths.data.join("apps");
    let ino = fs::metadata(s.copy_of(&record)).unwrap().ino();
    let mut unsaved = record.clone();
    for icon in [record.icon.clone(), preset] {
        unsaved.icon = icon;
        set_mode(&apps, 0o500);
        let result = s.update(&unsaved, &Fake(false));
        set_mode(&apps, 0o755);
        assert!(matches!(result, Err(Error::NotSaved { .. })), "{result:?}");
    }

    assert_eq!(fs::metadata(s.copy_of(&record)).unwrap().ino(), ino);
    assert_eq!(s.stored(&record), stored);
    assert_eq!(fs::read(s.copy_of(&record)).unwrap(), ICON);
    assert_eq!(s.icons(), 1);
}

#[test]
fn switching_to_a_preset_removes_the_copy() {
    let s = setup();
    let (mut record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    record.icon = IconSource::Preset("docs".into());
    s.update(&record, &Fake(false)).unwrap();
    assert_eq!(s.icons(), 0);
    assert!(source.is_file());
    assert_eq!(s.stored(&record), record);

    record.icon = IconSource::File(source);
    s.update(&record, &Fake(false)).unwrap();
    assert_eq!(s.stored(&record).icon, IconSource::Custom);
}

fn unwritable_records<T>(s: &Setup, action: impl FnOnce() -> T) -> T {
    let apps = s.paths.data.join("apps");
    set_mode(&apps, 0o500);
    let result = action();
    set_mode(&apps, 0o755);
    result
}

#[test]
fn create_and_update_return_the_saved_record() {
    let s = setup();
    let (record, _) = s.custom("Mail");
    let (app, mut saved) = create(&record, &s.template, &s.paths).unwrap();
    assert_eq!(saved.icon, IconSource::Custom);
    assert_eq!(saved, s.stored(&record));
    let (_, again) = update(&record, &s.template, &s.paths, &Fake(true)).unwrap();
    assert_eq!(again, saved);
    saved.name = "Work".into();
    let (renamed, returned) = update(&saved, &s.template, &s.paths, &Fake(false)).unwrap();
    assert_ne!(renamed, app);
    assert_eq!(returned, s.stored(&record));
}

#[test]
fn a_custom_icon_survives_moving_the_data_folder() {
    let mut s = setup();
    let (record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    fs::remove_file(source).unwrap();
    let moved = s.dir.path().join("moved");
    fs::rename(&s.paths.data, &moved).unwrap();
    s.paths.data = moved;
    s.template.version = "2.0.0".into();
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Updated
    );
}

#[test]
fn a_change_that_cannot_be_saved_says_the_app_was_changed() {
    let s = setup();
    let mut record = record("Mail");
    s.create(&record).unwrap();
    let again = unwritable_records(&s, || s.create(&record));
    record.name = "Work".into();
    let renamed = unwritable_records(&s, || s.update(&record, &Fake(false)));
    for result in [again, renamed] {
        let error = result.unwrap_err();
        assert!(
            matches!(&error, Error::NotSaved { leftover: None, .. }),
            "{error:?}"
        );
        let message = error.to_string();
        assert!(message.starts_with("The app was changed, but its settings couldn't be saved"));
        assert!(message.contains("Permission denied"), "{message}");
    }
}

#[test]
fn an_unsaved_change_still_reports_the_previous_version_left_behind() {
    for rename in [false, true] {
        let s = setup();
        let _unlock = Unlock(s.dir.path());
        let mut record = record("Mail");
        let app = s.create(&record).unwrap();
        chflags("uchg", &app.join("Contents/Resources/icon.icns"));
        if rename {
            record.name = "Work".into();
        }
        let result = unwritable_records(&s, || {
            if rename {
                s.update(&record, &Fake(false))
            } else {
                s.create(&record)
            }
        });
        let error = result.unwrap_err();
        let Error::NotSaved {
            leftover: Some((leftover, _)),
            ..
        } = &error
        else {
            panic!("{error:?}");
        };
        assert!(leftover.join("Contents").exists());
        let message = error.to_string();
        assert!(message.contains(leftover.to_str().unwrap()), "{message}");
        assert!(message.contains("Permission denied"), "{message}");
    }
}

struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// A process with a deleted executable counts for every bundle, so these tests take turns.

// A bundle holding a copy of sleep under the given name, and that copy running.
fn start_inside(s: &Setup, name: &str) -> (PathBuf, PathBuf, Ended) {
    let app = s.dir.path().join("Fake.app");
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&macos).unwrap();
    let program = macos.join(name);
    fs::copy("/bin/sleep", &program).unwrap();
    // A copy of a system binary is killed at launch unless it is signed again.
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&program)
        .status()
        .unwrap();
    assert!(signed.success());
    let child = Ended(Command::new(&program).arg("60").spawn().unwrap());
    thread::sleep(Duration::from_millis(500));
    (app, program, child)
}

fn open(app: &Path) -> bool {
    SystemRunning.is_running(&record("Mail").id.bundle_id(), app)
}

#[test]
fn a_process_started_from_inside_the_bundle_counts_as_running() {
    let _turn = processes();
    let s = setup();
    let (app, _, child) = start_inside(&s, "sleep");
    let neighbor = s.dir.path().join("Fake");
    fs::create_dir(&neighbor).unwrap();
    assert!(open(&app));
    assert!(!open(&neighbor));
    drop(child);
    assert!(!open(&app));
}

#[test]
fn the_bundle_is_recognized_through_the_data_volume() {
    let _turn = processes();
    let s = setup();
    let (app, _, _child) = start_inside(&s, "sleep");
    let real = fs::canonicalize(app).unwrap();
    let other = Path::new("/System/Volumes/Data").join(real.strip_prefix("/").unwrap());
    assert!(other.is_dir());
    assert!(open(&other));
}

#[test]
fn a_process_whose_executable_was_deleted_counts_as_running() {
    let _turn = processes();
    let s = setup();
    let (app, program, mut child) = start_inside(&s, "islnd-runtime");
    fs::remove_file(program).unwrap();
    assert!(open(&app));

    // Ended but not yet collected, and then collected.
    child.0.kill().unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(!open(&app));
    child.0.wait().unwrap();
    assert!(!open(&app));
}

#[test]
fn a_bundle_path_that_cannot_be_resolved_counts_as_running() {
    let _turn = processes();
    let s = setup();
    let (app, _, _child) = start_inside(&s, "sleep");
    fs::rename(&app, s.dir.path().join("Moved.app")).unwrap();
    assert!(open(&app));
}

#[test]
fn refresh_is_not_held_back_by_the_processes_on_this_mac() {
    let _turn = processes();
    let mut s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    s.template.version = "2.0.0".into();
    assert_eq!(
        s.refresh(&record, &SystemRunning).unwrap(),
        Refreshed::Updated
    );
}

const CLASSIC_ICON: &[u8] = b"icns\0\0\0\x09c";

#[test]
fn refresh_rebuilds_an_app_whose_icon_set_no_longer_fits() {
    let mut s = setup();
    s.template.macos = 15;
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    assert_eq!(bundled_icon(&app), CLASSIC_ICON);
    for (macos, bytes) in [(26, ICON), (15, CLASSIC_ICON)] {
        s.template.macos = macos;
        assert_eq!(
            s.refresh(&record, &Fake(true)).unwrap(),
            Refreshed::Deferred
        );
        assert_eq!(
            s.refresh(&record, &Fake(false)).unwrap(),
            Refreshed::Updated
        );
        assert_eq!(bundled_icon(&app), bytes);
        assert_eq!(
            s.refresh(&record, &Fake(false)).unwrap(),
            Refreshed::Current
        );
    }
    s.template.macos = 13;
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Current
    );
}

#[test]
fn a_custom_icon_is_not_rebuilt_for_a_new_macos_version() {
    let mut s = setup();
    s.template.macos = 15;
    let (record, _) = s.custom("Mail");
    s.create(&record).unwrap();
    s.template.macos = 26;
    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Current
    );
}

#[test]
fn refresh_leaves_the_app_alone_when_the_classic_icon_is_missing() {
    let mut s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    let missing = s.template.presets.join("gmail-classic.icns");
    fs::remove_file(&missing).unwrap();
    s.template.macos = 15;
    let error = s.refresh(&record, &Fake(false)).unwrap_err().to_string();
    assert!(error.contains(missing.to_str().unwrap()), "{error}");
    assert_eq!(bundled_icon(&app), ICON);
}

#[test]
fn an_icon_that_cannot_be_put_in_place_leaves_no_previous_copy() {
    let s = setup();
    let (mut record, source) = s.custom("Mail");
    s.create(&record).unwrap();
    let ino = fs::metadata(s.copy_of(&record)).unwrap().ino();
    fs::write(source, OTHER_ICON).unwrap();
    record.name = "Work".into();
    // The staged icon is the only hidden file in the folder, and goes just before it is placed.
    let icons = s.paths.data.join("icons");
    let running = RemovesStaged(icons, Cell::new(0));
    assert!(matches!(
        s.update(&record, &running),
        Err(Error::NotSaved { .. })
    ));
    assert_eq!(fs::metadata(s.copy_of(&record)).unwrap().ino(), ino);
    assert_eq!(s.icons(), 1);
}

struct RemovesStaged(PathBuf, Cell<u32>);

impl Running for RemovesStaged {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        if self.1.replace(self.1.get() + 1) > 0 {
            for entry in fs::read_dir(&self.0).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name().to_string_lossy().starts_with('.') {
                    fs::remove_file(entry.path()).unwrap();
                }
            }
        }
        false
    }
}

#[test]
fn leftover_previous_icons_are_removed_by_the_next_operation_on_their_record() {
    let s = setup();
    let (record, _) = s.custom("Mail");
    s.create(&record).unwrap();
    let icons = s.paths.data.join("icons");
    let previous = |id: &str| icons.join(format!("{id}.previous-abc123.icns"));
    let ours = previous(record.id.as_str());
    let theirs = previous("abcd2345");
    fs::write(&theirs, ICON).unwrap();
    let operations: [&dyn Fn(); 3] = [
        &|| {
            s.create(&record).unwrap();
        },
        &|| {
            s.update(&s.stored(&record), &Fake(true)).unwrap();
        },
        &|| {
            s.refresh(&record, &Fake(false)).unwrap();
        },
    ];
    for operation in operations {
        fs::write(&ours, ICON).unwrap();
        operation();
        assert!(!ours.exists());
        assert!(theirs.exists());
        assert!(s.copy_of(&record).is_file());
    }
}

fn set_aside_icon(s: &Setup, record: &AppRecord, tag: &str, bytes: &[u8], age: u64) -> PathBuf {
    let file = s
        .paths
        .data
        .join(format!("icons/{}.previous-{tag}.icns", record.id.as_str()));
    fs::write(&file, bytes).unwrap();
    File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(age))
        .unwrap();
    file
}

#[test]
fn the_newest_set_aside_icon_is_put_back_when_the_icon_is_missing() {
    let mut s = setup();
    let (record, _) = s.custom("Mail");
    let app = s.create(&record).unwrap();
    fs::remove_file(s.copy_of(&record)).unwrap();
    let older = set_aside_icon(&s, &record, "aaa", b"older", 600);
    let newest = set_aside_icon(&s, &record, "bbb", OTHER_ICON, 60);
    let oldest = set_aside_icon(&s, &record, "ccc", b"oldest", 6000);
    s.template.version = "2.0.0".into();

    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Updated
    );

    assert_eq!(fs::read(s.copy_of(&record)).unwrap(), OTHER_ICON);
    assert_eq!(bundled_icon(&app), OTHER_ICON);
    assert!(!newest.exists());
    assert!(older.exists() && oldest.exists());

    s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(s.icons(), 1);
}

#[test]
fn set_aside_icons_of_a_preset_app_are_removed() {
    let s = setup();
    let record = record("Mail");
    s.create(&record).unwrap();
    fs::create_dir_all(s.paths.data.join("icons")).unwrap();
    set_aside_icon(&s, &record, "aaa", ICON, 60);
    s.refresh(&record, &Fake(false)).unwrap();
    assert_eq!(s.icons(), 0);
}

#[test]
fn set_aside_icons_are_kept_when_the_record_cannot_be_read() {
    let s = setup();
    let (record, _) = s.custom("Mail");
    s.create(&record).unwrap();
    let aside = set_aside_icon(&s, &record, "aaa", ICON, 60);
    fs::write(Store::new(&s.paths).file(&record.id), "{").unwrap();
    assert!(s.refresh(&record, &Fake(false)).is_err());
    assert!(aside.exists());
    assert!(s.copy_of(&record).exists());
}

#[test]
fn refresh_hardens_an_app_made_before_apps_were_hardened() {
    let s = setup();
    let record = record("Mail");
    let app = s.create(&record).unwrap();
    let file = app.join("Contents/Info.plist");
    let mut info = plist::Value::from_file(&file)
        .unwrap()
        .into_dictionary()
        .unwrap();
    info.insert("IslndFormat".into(), 2.into());
    plist::Value::Dictionary(info).to_file_xml(&file).unwrap();
    let codesign = |args: &[&str]| {
        let output = std::process::Command::new("/usr/bin/codesign")
            .args(args)
            .arg(&app)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stderr).unwrap()
    };
    codesign(&["--force", "--sign", "-"]);
    assert!(codesign(&["-d", "--verbose=2"]).contains("flags=0x2(adhoc)"));

    assert_eq!(
        s.refresh(&record, &Fake(false)).unwrap(),
        Refreshed::Updated
    );

    assert!(codesign(&["-d", "--verbose=2"]).contains("flags=0x10002(adhoc,runtime)"));
    assert_eq!(bundle_id(&app), record.id.bundle_id());
}
