mod common;

use std::{
    cell::{Cell, RefCell},
    fs::{self, File},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::Duration,
};

use common::processes;
use islnd_core::{
    AppId, AppRecord, Detected, Error, Frame, IconSource, Paths, Running, SavedTab, SessionState,
    SiteData, Store, SystemRunning, SystemTrash, Template, Trash, clear_data, create, delete,
    hold_open,
};
use tempfile::TempDir;

const ICON: &[u8] = b"icns\0\0\0\x08";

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
            temporary: dir.path().join("C"),
        },
        template: Template {
            runtime,
            presets,
            version: "1.0.0".into(),
            hash: Some("a1".into()),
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

    fn delete(&self, id: &AppId) -> Result<Vec<PathBuf>, Error> {
        delete(
            id,
            &self.data,
            &self.paths,
            &Fake(false),
            &self.trash,
            false,
        )
    }

    fn delete_anyway(&self, id: &AppId) -> Result<Vec<PathBuf>, Error> {
        delete(id, &self.data, &self.paths, &Fake(false), &self.trash, true)
    }

    fn clear(&self, id: &AppId) -> Result<(), Error> {
        clear_data(id, &self.data, &self.paths, &Fake(false))
    }
}

#[test]
fn folders_are_exactly_the_seven_places_named_by_the_bundle_id() {
    let data = SiteData {
        library: "/somewhere/Library".into(),
        temporary: "/somewhere/C".into(),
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
fn the_system_temporary_folder_is_the_one_macos_gives_this_user() {
    let output = Command::new("/usr/bin/getconf")
        .arg("DARWIN_USER_CACHE_DIR")
        .output()
        .unwrap();
    let folder = String::from_utf8(output.stdout).unwrap();
    assert_eq!(SiteData::system().temporary, Path::new(folder.trim()));
}

#[test]
fn clearing_and_deleting_remove_the_temporary_folders_of_this_app_only() {
    for deletes in [false, true] {
        let s = setup();
        let (record, _) = s.app("Mail");
        let bundle = record.id.bundle_id();
        let ours = [
            bundle.clone(),
            format!("com.apple.WebKit.GPU+{bundle}"),
            format!("com.apple.WebKit.Networking+{bundle}"),
            format!("com.apple.WebKit.WebContent.EnhancedSecurity+{bundle}"),
        ];
        let others = [
            "com.thomasguillot.islnd".to_owned(),
            "com.apple.WebKit.GPU".to_owned(),
            "com.apple.WebKit.GPU+com.thomasguillot.islnd".to_owned(),
            "com.apple.WebKit.GPU+com.thomasguillot.islnd.site.other234".to_owned(),
            format!("com.apple.WebKit.GPU+{bundle}x"),
            format!("com.apple.WebKit.GPU+{bundle}.more"),
            format!("com.apple.WebKit.GPU+x{bundle}"),
            format!("com.apple.WebKit.GPU+x+{bundle}"),
            format!("com.example.else+{bundle}"),
            format!("{bundle}.more"),
        ];
        for name in ours.iter().chain(&others) {
            write(&s.data.temporary.join(name).join("deep/file"), b"x");
        }
        let kept = s.dir.path().join("kept");
        write(&kept.join("file"), b"x");
        let link = format!("com.apple.WebKit.Link+{bundle}");
        symlink(&kept, s.data.temporary.join(&link)).unwrap();

        if deletes {
            s.delete(&record.id).unwrap();
        } else {
            s.clear(&record.id).unwrap();
        }

        let there = |name: &String| there(&s.data.temporary.join(name));
        assert!(!ours.iter().chain([&link]).any(there));
        assert!(others.iter().all(there));
        assert!(kept.join("file").exists());
    }
}

#[test]
fn a_temporary_folder_that_stays_doesnt_stop_the_delete() {
    let s = setup();
    let (record, _) = s.app("Mail");
    let name = format!("com.apple.WebKit.GPU+{}", record.id.bundle_id());
    let folder = s.data.temporary.join(name);
    write(&folder.join("file"), b"x");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
    s.delete(&record.id).unwrap();
    assert!(folder.exists());
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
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
    let deleted = delete(&record.id, &s.data, &s.paths, &Fake(true), &s.trash, true);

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

    assert_eq!(s.delete(&record.id).unwrap(), Vec::<PathBuf>::new());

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

    assert!(matches!(s.delete(&record.id), Err(Error::AppNotFound)));
    s.delete_anyway(&record.id).unwrap();

    assert!(other.is_dir());
    assert!(s.trash.taken.borrow().is_empty());
}

#[test]
fn nothing_is_removed_when_the_app_itself_cant_be_found() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::rename(&app, s.dir.path().join("Elsewhere.app")).unwrap();

    let error = s.delete(&record.id).unwrap_err();

    assert!(matches!(error, Error::AppNotFound), "{error}");
    assert_eq!(s.left(&record.id).len(), 7);
    assert!(s.kept(&record.id).iter().all(|file| file.is_file()));

    s.delete_anyway(&record.id).unwrap();

    assert!(s.trash.taken.borrow().is_empty());
    assert_eq!(s.left(&record.id), Vec::<String>::new());
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
}

#[test]
fn a_bundle_that_cant_be_identified_is_named_when_the_data_goes_anyway() {
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_file(app.join("Contents/Info.plist")).unwrap();
    let id = record.id.as_str();
    fs::remove_file(s.paths.data.join(format!("installed/{id}.json"))).unwrap();

    let left = s.delete_anyway(&record.id).unwrap();

    assert_eq!(left, std::slice::from_ref(&app));
    assert!(app.is_dir());
    assert!(s.trash.taken.borrow().is_empty());
}

#[test]
fn a_second_run_finishes_after_the_app_was_trashed_by_the_first() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let [webkit, ..] = places(record.id.as_str());
    let locked = s.data.library.join(&webkit).join("deep");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

    let first = s.delete(&record.id);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

    assert!(matches!(first, Err(Error::NotRemovedFiles(_))));
    assert_eq!(*s.trash.taken.borrow(), std::slice::from_ref(&app));
    assert_eq!(s.left(&record.id), [webkit]);

    s.delete(&record.id).unwrap();

    assert_eq!(s.left(&record.id), Vec::<String>::new());
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
}

