//! Follows the app's record while the app runs.

use std::{
    ffi::CString,
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
    ptr, thread,
};

use islnd_core::{AppRecord, Paths, Store};
use tauri::AppHandle;

use crate::{menu, notifier, row::push_row, site, window};

pub fn follow(app: AppHandle, paths: &Paths, record: AppRecord) {
    let store = Store::new(paths);
    thread::spawn(move || {
        let file = store.file(&record.id);
        let folder = file.parent().unwrap_or(Path::new("/"));
        let result = Watcher::new(folder).and_then(|watcher| {
            let mut last = record;
            loop {
                if let Some(record) = changed(&store, &last) {
                    last = record.clone();
                    site::on_main(&app, move || apply(&record));
                }
                watcher.wait()?;
            }
        });
        let result: io::Result<()> = result;
        if let Err(e) = result {
            eprintln!("can't follow the settings: {e}");
        }
    });
}

/// The new record. One that is missing or damaged changes nothing.
fn changed(store: &Store, last: &AppRecord) -> Option<AppRecord> {
    let record = store.load(&last.id).ok()?;
    (record != *last).then_some(record)
}

fn apply(record: &AppRecord) {
    site::change(|sites| {
        sites.toolbar = record.toolbar;
        sites.tabs_on = record.tabs;
        sites.unread_on = record.unread_count;
        sites.home = record.url.clone();
        Some(())
    });
    window::arrange();
    menu::show_new_tab(record.tabs);
    notifier::switch(record.notifications);
    push_row();
}

/// Tells when something in a folder was added, replaced or removed. The maker replaces a record
/// as a whole, so watching the file itself would follow the old one.
struct Watcher {
    queue: OwnedFd,
    _folder: OwnedFd,
}

impl Watcher {
    fn new(folder: &Path) -> io::Result<Self> {
        let path = CString::new(folder.as_os_str().as_bytes())?;
        // SAFETY: the path lives until the call returns, and each new descriptor has one owner.
        let (folder, queue) = unsafe {
            let folder = owned(libc::open(path.as_ptr(), libc::O_EVTONLY | libc::O_CLOEXEC))?;
            (folder, owned(libc::kqueue())?)
        };
        let event = libc::kevent {
            ident: folder.as_raw_fd() as usize,
            filter: libc::EVFILT_VNODE,
            flags: libc::EV_ADD | libc::EV_CLEAR,
            fflags: libc::NOTE_WRITE,
            data: 0,
            udata: ptr::null_mut(),
        };
        // SAFETY: the event lives until the call returns.
        let failed = unsafe {
            libc::kevent(
                queue.as_raw_fd(),
                &event,
                1,
                ptr::null_mut(),
                0,
                ptr::null(),
            )
        };
        if failed < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            queue,
            _folder: folder,
        })
    }

    fn wait(&self) -> io::Result<()> {
        loop {
            // SAFETY: an all-zero event is valid, and there is room for the one asked for.
            let count = unsafe {
                let mut event: libc::kevent = std::mem::zeroed();
                libc::kevent(
                    self.queue.as_raw_fd(),
                    ptr::null(),
                    0,
                    &mut event,
                    1,
                    ptr::null(),
                )
            };
            if count > 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

// SAFETY: the caller hands over a descriptor that nothing else owns.
unsafe fn owned(descriptor: libc::c_int) -> io::Result<OwnedFd> {
    if descriptor < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(descriptor) })
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc::channel, time::Duration};

    use islnd_core::IconSource;

    use super::*;

    fn store() -> (tempfile::TempDir, Store, AppRecord) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(&Paths {
            data: dir.path().into(),
            apps: dir.path().join("Applications"),
        });
        let url = "https://example.com".parse().unwrap();
        let record = AppRecord::new("Mail", url, IconSource::Preset("gmail".into())).unwrap();
        store.save(&record).unwrap();
        (dir, store, record)
    }

    #[test]
    fn a_damaged_or_missing_record_changes_nothing() {
        let (_dir, store, mut record) = store();
        assert_eq!(changed(&store, &record), None);
        let before = record.clone();
        record.tabs = false;
        store.save(&record).unwrap();
        assert_eq!(changed(&store, &before), Some(record));
        fs::write(store.file(&before.id), "{\"schema\":").unwrap();
        assert_eq!(changed(&store, &before), None);
        fs::remove_file(store.file(&before.id)).unwrap();
        assert_eq!(changed(&store, &before), None);
    }

    #[test]
    fn replacing_a_record_wakes_the_watcher_each_time() {
        let (_dir, store, mut record) = store();
        let watcher = Watcher::new(store.file(&record.id).parent().unwrap()).unwrap();
        let (send, receive) = channel();
        thread::spawn(
            move || {
                while watcher.wait().is_ok() && send.send(()).is_ok() {}
            },
        );
        for toolbar in [false, true] {
            record.toolbar = toolbar;
            store.save(&record).unwrap();
            receive.recv_timeout(Duration::from_secs(5)).unwrap();
            while receive.recv_timeout(Duration::from_millis(200)).is_ok() {}
        }
    }
}
