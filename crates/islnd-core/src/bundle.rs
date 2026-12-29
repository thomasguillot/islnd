use std::{
    fs,
    io::{self, ErrorKind},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use plist::{Dictionary, Value};

use crate::{AppId, AppRecord, Error, IconSource, Paths};

const EXECUTABLE: &str = "islnd-runtime";
const ICON: &str = "icon.icns";

pub struct Template {
    pub runtime: PathBuf,
    pub presets: PathBuf,
    pub version: String,
}

pub fn install(record: &AppRecord, template: &Template, paths: &Paths) -> Result<PathBuf, Error> {
    record.validate()?;
    let icon = icon_file(&record.icon, template)?;
    fs::create_dir_all(&paths.apps)?;
    let target = paths.apps.join(format!("{}.app", record.name));
    if exists(&target)? && installed_id(&target).as_ref() != Some(&record.id) {
        return Err(Error::NameTaken(target));
    }

    let staging = tempfile::Builder::new()
        .prefix(".islnd-")
        .tempdir_in(&paths.apps)?;
    let new = staging.path().join("new.app");
    build(&new, record, template, &icon)?;

    let aside = staging.path().join("previous");
    fs::create_dir(&aside)?;
    let previous = installed(&record.id, paths)?;
    if let Err(error) = swap(&new, &target, &previous, &aside, |from, to| {
        fs::rename(from, to)
    }) {
        // Anything still set aside could not be put back, so it must outlive this call.
        if fs::read_dir(&aside).is_ok_and(|mut left| left.next().is_some()) {
            let _ = staging.keep();
        }
        return Err(error);
    }
    Ok(target)
}

pub fn find_installed(id: &AppId, paths: &Paths) -> Option<PathBuf> {
    installed(id, paths).ok()?.into_iter().next()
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

fn installed(id: &AppId, paths: &Paths) -> io::Result<Vec<PathBuf>> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(&paths.apps)? {
        let path = entry?.path();
        let is_app = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        if is_app && installed_id(&path).as_ref() == Some(id) {
            apps.push(path);
        }
    }
    apps.sort();
    Ok(apps)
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

// The previous bundles leave first, so that renaming only the case of a name takes effect.
fn swap(
    new: &Path,
    target: &Path,
    previous: &[PathBuf],
    aside: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), Error> {
    let mut moved = Vec::new();
    let result = (|| {
        for (index, app) in previous.iter().enumerate() {
            let held = aside.join(format!("{index}.app"));
            rename(app, &held)?;
            moved.push((held, app));
        }
        // rename would silently replace an empty folder that appeared during the build.
        if exists(target)? {
            return Err(Error::NameTaken(target.to_owned()));
        }
        Ok(rename(new, target)?)
    })();
    let Err(error) = result else {
        return Ok(());
    };

    let mut stranded = Vec::new();
    for (held, app) in moved {
        if let Err(e) = rename(&held, app) {
            stranded.push(format!(
                "{} could not be put back ({e}) and is now at {}",
                app.display(),
                held.display()
            ));
        }
    }
    if stranded.is_empty() {
        Err(error)
    } else {
        Err(io::Error::other(format!("{error}. {}", stranded.join(". "))).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Swap {
        dir: tempfile::TempDir,
        new: PathBuf,
        old: PathBuf,
        target: PathBuf,
        aside: PathBuf,
    }

    fn setup() -> Swap {
        let dir = tempfile::tempdir().unwrap();
        let [new, old, target, aside] =
            ["staged.app", "Old.app", "Target.app", "aside"].map(|name| dir.path().join(name));
        for folder in [&new, &old, &aside] {
            fs::create_dir(folder).unwrap();
        }
        fs::write(old.join("marker"), "old").unwrap();
        Swap {
            dir,
            new,
            old,
            target,
            aside,
        }
    }

    fn denied() -> io::Error {
        io::Error::from(ErrorKind::PermissionDenied)
    }

    #[test]
    fn a_failed_swap_puts_the_previous_app_back() {
        let s = setup();
        let result = swap(
            &s.new,
            &s.target,
            std::slice::from_ref(&s.old),
            &s.aside,
            |from, to| {
                if from == s.new {
                    Err(denied())
                } else {
                    fs::rename(from, to)
                }
            },
        );
        assert!(
            matches!(&result, Err(Error::Io(e)) if e.kind() == ErrorKind::PermissionDenied),
            "{result:?}"
        );
        assert_eq!(fs::read_to_string(s.old.join("marker")).unwrap(), "old");
        assert!(!s.target.exists());
    }

    #[test]
    fn a_failure_setting_apps_aside_puts_the_earlier_ones_back() {
        let s = setup();
        let second = s.dir.path().join("Second.app");
        let previous = [s.old.clone(), second.clone()];
        let result = swap(&s.new, &s.target, &previous, &s.aside, |from, to| {
            fs::rename(from, to)
        });
        assert!(matches!(result, Err(Error::Io(_))), "{result:?}");
        assert_eq!(fs::read_to_string(s.old.join("marker")).unwrap(), "old");
        assert!(!s.target.exists());
    }

    #[test]
    fn a_target_that_appears_during_the_build_is_kept() {
        let s = setup();
        fs::create_dir(&s.target).unwrap();
        let result = swap(
            &s.new,
            &s.target,
            std::slice::from_ref(&s.old),
            &s.aside,
            |from, to| fs::rename(from, to),
        );
        assert!(matches!(result, Err(Error::NameTaken(_))), "{result:?}");
        assert_eq!(fs::read_dir(&s.target).unwrap().count(), 0);
        assert!(s.old.join("marker").exists());
        assert!(s.new.exists());
    }

    #[test]
    fn an_app_that_cannot_be_put_back_is_reported() {
        let s = setup();
        let result = swap(
            &s.new,
            &s.target,
            std::slice::from_ref(&s.old),
            &s.aside,
            |from, to| {
                if from == s.old {
                    fs::rename(from, to)
                } else {
                    Err(denied())
                }
            },
        );
        let held = s.aside.join("0.app");
        let message = result.unwrap_err().to_string();
        assert!(message.contains(held.to_str().unwrap()), "{message}");
        assert!(message.contains(s.old.to_str().unwrap()), "{message}");
        assert!(held.join("marker").exists());
    }
}
