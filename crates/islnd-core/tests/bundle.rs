use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use islnd_core::{
    AppId, AppRecord, Error, IconSource, Paths, Template, find_installed, install,
    installed_version,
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
    let before = snapshot(&s.paths.apps);
    let result = s.install(record);
    assert!(
        matches!(&result, Err(Error::NameTaken(path)) if path == occupied),
        "{result:?}"
    );
    assert_eq!(snapshot(&s.paths.apps), before);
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
        ("LSMinimumSystemVersion", "13.0"),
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
    assert_eq!(find_installed(&record.id, &s.paths), Some(app.clone()));
    assert_eq!(installed_version(&app), Some("1.2.3".into()));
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
    assert_eq!(find_installed(&record.id, &s.paths), Some(new));
    assert_eq!(s.entries(), ["Work.app"]);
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
    let id = AppId::random();
    assert_eq!(find_installed(&id, &s.paths), None);

    let outside = s.dir.path().join("Outside.app");
    fake_app(&outside, &id.bundle_id());
    fs::create_dir_all(&s.paths.apps).unwrap();
    symlink(&outside, s.paths.apps.join("Linked.app")).unwrap();
    fake_app(&s.paths.apps.join("Folder/Nested.app"), &id.bundle_id());
    fs::write(s.paths.apps.join("File.app"), "").unwrap();
    fake_app(&s.paths.apps.join("Broken.app"), "");
    fs::write(s.paths.apps.join("Broken.app/Contents/Info.plist"), "<").unwrap();
    assert_eq!(find_installed(&id, &s.paths), None);

    let app = s.paths.apps.join("Real.app");
    fake_app(&app, &id.bundle_id());
    assert_eq!(find_installed(&id, &s.paths), Some(app));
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

fn named_app(app: &Path, bundle_id: &str, name: &str) {
    fake_app(app, bundle_id);
    let file = app.join("Contents/Info.plist");
    let mut info = plist::Value::from_file(&file).unwrap();
    info.as_dictionary_mut()
        .unwrap()
        .insert("CFBundleName".into(), name.into());
    info.to_file_xml(file).unwrap();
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
fn renaming_onto_our_own_copy_replaces_only_that_copy() {
    let s = setup();
    let mut record = record("Mail");
    let app = s.install(&record).unwrap();
    let copy = s.paths.apps.join("Work.app");
    copy_app(&app, &copy);
    let before = snapshot(&app);
    record.name = "Work".into();
    s.install(&record).unwrap();
    assert_eq!(snapshot(&app), before);
    assert_eq!(plist(&copy, "CFBundleName"), "Work");
}

#[test]
fn find_installed_prefers_the_app_named_after_itself() {
    let s = setup();
    let id = AppId::random();
    named_app(&s.paths.apps.join("B copy.app"), &id.bundle_id(), "Mail");
    named_app(&s.paths.apps.join("A copy.app"), &id.bundle_id(), "Mail");
    let first = s.paths.apps.join("A copy.app");
    assert_eq!(find_installed(&id, &s.paths), Some(first));
    let original = s.paths.apps.join("Mail.app");
    named_app(&original, &id.bundle_id(), "Mail");
    assert_eq!(find_installed(&id, &s.paths), Some(original));
}

#[test]
fn a_name_of_the_longest_length_installs() {
    let s = setup();
    let app = s.install(&record(&"📬".repeat(60))).unwrap();
    assert!(codesign_verify(&app));
}

#[test]
fn leftover_build_folders_of_this_record_are_removed() {
    let s = setup();
    let record = record("Mail");
    let id = record.id.as_str();
    let apps = &s.paths.apps;
    fs::create_dir_all(apps.join(format!(".islnd-{id}-partial/new.app/Contents"))).unwrap();
    fake_app(
        &apps.join(format!(".islnd-{id}-old/new.app")),
        &record.id.bundle_id(),
    );
    fake_app(
        &apps.join(format!(".islnd-{id}-foreign/new.app")),
        "com.example.mail",
    );
    fs::create_dir(apps.join(".islnd-abcd2345-other")).unwrap();
    fs::create_dir(apps.join(".islnd-kept-x")).unwrap();
    let outside = s.dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("file"), "keep").unwrap();
    symlink(&outside, apps.join(format!(".islnd-{id}-link"))).unwrap();

    s.install(&record).unwrap();

    let mut expected = vec![
        format!(".islnd-{id}-foreign"),
        format!(".islnd-{id}-link"),
        ".islnd-abcd2345-other".to_owned(),
        ".islnd-kept-x".to_owned(),
        "Mail.app".to_owned(),
    ];
    expected.sort();
    assert_eq!(s.entries(), expected);
    assert!(outside.join("file").exists());
}
