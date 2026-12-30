use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

use objc2_foundation::{NSFileManager, NSString, NSURL};

use crate::{
    AppId, Error, Paths, Running, SessionState, Store,
    bundle::{
        TRASHED, app_path, bundle_id_of, exists, list, list_file, listed, noted, old_versions,
        original, remove_leftovers, scan, still_ours,
    },
    lifecycle::{lock, previous_prefix},
    paths::{home, temporary},
};

const ATTEMPTS: usize = 3;
const RETRY: Duration = Duration::from_millis(100);
const LETTING_GO: Duration = Duration::from_millis(300);

pub struct SiteData {
    pub library: PathBuf,
    /// Where macOS keeps the temporary files of programs, WebKit's among them.
    pub temporary: PathBuf,
}

impl SiteData {
    pub fn system() -> Self {
        Self {
            library: home().join("Library"),
            temporary: temporary(),
        }
    }

    pub fn folders(&self, id: &AppId) -> Vec<PathBuf> {
        let bundle = id.bundle_id();
        [
            ("WebKit", ""),
            ("HTTPStorages", ""),
            ("HTTPStorages", ".binarycookies"),
            ("Caches", ""),
            ("Preferences", ".plist"),
            ("Saved Application State", ".savedState"),
            ("Application Support", ""),
        ]
        .map(|(parent, suffix)| self.library.join(parent).join(format!("{bundle}{suffix}")))
        .into()
    }

    /// WebKit names them after its own program and the app, such as
    /// `com.apple.WebKit.GPU+com.example.app`.
    fn temporary_folders(&self, id: &AppId) -> Vec<PathBuf> {
        let bundle = id.bundle_id();
        let is_ours = |name: &str| match name.split_once('+') {
            Some((program, app)) => program.starts_with("com.apple.WebKit.") && app == bundle,
            None => name == bundle,
        };
        let entries = fs::read_dir(&self.temporary)
            .into_iter()
            .flatten()
            .flatten();
        entries
            .filter(|entry| entry.file_name().to_str().is_some_and(is_ours))
            .map(|entry| entry.path())
            .collect()
    }

    fn remove(&self, id: &AppId, left: &mut Vec<(PathBuf, io::Error)>) {
        remove_all(self.folders(id), left);
        // macOS clears these by itself in time, so one that it protects isn't worth an error.
        remove_all(self.temporary_folders(id), &mut Vec::new());
    }

    pub fn size(&self, id: &AppId) -> u64 {
        self.folders(id).iter().map(|path| size_of_item(path)).sum()
    }
}

pub trait Trash {
    fn trash(&self, path: &Path) -> Result<(), Error>;
}

pub struct SystemTrash;

impl Trash for SystemTrash {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::other("The path isn't valid text"))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|e| io::Error::other(e.localizedDescription().to_string()).into())
    }
}

/// Removes the site's data and forgets its tabs.
pub fn clear_data(
    id: &AppId,
    data: &SiteData,
    paths: &Paths,
    running: &dyn Running,
) -> Result<(), Error> {
    let _lock = lock(id, paths)?;
    let _closed = open_lock(id, paths)?;
    closed_app(id, paths, running)?;
    let mut left = Vec::new();
    data.remove(id, &mut left);
    forget_tabs(id, paths, &mut left);
    report(left)
}

/// On success the app, its data and its record are gone. The paths returned, usually none, are
/// bundles left in place because they couldn't be identified.
///
/// After an error the record is still there, and it can be run again.
///
/// Nothing is removed when the app itself can't be found, unless `remove_data_anyway` is set.
pub fn delete(
    id: &AppId,
    data: &SiteData,
    paths: &Paths,
    running: &dyn Running,
    trash: &dyn Trash,
    remove_data_anyway: bool,
) -> Result<Vec<PathBuf>, Error> {
    let _lock = lock(id, paths)?;
    let _closed = open_lock(id, paths)?;
    let mut unidentified = None;
    match closed_app(id, paths, running)? {
        Some((app, ino)) => {
            if !still_ours(&app, ino, id) {
                return Err(io::Error::other(format!("{} has just changed", app.display())).into());
            }
            trash.trash(&app)?;
            // Only spares another try the question, so failing to note it is harmless.
            let _ = list(id, paths, &[ino, TRASHED]);
        }
        None if listed(id, paths).contains(&TRASHED) => {}
        None if remove_data_anyway => unidentified = left_at_its_name(id, paths),
        None => return Err(Error::AppNotFound),
    }
    // It may have been opened while it was on its way to the Trash.
    if running.is_running_without_bundle(&id.bundle_id()) {
        return Err(Error::Running);
    }
    let mut left = Vec::new();
    let mut unreadable = Vec::new();
    data.remove(id, &mut left);
    let icons = icons(id, paths, &mut left);
    remove_all(icons, &mut left);
    remove_all([state_file(id, paths)], &mut left);
    if left.is_empty() {
        let (ours, unknown) = old_versions(id, &paths.apps);
        unreadable = unknown;
        for old in ours {
            if let Err(e) = trash.trash(&old) {
                left.push((old, io::Error::other(e.to_string())));
            }
        }
        remove_leftovers(id, &paths.apps);
    }
    // These two are what another try needs.
    if left.is_empty() {
        remove_all([list_file(id, paths)], &mut left);
    }
    if left.is_empty() {
        remove_all([Store::new(paths).file(id)], &mut left);
    }
    // These don't stop the delete: they may never become readable.
    unreadable.extend(unidentified);
    report(left).map(|()| unreadable)
}

