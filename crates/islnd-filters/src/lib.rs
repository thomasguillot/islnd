mod checks;
mod convert;
mod fetch;
mod hiding;
mod sign_in;
mod sites;

use thiserror::Error;
use url::Url;

pub use convert::{Part, convert};
pub use fetch::{Limits, check, fetch};
pub use islnd_core::{SIGN_IN, SignIn};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Starts the names of the list's parts.
    pub name: &'static str,
    /// What the list calls itself.
    pub title: &'static str,
    pub url: Url,
}

pub fn sources() -> [Source; 2] {
    let source = |name, title| Source {
        name,
        title,
        url: Url::parse(&format!("https://easylist.to/easylist/{name}.txt"))
            .expect("the address is written here"),
    };
    [
        source("easylist", "EasyList"),
        source("easyprivacy", "EasyPrivacy"),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Problem {
    #[error("the list can't be downloaded: {0}")]
    Unreachable(String),
    #[error("the server answered with status {0}")]
    Status(u16),
    #[error("the list or what it is made into is too large")]
    TooLarge,
    #[error("the download was cut short")]
    CutShort,
    #[error("the download isn't a block list")]
    NotAList,
    #[error("this is another list")]
    OtherList,
    #[error("the list has no valid version")]
    NoVersion,
    #[error("the list is older than the last one")]
    Older,
    #[error("the list is from the future")]
    FromTheFuture,
    #[error("the list has only {0} lines")]
    TooShort(usize),
    #[error("the lists have more than 50,000 exceptions")]
    TooManyExceptions,
    #[error("the list would take WebKit too long")]
    TooSlow,
    #[error("the list can't be converted")]
    NotConverted,
}
