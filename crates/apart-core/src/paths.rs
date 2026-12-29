use std::{
    env,
    path::{Path, PathBuf},
};

pub struct Paths {
    pub data: PathBuf,
    pub apps: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        let home = env::home_dir().expect("no home folder");
        Self {
            data: home.join("Library/Application Support/com.thomasguillot.apart"),
            apps: apps_folder(Path::new("/Applications"), &home),
        }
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
    use std::fs;

    use super::*;

    #[test]
    fn uses_the_shared_folder_when_it_is_writable() {
        let shared = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        assert_eq!(apps_folder(shared.path(), home.path()), shared.path());
        assert_eq!(fs::read_dir(shared.path()).unwrap().count(), 0);
    }

    #[test]
    fn falls_back_to_the_home_folder() {
        let home = tempfile::tempdir().unwrap();
        let missing = home.path().join("missing");
        assert_eq!(
            apps_folder(&missing, home.path()),
            home.path().join("Applications")
        );
    }
}
