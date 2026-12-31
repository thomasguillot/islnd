use std::{fs, io, path::PathBuf, sync::Mutex};

use islnd_core::write_atomically;
use semver::Version;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::locked;

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// What is kept about updates from one start of islnd to the next.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Kept {
    /// Whether islnd looks for updates by itself.
    pub automatic: bool,
    /// When it last did and got an answer, in seconds since 1970.
    pub looked: Option<u64>,
    /// When it last did, for as long as there was no answer.
    pub tried: Option<u64>,
    pub skipped: Option<Version>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            automatic: true,
            looked: None,
            tried: None,
            skipped: None,
        }
    }
}

impl Kept {
    /// Each part by itself, so that a damaged one leaves the others as they are.
    fn parse(json: &[u8]) -> Self {
        fn part<T: DeserializeOwned>(all: &Value, name: &str) -> Option<T> {
            serde_json::from_value(all.get(name)?.clone()).ok()
        }
        let all: Value = serde_json::from_slice(json).unwrap_or_default();
        Self {
            // It may have been turned off, and asking anyway would be worse than not asking.
            automatic: part(&all, "automatic").unwrap_or(false),
            looked: part(&all, "looked"),
            tried: part(&all, "tried"),
            skipped: part(&all, "skipped"),
        }
    }

    pub fn is_due(&self, now: u64) -> bool {
        self.automatic && left(self.looked, DAY, now) == 0 && left(self.tried, HOUR, now) == 0
    }

    /// In how many seconds to try again, asked right after a try without an answer. A whole hour
    /// if that try couldn't be saved.
    pub fn retry_in(&self, now: u64) -> Option<u64> {
        let is_open = self.automatic && self.tried.is_some() && left(self.looked, DAY, now) == 0;
        is_open.then(|| match left(self.tried, HOUR, now) {
            0 => HOUR,
            left => left,
        })
    }

    pub fn skips(&self, version: &Version) -> bool {
        self.skipped
            .as_ref()
            .is_some_and(|skipped| version <= skipped)
    }
}

/// What is left of `span`. A time in the future, set by a wrong clock, holds nothing back.
fn left(then: Option<u64>, span: u64, now: u64) -> u64 {
    then.and_then(|then| now.checked_sub(then))
        .map_or(0, |age| span.saturating_sub(age))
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
        match fs::read(&self.file) {
            Ok(json) => Kept::parse(&json),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Kept::default(),
            Err(_) => Kept::parse(&[]),
        }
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
    fn a_try_without_an_answer_only_holds_for_an_hour() {
        let now = 1_800_000_000;
        let tried = |looked, tried| Kept {
            looked,
            tried,
            ..Kept::default()
        };
        assert!(!tried(None, Some(now)).is_due(now));
        assert!(!tried(None, Some(now - HOUR + 1)).is_due(now));
        assert!(tried(None, Some(now - HOUR)).is_due(now));
        assert!(!tried(Some(now - HOUR), Some(now - HOUR)).is_due(now));
        assert_eq!(tried(None, Some(now - 10)).retry_in(now), Some(HOUR - 10));
        assert_eq!(tried(None, Some(now - DAY)).retry_in(now), Some(HOUR));
        assert_eq!(tried(Some(now), None).retry_in(now), None);
        let off = Kept {
            automatic: false,
            ..tried(None, Some(now))
        };
        assert_eq!(off.retry_in(now), None);
    }

    #[test]
    fn a_damaged_part_never_turns_automatic_checks_on_again() {
        let kept = |json: &str| Kept::parse(json.as_bytes());
        let off = kept(r#"{ "automatic": false, "looked": "x", "tried": 5, "skipped": "one" }"#);
        assert!(!off.automatic);
        assert_eq!((off.looked, off.tried, off.skipped), (None, Some(5), None));
        let on = kept(r#"{ "automatic": true, "looked": 5, "skipped": 7 }"#);
        assert!(on.automatic);
        assert_eq!(on.looked, Some(5));
        let unknown = kept(r#"{ "automatic": "no", "skipped": "1.2.0" }"#);
        assert!(!unknown.automatic);
        assert_eq!(unknown.skipped, Some(version("1.2.0")));
        for json in ["", "{", "[]", "{}"] {
            assert!(!kept(json).automatic, "{json}");
        }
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
            tried: None,
            skipped: Some(version("1.2.0")),
        };
        assert_eq!(Memory::new(file.clone()).read(), expected);
    }
}
