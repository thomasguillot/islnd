use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use plist::{Dictionary, Value};
use tempfile::NamedTempFile;

use crate::{AppId, AppRecord, Error, IconSource, Paths, Store, store::write_atomically};

const EXECUTABLE: &str = "islnd-runtime";
const ICON: &str = "icon.icns";
// Only an unplaced build ever has this name, which is what lets a later install delete it.
const BUILD: &str = "build.app";
const OUT: &str = "out.app";

pub struct Template {
    pub runtime: PathBuf,
    pub presets: PathBuf,
    pub version: String,
}

pub trait Running {
    fn is_running(&self, bundle_id: &str) -> bool;
}

pub struct SystemRunning;

impl Running for SystemRunning {
    fn is_running(&self, bundle_id: &str) -> bool {
        let id = NSString::from_str(bundle_id);
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Updated,
    Current,
    Deferred,
}

pub fn create(record: &AppRecord, template: &Template, paths: &Paths) -> Result<PathBuf, Error> {
    let _lock = lock(&record.id, paths)?;
    let fresh = find_installed(record, paths).is_none();
    record.validate()?;
    let icon = stage_icon(record, template, paths)?;
    let installed = install(&built_from(record, icon.as_ref()), template, paths);
    if let Err(e) = &installed
        && placed(e).is_none()
    {
        return installed;
    }
    if let Err(cause) = keep(record, icon, paths) {
        if fresh {
            take_back(record, paths).map_err(|(leftover, e)| {
                io::Error::other(format!(
                    "The app couldn't be saved ({cause}), and its bundle couldn't be removed ({e}). It is at {}",
                    leftover.display()
                ))
            })?;
        }
        return Err(cause);
    }
    installed
}

pub fn update(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
) -> Result<PathBuf, Error> {
    let _lock = lock(&record.id, paths)?;
    let store = Store::new(paths);
    let stored = store.load(&record.id)?;
    let mut record = record.clone();
    if same_icon(&record, &stored, template, paths) {
        record.icon = stored.icon.clone();
    }
    if stored.name == record.name && stored.icon == record.icon {
        store.save(&record)?;
        return Ok(find_installed(&record, paths).unwrap_or_else(|| app_path(&record, paths)));
    }
    let ready = || closed(&stored, paths, running);
    ready()?;
    record.validate()?;
    let icon = stage_icon(&record, template, paths)?;
    let building = built_from(&record, icon.as_ref());
    let installed = install_over(&building, &stored, template, paths, &ready);
    if let Err(e) = &installed
        && placed(e).is_none()
    {
        return installed;
    }
    keep(&record, icon, paths)?;
    if installed.is_ok() && matches!(record.icon, IconSource::Preset(_)) {
        // A copy left behind is never read, so failing to remove it is harmless.
        let _ = fs::remove_file(icon_copy(&record.id, paths));
    }
    installed
}

pub fn refresh(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
) -> Result<Refreshed, Error> {
    let _lock = lock(&record.id, paths)?;
    // The record passed in may date from before another operation we waited for.
    let record = Store::new(paths).load(&record.id)?;
    let app =
        find_installed(&record, paths).ok_or_else(|| Error::NotInstalled(record.name.clone()))?;
    if running.is_running(&record.id.bundle_id()) {
        return Ok(Refreshed::Deferred);
    }
    if installed_version(&app).as_ref() == Some(&template.version) {
        return Ok(Refreshed::Current);
    }
    let ready = || closed(&record, paths, running);
    match install_over(&record, &record, template, paths, &ready) {
        Ok(_) => Ok(Refreshed::Updated),
        Err(Error::Running) => Ok(Refreshed::Deferred),
        Err(e) => Err(e),
    }
}

fn icon_copy(id: &AppId, paths: &Paths) -> PathBuf {
    paths.data.join(format!("icons/{}.icns", id.as_str()))
}

// The original may have been saved again since it was copied, so the bytes decide.
fn same_icon(new: &AppRecord, stored: &AppRecord, template: &Template, paths: &Paths) -> bool {
    let copy = icon_copy(&stored.id, paths);
    if stored.icon != IconSource::File(copy.clone()) {
        return false;
    }
    matches!(new.icon, IconSource::File(_))
        && icon_file(&new.icon, template)
            .and_then(|file| Ok(fs::read(file)? == fs::read(copy)?))
            .unwrap_or(false)
}

// A custom icon waits under a temporary name, so the current copy stays until the app is in place.
fn stage_icon(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
) -> Result<Option<NamedTempFile>, Error> {
    let copy = icon_copy(&record.id, paths);
    match &record.icon {
        IconSource::File(source) if *source != copy => {
            let bytes = fs::read(icon_file(&record.icon, template)?)?;
            let dir = paths.data.join("icons");
            fs::create_dir_all(&dir)?;
            let mut staged = tempfile::Builder::new()
                .prefix(".")
                .suffix(".icns")
                .tempfile_in(dir)?;
            staged.write_all(&bytes)?;
            staged.as_file().sync_all()?;
            Ok(Some(staged))
        }
        _ => Ok(None),
    }
}

fn built_from(record: &AppRecord, icon: Option<&NamedTempFile>) -> AppRecord {
    let mut record = record.clone();
    if let Some(icon) = icon {
        record.icon = IconSource::File(icon.path().to_owned());
    }
    record
}

// Puts a staged icon in place and saves the record pointing at it, or neither.
fn keep(record: &AppRecord, icon: Option<NamedTempFile>, paths: &Paths) -> Result<(), Error> {
    let store = Store::new(paths);
    let Some(icon) = icon else {
        return store.save(record);
    };
    let copy = icon_copy(&record.id, paths);
    let before = match fs::read(&copy) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    icon.persist(&copy).map_err(|e| e.error)?;
    let mut record = record.clone();
    record.icon = IconSource::File(copy.clone());
    store.save(&record).inspect_err(|_| {
        let _ = match before {
            Some(bytes) => write_atomically(&copy, &bytes),
            None => fs::remove_file(&copy),
        };
    })
}

// Held until the file is closed. The file stays, as removing it would split the lock in two.
fn lock(id: &AppId, paths: &Paths) -> io::Result<File> {
    let dir = paths.data.join("locks");
    fs::create_dir_all(&dir)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("{}.lock", id.as_str())))?;
    file.lock()?;
    Ok(file)
}

