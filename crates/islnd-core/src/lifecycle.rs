use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    mem,
    os::unix::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
    ptr,
};

use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use tempfile::NamedTempFile;

use crate::{
    AppId, AppRecord, Error, IconSource, Paths, Store, Trash,
    bundle::{
        EXECUTABLE, Installed, Template, app_path, bundle_id_of, exists, find_installed, icon_file,
        inode, install, install_over, installed, is_current, still_ours, take_back,
    },
    remove::open_lock,
};

pub trait Running {
    /// `app` is the installed bundle that has this ID.
    fn is_running(&self, bundle_id: &str, app: &Path) -> bool;

    /// For an ID that no installed bundle has any more.
    fn is_running_without_bundle(&self, bundle_id: &str) -> bool {
        self.is_running(bundle_id, Path::new(""))
    }
}

pub struct SystemRunning;

impl Running for SystemRunning {
    fn is_running(&self, bundle_id: &str, app: &Path) -> bool {
        // The list of applications can be out of date in a process without a run loop.
        is_registered(bundle_id) || runs_inside(app)
    }

    fn is_running_without_bundle(&self, bundle_id: &str) -> bool {
        is_registered(bundle_id) || any_runs_elsewhere(bundle_id, &process_ids())
    }
}

fn is_registered(bundle_id: &str) -> bool {
    let id = NSString::from_str(bundle_id);
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).is_empty()
}

// Every doubt counts as running: replacing an open app is worse than waiting for another time.
fn runs_inside(app: &Path) -> bool {
    any_runs_inside(app, &process_ids())
}

fn any_runs_inside(app: &Path, ids: &[libc::pid_t]) -> bool {
    // Our own process is always listed, so an empty list means the call failed.
    if ids.is_empty() {
        return true;
    }
    // A process reports its real path, so the bundle's has to be resolved to match.
    let resolved = fs::canonicalize(app).and_then(|real| Ok((file_id(&real)?, real)));
    let Ok((folder, real)) = resolved else {
        return true;
    };
    // The same folder can be reached by another path, through /System/Volumes/Data.
    let is_bundle = |dir: &Path| file_id(dir).is_ok_and(|found| found == folder);
    any_process(ids, |path| {
        path.starts_with(&real) || path.ancestors().skip(1).any(is_bundle)
    })
}

// The bundle may have been moved while its app stayed open.
fn any_runs_elsewhere(bundle_id: &str, ids: &[libc::pid_t]) -> bool {
    ids.is_empty()
        || any_process(ids, |path| {
            let in_a_bundle = path.ends_with(Path::new("Contents/MacOS").join(EXECUTABLE));
            in_a_bundle
                && path
                    .ancestors()
                    .nth(3)
                    .is_some_and(|app| bundle_id_of(app).is_none_or(|found| found == bundle_id))
        })
}

fn any_process(ids: &[libc::pid_t], matches: impl Fn(&Path) -> bool) -> bool {
    ids.iter().any(|&id| match executable(id) {
        Ok(path) => matches(&path),
        Err(e) if has_ended(&e) => false,
        // A deleted executable has no path any more, but the process keeps its name.
        Err(_) => match process_name(id) {
            Ok(name) => name.is_empty() || name == EXECUTABLE.as_bytes(),
            Err(e) => !has_ended(&e),
        },
    })
}

fn file_id(path: &Path) -> io::Result<(u64, u64)> {
    let meta = fs::metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}

fn has_ended(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::ESRCH)
}

fn process_ids() -> Vec<libc::pid_t> {
    // SAFETY: a null buffer only asks for the number of processes.
    let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
    let mut capacity = usize::try_from(count).unwrap_or(0) + 64;
    loop {
        let mut ids: Vec<libc::pid_t> = vec![0; capacity];
        let size = i32::try_from(size_of_val(ids.as_slice())).unwrap_or(i32::MAX);
        // SAFETY: the size given is that of the buffer.
        let found = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), size) };
        let found = usize::try_from(found).unwrap_or(0);
        if found < capacity {
            ids.truncate(found);
            return ids;
        }
        capacity *= 2;
    }
}