fn left_at_its_name(id: &AppId, paths: &Paths) -> Option<PathBuf> {
    let record = Store::new(paths).load(id).ok()?;
    let app = app_path(&record, paths);
    let other = bundle_id_of(&app).is_some_and(|found| found != id.bundle_id());
    (exists(&app).unwrap_or(false) && !other).then_some(app)
}

/// For an app to call when it opens and to keep until it quits, so that nothing replaces or
/// deletes it or its data meanwhile. Waits as long as `patience` for a change that is under way.
pub fn hold_open(id: &AppId, paths: &Paths, patience: Duration) -> Result<File, Error> {
    let file = open_lock_file(id, paths)?;
    let start = Instant::now();
    loop {
        match file.try_lock_shared() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < patience => sleep(RETRY),
            Err(TryLockError::WouldBlock) => return Err(Error::Changing),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

fn open_lock_file(id: &AppId, paths: &Paths) -> io::Result<File> {
    let dir = paths.data.join("locks");
    fs::create_dir_all(&dir)?;
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("{}.open", id.as_str())))
}

pub(crate) fn open_lock(id: &AppId, paths: &Paths) -> Result<File, Error> {
    let file = open_lock_file(id, paths)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            // A program the app was starting as it quit can still hold the lock for a moment.
            Err(TryLockError::WouldBlock) if start.elapsed() < LETTING_GO => sleep(RETRY),
            Err(TryLockError::WouldBlock) => return Err(Error::Running),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

fn state_file(id: &AppId, paths: &Paths) -> PathBuf {
    paths.data.join(format!("state/{}.json", id.as_str()))
}

// Tab addresses are browsing data too. The window's place and the last use stay.
fn forget_tabs(id: &AppId, paths: &Paths, left: &mut Vec<(PathBuf, io::Error)>) {
    let file = state_file(id, paths);
    if matches!(fs::symlink_metadata(&file), Err(e) if e.kind() == ErrorKind::NotFound) {
        return;
    }
    let mut state = SessionState::load(paths, id);
    state.tabs.clear();
    state.active = 0;
    // What can't be rewritten, such as a newer version's file, goes altogether.
    if state.save(paths, id).is_err() {
        remove_all([file], left);
    }
}

// The installed bundle and its file number, once it is certain that the app isn't open.
fn closed_app(
    id: &AppId,
    paths: &Paths,
    running: &dyn Running,
) -> Result<Option<(PathBuf, u64)>, Error> {
    let name = match Store::new(paths).load(id) {
        Ok(record) => Some(record.name),
        Err(Error::Io(e)) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        // A missing or broken record must not stop the app from being removed.
        Err(_) => None,
    };
    // An unreadable folder would make an installed app look as if it were gone.
    match fs::read_dir(&paths.apps) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let found = original(id, name.as_deref(), paths)
        .or_else(|| noted(&scan(&paths.apps).unread, id, paths));
    let open = match &found {
        Some((app, _)) => running.is_running(&id.bundle_id(), app),
        None => running.is_running_without_bundle(&id.bundle_id()),
    };
    if open { Err(Error::Running) } else { Ok(found) }
}

// The icon copy, and any that an earlier change left set aside.
fn icons(id: &AppId, paths: &Paths, left: &mut Vec<(PathBuf, io::Error)>) -> Vec<PathBuf> {
    let dir = paths.data.join("icons");
    let prefix = previous_prefix(id);
    let mut icons = vec![paths.icon(id)];
    let listed = fs::read_dir(&dir).and_then(|entries| {
        for entry in entries {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                icons.push(entry.path());
            }
        }
        Ok(())
    });
    if let Err(e) = listed
        && e.kind() != ErrorKind::NotFound
    {
        left.push((dir, e));
    }
    icons
}

fn remove_all(items: impl IntoIterator<Item = PathBuf>, left: &mut Vec<(PathBuf, io::Error)>) {
    for item in items {
        if let Err(e) = remove_item(&item) {
            left.push((item, e));
        }
    }
}