fn closed(record: &AppRecord, paths: &Paths, running: &dyn Running) -> Result<(), Error> {
    if running.is_running(&record.id.bundle_id()) {
        Err(Error::Running)
    } else if find_installed(record, paths).is_none() {
        Err(Error::NotInstalled(record.name.clone()))
    } else {
        Ok(())
    }
}

// The new app, for the errors that leave it working.
fn placed(error: &Error) -> Option<&Path> {
    match error {
        Error::NotRemoved { app, .. } => Some(app),
        Error::NotRenamed { target, .. } => Some(target),
        _ => None,
    }
}

// Moved aside and checked before deleting, so nothing else that took its place is lost.
fn take_back(record: &AppRecord, paths: &Paths) -> Result<(), (PathBuf, io::Error)> {
    let id = &record.id;
    let Some(new) = listed(id, paths).pop() else {
        return Ok(());
    };
    let app = app_path(record, paths);
    let staging = tempfile::Builder::new()
        .prefix(&staging_prefix(id))
        .tempdir_in(&paths.apps)
        .map_err(|e| (app.clone(), e))?
        .keep();
    let out = staging.join(OUT);
    let result = match rename(&app, &out, Rename::Exclusive) {
        Ok(()) if is_bundle(&out, new, id) => {
            fs::remove_dir_all(&out).map_err(|e| (out.clone(), e))
        }
        Ok(()) => rename(&out, &app, Rename::Exclusive)
            .map_err(|e| (out.clone(), stranded(&app, &out, e))),
        Err(e) => Err((app, e)),
    };
    discard(&staging);
    if result.is_ok() {
        let _ = fs::remove_file(list_file(id, paths));
    }
    result
}

