use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use crate::{AppId, AppRecord, Error, IconSource, Paths, parse_address, record::SCHEMA};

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
        let r = &r.without_unused_design();
        r.validate()?;
        if matches!(r.icon, IconSource::File(_)) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "A custom icon has to be copied before its app is saved.",
            )
            .into());
        }
        let json = serde_json::to_vec_pretty(r).map_err(format_error)?;
        write_atomically(&self.file(&r.id), &json)?;
        Ok(())
    }

    pub fn load(&self, id: &AppId) -> Result<AppRecord, Error> {
        let json = fs::read(self.file(id))?;
        let value: serde_json::Value = serde_json::from_slice(&json).map_err(format_error)?;
        if value["schema"].as_f64() > Some(f64::from(SCHEMA)) {
            return Err(Error::NewerVersion);
        }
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

    pub fn load_all(&self) -> io::Result<Vec<(AppId, Result<AppRecord, Error>)>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut all = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            let id = name
                .to_str()
                .and_then(|name| name.strip_suffix(".json"))
                .and_then(|id| AppId::parse(id).ok());
            if let Some(id) = id {
                let record = self.load(&id);
                all.push((id, record));
            }
        }
        all.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        Ok(all)
    }

    pub fn list(&self) -> Vec<AppRecord> {
        let mut records: Vec<_> = self
            .load_all()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(_, record)| record.ok())
            .collect();
        records.sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.as_str().to_owned()));
        records
    }

    pub fn file(&self, id: &AppId) -> PathBuf {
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
