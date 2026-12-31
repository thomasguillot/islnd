use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use url::{Host, Url};

use crate::{Error, SessionState, presets};

pub const BUNDLE_PREFIX: &str = "com.thomasguillot.islnd.site.";

const ID_ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const ID_LENGTH: usize = 8;
/// In characters.
pub const NAME_LIMIT: usize = 64;
// A file name holds 255 bytes, and the app's also needs ".app".
pub const NAME_BYTE_LIMIT: usize = 240;
pub(crate) const SCHEMA: u32 = 1;
const DESIGN_LIMIT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AppId(String);

impl AppId {
    pub fn random() -> Self {
        let mut bytes = [0; ID_LENGTH];
        getrandom::fill(&mut bytes).expect("the system random source failed");
        Self(
            bytes
                .iter()
                .map(|byte| ID_ALPHABET[usize::from(byte % 32)] as char)
                .collect(),
        )
    }

    pub fn parse(s: &str) -> Result<Self, Error> {
        if s.len() == ID_LENGTH && s.bytes().all(|byte| ID_ALPHABET.contains(&byte)) {
            Ok(Self(s.to_owned()))
        } else {
            Err(Error::InvalidId)
        }
    }

    pub fn bundle_id(&self) -> String {
        format!("{BUNDLE_PREFIX}{}", self.0)
    }

    pub fn from_bundle_id(s: &str) -> Option<Self> {
        Self::parse(s.strip_prefix(BUNDLE_PREFIX)?).ok()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AppId {
    type Error = Error;

    fn try_from(s: String) -> Result<Self, Error> {
        Self::parse(&s)
    }
}

impl From<AppId> for String {
    fn from(id: AppId) -> Self {
        id.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconSource {
    Preset(String),
    /// The app's own icon, kept in the data folder.
    Custom,
    /// A file to copy from. It is never saved.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRecord {
    pub schema: u32,
    pub id: AppId,
    pub name: String,
    pub url: Url,
    pub icon: IconSource,
    /// How a custom icon was made, so that it can be edited again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_design: Option<serde_json::Value>,
    #[serde(default = "on", deserialize_with = "switch_on")]
    pub toolbar: bool,
    #[serde(default = "on", deserialize_with = "switch_on")]
    pub tabs: bool,
    #[serde(default, deserialize_with = "switch_off")]
    pub notifications: bool,
    #[serde(default, deserialize_with = "switch_off")]
    pub unread_count: bool,
    #[serde(default = "on", deserialize_with = "switch_on")]
    pub blocking: bool,
    /// Counts up when blocking is switched on again, which outdates an earlier refusal.
    #[serde(default, deserialize_with = "count_from_zero")]
    pub blocking_asked: u32,
    /// Apps from before there was this switch keep their banners.
    #[serde(default, deserialize_with = "switch_off")]
    pub reject_cookies: bool,
}

fn on() -> bool {
    true
}

// A damaged switch takes its default, as refusing the record would lose the app.
fn switch_on<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_bool().unwrap_or(true))
}

fn switch_off<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_bool().unwrap_or(false))
}

fn count_from_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = Value::deserialize(deserializer)?.as_u64();
    Ok(value.and_then(|n| n.try_into().ok()).unwrap_or_default())
}

impl AppRecord {
    pub fn new(name: &str, url: Url, icon: IconSource) -> Result<Self, Error> {
        let record = Self {
            schema: SCHEMA,
            id: AppId::random(),
            name: parse_name(name)?,
            url,
            icon,
            icon_design: None,
            toolbar: on(),
            tabs: on(),
            notifications: false,
            unread_count: false,
            blocking: on(),
            blocking_asked: 0,
            reject_cookies: on(),
        };
        record.validate()?;
        Ok(record)
    }

    pub(crate) fn without_unused_design(&self) -> Self {
        let mut record = self.clone();
        // A null design would be read back as none.
        if matches!(record.icon, IconSource::Preset(_))
            || record.icon_design == Some(serde_json::Value::Null)
        {
            record.icon_design = None;
        }
        record
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.schema > SCHEMA {
            return Err(Error::NewerVersion);
        }
        if parse_name(&self.name)? != self.name {
            return Err(Error::InvalidName(self.name.clone()));
        }
        // The equality refuses a Url like "example.com:443", which parse_address would complete.
        if parse_address(self.url.as_str())? != self.url {
            return Err(Error::InvalidAddress(without_credentials(
                self.url.as_str(),
            )));
        }
        if let Some(design) = &self.icon_design {
            let text = design.to_string();
            if text.len() > DESIGN_LIMIT {
                return Err(Error::DesignTooLarge);
            }
            // Reading stops at a certain depth. The brackets stand for the record around it.
            if serde_json::from_str::<serde_json::Value>(&format!("[{text}]")).is_err() {
                return Err(Error::UnreadableDesign);
            }
        }
        match &self.icon {
            IconSource::Preset(slug) if presets().iter().all(|p| p.slug != slug) => {
                Err(Error::Format(format!("unknown preset \"{slug}\"")))
            }
            _ => Ok(()),
        }
    }
}

