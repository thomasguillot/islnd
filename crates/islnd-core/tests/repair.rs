use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
};

use islnd_core::{
    AppId, AppRecord, Error, IconSource, Paths, Running, Template, Trash, change, create, repair,
};
use tempfile::TempDir;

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

struct Bin {
    into: PathBuf,
    taken: Cell<u32>,
}

impl Trash for Bin {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        let n = self.taken.replace(self.taken.get() + 1);
        fs::rename(path, self.into.join(n.to_string()))?;
        Ok(())
    }
}

struct Setup {
    dir: TempDir,
    trash: Bin,
    paths: Paths,
    template: Template,
}

impl Setup {
    fn app(&self, name: &str) -> (AppRecord, PathBuf) {
        let url = "https://mail.google.com/".parse().unwrap();
        let record = AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap();
        let (app, record) = create(&record, &self.template, &self.paths).unwrap();
        (record, app)
    }

    fn repair(&self, id: &AppId, running: &dyn Running) -> Result<PathBuf, Error> {
        repair(id, &self.template, &self.paths, running, &self.trash).map(|(app, _)| app)
    }
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    fs::copy("/usr/bin/true", &runtime).unwrap();
    let presets = dir.path().join("presets");
    fs::create_dir(&presets).unwrap();
    fs::write(presets.join("gmail.icns"), ICON).unwrap();
    let into = dir.path().join("trash");
    fs::create_dir(&into).unwrap();
    Setup {
        trash: Bin {
            into,
            taken: Cell::new(0),
        },
        paths: Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        },
        template: Template {
            runtime,
            presets,
            version: "1.0.0".into(),
            hash: Some("a1".into()),
            macos: 26,
        },
        dir,
    }
}

fn executable(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/islnd-runtime")
}

fn info(app: &Path) -> String {
    fs::read_to_string(app.join("Contents/Info.plist")).unwrap()
}

#[test]
fn a_missing_app_is_built_again_with_the_same_id() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();

    assert_eq!(s.repair(&record.id, &Fake(false)).unwrap(), app);

    assert!(executable(&app).is_file());
    assert!(info(&app).contains(&record.id.bundle_id()));
}

#[test]
fn a_broken_bundle_of_ours_goes_to_the_trash_and_is_built_again() {
    for part in ["Contents/MacOS/islnd-runtime", "Contents/Info.plist"] {
        let s = setup();
        let (record, app) = s.app("Mail");
        fs::remove_file(app.join(part)).unwrap();
        fs::write(app.join("kept"), "x").unwrap();

        assert_eq!(s.repair(&record.id, &Fake(false)).unwrap(), app, "{part}");

        assert!(executable(&app).is_file());
        assert!(info(&app).contains(&record.id.bundle_id()));
        assert!(s.dir.path().join("trash/0/kept").is_file());
    }
}

#[test]
fn a_whole_app_is_rebuilt_without_the_trash() {
    let s = setup();
    let (record, app) = s.app("Mail");
    s.repair(&record.id, &Fake(false)).unwrap();
    assert!(executable(&app).is_file());
    assert_eq!(s.trash.taken.get(), 0);
}

#[test]
fn a_broken_bundle_stays_when_its_name_is_taken() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_file(executable(&app)).unwrap();
    let renamed = s.paths.apps.join("Old mail.app");
    fs::rename(&app, &renamed).unwrap();
    fs::create_dir(&app).unwrap();

    let error = s.repair(&record.id, &Fake(false)).unwrap_err();

    assert!(matches!(error, Error::NameTaken(_)), "{error}");
    assert!(renamed.is_dir());
    assert_eq!(s.trash.taken.get(), 0);
}

#[test]
fn an_app_that_is_not_ours_is_never_replaced() {
    for unreadable in [false, true] {
        let s = setup();
        let (record, app) = s.app("Mail");
        if unreadable {
            // Without its Info.plist, and without the number install noted.
            fs::remove_file(app.join("Contents/Info.plist")).unwrap();
            fs::remove_file(
                s.paths
                    .data
                    .join(format!("installed/{}.json", record.id.as_str())),
            )
            .unwrap();
        } else {
            let other = info(&app).replace(record.id.as_str(), "aaaaaaaa");
            fs::write(app.join("Contents/Info.plist"), other).unwrap();
        }
        fs::write(app.join("theirs"), "x").unwrap();

        let error = s.repair(&record.id, &Fake(false)).unwrap_err();

        if unreadable {
            assert!(matches!(error, Error::Unidentified(_)), "{error}");
        } else {
            assert!(matches!(error, Error::NameTaken(_)), "{error}");
        }
        assert!(app.join("theirs").is_file());
        assert_eq!(s.trash.taken.get(), 0);
    }
}

#[test]
fn an_open_app_is_not_repaired() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_file(executable(&app)).unwrap();
    let opens_later = OpensLater::default();
    for running in [&Fake(true) as &dyn Running, &opens_later] {
        let error = s.repair(&record.id, running).unwrap_err();
        assert!(matches!(error, Error::Running), "{error}");
        assert!(!executable(&app).exists());
    }
    // Open still, though its bundle is gone.
    fs::remove_dir_all(&app).unwrap();
    let error = s.repair(&record.id, &Fake(true)).unwrap_err();
    assert!(matches!(error, Error::Running), "{error}");
    assert!(!app.exists());
}

#[test]
fn an_app_without_a_readable_record_is_not_repaired() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();
    fs::write(
        s.paths
            .data
            .join(format!("apps/{}.json", record.id.as_str())),
        "{",
    )
    .unwrap();

    let error = s.repair(&record.id, &Fake(false)).unwrap_err();

    assert!(matches!(error, Error::Format(_)), "{error}");
    assert!(!app.exists());
}

#[test]
fn a_change_to_a_vanished_app_does_not_speak_of_removing() {
    let s = setup();
    let id = AppId::random();

    let changed = change(&id, &s.template, &s.paths, &Fake(false), |_| {}).unwrap_err();
    let repaired = s.repair(&id, &Fake(false)).unwrap_err();

    for error in [changed, repaired] {
        assert!(matches!(error, Error::RecordGone), "{error}");
        assert!(!error.to_string().contains("removed"), "{error}");
    }
}
