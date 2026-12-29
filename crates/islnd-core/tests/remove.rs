use std::{
    cell::RefCell,
    fs::{self, File},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use islnd_core::{
    AppId, AppRecord, Error, IconSource, Paths, Running, SessionState, SiteData, Store,
    SystemRunning, SystemTrash, Template, Trash, clear_data, create, delete,
};
use tempfile::TempDir;

const ICON: &[u8] = b"icns\0\0\0\x08";

// Both look at the processes on this Mac, and one of them starts one.
static PROCESSES: Mutex<()> = Mutex::new(());

struct Fake(bool);

impl Running for Fake {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        self.0
    }
}

struct FakeTrash {
    into: PathBuf,
    fails: bool,
    taken: RefCell<Vec<PathBuf>>,
}

impl Trash for FakeTrash {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        if self.fails {
            return Err(std::io::Error::other("the Trash is full").into());
        }
        let mut taken = self.taken.borrow_mut();
        fs::rename(path, self.into.join(taken.len().to_string()))?;
        taken.push(path.to_owned());
        Ok(())
    }
}

struct Setup {
    dir: TempDir,
    paths: Paths,
    data: SiteData,
    template: Template,
    trash: FakeTrash,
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
        paths: Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        },
        data: SiteData {
            library: dir.path().join("Library"),
        },
        template: Template {
            runtime,
            presets,
            version: "1.0.0".into(),
            macos: 26,
        },
        trash: FakeTrash {
            into,
            fails: false,
            taken: RefCell::default(),
        },
        dir,
    }
}

fn places(id: &str) -> [String; 7] {
    let bundle = format!("com.thomasguillot.islnd.site.{id}");
    [
        format!("WebKit/{bundle}"),
        format!("HTTPStorages/{bundle}"),
        format!("HTTPStorages/{bundle}.binarycookies"),
        format!("Caches/{bundle}"),
        format!("Preferences/{bundle}.plist"),
        format!("Saved Application State/{bundle}.savedState"),
        format!("Application Support/{bundle}"),
    ]
}

