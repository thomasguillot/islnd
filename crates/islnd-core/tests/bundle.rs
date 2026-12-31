use std::{
    fs,
    os::{
        macos::fs::MetadataExt as _,
        unix::fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::Command,
};

use islnd_core::{
    AppRecord, Error, IconSource, Installed, Paths, Template, find_installed, install, installed,
    installed_version, macos_major,
};
use tempfile::TempDir;
use url::Url;

const ICON: &[u8] = b"icns\0\0\0\x08";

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
    fs::write(presets.join("gmail.icns"), ICON).unwrap();
    let paths = Paths {
        data: dir.path().join("data"),
        apps: dir.path().join("Applications"),
    };
    let template = Template {
        runtime,
        presets,
        version: "1.2.3".into(),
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
    fn install(&self, record: &AppRecord) -> Result<PathBuf, Error> {
        install(record, &self.template, &self.paths)
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.paths.apps)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn record(name: &str) -> AppRecord {
    let url = Url::parse("https://mail.google.com/").unwrap();
    AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap()
}

fn plist(app: &Path, key: &str) -> String {
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).unwrap();
    let value = &info.as_dictionary().unwrap()[key];
    match value.as_boolean() {
        Some(flag) => flag.to_string(),
        None => value.as_string().unwrap().to_owned(),
    }
}

fn codesign_verify(app: &Path) -> bool {
    Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(app)
        .status()
        .unwrap()
        .success()
}

fn xattrs(path: &Path) -> String {
    let output = Command::new("/usr/bin/xattr")
        .arg("-r")
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn snapshot(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let meta = fs::symlink_metadata(path).unwrap();
    if meta.is_symlink() {
        let link = fs::read_link(path).unwrap();
        return vec![(path.into(), link.into_os_string().into_encoded_bytes())];
    }
    if meta.is_file() {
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

fn fake_app(app: &Path, bundle_id: &str) {
    fs::create_dir_all(app.join("Contents")).unwrap();
    let mut info = plist::Dictionary::new();
    info.insert("CFBundleIdentifier".into(), bundle_id.into());
    plist::Value::Dictionary(info)
        .to_file_xml(app.join("Contents/Info.plist"))
        .unwrap();
}

fn assert_name_taken(s: &Setup, record: &AppRecord, occupied: &Path) {
    let state = || {
        let data = s.paths.data.exists().then(|| snapshot(&s.paths.data));
        (snapshot(&s.paths.apps), data)
    };
    let before = state();
    let result = s.install(record);
    assert!(
        matches!(&result, Err(Error::NameTaken(path)) if path == occupied),
        "{result:?}"
    );
    assert_eq!(state(), before);
}

#[test]
fn installs_a_signed_bundle() {
    let s = setup();
    let record = record("Work Gmail");
    let app = s.install(&record).unwrap();
    assert_eq!(app, s.paths.apps.join("Work Gmail.app"));
    for (key, value) in [
        ("CFBundleIdentifier", record.id.bundle_id().as_str()),
        ("CFBundleName", "Work Gmail"),
        ("CFBundleDisplayName", "Work Gmail"),
        ("CFBundleExecutable", "islnd-runtime"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleIconFile", "icon.icns"),
        ("CFBundleShortVersionString", "1.2.3"),
        ("CFBundleVersion", "1.2.3"),
        ("LSMinimumSystemVersion", "26.0"),
        ("NSHighResolutionCapable", "true"),
        (
            "NSCameraUsageDescription",
            "This site wants to use your camera.",
        ),
        (
            "NSMicrophoneUsageDescription",
            "This site wants to use your microphone.",
        ),
    ] {
        assert_eq!(plist(&app, key), value, "{key}");
    }
    let executable = app.join("Contents/MacOS/islnd-runtime");
    assert_eq!(
        fs::metadata(executable).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::read(app.join("Contents/Resources/icon.icns")).unwrap(),
        ICON
    );
    assert!(codesign_verify(&app));
    assert_eq!(find_installed(&record, &s.paths), Some(app.clone()));
    assert_eq!(installed_version(&app), Some("1.2.3".into()));
}

#[test]
fn web_pages_may_use_plain_http_and_nothing_else_is_relaxed() {
    let s = setup();
    let app = s.install(&record("Mail")).unwrap();
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).unwrap();
    let info = info.as_dictionary().unwrap();
    let mut transport = plist::Dictionary::new();
    transport.insert("NSAllowsArbitraryLoadsInWebContent".into(), true.into());
    assert_eq!(
        info["NSAppTransportSecurity"].as_dictionary(),
        Some(&transport)
    );
    assert_eq!(info["IslndFormat"].as_unsigned_integer(), Some(3));
}

#[test]
fn name_with_accents_quotes_and_emoji_makes_a_valid_bundle() {
    let s = setup();
    let name = "À Côté & \"Co\" 'x' <y> $(z) 📬";
    let app = s.install(&record(name)).unwrap();
    assert_eq!(app, s.paths.apps.join(format!("{name}.app")));
    assert_eq!(plist(&app, "CFBundleName"), name);
    assert!(codesign_verify(&app));
}

#[test]
fn installs_an_icon_from_a_file() {
    let s = setup();
    let icon = s.dir.path().join("mine.icns");
    fs::write(&icon, ICON).unwrap();
    let mut record = record("Mail");
    record.icon = IconSource::File(icon);
    let app = s.install(&record).unwrap();
    assert_eq!(
        fs::read(app.join("Contents/Resources/icon.icns")).unwrap(),
        ICON
    );
}

#[test]
fn refuses_unusable_icon_files() {
    let s = setup();
    let png = s.dir.path().join("icon.png");
    fs::write(&png, ICON).unwrap();
    let folder = s.dir.path().join("folder.icns");
    fs::create_dir(&folder).unwrap();
    let link = s.dir.path().join("link.icns");
    symlink(s.template.presets.join("gmail.icns"), &link).unwrap();
    let real = s.template.presets.join("gmail.icns");
    let up = std::env::current_dir()
        .unwrap()
        .components()
        .skip(1)
        .count();
    let relative = PathBuf::from("../".repeat(up)).join(real.strip_prefix("/").unwrap());
    assert!(relative.is_file());
    for icon in [
        png,
        folder,
        link,
        relative,
        s.dir.path().join("missing.icns"),
    ] {
        let mut record = record("Mail");
        record.icon = IconSource::File(icon.clone());
        assert!(matches!(s.install(&record), Err(Error::Io(_))), "{icon:?}");
        assert!(!s.paths.apps.exists());
    }
}

#[test]
fn refuses_an_invalid_record() {
    let s = setup();
    let mut record = record("Mail");
    record.name = "../escaped".into();
    assert!(matches!(s.install(&record), Err(Error::InvalidName(_))));
    assert!(!s.paths.apps.exists());
    assert!(!s.dir.path().join("escaped.app").exists());
}

#[test]
fn quarantine_on_the_runtime_is_not_carried_over() {
    let s = setup();
    let icon = s.template.presets.join("gmail.icns");
    for file in [&s.template.runtime, &icon] {
        let status = Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.quarantine", "0081;00000000;Test;"])
            .arg(file)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let app = s.install(&record("Mail")).unwrap();
    assert!(!xattrs(&app).contains("com.apple.quarantine"));
    assert!(xattrs(&s.template.runtime).contains("com.apple.quarantine"));
}

#[test]
fn reinstalling_replaces_our_own_app() {
    let mut s = setup();
    let record = record("Mail");
    s.install(&record).unwrap();
    s.template.version = "2.0.0".into();
    let app = s.install(&record).unwrap();
    assert_eq!(installed_version(&app), Some("2.0.0".into()));
    assert!(codesign_verify(&app));
    assert_eq!(s.entries(), ["Mail.app"]);
}

#[test]
fn renaming_moves_the_app_and_keeps_its_bundle_id() {
    let s = setup();
    let mut record = record("Mail");
    let old = s.install(&record).unwrap();
    record.name = "Work".into();
    let new = s.install(&record).unwrap();
    assert!(!old.exists());
    assert_eq!(plist(&new, "CFBundleIdentifier"), record.id.bundle_id());
    assert_eq!(find_installed(&record, &s.paths), Some(new));
    assert_eq!(s.entries(), ["Work.app"]);
}

#[test]
fn the_folder_stays_the_same_so_the_dock_and_aliases_can_follow_it() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    let folder = fs::metadata(&app).unwrap().ino();
    for name in ["Mail", "Work", "work", "caf\u{e9}", "cafe\u{301}"] {
        record.name = name.into();
        let before = fs::metadata(find_installed(&record, &s.paths).unwrap()).unwrap();
        let app = s.install(&record).unwrap();
        let after = fs::metadata(&app).unwrap();
        assert_eq!(after.ino(), folder, "{name}");
        assert!(
            after.modified().unwrap() > before.modified().unwrap(),
            "{name}"
        );
        assert_eq!(s.entries(), [format!("{name}.app")]);
        assert_eq!(plist(&app, "CFBundleName"), name);
        assert!(codesign_verify(&app));
    }
}

#[test]
fn what_finder_puts_beside_the_contents_goes_with_a_change() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    fs::write(app.join("Icon\r"), "").unwrap();
    fs::create_dir(app.join("More")).unwrap();
    let finder = format!("{}04{}", "0".repeat(16), "0".repeat(46));
    for args in [
        ["-wx", "com.apple.FinderInfo", &finder],
        ["-w", "com.apple.quarantine", "0081;0;Safari;"],
    ] {
        let set = Command::new("xattr").args(args).arg(&app).status();
        assert!(set.unwrap().success());
    }
    assert!(!codesign_verify(&app));
    s.install(&record).unwrap();
    assert!(codesign_verify(&app));
    let left = xattrs(&app);
    assert!(
        !left.contains("FinderInfo") && !left.contains("quarantine"),
        "{left}"
    );
    assert_eq!(fs::read_dir(&app).unwrap().count(), 1);
}

#[test]
fn renaming_only_the_case_works() {
    let s = setup();
    let mut record = record("gmail");
    s.install(&record).unwrap();
    record.name = "Gmail".into();
    let app = s.install(&record).unwrap();
    assert_eq!(s.entries(), ["Gmail.app"]);
    assert_eq!(plist(&app, "CFBundleName"), "Gmail");
    assert!(codesign_verify(&app));
}

#[test]
fn renaming_onto_a_foreign_app_keeps_both() {
    let s = setup();
    let mut record = record("Mail");
    s.install(&record).unwrap();
    let foreign = s.paths.apps.join("Work.app");
    fake_app(&foreign, "com.example.work");
    record.name = "Work".into();
    assert_name_taken(&s, &record, &foreign);
}

#[test]
fn foreign_app_with_the_same_name_is_untouched() {
    let s = setup();
    let foreign = s.paths.apps.join("Gmail.app");
    fake_app(&foreign, "com.example.gmail");
    assert_name_taken(&s, &record("Gmail"), &foreign);
}

#[test]
fn names_are_compared_the_way_the_disk_does() {
    let s = setup();
    fake_app(&s.paths.apps.join("Gmail.app"), "com.example.gmail");
    fake_app(&s.paths.apps.join("Caf\u{e9}.app"), "com.example.cafe");
    for name in ["gmail", "Cafe\u{301}"] {
        let target = s.paths.apps.join(format!("{name}.app"));
        assert_name_taken(&s, &record(name), &target);
    }
}

#[test]
fn another_islnd_app_with_the_same_name_is_untouched() {
    let s = setup();
    let first = s.install(&record("Mail")).unwrap();
    assert_name_taken(&s, &record("Mail"), &first);
}

#[test]
fn anything_else_at_the_target_is_untouched() {
    let s = setup();
    let record = record("Mail");
    let target = s.paths.apps.join("Mail.app");
    fs::create_dir_all(&s.paths.apps).unwrap();

    fs::write(&target, "a file").unwrap();
    assert_name_taken(&s, &record, &target);
    fs::remove_file(&target).unwrap();

    fs::create_dir(&target).unwrap();
    assert_name_taken(&s, &record, &target);
    fs::remove_dir(&target).unwrap();

    symlink(s.dir.path().join("nowhere"), &target).unwrap();
    assert_name_taken(&s, &record, &target);
    fs::remove_file(&target).unwrap();

    let outside = s.dir.path().join("Mail.app");
    fake_app(&outside, &record.id.bundle_id());
    symlink(&outside, &target).unwrap();
    assert_name_taken(&s, &record, &target);
    fs::remove_file(&target).unwrap();

    fs::create_dir(&target).unwrap();
    symlink(outside.join("Contents"), target.join("Contents")).unwrap();
    assert_name_taken(&s, &record, &target);
}

#[test]
fn find_installed_stays_inside_the_folder() {
    let s = setup();
    let record = record("Mail");
    assert_eq!(find_installed(&record, &s.paths), None);

    let app = s.install(&record).unwrap();
    let outside = s.dir.path().join("Outside.app");
    fs::rename(&app, &outside).unwrap();
    symlink(&outside, &app).unwrap();
    assert_eq!(find_installed(&record, &s.paths), None);
    fs::remove_file(&app).unwrap();

    let nested = s.paths.apps.join("Folder");
    fs::create_dir(&nested).unwrap();
    fs::rename(&outside, nested.join("Mail.app")).unwrap();
    assert_eq!(find_installed(&record, &s.paths), None);

    fs::rename(nested.join("Mail.app"), &app).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn failed_copy_leaves_the_previous_app_working() {
    let mut s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let before = snapshot(&s.paths.apps);
    s.template.runtime = s.dir.path().join("missing");
    assert!(matches!(s.install(&record), Err(Error::Io(_))));
    assert_eq!(snapshot(&s.paths.apps), before);
    assert!(codesign_verify(&app));
}

#[test]
fn failed_signing_leaves_the_previous_app_working() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let before = snapshot(&s.paths.apps);
    let whole = fs::read("/usr/bin/true").unwrap();
    fs::write(&s.template.runtime, &whole[..20_000]).unwrap();
    let result = s.install(&record);
    assert!(
        matches!(&result, Err(Error::Tool { name, .. }) if name == "codesign"),
        "{result:?}"
    );
    assert_eq!(snapshot(&s.paths.apps), before);
    assert!(codesign_verify(&app));
}

#[test]
fn no_temporary_folders_remain() {
    let mut s = setup();
    let mut record = record("Mail");
    s.install(&record).unwrap();
    record.name = "Work".into();
    s.install(&record).unwrap();
    assert_eq!(s.entries(), ["Work.app"]);
    s.template.runtime = s.dir.path().join("missing");
    assert!(s.install(&record).is_err());
    assert_eq!(s.entries(), ["Work.app"]);
}

fn copy_app(from: &Path, to: &Path) {
    let status = Command::new("/bin/cp")
        .arg("-R")
        .args([from, to])
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn a_copy_the_user_made_is_never_touched() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    let copy = s.paths.apps.join("Aaa copy.app");
    copy_app(&app, &copy);
    let before = snapshot(&copy);

    s.install(&record).unwrap();
    assert_eq!(snapshot(&copy), before);

    record.name = "Work".into();
    s.install(&record).unwrap();
    assert_eq!(snapshot(&copy), before);
    assert_eq!(s.entries(), ["Aaa copy.app", "Work.app"]);
}

#[test]
fn renaming_onto_our_own_copy_is_refused() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    let copy = s.paths.apps.join("Work.app");
    copy_app(&app, &copy);
    record.name = "Work".into();
    assert_name_taken(&s, &record, &copy);
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn a_name_of_the_longest_length_installs() {
    let s = setup();
    let app = s.install(&record(&"📬".repeat(60))).unwrap();
    assert!(codesign_verify(&app));
}

#[test]
fn leftover_cleanup_deletes_only_unplaced_builds() {
    let s = setup();
    let record = record("Mail");
    let id = record.id.as_str();
    let apps = &s.paths.apps;
    let folder = |name: &str| apps.join(format!(".islnd-{id}-{name}"));
    fs::create_dir_all(folder("partial").join("build.app/Contents")).unwrap();
    fs::create_dir_all(folder("mixed").join("build.app")).unwrap();
    fake_app(&folder("mixed").join("out.app"), &record.id.bundle_id());
    fake_app(&folder("unknown").join("new.app"), &record.id.bundle_id());
    fs::create_dir_all(apps.join(".islnd-abcd2345-other/build.app")).unwrap();
    let outside = s.dir.path().join("outside");
    fs::create_dir_all(outside.join("build.app")).unwrap();
    symlink(&outside, folder("link")).unwrap();

    s.install(&record).unwrap();

    let mut expected = vec![
        format!(".islnd-{id}-link"),
        format!(".islnd-{id}-mixed"),
        format!(".islnd-{id}-unknown"),
        ".islnd-abcd2345-other".to_owned(),
        "Mail.app".to_owned(),
    ];
    expected.sort();
    assert_eq!(s.entries(), expected);
    assert!(!folder("mixed").join("build.app").exists());
    assert!(folder("mixed").join("out.app/Contents").exists());
    assert!(folder("unknown").join("new.app/Contents").exists());
    assert!(apps.join(".islnd-abcd2345-other/build.app").exists());
    assert!(outside.join("build.app").exists());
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

fn flags_and_mode(path: &Path) -> (u32, u32) {
    let meta = fs::symlink_metadata(path).unwrap();
    (meta.st_flags(), meta.mode() & 0o7777)
}

#[test]
fn a_renamed_original_is_replaced_and_the_copy_beside_it_survives() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let renamed = s.paths.apps.join("Post.app");
    fs::rename(&app, &renamed).unwrap();
    let copy = s.paths.apps.join("Backup.app");
    copy_app(&renamed, &copy);
    let before = snapshot(&copy);
    assert_eq!(find_installed(&record, &s.paths), Some(renamed));

    let app = s.install(&record).unwrap();

    assert_eq!(s.entries(), ["Backup.app", "Mail.app"]);
    assert_eq!(snapshot(&copy), before);
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn a_copy_left_after_the_original_was_deleted_survives() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let copy = s.paths.apps.join("My backup.app");
    copy_app(&app, &copy);
    fs::remove_dir_all(&app).unwrap();
    let before = snapshot(&copy);
    assert_eq!(find_installed(&record, &s.paths), None);

    s.install(&record).unwrap();

    assert_eq!(s.entries(), ["Mail.app", "My backup.app"]);
    assert_eq!(snapshot(&copy), before);
}

fn list_file(s: &Setup, record: &AppRecord) -> PathBuf {
    s.paths
        .data
        .join(format!("installed/{}.json", record.id.as_str()))
}

// What a restore or a migration does: the same bundle under a new file number.
fn restore(app: &Path, to: &Path) {
    let before = fs::metadata(app).unwrap().ino();
    let held = app.with_extension("restoring");
    fs::rename(app, &held).unwrap();
    copy_app(&held, to);
    assert_ne!(fs::metadata(to).unwrap().ino(), before);
    fs::remove_dir_all(held).unwrap();
}

#[test]
fn a_restored_app_at_its_own_name_is_adopted_and_updated() {
    let mut s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    restore(&app, &app);
    assert_eq!(find_installed(&record, &s.paths), Some(app.clone()));

    s.template.version = "2.0.0".into();
    assert_eq!(s.install(&record).unwrap(), app);
    assert_eq!(installed_version(&app), Some("2.0.0".into()));
    assert_eq!(s.entries(), ["Mail.app"]);

    record.name = "Work".into();
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn without_a_usable_list_only_an_app_at_its_own_name_is_adopted() {
    let s = setup();
    let record = record("Gmail");
    let app = s.install(&record).unwrap();
    let list = list_file(&s, &record);
    for broken in ["[", "", "[]", r#"[{"dev":1,"ino":2}]"#] {
        fs::write(&list, broken).unwrap();
        assert_eq!(find_installed(&record, &s.paths), Some(app.clone()));
    }
    fs::remove_file(&list).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(app.clone()));

    let other_case = s.paths.apps.join("gmail.app");
    fs::rename(&app, &other_case).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(other_case.clone()));

    fs::rename(&other_case, s.paths.apps.join("Post.app")).unwrap();
    assert_eq!(find_installed(&record, &s.paths), None);
}

#[test]
fn two_unlisted_bundles_are_both_left_alone() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    restore(&app, &app);
    let copy = s.paths.apps.join("Backup.app");
    copy_app(&app, &copy);
    let before = (snapshot(&app), snapshot(&copy));
    assert_eq!(find_installed(&record, &s.paths), None);
    assert_name_taken(&s, &record, &app);

    record.name = "Work".into();
    s.install(&record).unwrap();

    assert_eq!(s.entries(), ["Backup.app", "Mail.app", "Work.app"]);
    assert_eq!((snapshot(&app), snapshot(&copy)), before);
}

#[test]
fn a_single_copy_under_another_name_is_left_alone() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let copy = s.paths.apps.join("Post.app");
    restore(&app, &copy);
    let before = snapshot(&copy);
    assert_eq!(find_installed(&record, &s.paths), None);

    let app = s.install(&record).unwrap();

    assert_eq!(s.entries(), ["Mail.app", "Post.app"]);
    assert_eq!(snapshot(&copy), before);
    assert_eq!(find_installed(&record, &s.paths), Some(app));
}

