use std::{
    fs,
    io::ErrorKind,
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use url::Url;

use crate::{AppId, Error, Paths, store::write_atomically};

const SCHEMA: u32 = 1;
const TAB_LIMIT: usize = 20;
const SIZE_LIMITS: RangeInclusive<f64> = 200.0..=20000.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    fn is_usable(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && SIZE_LIMITS.contains(&self.width)
            && SIZE_LIMITS.contains(&self.height)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct SessionState {
    pub schema: u32,
    pub last_opened: Option<u64>,
    pub frame: Option<Frame>,
    pub tabs: Vec<Url>,
    pub active: usize,
}

#[derive(Deserialize)]
struct Stored {
    schema: u32,
    last_opened: Option<u64>,
    #[serde(default, deserialize_with = "usable_frame")]
    frame: Option<Frame>,
    #[serde(default)]
    tabs: Vec<Value>,
    #[serde(default)]
    active: Value,
}

impl From<Stored> for SessionState {
    fn from(stored: Stored) -> Self {
        let wanted = stored.active.as_u64().unwrap_or_default() as usize;
        let mut tabs: Vec<Url> = Vec::new();
        let mut active = wanted;
        for (index, value) in stored.tabs.into_iter().enumerate() {
            match serde_json::from_value(value) {
                Ok(url) => tabs.push(url),
                Err(_) if index < wanted => active -= 1,
                Err(_) if index == wanted => active = 0,
                Err(_) => {}
            }
        }
        Self {
            schema: stored.schema,
            last_opened: stored.last_opened,
            frame: stored.frame,
            tabs,
            active,
        }
    }
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            last_opened: None,
            frame: None,
            tabs: Vec::new(),
            active: 0,
        }
    }
}

impl SessionState {
    pub fn load(paths: &Paths, id: &AppId) -> Self {
        fs::read(file(paths, id))
            .ok()
            .filter(|json| !is_newer(json))
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths, id: &AppId) -> Result<(), Error> {
        let path = file(paths, id);
        refuse_newer(&path)?;
        let state = Self {
            schema: SCHEMA,
            last_opened: self.last_opened,
            frame: self.frame.filter(Frame::is_usable),
            tabs: self.tabs.iter().map(without_credentials).collect(),
            active: self.active,
        };
        let json = serde_json::to_vec_pretty(&state).map_err(|e| Error::Format(e.to_string()))?;
        write_atomically(&path, &json)?;
        Ok(())
    }

    pub fn restorable(&self, home: &Url) -> (Vec<Url>, usize) {
        let mut tabs = Vec::new();
        let mut active = 0;
        for (index, url) in self.tabs.iter().enumerate() {
            if matches!(url.scheme(), "http" | "https") {
                if index == self.active {
                    active = tabs.len();
                }
                tabs.push(without_credentials(url));
            }
        }
        if tabs.is_empty() {
            return (vec![home.clone()], 0);
        }
        let start = active.saturating_sub(TAB_LIMIT - 1);
        let kept = tabs.into_iter().skip(start).take(TAB_LIMIT).collect();
        (kept, active - start)
    }
}

fn file(paths: &Paths, id: &AppId) -> PathBuf {
    paths.data.join(format!("state/{}.json", id.as_str()))
}

fn is_newer(json: &[u8]) -> bool {
    serde_json::from_slice::<Value>(json)
        .is_ok_and(|value| value["schema"].as_f64() > Some(f64::from(SCHEMA)))
}

fn refuse_newer(path: &Path) -> Result<(), Error> {
    match fs::read(path) {
        Ok(json) if is_newer(&json) => Err(Error::Format(
            "a newer version of Islnd saved this window".to_owned(),
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn without_credentials(url: &Url) -> Url {
    let mut url = url.clone();
    // Both fail only for addresses that can't hold credentials.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

fn usable_frame<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Frame>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok().filter(Frame::is_usable))
}