/// The color in a design ends up in the drawing of an icon, so only a plain name or `#rrggbb`
/// is taken.
pub fn check_design_color(design: &Value) -> Result<(), Error> {
    let Some(color) = design.get("color") else {
        return Ok(());
    };
    let is_hex = |text: &str| {
        text.strip_prefix('#').is_some_and(|digits| {
            digits.len() == 6
                && digits
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
    };
    let is_name = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase());
    match color.as_str() {
        Some(text) if is_hex(text) || is_name(text) => Ok(()),
        _ => Err(Error::UnreadableDesign),
    }
}

pub fn blocks(record: &AppRecord, state: &SessionState) -> bool {
    record.blocking && state.blocking_refused != Some(record.blocking_asked)
}

pub fn set_blocking(record: &mut AppRecord, state: &SessionState, on: bool) {
    if on && !blocks(record, state) {
        record.blocking_asked = record.blocking_asked.wrapping_add(1);
    }
    record.blocking = on;
}

pub fn parse_name(input: &str) -> Result<String, Error> {
    let name = input.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= NAME_LIMIT
        && name.len() <= NAME_BYTE_LIMIT
        && !name.starts_with('.')
        && !name.chars().any(is_forbidden)
        && name.chars().any(|c| !c.is_whitespace() && !is_invisible(c));
    if valid {
        Ok(name.to_owned())
    } else {
        Err(Error::InvalidName(input.to_owned()))
    }
}

fn is_forbidden(c: char) -> bool {
    c.is_control() || matches!(c, '/' | ':') || is_direction_change(c)
}

/// Direction marks, and the characters that break a line or a paragraph.
pub fn is_direction_change(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

// Unicode's default ignorable code points, and the blank Braille pattern.
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

pub fn parse_address(input: &str) -> Result<Url, Error> {
    let invalid = || Error::InvalidAddress(without_credentials(input));
    let address = input.trim();
    let url = if has_scheme(address) {
        Url::parse(address)
    } else {
        Url::parse(&format!("https://{address}"))
    }
    .map_err(|_| invalid())?;

    // Url::parse turns "1234" or "1.1" into another IPv4 address, so look at what was typed too.
    let typed = typed_host(address);
    let typed = typed.strip_suffix('.').unwrap_or(typed);
    let dotted = typed.contains('.');
    let rewritten = matches!(url.host(), Some(Host::Ipv4(ip)) if ip.to_string() != typed);
    let local = url.host_str() == Some("localhost");

    if is_allowed(&url) && (local || dotted) && !rewritten {
        Ok(url)
    } else {
        Err(invalid())
    }
}

fn is_allowed(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    let local = host == "localhost";
    let secure = match url.scheme() {
        "https" => true,
        "http" => local || host == "127.0.0.1" || host.ends_with(".test"),
        _ => false,
    };
    let dotted = host.contains('.') && host.split('.').all(|label| !label.is_empty());
    let signed_in = !url.username().is_empty() || url.password().is_some();

    secure && (local || dotted) && !signed_in
}

fn typed_host(address: &str) -> &str {
    let rest = match address.split_once("://") {
        Some((_, rest)) if has_scheme(address) => rest,
        _ => address,
    };
    let authority = rest
        .trim_start_matches(['/', '\\'])
        .split(['/', '\\', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    host.split_once(':').map_or(host, |(host, _)| host)
}

// Cuts at the last "@" wherever it is, so a password holding "/" or a space can't slip through.
fn without_credentials(address: &str) -> String {
    let Some((before, after)) = address.rsplit_once('@') else {
        return address.to_owned();
    };
    match before.split_once("://") {
        Some((scheme, _)) if has_scheme(before) => format!("{scheme}://{after}"),
        _ => after.to_owned(),
    }
}

// Url::parse alone would read "localhost:3000" as the scheme "localhost".
fn has_scheme(address: &str) -> bool {
    address.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}