#[test]
fn an_unreadable_neighbor_is_skipped() {
    let s = setup();
    let record = record("Mail");
    s.install(&record).unwrap();
    let locked = s.paths.apps.join("Locked.app");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let result = s.install(&record);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(result.unwrap()));
}

#[test]
fn an_old_app_that_cannot_be_deleted_is_reported() {
    for name in ["Mail", "Work"] {
        let s = setup();
        let _unlock = Unlock(s.dir.path());
        let mut record = record("Mail");
        let app = s.install(&record).unwrap();
        chflags("uchg", &app.join("Contents/Resources/icon.icns"));
        record.name = name.into();

        let result = s.install(&record);

        let target = s.paths.apps.join(format!("{name}.app"));
        let Err(Error::NotRemoved {
            app: new, leftover, ..
        }) = result
        else {
            panic!("{result:?}");
        };
        assert_eq!(new, target);
        assert!(leftover.join("Contents/Resources/icon.icns").exists());
        assert!(codesign_verify(&target));
        assert_eq!(find_installed(&record, &s.paths), Some(target.clone()));

        assert_eq!(s.install(&record).unwrap(), target);
        assert!(leftover.join("Contents/Resources/icon.icns").exists());
    }
}

#[test]
fn only_the_bytes_of_the_icon_and_runtime_are_copied() {
    let s = setup();
    let _unlock = Unlock(s.dir.path());
    let icon = s.template.presets.join("gmail.icns");
    let status = Command::new("/usr/bin/xattr")
        .args(["-w", "com.apple.ResourceFork", "fork"])
        .arg(&icon)
        .status()
        .unwrap();
    assert!(status.success());
    fs::set_permissions(&icon, fs::Permissions::from_mode(0o400)).unwrap();
    fs::set_permissions(&s.template.runtime, fs::Permissions::from_mode(0o500)).unwrap();
    chflags("uchg", &icon);
    chflags("uchg", &s.template.runtime);

    let record = record("Mail");
    let app = s.install(&record).unwrap();

    let copied = app.join("Contents/Resources/icon.icns");
    assert_eq!(flags_and_mode(&copied), (0, 0o644));
    assert_eq!(fs::read(&copied).unwrap(), ICON);
    assert!(!xattrs(&app).contains("com.apple.ResourceFork"));
    assert_eq!(
        flags_and_mode(&app.join("Contents/MacOS/islnd-runtime")),
        (0, 0o755)
    );
    s.install(&record).unwrap();
    assert_eq!(s.entries(), ["Mail.app"]);
}

