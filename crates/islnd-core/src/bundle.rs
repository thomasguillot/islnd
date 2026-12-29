use std::{
    ffi::CString,
    fs,
    io::{self, ErrorKind},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

use plist::{Dictionary, Value};
use tempfile::TempDir;

use crate::{AppId, AppRecord, Error, IconSource, Paths};

const EXECUTABLE: &str = "islnd-runtime";
const ICON: &str = "icon.icns";
const NEW: &str = "new.app";
const OLD: &str = "old.app";

pub struct Template {
    pub runtime: PathBuf,
    pub presets: PathBuf,
    pub version: String,
}

pub fn install(record: &AppRecord, template: &Template, paths: &Paths) -> Result<PathBuf, Error> {
    record.validate()?;
    let icon = icon_file(&record.icon, template)?;
    fs::create_dir_all(&paths.apps)?;
    remove_leftovers(&record.id, &paths.apps);
    let target = paths.apps.join(format!("{}.app", record.name));
    if exists(&target)? && installed_id(&target).as_ref() != Some(&record.id) {
        return Err(Error::NameTaken(target));
    }

    let staging = tempfile::Builder::new()
        .prefix(&staging_prefix(&record.id))
        .tempdir_in(&paths.apps)?;
    build(&staging.path().join(NEW), record, template, &icon)?;

    match place(staging.path(), &target, &record.id, rename) {
        Ok(()) => Ok(target),
        Err(Failure {
            error,
            stranded: None,
        }) => Err(error),
        Err(Failure {
            error,
            stranded: Some(held),
        }) => Err(keep(staging, &held, error)),
    }
}

pub fn find_installed(id: &AppId, paths: &Paths) -> Option<PathBuf> {
    installed(id, &paths.apps).ok()?.into_iter().next()
}

pub fn installed_version(app: &Path) -> Option<String> {
    info(app)?
        .get("CFBundleShortVersionString")?
        .as_string()
        .map(str::to_owned)
}

fn icon_file(icon: &IconSource, template: &Template) -> Result<PathBuf, Error> {
    match icon {
        IconSource::Preset(slug) => Ok(template.presets.join(format!("{slug}.icns"))),
        IconSource::File(path) => {
            let usable = path.is_absolute()
                && path.extension().is_some_and(|e| e == "icns")
                && fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file());
            if usable {
                Ok(path.clone())
            } else {
                Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    format!("This isn't an .icns file: {}", path.display()),
                )
                .into())
            }
        }
    }
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

// Symlinks are not followed, so a bundle can't borrow the identity of one stored elsewhere.
fn info(app: &Path) -> Option<Dictionary> {
    let contents = app.join("Contents");
    let file = contents.join("Info.plist");
    let real = fs::symlink_metadata(app).ok()?.is_dir()
        && fs::symlink_metadata(&contents).ok()?.is_dir()
        && fs::symlink_metadata(&file).ok()?.is_file();
    if real {
        Value::from_file(file).ok()?.into_dictionary()
    } else {
        None
    }
}

fn installed_id(app: &Path) -> Option<AppId> {
    AppId::from_bundle_id(info(app)?.get("CFBundleIdentifier")?.as_string()?)
}

fn installed(id: &AppId, apps_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(apps_dir)? {
        let path = entry?.path();
        let is_app = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        if is_app && installed_id(&path).as_ref() == Some(id) {
            apps.push(path);
        }
    }
    apps.sort_by_cached_key(|app| (!is_named_after_itself(app), app.clone()));
    Ok(apps)
}

fn is_named_after_itself(app: &Path) -> bool {
    info(app).is_some_and(|info| {
        info.get("CFBundleName")
            .and_then(Value::as_string)
            .is_some_and(|name| {
                app.file_name()
                    .is_some_and(|file| *file == *format!("{name}.app"))
            })
    })
}

fn staging_prefix(id: &AppId) -> String {
    format!(".islnd-{}-", id.as_str())
}