// A link is removed as a link. remove_dir_all follows none inside a folder either. Links above
// the item are followed, as the user may have moved a folder such as Caches.
fn remove_item(path: &Path) -> io::Result<()> {
    until_gone(path, || remove_once(path, &|_| {}))
}

// Only the item's own absence counts: something inside it may vanish or appear while it is
// being removed.
fn until_gone(path: &Path, mut remove: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..ATTEMPTS {
        let removed = remove();
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        if let Err(e) = removed
            && !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty)
        {
            return Err(e);
        }
    }
    Err(io::Error::other("it kept changing while it was removed"))
}

fn remove_once(path: &Path, before_reading: &dyn Fn(&Path)) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    let parent = path.parent().unwrap_or(Path::new("."));
    if !is_only_on(path, fs::metadata(parent)?.dev(), before_reading)? {
        return Err(io::Error::other("it holds another volume"));
    }
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

// What has vanished holds nothing, so the walk carries on past it.
fn is_only_on(path: &Path, volume: u64, before_reading: &dyn Fn(&Path)) -> io::Result<bool> {
    let walk = || -> io::Result<bool> {
        let meta = fs::symlink_metadata(path)?;
        if meta.dev() != volume {
            return Ok(false);
        }
        if meta.is_dir() {
            before_reading(path);
            for entry in fs::read_dir(path)? {
                if !is_only_on(&entry?.path(), volume, before_reading)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    };
    match walk() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        result => result,
    }
}

fn report(left: Vec<(PathBuf, io::Error)>) -> Result<(), Error> {
    if left.is_empty() {
        Ok(())
    } else {
        Err(Error::NotRemovedFiles(left))
    }
}

fn size_of_item(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    fs::read_dir(path).map_or(0, |entries| {
        entries
            .flatten()
            .map(|entry| size_of_item(&entry.path()))
            .sum()
    })
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        thread,
    };

    use super::*;

    fn item() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let item = dir.path().join("item");
        fs::create_dir_all(item.join("passing")).unwrap();
        fs::write(item.join("data"), "x").unwrap();
        (dir, item)
    }

    #[test]
    fn a_subfolder_that_vanishes_during_the_walk_does_not_end_the_removal() {
        let (_dir, item) = item();
        let vanish = |folder: &Path| {
            if folder.ends_with("passing") {
                fs::remove_dir(folder).unwrap();
            }
        };

        until_gone(&item, || remove_once(&item, &vanish)).unwrap();

        assert!(!item.exists());
    }

    #[test]
    fn an_item_that_is_still_there_is_never_reported_as_removed() {
        let claims: [fn() -> io::Result<()>; 3] = [
            || Ok(()),
            || Err(ErrorKind::NotFound.into()),
            || Err(ErrorKind::DirectoryNotEmpty.into()),
        ];
        for claim in claims {
            let (_dir, item) = item();
            let mut attempts = 0;
            let result = until_gone(&item, || {
                attempts += 1;
                claim()
            });
            assert!(result.is_err());
            assert_eq!(attempts, 3);
        }
    }

    #[test]
    fn removing_is_tried_again_when_something_new_appeared() {
        let (_dir, item) = item();
        let mut attempts = 0;
        until_gone(&item, || {
            attempts += 1;
            if attempts < 3 {
                Err(ErrorKind::DirectoryNotEmpty.into())
            } else {
                remove_once(&item, &|_| {})
            }
        })
        .unwrap();
        assert_eq!(attempts, 3);
    }

    #[test]
    fn a_lasting_failure_is_reported_at_once() {
        let (_dir, item) = item();
        let mut attempts = 0;
        let error = until_gone(&item, || {
            attempts += 1;
            Err(ErrorKind::PermissionDenied.into())
        })
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert_eq!(attempts, 1);
    }

    #[test]
    fn success_means_gone_while_subfolders_come_and_go() {
        let dir = tempfile::tempdir().unwrap();
        for round in 0..200 {
            let item = dir.path().join(round.to_string());
            fs::create_dir(&item).unwrap();
            for n in 0..20 {
                fs::write(item.join(format!("file{n}")), "x").unwrap();
            }
            let done = AtomicBool::new(false);
            thread::scope(|scope| {
                scope.spawn(|| {
                    // Never creates the item itself, so it can't bring it back.
                    while !done.load(Ordering::Relaxed) {
                        for n in 0..4 {
                            let folder = item.join(format!("folder{n}"));
                            let _ = fs::create_dir(&folder);
                            let _ = fs::remove_dir(&folder);
                        }
                    }
                });
                let removed = remove_item(&item);
                done.store(true, Ordering::Relaxed);
                if removed.is_ok() {
                    assert!(fs::symlink_metadata(&item).is_err(), "round {round}");
                }
            });
        }
    }
}
