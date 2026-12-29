use std::{
    env,
    path::{Path, PathBuf},
};

use crate::AppId;

pub struct Paths {
    pub data: PathBuf,
    pub apps: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        let home = env::home_dir().expect("no home folder");
        Self {
            data: home.join("Library/Application Support/com.thomasguillot.islnd"),
            apps: apps_folder(Path::new("/Applications"), &home),
        }
    }

    pub(crate) fn icon(&self, id: &AppId) -> PathBuf {
        self.data.join(format!("icons/{}.icns", id.as_str()))
    }
}

// Creating a file is the only check that also accounts for ACLs and read-only volumes.
fn apps_folder(shared: &Path, home: &Path) -> PathBuf {
    if tempfile::tempfile_in(shared).is_ok() {
        shared.to_owned()
    } else {
        home.join("Applications")
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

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
