use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use objc2_foundation::{NSFileManager, NSString, NSURL};

use crate::{
    AppId, Error, Paths, Running, Store,
    bundle::{is_bundle, list_file, original},
    lifecycle::{lock, previous_prefix},
    paths::home,
};

pub struct SiteData {
    pub library: PathBuf,
}

impl SiteData {
    pub fn system() -> Self {
        Self {
            library: home().join("Library"),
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

pub fn clear_data(
    id: &AppId,
    data: &SiteData,
    paths: &Paths,
    running: &dyn Running,
) -> Result<(), Error> {
    let _lock = lock(id, paths)?;
    closed_app(id, paths, running)?;
    let mut left = Vec::new();
    remove_all(data.folders(id), &mut left);
    report(left)
}

/// Run it again after an error: the record stays until everything else is gone.
pub fn delete(
    id: &AppId,
    data: &SiteData,
    paths: &Paths,
    running: &dyn Running,
    trash: &dyn Trash,
) -> Result<(), Error> {
    let _lock = lock(id, paths)?;
    if let Some((app, ino)) = closed_app(id, paths, running)? {
        if !is_bundle(&app, ino, id) {
            return Err(io::Error::other(format!("{} has just changed", app.display())).into());
        }
        trash.trash(&app)?;
    }
    let mut left = Vec::new();
    remove_all(data.folders(id), &mut left);
    let icons = icons(id, paths, &mut left);
    remove_all(icons, &mut left);
    let state = paths.data.join(format!("state/{}.json", id.as_str()));
    remove_all([state], &mut left);
    // These two are what another try needs.
    if left.is_empty() {
        remove_all([list_file(id, paths)], &mut left);
    }
    if left.is_empty() {
        remove_all([Store::new(paths).file(id)], &mut left);
    }
    report(left)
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
    let found = original(id, name.as_deref(), paths);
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

// A link is removed as a link. remove_dir_all follows none inside a folder either.
fn remove_item(path: &Path) -> io::Result<()> {
    let removed = fs::symlink_metadata(path).and_then(|meta| {
        if meta.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    });
    match removed {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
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