const CLASSIC_ICON: &[u8] = b"icns\0\0\0\x09c";

fn bundled_icon(app: &Path) -> Vec<u8> {
    fs::read(app.join("Contents/Resources/icon.icns")).unwrap()
}

fn icon_set(app: &Path) -> Option<String> {
    let info = plist::Value::from_file(app.join("Contents/Info.plist")).unwrap();
    let value = info.as_dictionary().unwrap().get("IslndIconSet")?;
    Some(value.as_string().unwrap().to_owned())
}

#[test]
fn a_preset_icon_follows_the_macos_version() {
    for (macos, bytes, set) in [
        (13, CLASSIC_ICON, "classic"),
        (15, CLASSIC_ICON, "classic"),
        (26, ICON, "default"),
        (27, ICON, "default"),
    ] {
        let mut s = setup();
        fs::write(s.template.presets.join("gmail-classic.icns"), CLASSIC_ICON).unwrap();
        s.template.macos = macos;
        let app = s.install(&record("Mail")).unwrap();
        assert_eq!(bundled_icon(&app), bytes, "{macos}");
        assert_eq!(icon_set(&app).as_deref(), Some(set), "{macos}");
    }
}

#[test]
fn a_custom_icon_is_used_as_it_is_on_any_version() {
    for macos in [15, 26] {
        let mut s = setup();
        s.template.macos = macos;
        let icon = s.dir.path().join("mine.icns");
        fs::write(&icon, ICON).unwrap();
        let mut record = record("Mail");
        record.icon = IconSource::File(icon);
        let app = s.install(&record).unwrap();
        assert_eq!(bundled_icon(&app), ICON);
        assert_eq!(icon_set(&app), None);
    }
}

