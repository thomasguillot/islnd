use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Seek, Write},
    path::Path,
    process,
};

pub enum Claim {
    /// Held until it is dropped.
    Ours(File),
    /// Another process holds it.
    Theirs(Option<i32>),
    Unknown(io::Error),
}

pub fn claim(data: &Path) -> Claim {
    let locked = || -> io::Result<Claim> {
        fs::create_dir_all(data)?;
        let mut file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(data.join("islnd.lock"))?;
        match file.try_lock() {
            Ok(()) => {
                file.set_len(0)?;
                file.rewind()?;
                write!(file, "{}", process::id())?;
                Ok(Claim::Ours(file))
            }
            Err(TryLockError::WouldBlock) => {
                let mut holder = String::new();
                file.read_to_string(&mut holder)?;
                Ok(Claim::Theirs(holder.parse().ok()))
            }
            Err(TryLockError::Error(e)) => Err(e),
        }
    };
    locked().unwrap_or_else(Claim::Unknown)
}

#[cfg(test)]
mod tests {
    use std::process;

    use super::*;

    #[test]
    fn a_second_claim_is_told_who_holds_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");

        let first = claim(&data);
        assert!(matches!(first, Claim::Ours(_)));
        let second = claim(&data);
        assert!(matches!(second, Claim::Theirs(Some(id)) if id == process::id() as i32));

        // A program another test is starting holds a copy of the file for a moment, and
        // with it the lock, unless it is given up first.
        let Claim::Ours(lock) = first else {
            unreachable!("claimed above");
        };
        lock.unlock().unwrap();
        assert!(matches!(claim(&data), Claim::Ours(_)));
    }

    #[test]
    fn a_lock_that_cannot_be_made_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(matches!(claim(&file), Claim::Unknown(_)));
    }
}
