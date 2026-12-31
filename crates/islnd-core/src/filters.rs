use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    io,
    path::PathBuf,
};

use serde::{Deserialize, Deserializer, Serialize};

use crate::{Error, Paths, SessionState, Store, blocks, store::write_atomically};

const SCHEMA: u32 = 1;
const HOUR: u64 = 60 * 60;
const WEEK: u64 = 7 * 24 * HOUR;
const RETRY: u64 = 6 * HOUR;
const RETRY_WITHOUT_LISTS: u64 = HOUR;

/// The blocking lists on disk. Only islnd writes them. Times are in seconds since 1970.
pub struct Filters {
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Current {
    pub schema: u32,
    pub checked: u64,
    pub lists: Vec<String>,
    /// By list name, of the compiled file. Only islnd's refresh looks at them.
    #[serde(default, deserialize_with = "readable")]
    pub hashes: BTreeMap<String, String>,
}

fn readable<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl Filters {
    pub fn new(paths: &Paths) -> Self {
        Self {
            folder: paths.data.join("filters"),
        }
    }

    pub fn compiled(&self) -> PathBuf {
        self.folder.join("compiled")
    }

    pub fn current(&self) -> Option<Current> {
        let json = fs::read(self.current_file()).ok()?;
        let current: Current = serde_json::from_slice(&json).ok()?;
        let listed = !current.lists.is_empty() && are_list_names(&current.lists);
        (current.schema <= SCHEMA && listed).then_some(current)
    }

    pub fn save(&self, current: &Current) -> Result<(), Error> {
        if current.lists.is_empty() || !are_list_names(&current.lists) {
            return Err(Error::Format(
                "there is no list, or one has a name that can't be used".to_owned(),
            ));
        }
        let json = serde_json::to_vec_pretty(current).map_err(|e| Error::Format(e.to_string()))?;
        write_atomically(&self.current_file(), &json)?;
        Ok(())
    }

    /// When a refresh was last tried, whether it worked or not.
    pub fn tried(&self) -> Option<u64> {
        fs::read_to_string(self.tried_file()).ok()?.parse().ok()
    }

    pub fn note_try(&self, now: u64) -> Result<(), Error> {
        write_atomically(&self.tried_file(), now.to_string().as_bytes())?;
        Ok(())
    }

    pub fn is_due(&self, now: u64) -> bool {
        let current = self.current().filter(|current| self.has_files(current));
        let wait = if current.is_some() {
            RETRY
        } else {
            RETRY_WITHOUT_LISTS
        };
        !self.tried().is_some_and(|tried| within(now, tried, wait))
            && !current.is_some_and(|current| within(now, current.checked, WEEK))
    }

    /// Whether the last try is too recent for another one, even with no usable lists.
    pub fn tried_lately(&self, now: u64) -> bool {
        self.tried()
            .is_some_and(|tried| within(now, tried, RETRY_WITHOUT_LISTS))
    }

    fn has_files(&self, current: &Current) -> bool {
        // WebKit's file names end in the part's name.
        let names: Vec<_> = fs::read_dir(self.compiled())
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.file_name().to_string_lossy().into_owned())
            .collect();
        let there = |id: &String| names.iter().any(|name| name.ends_with(id.as_str()));
        current.lists.iter().all(there)
    }

    /// None while someone else is refreshing. The turn lasts until the file is closed.
    pub fn lock(&self) -> io::Result<Option<File>> {
        fs::create_dir_all(&self.folder)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join("lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn current_file(&self) -> PathBuf {
        self.folder.join("current.json")
    }

    fn tried_file(&self) -> PathBuf {
        self.folder.join("tried")
    }
}

// A time in the future, left by a wrong clock, holds nothing back.
fn within(now: u64, then: u64, span: u64) -> bool {
    now.checked_sub(then).is_some_and(|age| age < span)
}

pub fn wants_filters(paths: &Paths) -> bool {
    Store::new(paths)
        .list()
        .iter()
        .any(|record| blocks(record, &SessionState::load(paths, &record.id)))
}

fn are_list_names(names: &[String]) -> bool {
    names.iter().all(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
    })
}