#[test]
fn a_missing_preset_icon_is_an_error_that_names_it() {
    for (macos, missing) in [(15, "gmail-classic.icns"), (26, "gmail.icns")] {
        let mut s = setup();
        s.template.macos = macos;
        fs::write(s.template.presets.join("gmail-classic.icns"), CLASSIC_ICON).unwrap();
        let file = s.template.presets.join(missing);
        fs::remove_file(&file).unwrap();
        let error = s.install(&record("Mail")).unwrap_err().to_string();
        assert!(error.contains(file.to_str().unwrap()), "{error}");
        assert!(!s.paths.apps.exists());
    }
}

#[test]
fn the_real_preset_icons_are_copied_byte_for_byte() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/presets");
    for (macos, suffix) in [(26, ""), (15, "-classic")] {
        let mut s = setup();
        s.template.presets = assets.clone();
        s.template.macos = macos;
        for slug in ["gmail", "docs"] {
            let mut record = record(slug);
            record.icon = IconSource::Preset(slug.into());
            let app = s.install(&record).unwrap();
            let asset = fs::read(assets.join(format!("{slug}{suffix}.icns"))).unwrap();
            assert!(bundled_icon(&app) == asset, "{slug}{suffix}");
            assert!(codesign_verify(&app));
        }
    }
}

