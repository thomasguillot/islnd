//! Downloaded files on disk.

use std::{
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use islnd_core::{AppId, free_name};

const ATTEMPTS: usize = 100;
const PARTIAL_START: &str = ".islnd-";
const PARTIAL_END: &str = ".download";

/// A download on its way to its final name. Until it is complete it is a hidden file, so half a
/// file never passes for a whole one and nothing is ever overwritten.
pub struct Landing {
    pub target: PathBuf,
    pub partial: PathBuf,
}

impl Landing {
    pub fn new(target: PathBuf) -> io::Result<Self> {
        let folder = target.parent().unwrap_or(Path::new("/"));
        fs::create_dir_all(folder)?;
        let random = AppId::random();
        let partial = folder.join(format!("{PARTIAL_START}{}{PARTIAL_END}", random.as_str()));
        Ok(Self { target, partial })
    }

    pub fn settle(self, taken: &[PathBuf], app: &str) -> io::Result<PathBuf> {
        let kept = quarantine(&self.partial, app).and_then(|()| self.place(taken));
        if kept.is_err() {
            self.discard();
        }
        kept
    }

    fn place(&self, taken: &[PathBuf]) -> io::Result<PathBuf> {
        let folder = self.target.parent().unwrap_or(Path::new("/"));
        let mut taken: Vec<_> = taken
            .iter()
            .filter(|path| **path != self.target)
            .cloned()
            .collect();
        // Another program may take a name at any moment, so only the attempt itself tells.
        for _ in 0..ATTEMPTS {
            let target = free_name(folder, &name(&self.target), &taken);
            match move_to_free(&self.partial, &target) {
                Ok(()) => return Ok(target),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => taken.push(target),
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub fn discard(&self) {
        remove_partial(&self.partial);
    }
}

/// Removes an unfinished download, and nothing else.
pub fn remove_partial(path: &Path) {
    let name = name(path);
    if name.starts_with(PARTIAL_START) && name.ends_with(PARTIAL_END) {
        let _ = fs::remove_file(path);
    }
}

// Unlike rename(2), this fails when something is already there.
fn move_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let [from, to] = [from, to].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (from, to) = (from?, to?);
    // SAFETY: both pointers come from CStrings that live until the call returns.
    match unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Marks a file as coming from the web, as Safari does, so macOS checks it before it is first
/// opened. Foundation can do this too, but left out the app's name.
pub fn quarantine(file: &Path, app: &str) -> io::Result<()> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mark = format!("0083;{now:08x};{};", app.replace(';', " "));
    let path = CString::new(file.as_os_str().as_bytes())?;
    // SAFETY: the pointers live until the call returns, and the length is that of the mark.
    let failed = unsafe {
        libc::setxattr(
            path.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            mark.as_ptr().cast(),
            mark.len(),
            0,
            0,
        )
    };
    match failed {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(folder: &Path, suggested: &str, taken: &[PathBuf], text: &str) -> Landing {
        let landing = Landing::new(free_name(folder, suggested, taken)).unwrap();
        fs::write(&landing.partial, text).unwrap();
        landing
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_gets_its_name_only_when_it_is_complete() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "report.pdf", &[], "all of it");
        assert!(names(folder.path())[0].starts_with(".islnd-"));
        let path = landing.settle(&[], "Mail").unwrap();
        assert_eq!(names(folder.path()), ["report.pdf"]);
        assert_eq!(fs::read_to_string(path).unwrap(), "all of it");
    }

    #[test]
    fn two_at_once_with_one_name_both_survive() {
        let folder = tempfile::tempdir().unwrap();
        let first = start(folder.path(), "a.txt", &[], "first");
        let taken = [first.target.clone()];
        let second = start(folder.path(), "a.txt", &taken, "second");
        second.settle(&taken, "Mail").unwrap();
        first.settle(&[], "Mail").unwrap();
        assert_eq!(names(folder.path()), ["a 2.txt", "a.txt"]);
        let read = |name| fs::read_to_string(folder.path().join(name)).unwrap();
        assert_eq!(
            (read("a.txt"), read("a 2.txt")),
            ("first".into(), "second".into())
        );
    }

    #[test]
    fn a_file_that_turned_up_meanwhile_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "a.txt", &[], "new");
        fs::write(folder.path().join("a.txt"), "mine").unwrap();
        let path = landing.settle(&[], "Mail").unwrap();
        assert_eq!(name(&path), "a 2.txt");
        let mine = fs::read_to_string(folder.path().join("a.txt")).unwrap();
        assert_eq!(mine, "mine");
    }

    #[test]
    fn moving_never_overwrites() {
        let folder = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| folder.path().join(name));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        let error = move_to_free(&from, &to).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
    }

    #[test]
    fn a_failed_download_leaves_nothing_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.txt"), "mine").unwrap();
        let landing = start(folder.path(), "a.txt", &[], "half");
        landing.discard();
        assert_eq!(names(folder.path()), ["a.txt"]);
        remove_partial(&folder.path().join("a.txt"));
        assert_eq!(names(folder.path()), ["a.txt"]);
    }

    #[test]
    fn a_file_that_cannot_be_marked_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "a.txt", &[], "text");
        fs::remove_file(&landing.partial).unwrap();
        assert!(landing.settle(&[], "Mail").is_err());
        assert!(names(folder.path()).is_empty());
    }

    #[test]
    fn a_marked_file_carries_the_quarantine_flag_and_the_apps_name() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.command");
        fs::write(&file, "echo").unwrap();
        let xattr = |arguments: &[&str]| {
            let output = std::process::Command::new("/usr/bin/xattr")
                .args(arguments)
                .arg(&file)
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout).unwrap()
        };
        xattr(&["-w", "com.apple.quarantine", "0083;6b3408f0;;"]);
        quarantine(&file, "Work Mail").unwrap();
        let mark = xattr(&["-p", "com.apple.quarantine"]);
        assert!(
            mark.starts_with("0083;") && mark.trim_end().ends_with(";Work Mail;"),
            "{mark}"
        );
    }
}
