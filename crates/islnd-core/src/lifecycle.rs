use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use tempfile::NamedTempFile;

use crate::{
    AppId, AppRecord, Error, IconSource, Paths, Store,
    bundle::{
        Template, app_path, find_installed, icon_file, install, install_over, installed_version,
        take_back,
    },
    store::write_atomically,
};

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