#[test]
fn the_macos_version_is_the_one_the_system_reports() {
    let output = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .unwrap();
    let version = String::from_utf8(output.stdout).unwrap();
    let major = version.trim().split('.').next().unwrap();
    assert_eq!(macos_major().to_string(), major);
}

#[test]
fn only_a_folder_named_as_an_app_can_be_ours() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();

    let folder = s.paths.apps.join("Mail backup");
    fs::rename(&app, &folder).unwrap();
    assert_eq!(installed(&record, &s.paths), Installed::Missing);
    fs::remove_file(folder.join("Contents/Info.plist")).unwrap();
    assert_eq!(installed(&record, &s.paths), Installed::Missing);

    let file = s.paths.apps.join("Notes.app");
    fs::write(&file, "x").unwrap();
    let number = fs::metadata(&file).unwrap().ino();
    fs::write(list_file(&s, &record), format!("[{number}]")).unwrap();
    assert_eq!(installed(&record, &s.paths), Installed::Missing);
}

fn volume_and_files(list: &Path) -> (String, Vec<u64>) {
    let json: serde_json::Value = serde_json::from_slice(&fs::read(list).unwrap()).unwrap();
    let files = json["files"].as_array().unwrap();
    (
        json["volume"].as_str().unwrap().to_owned(),
        files.iter().map(|n| n.as_u64().unwrap()).collect(),
    )
}