fn is_file_place(place: &str) -> bool {
    place.ends_with(".binarycookies") || place.ends_with(".plist")
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn new_record(name: &str) -> AppRecord {
    let url = "https://mail.google.com/".parse().unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

impl Setup {
    fn fill(&self, id: &AppId) {
        for place in places(id.as_str()) {
            let path = self.data.library.join(&place);
            if is_file_place(&place) {
                write(&path, b"12345");
            } else {
                write(&path.join("deep/file"), b"123");
            }
        }
    }

    fn fill_others(&self, id: &AppId) {
        for place in places(id.as_str()).iter().skip(1) {
            let path = self.data.library.join(place);
            if is_file_place(place) {
                write(&path, b"12345");
            } else {
                write(&path.join("deep/file"), b"123");
            }
        }
    }

    fn left(&self, id: &AppId) -> Vec<String> {
        places(id.as_str())
            .into_iter()
            .filter(|place| there(&self.data.library.join(place)))
            .collect()
    }

    fn app(&self, name: &str) -> (AppRecord, PathBuf) {
        let record = new_record(name);
        let (app, record) = create(&record, &self.template, &self.paths).unwrap();
        self.fill(&record.id);
        SessionState::default()
            .save(&self.paths, &record.id)
            .unwrap();
        for file in self.kept(&record.id) {
            if !file.exists() {
                write(&file, b"x");
            }
        }
        (record, app)
    }

    // The icon copy, the state, the number list and the record.
    fn kept(&self, id: &AppId) -> [PathBuf; 4] {
        let id = id.as_str();
        [
            format!("icons/{id}.icns"),
            format!("state/{id}.json"),
            format!("installed/{id}.json"),
            format!("apps/{id}.json"),
        ]
        .map(|file| self.paths.data.join(file))
    }

    fn delete(&self, id: &AppId) -> Result<(), Error> {
        delete(id, &self.data, &self.paths, &Fake(false), &self.trash)
    }

    fn clear(&self, id: &AppId) -> Result<(), Error> {
        clear_data(id, &self.data, &self.paths, &Fake(false))
    }
}

#[test]
fn folders_are_exactly_the_seven_places_named_by_the_bundle_id() {
    let data = SiteData {
        library: "/somewhere/Library".into(),
    };
    let id = AppId::parse("abcd2345").unwrap();
    let expected: Vec<_> = places("abcd2345")
        .iter()
        .map(|place| data.library.join(place))
        .collect();
    assert_eq!(data.folders(&id), expected);
}

#[test]
fn the_system_library_is_the_home_library() {
    let home = std::env::home_dir().unwrap();
    assert_eq!(SiteData::system().library, home.join("Library"));
}

#[test]
fn size_counts_the_files_in_those_places_and_follows_no_link() {
    let s = setup();
    let id = AppId::random();
    assert_eq!(s.data.size(&id), 0);
    s.fill(&id);
    let outside = s.dir.path().join("outside");
    write(&outside.join("big"), &[0; 1000]);
    let [webkit, ..] = places(id.as_str());
    symlink(&outside, s.data.library.join(webkit).join("link")).unwrap();
    assert_eq!(s.data.size(&id), 5 * 3 + 2 * 5);
}

#[test]
fn clearing_removes_the_data_and_nothing_near_it() {
    let s = setup();
    let id = AppId::parse("abcd2345").unwrap();
    s.fill(&id);
    let mut near = Vec::new();
    for place in places(id.as_str()) {
        for neighbor in [
            format!("{place}x"),
            format!("{place}.backup"),
            place.replace("abcd2345", "abcd2346"),
        ] {
            let path = s.data.library.join(neighbor);
            write(&path, b"mine");
            near.push(path);
        }
    }

    s.clear(&id).unwrap();

    assert_eq!(s.left(&id), Vec::<String>::new());
    for path in near {
        assert!(there(&path), "{}", path.display());
    }
    for place in places(id.as_str()) {
        assert!(s.data.library.join(place).parent().unwrap().is_dir());
    }
    s.clear(&id).unwrap();
}

#[test]
fn a_link_is_removed_and_never_followed() {
    let s = setup();
    let id = AppId::random();
    let outside = s.dir.path().join("outside");
    write(&outside.join("folder/file"), b"keep");
    write(&outside.join("file"), b"keep");
    for place in places(id.as_str()) {
        let path = s.data.library.join(&place);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let target = if is_file_place(&place) {
            "file"
        } else {
            "folder"
        };
        symlink(outside.join(target), path).unwrap();
    }
    let [webkit, ..] = places(id.as_str());
    let path = s.data.library.join(webkit);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    symlink(&outside, path.join("inner")).unwrap();

    s.clear(&id).unwrap();

    assert_eq!(s.left(&id), Vec::<String>::new());
    assert_eq!(fs::read(outside.join("folder/file")).unwrap(), b"keep");
    assert_eq!(fs::read(outside.join("file")).unwrap(), b"keep");
}

#[test]
fn a_running_app_keeps_everything() {
    let s = setup();
    let (record, app) = s.app("Mail");

    let cleared = clear_data(&record.id, &s.data, &s.paths, &Fake(true));
    let deleted = delete(&record.id, &s.data, &s.paths, &Fake(true), &s.trash);

    assert!(matches!(cleared, Err(Error::Running)));
    assert!(matches!(deleted, Err(Error::Running)));
    assert!(app.is_dir());
    assert_eq!(s.left(&record.id).len(), 7);
    assert!(s.kept(&record.id).iter().all(|file| file.is_file()));
    assert!(s.trash.taken.borrow().is_empty());
}

#[test]
fn delete_trashes_the_app_and_removes_what_is_its_own() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let (other, other_app) = s.app("Other");
    let set_aside = s
        .paths
        .data
        .join(format!("icons/{}.previous-abc.icns", record.id.as_str()));
    write(&set_aside, b"old");

    s.delete(&record.id).unwrap();

    assert_eq!(*s.trash.taken.borrow(), std::slice::from_ref(&app));
    assert!(!there(&app));
    assert_eq!(s.left(&record.id), Vec::<String>::new());
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
    assert!(!there(&set_aside));
    assert!(other_app.is_dir());
    assert_eq!(s.left(&other.id).len(), 7);
    assert!(s.kept(&other.id).iter().all(|file| file.is_file()));
}

#[test]
fn delete_trashes_the_original_under_its_new_name_and_no_copy() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let renamed = s.paths.apps.join("Post.app");
    fs::rename(&app, &renamed).unwrap();
    let status = Command::new("/bin/cp")
        .arg("-R")
        .arg(&renamed)
        .arg(&app)
        .status()
        .unwrap();
    assert!(status.success());

    s.delete(&record.id).unwrap();

    assert_eq!(*s.trash.taken.borrow(), [renamed]);
    assert!(app.is_dir());
}

#[test]
fn another_app_at_the_records_name_is_left_alone() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();
    let (_, other) = s.app("Mail");
    assert_eq!(app, other);

    s.delete(&record.id).unwrap();

    assert!(other.is_dir());
    assert!(s.trash.taken.borrow().is_empty());
}

#[test]
fn delete_cleans_up_after_an_app_that_is_already_gone() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();

    s.delete(&record.id).unwrap();

    assert!(s.trash.taken.borrow().is_empty());
    assert_eq!(s.left(&record.id), Vec::<String>::new());
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
    s.delete(&record.id).unwrap();
}

