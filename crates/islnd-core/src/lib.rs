use std::{io, path::PathBuf};

mod bundle;
mod paths;
mod presets;
mod record;
mod store;

pub use bundle::{Template, find_installed, install, installed_version};
pub use paths::Paths;
pub use presets::{Preset, presets};
pub use record::{AppId, AppRecord, BUNDLE_PREFIX, IconSource, parse_address, parse_name};
pub use store::Store;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("\"{0}\" can't be used as an app name.")]
    InvalidName(String),
    #[error("\"{0}\" isn't a web address that can be used.")]
    InvalidAddress(String),
    #[error("This isn't a valid app ID.")]
    InvalidId,
    #[error("Another app already uses this name: {}", .0.display())]
    NameTaken(PathBuf),
    #[error("The app is running. Quit it and try again.")]
    Running,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("The app's data couldn't be read: {0}")]
    Format(String),
    #[error("{name} failed: {output}")]
    Tool { name: String, output: String },
}