#[test]
fn file_numbers_noted_on_another_volume_are_ignored() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let list = list_file(&s, &record);
    let (volume, files) = volume_and_files(&list);
    assert_eq!(volume.len(), 36);
    assert_eq!(files, [fs::metadata(&app).unwrap().ino()]);

    let elsewhere = serde_json::json!({ "volume": "another", "files": files });
    fs::write(&list, elsewhere.to_string()).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(app.clone()));
    let renamed = s.paths.apps.join("Post.app");
    fs::rename(&app, &renamed).unwrap();
    assert_eq!(find_installed(&record, &s.paths), None);
}

#[test]
fn a_list_without_a_volume_is_read_and_gets_one_at_the_next_write() {
    let s = setup();
    let record = record("Mail");
    let app = s.install(&record).unwrap();
    let list = list_file(&s, &record);
    let renamed = s.paths.apps.join("Post.app");
    fs::rename(&app, &renamed).unwrap();
    let number = fs::metadata(&renamed).unwrap().ino();
    fs::write(&list, format!("[{number}]")).unwrap();
    assert_eq!(find_installed(&record, &s.paths), Some(renamed));

    let app = s.install(&record).unwrap();

    let (volume, files) = volume_and_files(&list);
    assert_eq!(volume.len(), 36);
    assert_eq!(files, [fs::metadata(app).unwrap().ino()]);
}