// Closed until the app has gone to the Trash, and open from then on.
#[derive(Default)]
struct OpenAfterTrashing(Cell<u32>);

impl Running for OpenAfterTrashing {
    fn is_running(&self, _: &str, _: &Path) -> bool {
        self.0.replace(self.0.get() + 1) > 0
    }
}

#[test]
fn an_app_that_opens_while_it_is_trashed_keeps_its_data() {
    let s = setup();
    let (record, app) = s.app("Mail");

    let result = delete(
        &record.id,
        &s.data,
        &s.paths,
        &OpenAfterTrashing::default(),
        &s.trash,
        false,
    );

    assert!(matches!(result, Err(Error::Running)));
    assert_eq!(*s.trash.taken.borrow(), [app]);
    assert_eq!(s.left(&record.id).len(), 7);
    assert!(s.kept(&record.id).iter().all(|file| file.is_file()));
    s.delete(&record.id).unwrap();
}

#[test]
fn an_app_that_holds_its_open_lock_counts_as_running() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let held = hold_open(&record.id, &s.paths, Duration::ZERO).unwrap();
    let again = hold_open(&record.id, &s.paths, Duration::ZERO).unwrap();
    assert!(matches!(s.delete(&record.id), Err(Error::Running)));
    assert!(matches!(s.clear(&record.id), Err(Error::Running)));
    assert!(app.is_dir());
    assert_eq!(s.left(&record.id).len(), 7);
    // A program another test is starting holds a copy of the file for a moment, and with it
    // the lock, unless it is given up first.
    held.unlock().unwrap();
    assert!(matches!(s.delete(&record.id), Err(Error::Running)));
    again.unlock().unwrap();
    s.delete(&record.id).unwrap();
}

#[test]
fn a_lock_that_is_let_go_a_moment_later_does_not_count() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let held = hold_open(&record.id, &s.paths, Duration::ZERO).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(120));
            held.unlock().unwrap();
        });
        s.delete(&record.id).unwrap();
    });
    assert!(!app.exists());
}