pub fn install(record: &AppRecord, template: &Template, paths: &Paths) -> Result<PathBuf, Error> {
    install_over(record, record, template, paths, &|| Ok(()))
}

// `previous` is the record the installed app was built from, which finds it under its old name.
// `ready` has the last word before anything is replaced.
fn install_over(
    record: &AppRecord,
    previous: &AppRecord,
    template: &Template,
    paths: &Paths,
    ready: &dyn Fn() -> Result<(), Error>,
) -> Result<PathBuf, Error> {
    record.validate()?;
    let icon = icon_file(&record.icon, template)?;
    fs::create_dir_all(&paths.apps)?;
    remove_leftovers(&record.id, &paths.apps);
    let target = app_path(record, paths);

    let staging = tempfile::Builder::new()
        .prefix(&staging_prefix(&record.id))
        .tempdir_in(&paths.apps)?
        .keep();
    let result = build(&staging.join(BUILD), record, template, &icon)
        .and_then(|()| ready())
        .and_then(|()| place(&staging, &target, previous, paths, rename));
    discard(&staging);
    result.map(|()| target)
}

pub fn find_installed(record: &AppRecord, paths: &Paths) -> Option<PathBuf> {
    original(record, paths).map(|(app, _)| app)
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

fn app_path(record: &AppRecord, paths: &Paths) -> PathBuf {
    paths.apps.join(format!("{}.app", record.name))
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

// A rename keeps the file number and a copy gets a new one, so a copy is never taken for ours.
fn inode(path: &Path) -> io::Result<u64> {
    Ok(fs::symlink_metadata(path)?.ino())
}

fn has_bundle_id(app: &Path, id: &AppId) -> bool {
    info(app).is_some_and(|info| {
        info.get("CFBundleIdentifier").and_then(Value::as_string) == Some(&id.bundle_id())
    })
}

fn is_bundle(app: &Path, ino: u64, id: &AppId) -> bool {
    inode(app).is_ok_and(|found| found == ino) && has_bundle_id(app, id)
}

fn list_file(id: &AppId, paths: &Paths) -> PathBuf {
    paths.data.join(format!("installed/{}.json", id.as_str()))
}

fn listed(id: &AppId, paths: &Paths) -> Vec<u64> {
    fs::read(list_file(id, paths))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

fn list(id: &AppId, paths: &Paths, inodes: &[u64]) -> Result<(), Error> {
    let json = serde_json::to_vec(inodes).map_err(|e| Error::Format(e.to_string()))?;
    Ok(write_atomically(&list_file(id, paths), &json)?)
}

// A file number only means something on its own volume, so mounted volumes are left out.
fn bundles(apps_dir: &Path, device: u64, id: &AppId) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(apps_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let app = entry.path();
            let meta = fs::symlink_metadata(&app).ok()?;
            (meta.dev() == device && has_bundle_id(&app, id)).then_some((app, meta.ino()))
        })
        .collect()
}

// The bundle install put in place, under whatever name it has now. The last listed wins.
// A restore or migration changes file numbers, so a lone bundle at the record's own name
// is adopted.
fn original(record: &AppRecord, paths: &Paths) -> Option<(PathBuf, u64)> {
    let device = fs::metadata(&paths.apps).ok()?.dev();
    let mut found = bundles(&paths.apps, device, &record.id);
    let listed = listed(&record.id, paths);
    let best = found
        .iter()
        .enumerate()
        .filter_map(|(index, (_, ino))| {
            let rank = listed.iter().position(|known| known == ino)?;
            Some((rank, index))
        })
        .max();
    if let Some((_, index)) = best {
        return Some(found.swap_remove(index));
    }
    if found.len() != 1 {
        return None;
    }
    // Looking the name up compares it the way the disk does.
    let named = inode(&app_path(record, paths)).ok()?;
    found.pop().filter(|(_, ino)| *ino == named)
}

fn staging_prefix(id: &AppId) -> String {
    format!(".islnd-{}-", id.as_str())
}

// Removes only an unplaced build; a folder holding anything else stays.
fn discard(staging: &Path) {
    let _ = fs::remove_dir_all(staging.join(BUILD));
    let _ = fs::remove_dir(staging);
}

fn remove_leftovers(id: &AppId, apps_dir: &Path) {
    let prefix = staging_prefix(id);
    let Ok(entries) = fs::read_dir(apps_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(&prefix)
            && entry.file_type().is_ok_and(|kind| kind.is_dir());
        if ours {
            discard(&entry.path());
        }
    }
}

fn build(app: &Path, record: &AppRecord, template: &Template, icon: &Path) -> Result<(), Error> {
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    fs::create_dir_all(&macos)?;
    fs::create_dir_all(&resources)?;

    let executable = macos.join(EXECUTABLE);
    copy_bytes(&template.runtime, &executable, 0o755)?;
    copy_bytes(icon, &resources.join(ICON), 0o644)?;
    Value::Dictionary(info_plist(record, &template.version))
        .to_file_xml(contents.join("Info.plist"))
        .map_err(|e| Error::Format(e.to_string()))?;

    run("/usr/bin/xattr", &["-dr", "com.apple.quarantine"], app)?;
    run("/usr/bin/codesign", &["--force", "--sign", "-"], app)?;
    run("/usr/bin/codesign", &["--verify", "--strict"], app)
}

// fs::copy would bring permissions, flags and extended attributes along.
fn copy_bytes(from: &Path, to: &Path, mode: u32) -> io::Result<()> {
    fs::write(to, fs::read(from)?)?;
    fs::set_permissions(to, fs::Permissions::from_mode(mode))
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

// Every step leaves a working app behind: the new one arrives before the old one leaves,
// and is listed before it arrives.
fn place(
    staging: &Path,
    target: &Path,
    record: &AppRecord,
    paths: &Paths,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    let id = &record.id;
    let original = original(record, paths);
    let taken = exists(target)?;
    if taken
        && !original
            .as_ref()
            .is_some_and(|(_, old)| is_bundle(target, *old, id))
    {
        return Err(Error::NameTaken(target.to_owned()));
    }

    let new = inode(&staging.join(BUILD))?;
    let mut inodes: Vec<_> = original.iter().map(|(_, old)| *old).collect();
    inodes.push(new);
    let before = listed(id, paths);
    list(id, paths, &inodes)?;

    let result = match original {
        Some((app, old)) if taken => replace(staging, &app, target, old, id, rename),
        original => move_in(staging, target, original, id, rename),
    };
    // Failing to tidy the list is harmless, as the numbers left in it name nothing.
    match &result {
        Ok(()) => {
            let _ = list(id, paths, &[new]);
        }
        Err(_) if !inode(target).is_ok_and(|found| found == new) => {
            let _ = list(id, paths, &before);
        }
        Err(_) => {}
    }
    result
}

fn replace(
    staging: &Path,
    app: &Path,
    target: &Path,
    old: u64,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    let (build, out) = (staging.join(BUILD), staging.join(OUT));
    let new = inode(&build)?;
    // The old bundle must not end up under the name that cleanup deletes.
    rename(&build, &out, Rename::Plain)?;
    if let Err(e) = rename(&out, target, Rename::Swap) {
        let _ = rename(&out, &build, Rename::Plain);
        return Err(e.into());
    }
    if !is_bundle(&out, old, id) {
        rename(&out, target, Rename::Swap).map_err(|e| stranded(target, &out, e))?;
        // Only our build may go back under the name that cleanup deletes.
        if !inode(&out).is_ok_and(|found| found == new) {
            return Err(io::Error::other(format!(
                "Something else appeared at {} during the update. It is kept at {}",
                target.display(),
                out.display()
            ))
            .into());
        }
        let _ = rename(&out, &build, Rename::Plain);
        return Err(Error::NameTaken(target.to_owned()));
    }
    let removed = remove(&out, target);
    // The swap kept the old entry's name, which may differ in case or composition.
    if app.file_name() != target.file_name()
        && let Err(source) = rename(app, target, Rename::Plain)
    {
        let leftover = match removed {
            Err(Error::NotRemoved {
                leftover, source, ..
            }) => Some((leftover, source)),
            _ => None,
        };
        return Err(Error::NotRenamed {
            target: target.to_owned(),
            source,
            leftover,
        });
    }
    removed
}

fn move_in(
    staging: &Path,
    target: &Path,
    original: Option<(PathBuf, u64)>,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    rename(&staging.join(BUILD), target, Rename::Exclusive).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => Error::NameTaken(target.to_owned()),
        _ => e.into(),
    })?;
    let Some((app, old)) = original else {
        return Ok(());
    };
    let out = staging.join(OUT);
    match rename(&app, &out, Rename::Exclusive) {
        Ok(()) if is_bundle(&out, old, id) => remove(&out, target),
        Ok(()) => rename(&out, &app, Rename::Exclusive).map_err(|e| stranded(&app, &out, e).into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::NotRemoved {
            app: target.to_owned(),
            leftover: app,
            source,
        }),
    }
}

