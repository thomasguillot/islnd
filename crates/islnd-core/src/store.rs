use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use crate::{AppId, AppRecord, Error, Paths, parse_address};

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(paths: &Paths) -> Self {
        Self {
            dir: paths.data.join("apps"),
        }
    }

    pub fn save(&self, r: &AppRecord) -> Result<(), Error> {
        r.validate()?;
        let json = serde_json::to_vec_pretty(r).map_err(format_error)?;
        write_atomically(&self.file(&r.id), &json)?;
        Ok(())
    }

    pub fn load(&self, id: &AppId) -> Result<AppRecord, Error> {
        let json = fs::read(self.file(id))?;
        let value: serde_json::Value = serde_json::from_slice(&json).map_err(format_error)?;
        // Deserializing a Url normalizes it, which would hide what the file really says.
        if let Some(address) = value["url"].as_str() {
            parse_address(address)?;
        }
        let record: AppRecord = serde_json::from_value(value).map_err(format_error)?;
        if record.id != *id {
            return Err(Error::Format(format!(
                "{}.json holds the record for {}",
                id.as_str(),
                record.id.as_str()
            )));
        }
        record.validate()?;
        Ok(record)
    }

    pub fn list(&self) -> Vec<AppRecord> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut records: Vec<_> = entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                let id = AppId::parse(name.to_str()?.strip_suffix(".json")?).ok()?;
                self.load(&id).ok()
            })
            .collect();
        records.sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.as_str().to_owned()));
        records
    }

    fn file(&self, id: &AppId) -> PathBuf {
        self.dir.join(format!("{}.json", id.as_str()))
    }
}

pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn format_error(e: serde_json::Error) -> Error {
    Error::Format(e.to_string())
}