#[test]
fn an_app_waits_a_while_for_a_change_to_end() {
    let s = setup();
    let id = AppId::random();
    drop(hold_open(&id, &s.paths, Duration::ZERO).unwrap());
    let changing = File::open(s.paths.data.join(format!("locks/{}.open", id.as_str()))).unwrap();
    changing.lock().unwrap();

    let refused = hold_open(&id, &s.paths, Duration::from_millis(50));
    assert!(matches!(refused, Err(Error::Changing)));

    thread::scope(|scope| {
        let opening = scope.spawn(|| hold_open(&id, &s.paths, Duration::from_secs(30)));
        thread::sleep(Duration::from_millis(150));
        assert!(!opening.is_finished());
        changing.unlock().unwrap();
        opening.join().unwrap().unwrap();
    });
}

#[test]
fn clearing_forgets_the_tabs_and_keeps_the_window() {
    let s = setup();
    let (record, _) = s.app("Mail");
    let state = SessionState {
        last_opened: Some(1_800_000_000),
        frame: Some(Frame {
            x: 10.0,
            y: 20.0,
            width: 900.0,
            height: 700.0,
        }),
        tabs: vec![SavedTab {
            url: "https://example.com/private".parse().unwrap(),
            title: "My private page".into(),
        }],
        active: 0,
        detected: Detected {
            notifications: true,
            unread_count: true,
        },
        mac_refuses: true,
        told_refused: true,
        blocking_refused: Some(2),
        ..SessionState::default()
    };
    state.save(&s.paths, &record.id).unwrap();

    s.clear(&record.id).unwrap();

    let kept = SessionState::load(&s.paths, &record.id);
    assert_eq!(kept.tabs, []);
    assert_eq!(kept.last_opened, state.last_opened);
    assert_eq!(kept.frame, state.frame);
    assert_eq!(kept.detected, state.detected);
    assert!(kept.mac_refuses);
    assert!(kept.told_refused);
    assert_eq!(kept.blocking_refused, Some(2));
    let [_, file, ..] = s.kept(&record.id);
    assert!(!fs::read_to_string(&file).unwrap().contains("private"));

    fs::write(
        &file,
        r#"{"schema": 99, "tabs": ["https://example.com/private"]}"#,
    )
    .unwrap();
    s.clear(&record.id).unwrap();
    assert!(!there(&file));
    s.clear(&record.id).unwrap();
    assert!(!there(&file));
}

struct Detach(PathBuf);

impl Drop for Detach {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-force"])
            .arg(&self.0)
            .output();
    }
}

// A small disk image, mounted inside the test's own folder.
fn mount(at: &Path, image: &Path) -> Detach {
    let run = |command: &mut Command| {
        let done = command.output().unwrap();
        let error = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{error}");
    };
    run(Command::new("/usr/bin/hdiutil")
        .args([
            "create",
            "-size",
            "2m",
            "-fs",
            "HFS+",
            "-volname",
            "islnd-test",
        ])
        .arg(image));
    fs::create_dir_all(at).unwrap();
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-mountpoint"])
        .arg(at)
        .arg(image));
    Detach(at.to_owned())
}

#[test]
fn nothing_on_another_volume_is_removed() {
    let s = setup();
    let id = AppId::random();
    s.fill(&id);
    let [webkit, _, _, caches, ..] = places(id.as_str());
    // One volume deep inside a folder, and one in the place of a folder.
    let inside = s.data.library.join(&webkit).join("deep/volume");
    let _inside = mount(&inside, &s.dir.path().join("inside.dmg"));
    let instead = s.data.library.join(&caches);
    fs::remove_dir_all(&instead).unwrap();
    let _instead = mount(&instead, &s.dir.path().join("instead.dmg"));
    write(&inside.join("theirs"), b"keep");
    write(&instead.join("theirs"), b"keep");

    let error = s.clear(&id).unwrap_err().to_string();

    for path in [&inside, &instead] {
        assert_eq!(fs::read(path.join("theirs")).unwrap(), b"keep");
    }
    for place in [&webkit, &caches] {
        let folder = s.data.library.join(place);
        assert!(error.contains(folder.to_str().unwrap()), "{error}");
    }
    assert_eq!(s.left(&id), [webkit, caches]);
}