const HARDENED: &str = "flags=0x10002(adhoc,runtime)";

fn signature(app: &Path, args: &[&str]) -> String {
    let output = Command::new("/usr/bin/codesign")
        .args(args)
        .arg(app)
        .output()
        .unwrap();
    assert!(output.status.success());
    [output.stdout, output.stderr]
        .map(|bytes| String::from_utf8(bytes).unwrap())
        .concat()
}

fn compile(dir: &Path, name: &str, source: &str, flags: &[&str]) -> PathBuf {
    let file = dir.join(format!("{name}.c"));
    fs::write(&file, source).unwrap();
    let out = dir.join(name);
    let status = Command::new("/usr/bin/cc")
        .args(flags)
        .arg(&file)
        .arg("-o")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    out
}

// The library says so by writing the file named in TOLD.
fn takes_in(program: &Path, library: &Path) -> bool {
    let told = library.with_file_name("told");
    let _ = fs::remove_file(&told);
    let status = Command::new(program)
        .env("DYLD_INSERT_LIBRARIES", library)
        .env("TOLD", &told)
        .status()
        .unwrap();
    assert!(status.success());
    told.exists()
}

fn is_protected() -> bool {
    let output = Command::new("/usr/bin/csrutil")
        .arg("status")
        .output()
        .unwrap();
    !String::from_utf8_lossy(&output.stdout).contains("status: disabled")
}

