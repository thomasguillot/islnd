use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    /// Made by the page once for each sheet, so that pressing Make twice makes one app.
    pub token: String,
    pub name: String,
    pub url: String,
    pub icon: DraftIcon,
    pub toolbar: bool,
    pub tabs: bool,
    pub notifications: bool,
    pub unread_count: bool,
    #[serde(default)]
    pub icon_design: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum DraftIcon {
    Keep(Keep),
    Preset {
        preset: String,
    },
    /// PNGs in base64, one for each size of the set.
    Images {
        set: Set,
        png: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keep {
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    Default,
    Classic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Missing,
    /// Ours, but with a part missing or unreadable. It can be repaired.
    Broken,
    /// The record can't be read. It can only be deleted.
    Damaged,
    /// Installed, but without a record. It can only be deleted.
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: Option<String>,
    pub url: Option<String>,
    pub status: Status,
    pub open: bool,
    /// Seconds since 1970.
    pub last_opened: Option<u64>,
    pub toolbar: bool,
    pub tabs: bool,
    pub notifications: bool,
    pub unread_count: bool,
    pub icon: Option<String>,
    pub waiting_for_update: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub icon_set: Set,
    pub apps: Vec<App>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub app: App,
    pub data_size: u64,
    pub preset: Option<String>,
    pub icon_design: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct Site {
    pub url: String,
    pub name: Option<String>,
    pub icon: Option<SiteImage>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteImage {
    pub data_url: String,
    pub kind: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Deleted {
    pub leftovers: Vec<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Refreshed {
    pub updated: u32,
    pub waiting: u32,
    pub failed: u32,
}
