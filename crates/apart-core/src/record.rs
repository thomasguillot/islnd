use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{Error, presets};

pub const BUNDLE_PREFIX: &str = "com.thomasguillot.apart.site.";

const ID_ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const ID_LENGTH: usize = 8;
const NAME_LIMIT: usize = 64;
const SCHEMA: u32 = 1;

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
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRecord {
    pub schema: u32,
    pub id: AppId,
    pub name: String,
    pub url: Url,
    pub icon: IconSource,
    #[serde(default = "shown")]
    pub toolbar: bool,
    #[serde(default)]
    pub notifications: bool,
    #[serde(default)]
    pub unread_count: bool,
}

fn shown() -> bool {
    true
}

impl AppRecord {
    pub fn new(name: &str, url: Url, icon: IconSource) -> Result<Self, Error> {
        let record = Self {
            schema: SCHEMA,
            id: AppId::random(),
            name: parse_name(name)?,
            url,
            icon,
            toolbar: shown(),
            notifications: false,
            unread_count: false,
        };
        record.validate()?;
        Ok(record)
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.schema > SCHEMA {
            return Err(Error::Format(format!("unknown schema {}", self.schema)));
        }
        if parse_name(&self.name)? != self.name {
            return Err(Error::InvalidName(self.name.clone()));
        }
        if !is_allowed(&self.url) {
            return Err(Error::InvalidAddress(self.url.to_string()));
        }
        match &self.icon {
            IconSource::Preset(slug) if presets().iter().all(|p| p.slug != slug) => {
                Err(Error::Format(format!("unknown preset \"{slug}\"")))
            }
            _ => Ok(()),
        }
    }
}

pub fn parse_name(input: &str) -> Result<String, Error> {
    let name = input.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= NAME_LIMIT
        && !name.starts_with('.')
        && !name.chars().any(|c| c == '/' || c == ':' || c.is_control());
    if valid {
        Ok(name.to_owned())
    } else {
        Err(Error::InvalidName(input.to_owned()))
    }
}

pub fn parse_address(input: &str) -> Result<Url, Error> {
    let invalid = || Error::InvalidAddress(input.to_owned());
    let address = input.trim();
    let url = if has_scheme(address) {
        Url::parse(address)
    } else {
        Url::parse(&format!("https://{address}"))
    }
    .map_err(|_| invalid())?;

    // Url::parse turns "1234" into the dotted address 0.0.4.210, so look at what was typed too.
    let typed = typed_host(address);
    let dotted = typed.strip_suffix('.').unwrap_or(typed).contains('.');
    let local = url.host_str() == Some("localhost");

    if is_allowed(&url) && (local || dotted) {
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

// Url::parse alone would read "localhost:3000" as the scheme "localhost".
fn has_scheme(address: &str) -> bool {
    address.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}