#[test]
fn a_linked_parent_folder_is_followed() {
    let s = setup();
    let id = AppId::random();
    s.fill(&id);
    let real = s.dir.path().join("elsewhere");
    fs::rename(s.data.library.join("Caches"), &real).unwrap();
    symlink(&real, s.data.library.join("Caches")).unwrap();

    s.clear(&id).unwrap();

    assert_eq!(s.left(&id), Vec::<String>::new());
    assert!(real.is_dir());
}

#[test]
fn delete_tidies_what_an_interrupted_change_left_beside_the_apps() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let staging = |id: &str, name: &str| s.paths.apps.join(format!(".islnd-{id}-{name}"));
    let id = record.id.as_str();
    let build = staging(id, "build");
    write(&build.join("build.app/Contents/file"), b"x");
    let out = staging(id, "out");
    fs::create_dir_all(&out).unwrap();
    let status = Command::new("/bin/cp")
        .arg("-R")
        .arg(&app)
        .arg(out.join("out.app"))
        .status()
        .unwrap();
    assert!(status.success());
    let strange = staging(id, "strange");
    let theirs_inside = strange.join("out.app/Contents/Info.plist");
    write(
        &theirs_inside,
        br#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>other</string></dict></plist>"#,
    );
    let theirs = staging("abcd2345", "build");
    write(&theirs.join("build.app/Contents/file"), b"x");

    s.delete(&record.id).unwrap();

    assert_eq!(*s.trash.taken.borrow(), [app, out.join("out.app")]);
    assert!(!there(&build) && !there(&out));
    assert!(theirs_inside.is_file());
    assert!(theirs.join("build.app").is_dir());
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
                    delete(&record.id, s_data, s_paths, &Fake(false), &trash, false).map(drop)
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
    let _turn = processes();
    let s = setup();
    let (record, app) = s.app("Mail");
    fs::remove_dir_all(&app).unwrap();

    delete(
        &record.id,
        &s.data,
        &s.paths,
        &SystemRunning,
        &s.trash,
        true,
    )
    .unwrap();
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
    let _turn = processes();
    let s = setup();
    let (record, app) = s.app("Mail");
    let moved = s.dir.path().join("Moved.app");
    fs::rename(&app, &moved).unwrap();
    let program = moved.join("Contents/MacOS/islnd-runtime");
    fs::copy("/bin/sleep", &program).unwrap();
    let signed = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&program)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&signed.stderr);
    assert!(signed.status.success(), "{error}");
    let mut child = Command::new(&program).arg("60").spawn().unwrap();
    thread::sleep(Duration::from_millis(500));

    let open = SystemRunning.is_running_without_bundle(&record.id.bundle_id());
    let other = SystemRunning.is_running_without_bundle(&AppId::random().bundle_id());
    let deleted = delete(
        &record.id,
        &s.data,
        &s.paths,
        &SystemRunning,
        &s.trash,
        true,
    );
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(open);
    assert!(!other);
    assert!(matches!(deleted, Err(Error::Running)));
    assert_eq!(s.left(&record.id).len(), 7);
}

#[test]
fn an_old_version_that_cant_be_identified_is_mentioned_and_left() {
    let s = setup();
    let (record, app) = s.app("Mail");
    let staging = s
        .paths
        .apps
        .join(format!(".islnd-{}-old", record.id.as_str()));
    fs::create_dir_all(&staging).unwrap();
    let out = staging.join("out.app");
    let status = Command::new("/bin/cp")
        .arg("-R")
        .arg(&app)
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let info = out.join("Contents/Info.plist");
    fs::set_permissions(&info, fs::Permissions::from_mode(0o000)).unwrap();

    let result = s.delete(&record.id);
    fs::set_permissions(&info, fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(result.unwrap(), std::slice::from_ref(&out));
    assert!(out.is_dir());
    assert_eq!(*s.trash.taken.borrow(), [app]);
    assert!(s.kept(&record.id).iter().all(|file| !there(file)));
}