fn remove(old: &Path, app: &Path) -> Result<(), Error> {
    fs::remove_dir_all(old).map_err(|source| Error::NotRemoved {
        app: app.to_owned(),
        leftover: old.to_owned(),
        source,
    })
}

fn stranded(from: &Path, now: &Path, cause: io::Error) -> io::Error {
    io::Error::other(format!(
        "Something else was at {} and couldn't be put back ({cause}). It is now at {}",
        from.display(),
        now.display()
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Setup {
        _dir: tempfile::TempDir,
        paths: Paths,
        staging: PathBuf,
        id: AppId,
    }

    impl Setup {
        fn path(&self, name: &str) -> PathBuf {
            self.paths.apps.join(name)
        }

        fn place(
            &self,
            name: &str,
            rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
        ) -> Result<(), Error> {
            place(
                &self.staging,
                &self.path(name),
                &self.record(name.strip_suffix(".app").unwrap()),
                &self.paths,
                rename,
            )
        }

        fn apps(&self) -> Vec<(String, String)> {
            let mut apps: Vec<_> = fs::read_dir(&self.paths.apps)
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

        fn record(&self, name: &str) -> AppRecord {
            let url = "https://mail.google.com/".parse().unwrap();
            let mut record = AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap();
            record.id = self.id.clone();
            record
        }

        // No app has this name, so only the list can make one count as installed.
        fn found(&self) -> Option<String> {
            find_installed(&self.record("Nobody"), &self.paths).map(|app| marker(&app))
        }

        // Fails the test if any step leaves no app that counts as installed.
        fn checked(&self, from: &Path, to: &Path, mode: Rename) -> io::Result<()> {
            let result = rename(from, to, mode);
            assert!(self.found().is_some(), "no app after {mode:?}");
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
        let paths = Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        };
        let staging = paths.apps.join(".islnd-staging");
        let id = AppId::random();
        app(&staging.join(BUILD), &id.bundle_id(), "new");
        app(&paths.apps.join(old), &id.bundle_id(), "old");
        let ino = inode(&paths.apps.join(old)).unwrap();
        list(&id, &paths, &[ino]).unwrap();
        Setup {
            _dir: dir,
            paths,
            staging,
            id,
        }
    }

    fn owned(apps: &[(&str, &str)]) -> Vec<(String, String)> {
        apps.iter()
            .map(|(name, marker)| (name.to_string(), marker.to_string()))
            .collect()
    }

    fn denied() -> io::Error {
        io::Error::from(ErrorKind::PermissionDenied)
    }

    fn replace_with_foreign(path: &Path) {
        fs::remove_dir_all(path).unwrap();
        app(path, "com.example.mail", "foreign");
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
        rename(&s.staging.join(BUILD), &s.path("Mail.app"), Rename::Swap).unwrap();
        assert_eq!(marker(&s.path("Mail.app")), "new");
        assert_eq!(marker(&s.staging.join(BUILD)), "old");
    }

    #[test]
    fn every_step_leaves_an_installed_app_and_the_list_ends_with_one() {
        for (old, new) in [
            ("Mail.app", "Mail.app"),
            ("Mail.app", "Work.app"),
            ("gmail.app", "Gmail.app"),
        ] {
            let s = setup(old);
            s.place(new, |f, t, m| s.checked(f, t, m)).unwrap();
            assert_eq!(s.apps(), owned(&[(new, "new")]));
            assert_eq!(listed(&s.id, &s.paths), [inode(&s.path(new)).unwrap()]);
            assert!(!s.staging.join(OUT).exists());
        }
    }

    #[test]
    fn the_new_app_is_listed_after_the_old_one_before_it_is_placed() {
        let s = setup("Mail.app");
        let old = inode(&s.path("Mail.app")).unwrap();
        let new = inode(&s.staging.join(BUILD)).unwrap();
        let _ = s.place("Work.app", |_, _, _| {
            assert_eq!(listed(&s.id, &s.paths), [old, new]);
            Err(denied())
        });
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn a_failed_change_of_case_leaves_the_new_app_and_says_so() {
        let s = setup("gmail.app");
        let old = s.path("gmail.app");
        let error = s
            .place("Gmail.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .unwrap_err();
        assert!(error.to_string().contains("Gmail.app"), "{error}");
        assert_eq!(s.apps(), owned(&[("gmail.app", "new")]));
        assert_eq!(s.found(), Some("new".into()));
        assert!(!s.staging.join(OUT).exists());
    }

    #[test]
    fn something_appearing_at_a_new_name_is_not_overwritten() {
        let s = setup("Mail.app");
        let target = s.path("Work.app");
        let error = s
            .place("Work.app", |f, t, m| {
                if t == target {
                    fs::create_dir(t).unwrap();
                }
                s.checked(f, t, m)
            })
            .unwrap_err();
        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn a_foreign_app_swapped_out_is_swapped_back() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let error = s
            .place("Mail.app", |f, t, m| {
                if m == Rename::Swap && marker(t) == "old" {
                    replace_with_foreign(t);
                }
                rename(f, t, m)
            })
            .unwrap_err();
        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert_eq!(marker(&target), "foreign");
        assert_eq!(marker(&s.staging.join(BUILD)), "new");
    }

    #[test]
    fn a_foreign_app_that_cannot_be_swapped_back_is_kept_and_reported() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let swaps = Cell::new(0);
        let error = s
            .place("Mail.app", |f, t, m| {
                if m == Rename::Swap {
                    if swaps.replace(swaps.get() + 1) > 0 {
                        return Err(denied());
                    }
                    replace_with_foreign(&target);
                }
                rename(f, t, m)
            })
            .unwrap_err();
        let held = s.staging.join(OUT);
        assert!(
            error.to_string().contains(held.to_str().unwrap()),
            "{error}"
        );
        discard(&s.staging);
        assert_eq!(marker(&held), "foreign");
    }

    #[test]
    fn an_old_app_replaced_before_its_removal_is_not_removed() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        s.place("Work.app", |f, t, m| {
            if f == old {
                replace_with_foreign(f);
            }
            rename(f, t, m)
        })
        .unwrap();
        assert_eq!(
            s.apps(),
            owned(&[("Mail.app", "foreign"), ("Work.app", "new")])
        );
    }

    #[test]
    fn an_old_app_that_is_no_longer_ours_is_not_removed() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        s.place("Work.app", |f, t, m| {
            if f == old {
                let mut info = Dictionary::new();
                info.insert("CFBundleIdentifier".into(), "com.example.mail".into());
                Value::Dictionary(info)
                    .to_file_xml(f.join("Contents/Info.plist"))
                    .unwrap();
            }
            rename(f, t, m)
        })
        .unwrap();
        assert_eq!(s.apps(), owned(&[("Mail.app", "old"), ("Work.app", "new")]));
    }

    #[test]
    fn a_child_on_another_volume_is_skipped() {
        let s = setup("Mail.app");
        let device = fs::metadata(&s.paths.apps).unwrap().dev();
        assert_eq!(bundles(&s.paths.apps, device, &s.id).len(), 1);
        assert_eq!(bundles(&s.paths.apps, device + 1, &s.id), []);
    }

    #[test]
    fn an_old_app_that_cannot_be_moved_is_reported_and_the_new_one_works() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        let error = s
            .place("Work.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .unwrap_err();
        assert!(
            matches!(&error, Error::NotRemoved { leftover, .. } if *leftover == old),
            "{error}"
        );
        assert_eq!(s.apps(), owned(&[("Mail.app", "old"), ("Work.app", "new")]));
        assert_eq!(s.found(), Some("new".into()));
    }

    #[test]
    fn a_failed_placement_restores_the_list() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let old = inode(&s.path("Mail.app")).unwrap();
            s.place(name, |f, t, m| match m {
                Rename::Plain => rename(f, t, m),
                _ => Err(denied()),
            })
            .unwrap_err();
            assert_eq!(listed(&s.id, &s.paths), [old]);
        }
    }

    #[test]
    fn something_else_swapped_back_out_is_not_taken_for_the_build() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let swaps = Cell::new(0);
        let error = s
            .place("Mail.app", |f, t, m| {
                if m == Rename::Swap {
                    replace_with_foreign(&target);
                    if swaps.replace(swaps.get() + 1) > 0 {
                        fs::write(target.join("marker"), "later").unwrap();
                    }
                }
                rename(f, t, m)
            })
            .unwrap_err();
        let held = s.staging.join(OUT);
        assert!(
            error.to_string().contains(held.to_str().unwrap()),
            "{error}"
        );
        assert!(!s.staging.join(BUILD).exists());
        discard(&s.staging);
        assert_eq!(marker(&held), "later");
    }

    #[test]
    fn a_failed_change_of_case_and_a_failed_removal_are_both_reported() {
        let s = setup("gmail.app");
        let old = s.path("gmail.app");
        let locked = old.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("file"), "").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
        let error = s
            .place("Gmail.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    rename(f, t, m)
                }
            })
            .unwrap_err()
            .to_string();
        let held = s.staging.join(OUT);
        fs::set_permissions(held.join("locked"), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(error.contains("Gmail.app"), "{error}");
        assert!(error.contains(held.to_str().unwrap()), "{error}");
    }

    #[test]
    fn a_disk_without_these_calls_is_left_alone() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let error = s
                .place(name, |f, t, m| match m {
                    Rename::Plain => rename(f, t, m),
                    _ => Err(io::Error::from_raw_os_error(libc::ENOTSUP)),
                })
                .unwrap_err();
            assert!(matches!(error, Error::Io(_)), "{error}");
            assert_eq!(s.apps(), owned(&[("Mail.app", "old")]));
            assert_eq!(s.found(), Some("old".into()));
            discard(&s.staging);
            assert!(!s.staging.exists());
        }
    }
}