fn remove_leftovers(id: &AppId, apps_dir: &Path) {
    let prefix = staging_prefix(id);
    let Ok(entries) = fs::read_dir(apps_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(&prefix)
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
            && holds_nothing_foreign(&entry.path(), id);
        if ours {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn holds_nothing_foreign(folder: &Path, id: &AppId) -> bool {
    let Ok(mut entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.all(|entry| {
        entry.is_ok_and(|entry| {
            info(&entry.path()).is_none_or(|info| {
                info.get("CFBundleIdentifier")
                    .and_then(Value::as_string)
                    .is_none_or(|bundle_id| bundle_id == id.bundle_id())
            })
        })
    })
}

fn build(app: &Path, record: &AppRecord, template: &Template, icon: &Path) -> Result<(), Error> {
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    fs::create_dir_all(&macos)?;
    fs::create_dir_all(&resources)?;

    let executable = macos.join(EXECUTABLE);
    fs::copy(&template.runtime, &executable)?;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755))?;
    fs::copy(icon, resources.join(ICON))?;
    Value::Dictionary(info_plist(record, &template.version))
        .to_file_xml(contents.join("Info.plist"))
        .map_err(|e| Error::Format(e.to_string()))?;

    run("/usr/bin/xattr", &["-dr", "com.apple.quarantine"], app)?;
    run("/usr/bin/codesign", &["--force", "--sign", "-"], app)?;
    run("/usr/bin/codesign", &["--verify", "--strict"], app)
}

fn info_plist(record: &AppRecord, version: &str) -> Dictionary {
    let bundle_id = record.id.bundle_id();
    let mut info: Dictionary = [
        ("CFBundleIdentifier", bundle_id.as_str()),
        ("CFBundleName", &record.name),
        ("CFBundleDisplayName", &record.name),
        ("CFBundleExecutable", EXECUTABLE),
        ("CFBundleIconFile", ICON),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSMinimumSystemVersion", "13.0"),
        (
            "NSCameraUsageDescription",
            "This site wants to use your camera.",
        ),
        (
            "NSMicrophoneUsageDescription",
            "This site wants to use your microphone.",
        ),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), Value::from(value)))
    .collect();
    info.insert("NSHighResolutionCapable".to_owned(), true.into());
    info
}