#[test]
fn delete_works_on_an_app_whose_record_cant_be_read() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::write(Store::new(&s.paths).file(&record.id), "{").unwrap();

    s.delete(&record.id).unwrap();

    assert!(!there(&app));
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
}

#[test]
fn nothing_else_is_removed_when_trashing_fails() {
    let mut s = setup();
    let (record, app) = s.app("Mail");
    s.trash.fails = true;

    let error = s.delete(&record.id).unwrap_err();

    assert!(error.to_string().contains("the Trash is full"), "{error}");
    assert!(app.is_dir());
    assert_eq!(s.left(&record.id).len(), 7);
    assert!(s.kept(&record.id).iter().all(|file| file.is_file()));
}

#[test]
fn what_cant_be_removed_is_named_and_the_delete_can_be_run_again() {
    let s = setup();
    let (record, _) = s.app("Mail");
    let [webkit, ..] = places(record.id.as_str());
    let stuck = s.data.library.join(&webkit);
    let locked = stuck.join("deep");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

    let cleared = s.clear(&record.id).map_err(|e| e.to_string());
    s.fill_others(&record.id);
    let deleted = s.delete(&record.id).map_err(|e| e.to_string());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

    for error in [cleared.unwrap_err(), deleted.unwrap_err()] {
        assert!(error.contains(stuck.to_str().unwrap()), "{error}");
    }
    assert_eq!(s.left(&record.id), [webkit]);
    let [icon, state, list, saved] = s.kept(&record.id);
    assert!(!there(&icon) && !there(&state));
    assert!(list.is_file() && saved.is_file());

    s.delete(&record.id).unwrap();

    assert_eq!(s.left(&record.id), Vec::<String>::new());
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
}

#[test]
fn delete_and_clear_wait_for_the_records_lock() {
    for deleting in [true, false] {
        let s = setup();
        let (record, _) = s.app("Mail");
        let lock = File::options()
            .write(true)
            .open(
                s.paths
                    .data
                    .join(format!("locks/{}.lock", record.id.as_str())),
            )
            .unwrap();
        lock.lock().unwrap();
        let (done, finished) = mpsc::channel();
        thread::scope(|scope| {
            let (record, s_paths, s_data) = (&record, &s.paths, &s.data);
            let into = s.trash.into.clone();
            scope.spawn(move || {
                let trash = FakeTrash {
                    into,
                    fails: false,
                    taken: RefCell::default(),
                };
                let result = if deleting {
                    delete(&record.id, s_data, s_paths, &Fake(false), &trash)
                } else {
                    clear_data(&record.id, s_data, s_paths, &Fake(false))
                };
                done.send(result.map_err(|e| e.to_string())).unwrap();
            });
            assert!(finished.recv_timeout(Duration::from_millis(300)).is_err());
            assert_eq!(s.left(&record.id).len(), 7);
            lock.unlock().unwrap();
            finished.recv().unwrap().unwrap();
        });
        assert_eq!(s.left(&record.id), Vec::<String>::new());
    }
}

#[test]
fn an_app_that_is_gone_and_not_open_is_not_taken_for_running() {
    let _turn = PROCESSES.lock().unwrap_or_else(PoisonError::into_inner);
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();

    delete(&record.id, &s.data, &s.paths, &SystemRunning, &s.trash).unwrap();
}

// Fails before anything reaches the Trash, as there is nothing to move.
#[test]
fn the_system_trash_reports_what_it_cant_move() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.app");
    assert!(SystemTrash.trash(&missing).is_err());
}

// Stands for an app left open while its bundle was moved away.
#[test]
fn an_app_left_open_after_its_bundle_moved_counts_as_running() {
    let _turn = PROCESSES.lock().unwrap_or_else(PoisonError::into_inner);
    let s = setup();
    let (record, app) = s.app("Mail");
    let moved = s.dir.path().join("Moved.app");
    fs::rename(&app, &moved).unwrap();
    let program = moved.join("Contents/MacOS/islnd-runtime");
    fs::copy("/bin/sleep", &program).unwrap();
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&program)
        .status()
        .unwrap();
    assert!(signed.success());
    let mut child = Command::new(&program).arg("60").spawn().unwrap();
    thread::sleep(Duration::from_millis(500));

    let open = SystemRunning.is_running_without_bundle(&record.id.bundle_id());
    let other = SystemRunning.is_running_without_bundle(&AppId::random().bundle_id());
    let deleted = delete(&record.id, &s.data, &s.paths, &SystemRunning, &s.trash);
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(open);
    assert!(!other);
    assert!(matches!(deleted, Err(Error::Running)));
    assert_eq!(s.left(&record.id).len(), 7);
}