fn executable(id: libc::pid_t) -> io::Result<PathBuf> {
    let mut path = vec![0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the size given is that of the buffer.
    let length = unsafe {
        libc::proc_pidpath(
            id,
            path.as_mut_ptr().cast(),
            libc::PROC_PIDPATHINFO_MAXSIZE as u32,
        )
    };
    match usize::try_from(length) {
        Ok(length) if length > 0 => {
            path.truncate(length);
            Ok(OsString::from_vec(path).into())
        }
        _ => Err(io::Error::last_os_error()),
    }
}

// The longer kind of information is refused for the processes of another user.
fn process_name(id: libc::pid_t) -> io::Result<Vec<u8>> {
    // SAFETY: the struct holds only integers and arrays of them, so zeroes are valid.
    let mut info: libc::proc_bsdshortinfo = unsafe { mem::zeroed() };
    let size = size_of::<libc::proc_bsdshortinfo>() as i32;
    // SAFETY: the size given is that of the struct.
    let written = unsafe {
        libc::proc_pidinfo(
            id,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if written != size {
        return Err(io::Error::last_os_error());
    }
    Ok(info
        .pbsi_comm
        .iter()
        .map(|byte| byte.cast_unsigned())
        .take_while(|byte| *byte != 0)
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Updated,
    Current,
    Deferred,
}

/// Returns the app and the record as saved.
pub fn create(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
) -> Result<(PathBuf, AppRecord), Error> {
    let _lock = lock(&record.id, paths)?;
    tidy_previous_icons(&record.id, paths)?;
    let record = &record.without_unused_design();
    let fresh = find_installed(record, paths).is_none();
    record.validate()?;
    let icon = stage_icon(record, template, paths)?;
    let installed = match install(&built_from(record, icon.as_ref()), template, paths) {
        Err(e) if placed(&e).is_none() => return Err(e),
        changed => changed,
    };
    match keep(record, icon, paths) {
        Ok(saved) => installed.map(|app| (app, saved)),
        Err(cause) if fresh => {
            take_back(record, paths).map_err(|(leftover, e)| {
                io::Error::other(format!(
                    "The app couldn't be saved ({cause}), and its bundle at {} couldn't be removed ({e})",
                    leftover.display()
                ))
            })?;
            Err(cause)
        }
        Err(cause) => Err(not_saved(installed, cause)),
    }
}

/// Returns the app and the record as saved.
pub fn update(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
) -> Result<(PathBuf, AppRecord), Error> {
    change(&record.id, template, paths, running, |stored| {
        stored.clone_from(record);
    })
}

/// [`update`] for part of a record: `edit` is given what is stored only once no other change
/// can be under way, so it never writes back something older. Returns the app and the record.
pub fn change(
    id: &AppId,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
    edit: impl FnOnce(&mut AppRecord),
) -> Result<(PathBuf, AppRecord), Error> {
    let _lock = lock(id, paths)?;
    tidy_previous_icons(id, paths)?;
    let store = Store::new(paths);
    let stored = stored_record(id, paths)?;
    let mut record = stored.clone();
    edit(&mut record);
    record.id = id.clone();
    let mut record = record.without_unused_design();
    if same_icon(&record, &stored, template, paths) {
        record.icon = IconSource::Custom;
    }
    if stored.name == record.name && stored.icon == record.icon {
        store.save(&record)?;
        let app = find_installed(&record, paths).unwrap_or_else(|| app_path(&record, paths));
        return Ok((app, record));
    }
    let ready = || closed(&stored, paths, running);
    ready()?;
    let _closed = open_lock(&record.id, paths)?;
    record.validate()?;
    let icon = stage_icon(&record, template, paths)?;
    let building = built_from(&record, icon.as_ref());
    let installed = match install_over(&building, &stored, template, paths, &ready) {
        Err(e) if placed(&e).is_none() => return Err(e),
        changed => changed,
    };
    let saved = match keep(&record, icon, paths) {
        Ok(saved) => saved,
        Err(cause) => return Err(not_saved(installed, cause)),
    };
    if installed.is_ok() && matches!(saved.icon, IconSource::Preset(_)) {
        // A copy left behind is never read, so failing to remove it is harmless.
        let _ = fs::remove_file(paths.icon(&saved.id));
    }
    installed.map(|app| (app, saved))
}

pub fn refresh(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
) -> Result<Refreshed, Error> {
    let _lock = lock(&record.id, paths)?;
    tidy_previous_icons(&record.id, paths)?;
    // The record passed in may date from before another operation we waited for.
    let record = Store::new(paths).load(&record.id)?;
    let app =
        find_installed(&record, paths).ok_or_else(|| Error::NotInstalled(record.name.clone()))?;
    if is_current(&app, &record, template) {
        return Ok(Refreshed::Current);
    }
    if running.is_running(&record.id.bundle_id(), &app) {
        return Ok(Refreshed::Deferred);
    }
    let _closed = match open_lock(&record.id, paths) {
        Err(Error::Running) => return Ok(Refreshed::Deferred),
        closed => closed?,
    };
    let ready = || closed(&record, paths, running);
    match install_over(&record, &record, template, paths, &ready) {
        Ok(_) => Ok(Refreshed::Updated),
        Err(Error::Running) => Ok(Refreshed::Deferred),
        Err(e) => Err(e),
    }
}

/// Builds the app again from its stored record, whether or not it is there. A broken one goes
/// to the Trash. Returns the app and the record.
pub fn repair(
    id: &AppId,
    template: &Template,
    paths: &Paths,
    running: &dyn Running,
    trash: &dyn Trash,
) -> Result<(PathBuf, AppRecord), Error> {
    let _lock = lock(id, paths)?;
    tidy_previous_icons(id, paths)?;
    let record = stored_record(id, paths)?;
    in_the_way(&record, paths, running)?;
    let ready = || clear_the_way(&record, paths, running, trash);
    let app = install_over(&record, &record, template, paths, &ready)?;
    Ok((app, record))
}

// Gives the broken bundle that has to make way, once nothing speaks against repairing.
fn in_the_way(
    record: &AppRecord,
    paths: &Paths,
    running: &dyn Running,
) -> Result<Option<(PathBuf, u64)>, Error> {
    let bundle_id = record.id.bundle_id();
    let target = app_path(record, paths);
    let state = installed(record, paths);
    let open = match state.bundle() {
        Some(app) => running.is_running(&bundle_id, app),
        None => running.is_running_without_bundle(&bundle_id),
    };
    if open {
        return Err(Error::Running);
    }
    match state {
        Installed::Whole(_) => Ok(None),
        Installed::Broken(app) => {
            let ino = inode(&app)?;
            if exists(&target)? && inode(&target)? != ino {
                return Err(Error::NameTaken(target));
            }
            Ok(Some((app, ino)))
        }
        // Something at its place that says it is another app is left to the install, which
        // reports the name as taken.
        Installed::Missing => {
            let other = bundle_id_of(&target).is_some_and(|found| found != bundle_id);
            if exists(&target)? && !other {
                Err(Error::Unidentified(target))
            } else {
                Ok(None)
            }
        }
    }
}

fn clear_the_way(
    record: &AppRecord,
    paths: &Paths,
    running: &dyn Running,
    trash: &dyn Trash,
) -> Result<(), Error> {
    let Some((app, ino)) = in_the_way(record, paths, running)? else {
        return Ok(());
    };
    if !still_ours(&app, ino, &record.id) {
        return Err(io::Error::other(format!("{} has just changed", app.display())).into());
    }
    trash.trash(&app)
}

fn stored_record(id: &AppId, paths: &Paths) -> Result<AppRecord, Error> {
    Store::new(paths).load(id).map_err(|error| match error {
        Error::Io(e) if e.kind() == ErrorKind::NotFound => Error::RecordGone,
        error => error,
    })
}

// The original may have been saved again since it was copied, so the bytes decide.
fn same_icon(new: &AppRecord, stored: &AppRecord, template: &Template, paths: &Paths) -> bool {
    stored.icon == IconSource::Custom
        && matches!(new.icon, IconSource::File(_))
        && icon_file(new, template, paths)
            .and_then(|file| Ok(fs::read(file)? == fs::read(paths.icon(&stored.id))?))
            .unwrap_or(false)
}

// A custom icon waits under a temporary name, so the current copy stays until the app is in place.
fn stage_icon(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
) -> Result<Option<NamedTempFile>, Error> {
    if !matches!(record.icon, IconSource::File(_)) {
        return Ok(None);
    }
    let bytes = fs::read(icon_file(record, template, paths)?)?;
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

fn built_from(record: &AppRecord, icon: Option<&NamedTempFile>) -> AppRecord {
    let mut record = record.clone();
    if let Some(icon) = icon {
        record.icon = IconSource::File(icon.path().to_owned());
    }
    record
}

fn keep(
    record: &AppRecord,
    icon: Option<NamedTempFile>,
    paths: &Paths,
) -> Result<AppRecord, Error> {
    keep_with(record, icon, paths, |record| Store::new(paths).save(record))
}

fn keep_with(
    record: &AppRecord,
    icon: Option<NamedTempFile>,
    paths: &Paths,
    save: impl FnOnce(&AppRecord) -> Result<(), Error>,
) -> Result<AppRecord, Error> {
    let mut record = record.clone();
    let Some(icon) = icon else {
        save(&record)?;
        return Ok(record);
    };
    record.icon = IconSource::Custom;
    let copy = paths.icon(&record.id);
    let aside = set_aside(&copy, &record.id)?;
    let kept = icon
        .persist(&copy)
        .map_err(|e| e.error.into())
        .and_then(|_| save(&record));
    let Err(cause) = kept else {
        if let Some(aside) = aside {
            let _ = fs::remove_file(aside);
        }
        return Ok(record);
    };
    // Renaming needs no free space, unlike writing the old bytes again, and leaves no gap.
    let (undone, failure, at) = match &aside {
        Some(aside) => (
            // Renaming one link of a file onto another does nothing, so it is removed after.
            fs::rename(aside, &copy).and_then(|()| remove_if_there(aside)),
            "the previous icon couldn't be put back",
            aside,
        ),
        None => (
            remove_if_there(&copy),
            "the new icon couldn't be removed",
            &copy,
        ),
    };
    match undone {
        Ok(()) => Err(cause),
        Err(e) => Err(io::Error::other(format!(
            "{cause}; {failure} ({e}) and is at {}",
            at.display()
        ))
        .into()),
    }
}

fn remove_if_there(file: &Path) -> io::Result<()> {
    fs::remove_file(file).or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

pub(crate) fn previous_prefix(id: &AppId) -> String {
    format!("{}.previous-", id.as_str())
}

// A link, so the icon never leaves its own name. A new name each time, so a copy that an
// earlier failure left aside is not overwritten.
fn set_aside(copy: &Path, id: &AppId) -> io::Result<Option<PathBuf>> {
    let linked = tempfile::Builder::new()
        .prefix(&previous_prefix(id))
        .suffix(".icns")
        .make_in(copy.parent().unwrap_or(Path::new(".")), |aside| {
            fs::hard_link(copy, aside)
        });
    match linked {
        Ok(aside) => Ok(Some(aside.into_temp_path().keep()?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Only for the holder of the record's lock, as no other operation can then be using them. A
// leftover may be the only copy of the icon, so they go only once nothing can need them.
fn tidy_previous_icons(id: &AppId, paths: &Paths) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(paths.data.join("icons")) else {
        return Ok(());
    };
    let prefix = previous_prefix(id);
    let leftovers: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .collect();
    let Some(newest) = leftovers
        .iter()
        .max_by_key(|entry| entry.metadata().and_then(|meta| meta.modified()).ok())
    else {
        return Ok(());
    };
    let copy = paths.icon(id);
    let stored = Store::new(paths).load(id).map(|record| record.icon);
    if !matches!(stored, Ok(IconSource::Preset(_))) {
        match fs::symlink_metadata(&copy) {
            Err(e) if e.kind() == ErrorKind::NotFound => return fs::rename(newest.path(), copy),
            Err(e) => return Err(e),
            Ok(_) if stored.is_err() => return Ok(()),
            Ok(_) => {}
        }
    }
    for entry in leftovers {
        // One left behind is never read, so failing to remove it is harmless.
        let _ = fs::remove_file(entry.path());
    }
    Ok(())
}

/// Waits for the app's turn, which lasts until the file is closed. Every change to an app holds
/// it. The file stays, as removing it would split the lock in two.
pub fn lock(id: &AppId, paths: &Paths) -> io::Result<File> {
    let file = lock_file(id, paths)?;
    file.lock()?;
    Ok(file)
}

// None while someone else has the turn.
pub(crate) fn try_lock(id: &AppId, paths: &Paths) -> Option<File> {
    let file = lock_file(id, paths).ok()?;
    file.try_lock().is_ok().then_some(file)
}

fn lock_file(id: &AppId, paths: &Paths) -> io::Result<File> {
    let dir = paths.data.join("locks");
    fs::create_dir_all(&dir)?;
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("{}.lock", id.as_str())))
}

fn closed(record: &AppRecord, paths: &Paths, running: &dyn Running) -> Result<(), Error> {
    let app =
        find_installed(record, paths).ok_or_else(|| Error::NotInstalled(record.name.clone()))?;
    if running.is_running(&record.id.bundle_id(), &app) {
        Err(Error::Running)
    } else {
        Ok(())
    }
}

fn placed(error: &Error) -> Option<&Path> {
    match error {
        Error::NotRemoved { app, .. } => Some(app),
        Error::NotRenamed { target, .. } => Some(target),
        _ => None,
    }
}

// The app is already changed here, so the error has to say so and keep what install reported.
fn not_saved(installed: Result<PathBuf, Error>, cause: Error) -> Error {
    let (app, leftover) = match installed {
        Ok(app) => (app, None),
        Err(Error::NotRemoved {
            app,
            leftover,
            source,
        }) => (app, Some((leftover, source))),
        Err(Error::NotRenamed {
            target, leftover, ..
        }) => (target, leftover),
        Err(_) => return cause,
    };
    Error::NotSaved {
        app,
        cause: Box::new(cause),
        leftover,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn an_empty_list_of_processes_counts_as_running() {
        let dir = tempfile::tempdir().unwrap();
        assert!(any_runs_inside(dir.path(), &[]));
    }

    #[test]
    fn the_name_of_a_process_of_another_user_can_be_read() {
        assert_eq!(process_name(1).unwrap(), b"launchd");
    }

    #[test]
    fn setting_the_previous_icon_aside_leaves_it_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let id = AppId::random();
        let copy = dir.path().join("icon.icns");
        fs::write(&copy, "old").unwrap();

        let aside = set_aside(&copy, &id).unwrap().unwrap();

        assert_eq!(fs::read_to_string(&copy).unwrap(), "old");
        let ino = |path: &Path| fs::metadata(path).unwrap().ino();
        assert_eq!(ino(&aside), ino(&copy));
    }

    #[test]
    fn an_icon_that_cannot_be_put_back_is_reported_with_where_it_is() {
        for previous in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths {
                data: dir.path().join("data"),
                apps: dir.path().join("Applications"),
            };
            let source = dir.path().join("mine.icns");
            fs::write(&source, "new").unwrap();
            let url = "https://example.com/".parse().unwrap();
            let record = AppRecord::new("Mail", url, IconSource::File(source)).unwrap();
            let template = Template {
                runtime: PathBuf::new(),
                presets: PathBuf::new(),
                version: String::new(),
                hash: None,
                macos: 26,
            };
            let icons = paths.data.join("icons");
            let copy = paths.icon(&record.id);
            fs::create_dir_all(&icons).unwrap();
            if previous {
                fs::write(&copy, "old").unwrap();
            }
            let staged = stage_icon(&record, &template, &paths).unwrap();

            let error = keep_with(&record, staged, &paths, |_| {
                fs::set_permissions(&icons, fs::Permissions::from_mode(0o500)).unwrap();
                Err(io::Error::other("no room").into())
            })
            .unwrap_err()
            .to_string();

            fs::set_permissions(&icons, fs::Permissions::from_mode(0o700)).unwrap();
            let left: Vec<_> = fs::read_dir(&icons)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| *p != copy)
                .collect();
            let at = if previous {
                assert_eq!(left.len(), 1);
                assert_eq!(fs::read_to_string(&left[0]).unwrap(), "old");
                &left[0]
            } else {
                assert!(left.is_empty());
                &copy
            };
            assert!(error.contains("no room"), "{error}");
            assert!(error.contains(at.to_str().unwrap()), "{error}");
        }
    }
}
