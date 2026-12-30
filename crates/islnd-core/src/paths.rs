use std::{
    env,
    ffi::{CString, OsString},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use crate::AppId;

pub struct Paths {
    pub data: PathBuf,
    pub apps: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        Self {
            apps: apps_folder(Path::new("/Applications"), &home()),
            ..Self::data_only()
        }
    }

    /// The system's data folder, for a caller that never installs apps. It touches nothing on
    /// disk, and `apps` is only a placeholder inside the data folder.
    pub fn data_only() -> Self {
        let data = home().join("Library/Application Support/com.thomasguillot.islnd");
        Self {
            apps: data.join("Applications"),
            data,
        }
    }

    pub(crate) fn icon(&self, id: &AppId) -> PathBuf {
        self.data.join(format!("icons/{}.icns", id.as_str()))
    }
}

pub(crate) fn home() -> PathBuf {
    env::home_dir().expect("no home folder")
}

/// This user's folder for the temporary files of programs, which has no fixed place.
pub(crate) fn temporary() -> PathBuf {
    let mut path = vec![0; libc::PATH_MAX as usize];
    // SAFETY: it writes no more than the length it is given.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_CACHE_DIR,
            path.as_mut_ptr().cast(),
            path.len(),
        )
    };
    // The length counts the closing 0, and is 0 when there is no answer.
    path.truncate(length.min(path.len()).saturating_sub(1));
    OsString::from_vec(path).into()
}

fn apps_folder(shared: &Path, home: &Path) -> PathBuf {
    if is_writable(shared) {
        shared.to_owned()
    } else {
        home.join("Applications")
    }
}

// access(2) also accounts for ACLs and read-only volumes, and writes nothing.
fn is_writable(path: &Path) -> bool {
    CString::new(path.as_os_str().as_bytes())
        // SAFETY: the pointer comes from a CString that lives until the call returns.
        .is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::SystemTime};

    use super::*;

    #[test]
    fn the_runtime_gets_the_system_data_folder() {
        let paths = Paths::data_only();
        assert!(
            paths
                .data
                .ends_with("Library/Application Support/com.thomasguillot.islnd")
        );
        assert_eq!(paths.apps, paths.data.join("Applications"));
    }

    #[test]
    fn checking_the_shared_folder_writes_nothing() {
        let shared = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let before = fs::File::open(shared.path()).unwrap();
        before.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        apps_folder(shared.path(), home.path());
        let after = fs::metadata(shared.path()).unwrap().modified().unwrap();
        assert_eq!(after, SystemTime::UNIX_EPOCH);
    }

    #[test]
    fn falls_back_when_an_acl_forbids_adding_to_the_shared_folder() {
        let shared = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let status = Command::new("/bin/chmod")
            .args(["+a", "everyone deny add_file"])
            .arg(shared.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            apps_folder(shared.path(), home.path()),
            home.path().join("Applications")
        );
    }

    #[test]
    fn uses_the_shared_folder_when_it_is_writable() {
        let shared = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        assert_eq!(apps_folder(shared.path(), home.path()), shared.path());
        assert_eq!(fs::read_dir(shared.path()).unwrap().count(), 0);
    }

    #[test]
    fn falls_back_when_the_shared_folder_is_read_only() {
        let shared = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::set_permissions(shared.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let folder = apps_folder(shared.path(), home.path());
        fs::set_permissions(shared.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(folder, home.path().join("Applications"));
    }

    #[test]
    fn falls_back_when_the_shared_folder_is_missing() {
        let home = tempfile::tempdir().unwrap();
        let missing = home.path().join("missing");
        assert_eq!(
            apps_folder(&missing, home.path()),
            home.path().join("Applications")
        );
    }
}