#[test]
fn a_made_app_takes_in_no_foreign_library() {
    let mut s = setup();
    let source = "int main(void) { return 0; }";
    s.template.runtime = compile(s.dir.path(), "program", source, &[]);
    let library = compile(
        s.dir.path(),
        "library",
        "#include <fcntl.h>\n#include <stdlib.h>\n#include <unistd.h>\n\
         __attribute__((constructor)) static void in(void) { \
         close(open(getenv(\"TOLD\"), O_CREAT | O_WRONLY, 0600)); }",
        &["-dynamiclib"],
    );
    assert!(
        takes_in(&s.template.runtime, &library),
        "the test proves nothing"
    );

    let app = s.install(&record("Mail")).unwrap();

    // Without System Integrity Protection, macOS lets a library into any program.
    if is_protected() {
        assert!(!takes_in(
            &app.join("Contents/MacOS/islnd-runtime"),
            &library
        ));
    }
    assert!(signature(&app, &["-d", "--verbose=2"]).contains(HARDENED));
}

#[test]
fn a_made_app_may_ask_for_the_camera_and_microphone_and_nothing_more() {
    let s = setup();
    let app = s.install(&record("Mail")).unwrap();

    let xml = signature(&app, &["-d", "--entitlements", "-", "--xml"]);
    let start = xml.find("<?xml").unwrap();
    let end = xml.find("</plist>").unwrap() + "</plist>".len();
    let found = plist::Value::from_reader_xml(&xml.as_bytes()[start..end]).unwrap();
    let found = found.as_dictionary().unwrap();
    let mut keys: Vec<_> = found.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "com.apple.security.device.audio-input",
            "com.apple.security.device.camera"
        ]
    );
    assert!(found.values().all(|value| value.as_boolean() == Some(true)));
}

#[test]
fn a_made_app_carries_the_license_texts_of_the_template() {
    let s = setup();
    fs::write(s.dir.path().join("THIRD-PARTY-LICENSES.txt"), "texts").unwrap();

    let app = s.install(&record("Mail")).unwrap();

    let carried = app.join("Contents/Resources/THIRD-PARTY-LICENSES.txt");
    assert_eq!(fs::read_to_string(carried).unwrap(), "texts");
    assert!(codesign_verify(&app));
}
