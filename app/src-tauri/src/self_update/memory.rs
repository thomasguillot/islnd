use std::{fs, io, path::PathBuf, sync::Mutex};

use islnd_core::write_atomically;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::locked;

const DAY: u64 = 24 * 60 * 60;

/// What is kept about updates from one start of islnd to the next.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Whether islnd looks for updates by itself.
    pub automatic: bool,
    /// When it last did, in seconds since 1970.
    pub looked: Option<u64>,
    pub skipped: Option<Version>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            automatic: true,
            looked: None,
            skipped: None,
        }
    }
}

impl Kept {
    pub fn is_due(&self, now: u64) -> bool {
        // A time in the future, left by a wrong clock, holds nothing back.
        let was_lately = |then| now.checked_sub(then).is_some_and(|age| age < DAY);
        self.automatic && !self.looked.is_some_and(was_lately)
    }

    pub fn skips(&self, version: &Version) -> bool {
        self.skipped
            .as_ref()
            .is_some_and(|skipped| version <= skipped)
    }
}

pub struct Memory {
    file: PathBuf,
    turn: Mutex<()>,
}

impl Memory {
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            turn: Mutex::default(),
        }
    }

    pub fn read(&self) -> Kept {
        fs::read(&self.file)
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default()
    }

    pub fn change(&self, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        let _turn = locked(&self.turn);
        let mut kept = self.read();
        change(&mut kept);
        write_atomically(&self.file, &serde_json::to_vec_pretty(&kept)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn it_looks_once_a_day_and_not_when_turned_off() {
        let now = 1_800_000_000;
        let looked = |looked| Kept {
            looked,
            ..Kept::default()
        };
        assert!(looked(None).is_due(now));
        assert!(!looked(Some(now)).is_due(now));
        assert!(!looked(Some(now - DAY + 1)).is_due(now));
        assert!(looked(Some(now - DAY)).is_due(now));
        assert!(looked(Some(now + DAY)).is_due(now));
        let off = Kept {
            automatic: false,
            ..Kept::default()
        };
        assert!(!off.is_due(now));
    }

    #[test]
    fn skipping_holds_up_to_that_version_only() {
        let skipping = Kept {
            skipped: Some(version("1.9.0")),
            ..Kept::default()
        };
        assert!(skipping.skips(&version("1.8.2")));
        assert!(skipping.skips(&version("1.9.0")));
        assert!(!skipping.skips(&version("1.10.0")));
        assert!(!Kept::default().skips(&version("1.0.0")));
    }

    #[test]
    fn what_is_kept_is_still_there_the_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("data/updates.json");
        let memory = Memory::new(file.clone());
        assert_eq!(memory.read(), Kept::default());
        memory.change(|kept| kept.automatic = false).unwrap();
        memory
            .change(|kept| kept.skipped = Some(version("1.2.0")))
            .unwrap();
        let expected = Kept {
            automatic: false,
            looked: None,
            skipped: Some(version("1.2.0")),
        };
        assert_eq!(Memory::new(file.clone()).read(), expected);
        fs::write(&file, "{").unwrap();
        assert_eq!(memory.read(), Kept::default());
    }
}
