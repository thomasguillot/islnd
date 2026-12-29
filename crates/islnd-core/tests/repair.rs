use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
};

use islnd_core::{AppId, AppRecord, Error, IconSource, Paths, Running, Template, create, repair};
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

struct Setup {
    _dir: TempDir,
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
        repair(id, &self.template, &self.paths, running).map(|(app, _)| app)
    }
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    fs::copy("/usr/bin/true", &runtime).unwrap();
    let presets = dir.path().join("presets");
    fs::create_dir(&presets).unwrap();
    fs::write(presets.join("gmail.icns"), ICON).unwrap();
    Setup {
        paths: Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        },
        template: Template {
            runtime,
            presets,
            version: "1.0.0".into(),
            macos: 26,
        },
        _dir: dir,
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
fn a_broken_bundle_of_ours_is_replaced() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_file(executable(&app)).unwrap();

    s.repair(&record.id, &Fake(false)).unwrap();

    assert!(executable(&app).is_file());
}

#[test]
fn an_app_that_is_not_ours_is_never_replaced() {
    for broken in [false, true] {
        let s = setup();
        let (record, app) = s.app("Mail");
        if broken {
            // Without its Info.plist a bundle can't be told from anyone's.
            fs::remove_file(app.join("Contents/Info.plist")).unwrap();
        } else {
            let other = info(&app).replace(record.id.as_str(), "aaaaaaaa");
            fs::write(app.join("Contents/Info.plist"), other).unwrap();
        }
        fs::write(app.join("theirs"), "x").unwrap();

        let error = s.repair(&record.id, &Fake(false)).unwrap_err();

        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert!(app.join("theirs").is_file());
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