fn run(tool: &str, args: &[&str], app: &Path) -> Result<(), Error> {
    let output = Command::new(tool).args(args).arg(app).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(Error::Tool {
        name: tool.rsplit('/').next().unwrap_or(tool).to_owned(),
        output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Rename {
    Plain,
    Exclusive,
    Swap,
}

struct Failure {
    error: Error,
    stranded: Option<PathBuf>,
}

fn rename(from: &Path, to: &Path, mode: Rename) -> io::Result<()> {
    let flags = match mode {
        Rename::Plain => return fs::rename(from, to),
        Rename::Exclusive => libc::RENAME_EXCL,
        Rename::Swap => libc::RENAME_SWAP,
    };
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both pointers come from CStrings that live until the call returns.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

impl<E: Into<Error>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self {
            error: error.into(),
            stranded: None,
        }
    }
}

// Every step leaves a working app behind: the new one arrives before the old one leaves.
fn place(
    staging: &Path,
    target: &Path,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Failure> {
    let apps_dir = target.parent().unwrap_or(Path::new("."));
    if exists(target)? {
        replace(staging, target, apps_dir, id, rename)
    } else {
        move_in(staging, target, apps_dir, id, rename)
    }
}

fn replace(
    staging: &Path,
    target: &Path,
    apps_dir: &Path,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Failure> {
    let new = staging.join(NEW);
    let taken = || Error::NameTaken(target.to_owned());
    if installed_id(target).as_ref() != Some(id) {
        return Err(taken().into());
    }
    // The disk may hold this name in another case or composition, which a swap keeps.
    let at_target = fs::symlink_metadata(target)?;
    let stored = installed(id, apps_dir)?.into_iter().find(|app| {
        fs::symlink_metadata(app)
            .is_ok_and(|meta| (meta.dev(), meta.ino()) == (at_target.dev(), at_target.ino()))
    });

    rename(&new, target, Rename::Swap)?;
    // What came out may not be what was checked above.
    if installed_id(&new).as_ref() != Some(id) {
        return match rename(&new, target, Rename::Swap) {
            Ok(()) => Err(taken().into()),
            Err(e) => Err(Failure {
                error: io::Error::other(format!(
                    "Something else was at {} and couldn't be put back ({e})",
                    target.display()
                ))
                .into(),
                stranded: Some(NEW.into()),
            }),
        };
    }

    match stored {
        Some(stored) if stored.file_name() != target.file_name() => {
            rename(&stored, target, Rename::Plain).map_err(|e| {
                io::Error::other(format!(
                    "The app was updated, but couldn't be renamed to {}: {e}",
                    target.display()
                ))
                .into()
            })
        }
        _ => Ok(()),
    }
}

fn move_in(
    staging: &Path,
    target: &Path,
    apps_dir: &Path,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Failure> {
    let old = installed(id, apps_dir)?.into_iter().next();
    rename(&staging.join(NEW), target, Rename::Exclusive).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => Error::NameTaken(target.to_owned()),
        _ => e.into(),
    })?;
    let Some(old) = old else {
        return Ok(());
    };

    let not_removed = |e: io::Error| {
        io::Error::other(format!(
            "The app is now at {}, but the old one at {} couldn't be removed: {e}",
            target.display(),
            old.display()
        ))
    };
    let held = staging.join(OLD);
    match rename(&old, &held, Rename::Exclusive) {
        Ok(()) if installed_id(&held).as_ref() != Some(id) => {
            rename(&held, &old, Rename::Exclusive).map_err(|e| Failure {
                error: not_removed(e).into(),
                stranded: Some(OLD.into()),
            })
        }
        Err(e) if e.kind() != ErrorKind::NotFound => Err(not_removed(e).into()),
        _ => Ok(()),
    }
}

// The folder is renamed out of the leftover prefix, so no later install deletes it.
fn keep(staging: TempDir, held: &Path, error: Error) -> Error {
    let folder = staging.keep();
    let suffix = folder.file_name().unwrap_or_default().to_string_lossy();
    let kept = folder.with_file_name(format!(".islnd-kept-{}", suffix.trim_start_matches('.')));
    let folder = match fs::rename(&folder, &kept) {
        Ok(()) => kept,
        Err(_) => folder,
    };
    io::Error::other(format!(
        "{error}. It is now at {}",
        folder.join(held).display()
    ))
    .into()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Setup {
        dir: tempfile::TempDir,
        staging: PathBuf,
        id: AppId,
    }

    impl Setup {
        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn place(
            &self,
            name: &str,
            rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
        ) -> Result<(), Failure> {
            place(&self.staging, &self.path(name), &self.id, rename)
        }

        fn apps(&self) -> Vec<(String, String)> {
            let mut apps: Vec<_> = fs::read_dir(self.dir.path())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "app"))
                .map(|p| {
                    let name = p.file_name().unwrap().to_str().unwrap().to_owned();
                    (name, marker(&p))
                })
                .collect();
            apps.sort();
            apps
        }

        // Fails the test if any step leaves the folder without an app of ours.
        fn checked(&self, from: &Path, to: &Path, mode: Rename) -> io::Result<()> {
            let result = rename(from, to, mode);
            let left = installed(&self.id, self.dir.path()).unwrap();
            assert!(!left.is_empty(), "no app after {mode:?}");
            result
        }
    }

    fn app(path: &Path, bundle_id: &str, marker: &str) {
        fs::create_dir_all(path.join("Contents")).unwrap();
        let mut info = Dictionary::new();
        info.insert("CFBundleIdentifier".into(), bundle_id.into());
        Value::Dictionary(info)
            .to_file_xml(path.join("Contents/Info.plist"))
            .unwrap();
        fs::write(path.join("marker"), marker).unwrap();
    }

    fn marker(app: &Path) -> String {
        fs::read_to_string(app.join("marker")).unwrap_or_default()
    }

    fn setup(old: &str) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let staging = dir.path().join(".islnd-staging");
        let id = AppId::random();
        app(&staging.join("new.app"), &id.bundle_id(), "new");
        app(&dir.path().join(old), &id.bundle_id(), "old");
        Setup { dir, staging, id }
    }

    fn owned(apps: &[(&str, &str)]) -> Vec<(String, String)> {
        apps.iter()
            .map(|(name, marker)| (name.to_string(), marker.to_string()))
            .collect()
    }

    fn denied() -> io::Error {
        io::Error::from(ErrorKind::PermissionDenied)
    }

    #[test]
    fn exclusive_rename_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        let error = rename(&from, &to, Rename::Exclusive).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert!(from.exists());
    }

    #[test]
    fn swap_exchanges_two_folders() {
        let s = setup("Mail.app");
        rename(
            &s.staging.join("new.app"),
            &s.path("Mail.app"),
            Rename::Swap,
        )
        .unwrap();
        assert_eq!(marker(&s.path("Mail.app")), "new");
        assert_eq!(marker(&s.staging.join("new.app")), "old");
    }

    #[test]
    fn the_same_name_is_exchanged_without_a_gap() {
        let s = setup("Mail.app");
        let result = s.place("Mail.app", |f, t, m| s.checked(f, t, m));
        assert!(result.is_ok());
        assert_eq!(s.apps(), owned(&[("Mail.app", "new")]));
    }

    #[test]
    fn a_new_name_is_in_place_before_the_old_one_leaves() {
        let s = setup("Mail.app");
        let result = s.place("Work.app", |f, t, m| s.checked(f, t, m));
        assert!(result.is_ok());
        assert_eq!(s.apps(), owned(&[("Work.app", "new")]));
    }

    #[test]
    fn a_change_of_case_has_no_gap() {
        let s = setup("gmail.app");
        let result = s.place("Gmail.app", |f, t, m| s.checked(f, t, m));
        assert!(result.is_ok());
        assert_eq!(s.apps(), owned(&[("Gmail.app", "new")]));
    }

    #[test]
    fn a_failed_change_of_case_leaves_the_new_app_and_says_so() {
        let s = setup("gmail.app");
        let failure = s
            .place("Gmail.app", |f, t, m| {
                if m == Rename::Plain {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .err()
            .unwrap();
        assert!(failure.error.to_string().contains("Gmail.app"));
        assert!(failure.stranded.is_none());
        assert_eq!(s.apps(), owned(&[("gmail.app", "new")]));
    }

    #[test]
    fn something_appearing_at_a_new_name_is_not_overwritten() {
        let s = setup("Mail.app");
        let target = s.path("Work.app");
        let failure = s
            .place("Work.app", |f, t, m| {
                if t == target {
                    fs::create_dir(t).unwrap();
                }
                s.checked(f, t, m)
            })
            .err()
            .unwrap();
        assert!(matches!(failure.error, Error::NameTaken(_)));
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        assert_eq!(marker(&s.path("Mail.app")), "old");
    }

    #[test]
    fn a_foreign_app_swapped_out_is_swapped_back() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let calls = Cell::new(0);
        let failure = s
            .place("Mail.app", |f, t, m| {
                if calls.replace(calls.get() + 1) == 0 {
                    fs::remove_dir_all(&target).unwrap();
                    app(&target, "com.example.mail", "foreign");
                }
                rename(f, t, m)
            })
            .err()
            .unwrap();
        assert!(matches!(failure.error, Error::NameTaken(_)));
        assert!(failure.stranded.is_none());
        assert_eq!(marker(&target), "foreign");
    }

    #[test]
    fn a_foreign_app_that_cannot_be_swapped_back_is_reported_as_stranded() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let calls = Cell::new(0);
        let failure = s
            .place("Mail.app", |f, t, m| {
                if calls.replace(calls.get() + 1) > 0 {
                    return Err(denied());
                }
                fs::remove_dir_all(&target).unwrap();
                app(&target, "com.example.mail", "foreign");
                rename(f, t, m)
            })
            .err()
            .unwrap();
        let held = failure.stranded.unwrap();
        assert_eq!(marker(&s.staging.join(held)), "foreign");
    }

    #[test]
    fn what_is_stranded_is_kept_out_of_the_way_of_later_cleanups() {
        let dir = tempfile::tempdir().unwrap();
        let id = AppId::random();
        let staging = tempfile::Builder::new()
            .prefix(&staging_prefix(&id))
            .tempdir_in(dir.path())
            .unwrap();
        fs::create_dir(staging.path().join(NEW)).unwrap();
        let message = keep(staging, Path::new(NEW), denied().into()).to_string();
        remove_leftovers(&id, dir.path());
        let kept = fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let name = kept.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".islnd-kept-"), "{name}");
        let held = kept.join(NEW);
        assert!(held.exists());
        assert!(message.contains(held.to_str().unwrap()), "{message}");
    }

    #[test]
    fn an_old_app_that_cannot_be_removed_is_reported_and_the_new_one_works() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        let failure = s
            .place("Work.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .err()
            .unwrap();
        let message = failure.error.to_string();
        assert!(message.contains(old.to_str().unwrap()), "{message}");
        assert!(message.contains("Work.app"), "{message}");
        assert_eq!(s.apps(), owned(&[("Mail.app", "old"), ("Work.app", "new")]));
    }

    #[test]
    fn a_disk_without_these_calls_is_left_alone() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let failure = s
                .place(name, |_, _, _| {
                    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
                })
                .err()
                .unwrap();
            assert!(matches!(failure.error, Error::Io(_)));
            assert_eq!(s.apps(), owned(&[("Mail.app", "old")]));
        }
    }
}
