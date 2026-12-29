//! Downloaded files on disk.

use std::{
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use islnd_core::free_name;

const ATTEMPTS: usize = 100;

/// A download on its way to its final name. Until it is complete it sits in a folder of its
/// own, so half a file never passes for a whole one and nothing is ever overwritten.
pub struct Landing {
    pub target: PathBuf,
    folder: PathBuf,
}

impl Landing {
    pub fn reserve(downloads: &Path, target: PathBuf, taken: &[PathBuf]) -> io::Result<Self> {
        fs::create_dir_all(downloads)?;
        let wanted = format!("{}.download", name(&target));
        let (folder, ()) =
            in_free_place(downloads, &wanted, taken, |folder| fs::create_dir(folder))?;
        Ok(Self { target, folder })
    }

    pub fn file(&self) -> PathBuf {
        self.folder.join(name(&self.target))
    }

    pub fn settle(
        self,
        taken: &[PathBuf],
        mark: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let kept = mark(&self.file()).and_then(|()| self.place(taken));
        self.discard();
        kept
    }

    fn place(&self, taken: &[PathBuf]) -> io::Result<PathBuf> {
        let downloads = self.target.parent().unwrap_or(Path::new("/"));
        let others: Vec<_> = taken
            .iter()
            .filter(|path| **path != self.target)
            .cloned()
            .collect();
        let (target, ()) = in_free_place(downloads, &name(&self.target), &others, |target| {
            move_to_free(&self.file(), target)
        })?;
        Ok(target)
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(self.file());
        let _ = fs::remove_dir(&self.folder);
    }
}

/// Another program may take a name at any moment, so only the attempt itself tells.
fn in_free_place<T>(
    folder: &Path,
    wanted: &str,
    taken: &[PathBuf],
    mut attempt: impl FnMut(&Path) -> io::Result<T>,
) -> io::Result<(PathBuf, T)> {
    let mut taken = taken.to_vec();
    for _ in 0..ATTEMPTS {
        let path = free_name(folder, wanted, &taken);
        match attempt(&path) {
            Ok(made) => return Ok((path, made)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => taken.push(path),
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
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

    fn start(downloads: &Path, suggested: &str, taken: &[PathBuf], text: &str) -> Landing {
        let target = free_name(downloads, suggested, taken);
        let landing = Landing::reserve(downloads, target, taken).unwrap();
        fs::write(landing.file(), text).unwrap();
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
        assert_eq!(names(folder.path()), ["report.pdf.download"]);
        let path = landing.settle(&[], |_| Ok(())).unwrap();
        assert_eq!(names(folder.path()), ["report.pdf"]);
        assert_eq!(fs::read_to_string(path).unwrap(), "all of it");
    }

    #[test]
    fn two_at_once_with_one_name_both_survive() {
        let folder = tempfile::tempdir().unwrap();
        let first = start(folder.path(), "a.txt", &[], "first");
        let taken = [first.target.clone()];
        let second = start(folder.path(), "a.txt", &taken, "second");
        second.settle(&taken, |_| Ok(())).unwrap();
        first.settle(&[], |_| Ok(())).unwrap();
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
        let path = landing.settle(&[], |_| Ok(())).unwrap();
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
        fs::create_dir(folder.path().join("a.txt.download")).unwrap();
        fs::write(folder.path().join("a.txt.download/keep"), "mine").unwrap();
        let landing = start(folder.path(), "a.txt", &[], "half");
        landing.discard();
        assert_eq!(names(folder.path()), ["a.txt.download"]);
        assert!(folder.path().join("a.txt.download/keep").exists());
    }

    #[test]
    fn a_file_that_cannot_be_marked_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "a.txt", &[], "text");
        let refused = landing.settle(&[], |_| Err(io::ErrorKind::PermissionDenied.into()));
        assert!(refused.is_err());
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
