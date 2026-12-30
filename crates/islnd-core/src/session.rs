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
// Two hundred, and a changed address in front of them.
const TAB_LIMIT: usize = 201;
const ZOOM_LIMITS: RangeInclusive<f64> = 0.5..=3.0;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: Url,
    #[serde(default)]
    pub title: String,
}

impl SavedTab {
    fn untitled(url: &Url) -> Self {
        Self {
            url: url.clone(),
            title: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Detected {
    pub notifications: bool,
    pub unread_count: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct SessionState {
    pub schema: u32,
    pub last_opened: Option<u64>,
    /// The app's address when this was saved.
    pub home: Option<Url>,
    pub frame: Option<Frame>,
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    pub zoom: f64,
    pub detected: Detected,
    /// The host of the app's address when that was seen.
    pub detected_for: Option<String>,
    /// macOS blocks this app's notifications.
    pub mac_refuses: bool,
    pub told_refused: bool,
    /// The record's `blocking_asked` when blocking was turned off from the app.
    pub blocking_refused: Option<u32>,
}

#[derive(Deserialize)]
struct Stored {
    schema: u32,
    last_opened: Option<u64>,
    #[serde(default)]
    home: Value,
    #[serde(default, deserialize_with = "usable_frame")]
    frame: Option<Frame>,
    #[serde(default)]
    tabs: Vec<Value>,
    #[serde(default)]
    active: Value,
    #[serde(default)]
    zoom: Value,
    #[serde(default)]
    detected: Value,
    #[serde(default)]
    detected_for: Value,
    #[serde(default)]
    mac_refuses: Value,
    #[serde(default)]
    told_refused: Value,
    #[serde(default)]
    blocking_refused: Value,
}

impl From<Stored> for SessionState {
    fn from(stored: Stored) -> Self {
        let wanted = stored.active.as_u64().unwrap_or_default() as usize;
        let mut tabs: Vec<SavedTab> = Vec::new();
        let mut active = wanted;
        for (index, value) in stored.tabs.into_iter().enumerate() {
            match serde_json::from_value(value) {
                Ok(tab) => tabs.push(tab),
                Err(_) if index < wanted => active -= 1,
                Err(_) if index == wanted => active = 0,
                Err(_) => {}
            }
        }
        Self {
            schema: stored.schema,
            last_opened: stored.last_opened,
            home: serde_json::from_value(stored.home).ok(),
            frame: stored.frame,
            tabs,
            active,
            zoom: usable_zoom(stored.zoom.as_f64()),
            detected: serde_json::from_value(stored.detected).unwrap_or_default(),
            detected_for: stored.detected_for.as_str().map(str::to_owned),
            mac_refuses: stored.mac_refuses.as_bool().unwrap_or_default(),
            told_refused: stored.told_refused.as_bool().unwrap_or_default(),
            blocking_refused: stored
                .blocking_refused
                .as_u64()
                .and_then(|asked| asked.try_into().ok()),
        }
    }
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            last_opened: None,
            home: None,
            frame: None,
            tabs: Vec::new(),
            active: 0,
            zoom: 1.0,
            detected: Detected::default(),
            detected_for: None,
            mac_refuses: false,
            told_refused: false,
            blocking_refused: None,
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
            home: self.home.clone(),
            frame: self.frame.filter(Frame::is_usable),
            tabs: self.tabs.iter().map(without_credentials).collect(),
            active: self.active,
            zoom: usable_zoom(Some(self.zoom)),
            detected: self.detected,
            detected_for: self.detected_for.clone(),
            mac_refuses: self.mac_refuses,
            told_refused: self.told_refused,
            blocking_refused: self.blocking_refused,
        };
        let json = serde_json::to_vec_pretty(&state).map_err(|e| Error::Format(e.to_string()))?;
        write_atomically(&path, &json)?;
        Ok(())
    }

    /// What was seen, unless the app has moved to another host since.
    pub fn detected_at(&self, home: &Url) -> Detected {
        let same = self.detected_for.is_none() || self.detected_for.as_deref() == home.host_str();
        if same {
            self.detected
        } else {
            Detected::default()
        }
    }

    /// For the start of the app: a new address opens in front of the tabs from before.
    pub fn open_at(&mut self, home: &Url) {
        let is_new = match &self.home {
            Some(before) => before != home,
            // Saved before the address was, but the host already.
            None => self.detected_for.is_some() && self.detected_for.as_deref() != home.host_str(),
        };
        if is_new {
            let open = self.tabs.iter().position(|tab| tab.url == *home);
            self.active = open.unwrap_or_else(|| {
                self.tabs.insert(0, SavedTab::untitled(home));
                0
            });
        }
        self.home = Some(home.clone());
        self.move_to(home);
    }

    /// Forgets what was seen on another host. The tabs stay as they are.
    pub fn move_to(&mut self, home: &Url) {
        self.detected = self.detected_at(home);
        self.detected_for = home.host_str().map(str::to_owned);
    }

    pub fn restorable(&self, home: &Url) -> (Vec<SavedTab>, usize) {
        let mut tabs = Vec::new();
        let mut active = 0;
        for (index, tab) in self.tabs.iter().enumerate() {
            if matches!(tab.url.scheme(), "http" | "https") {
                if index == self.active {
                    active = tabs.len();
                }
                tabs.push(without_credentials(tab));
            }
        }
        if tabs.is_empty() {
            return (vec![SavedTab::untitled(home)], 0);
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
            "a newer version of islnd saved this window".to_owned(),
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn without_credentials(tab: &SavedTab) -> SavedTab {
    let mut tab = tab.clone();
    // Both fail only for addresses that can't hold credentials.
    let _ = tab.url.set_username("");
    let _ = tab.url.set_password(None);
    tab
}

fn usable_zoom(zoom: Option<f64>) -> f64 {
    zoom.filter(|zoom| ZOOM_LIMITS.contains(zoom))
        .unwrap_or(1.0)
}

fn usable_frame<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Frame>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok().filter(Frame::is_usable))
}
