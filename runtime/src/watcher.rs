use std::{
    ffi::CString,
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
    ptr,
};

/// Looks now and whenever something in the folder changed. Only returns when it can't go on.
pub fn watch(folder: &Path, mut look: impl FnMut()) -> io::Result<()> {
    let watcher = Watcher::new(folder)?;
    loop {
        look();
        watcher.wait()?;
    }
}

/// Tells when something in a folder was added, replaced or removed. islnd replaces a file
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
    use std::{fs, sync::mpsc::channel, thread, time::Duration};

    use super::*;

    #[test]
    fn replacing_a_file_wakes_the_watcher_each_time() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_owned();
        let (send, receive) = channel();
        thread::spawn(move || {
            watch(&folder, || {
                let _ = send.send(());
            })
        });
        let woken = || receive.recv_timeout(Duration::from_secs(5)).unwrap();
        woken();
        for text in ["one", "two"] {
            while receive.recv_timeout(Duration::from_millis(200)).is_ok() {}
            fs::write(dir.path().join("new"), text).unwrap();
            fs::rename(dir.path().join("new"), dir.path().join("current")).unwrap();
            woken();
        }
    }
}
