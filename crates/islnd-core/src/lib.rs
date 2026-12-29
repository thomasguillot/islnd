use std::{io, path::PathBuf};

mod bundle;
mod downloads;
mod lifecycle;
mod paths;
mod presets;
mod record;
mod session;
mod store;
mod tabs;

pub use bundle::{Template, find_installed, install, installed_version, macos_major};
pub use downloads::free_name;
pub use lifecycle::{Refreshed, Running, SystemRunning, create, refresh, update};
pub use paths::Paths;
pub use presets::{Preset, presets};
pub use record::{AppId, AppRecord, BUNDLE_PREFIX, IconSource, parse_address, parse_name};
pub use session::{Frame, SessionState};
pub use store::Store;
pub use tabs::{Closed, Tab, TabList};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("\"{0}\" can't be used as an app name.")]
    InvalidName(String),
    #[error("\"{0}\" isn't a web address that can be used.")]
    InvalidAddress(String),
    #[error("This isn't a valid app ID.")]
    InvalidId,
    #[error(
        "There's already an app called {}. Choose another name.",
        .0.file_stem().unwrap_or_default().to_string_lossy()
    )]
    NameTaken(PathBuf),
    #[error("The app is running. Quit it and try again.")]
    Running,
    #[error(
        "The app was changed, but its settings couldn't be saved: {cause}{}",
        also_left(.leftover)
    )]
    NotSaved {
        app: PathBuf,
        cause: Box<Error>,
        leftover: Option<(PathBuf, io::Error)>,
    },
    #[error("{0} isn't installed.")]
    NotInstalled(String),
    #[error(
        "The app was updated, but couldn't be renamed to {}: {source}{}",
        .target.display(),
        also_left(.leftover)
    )]
    NotRenamed {
        target: PathBuf,
        source: io::Error,
        leftover: Option<(PathBuf, io::Error)>,
    },
    #[error(
        "The app was updated, but the previous version couldn't be removed. It is at {}: {source}",
        .leftover.display()
    )]
    NotRemoved {
        app: PathBuf,
        leftover: PathBuf,
        source: io::Error,
    },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("The app's data couldn't be read: {0}")]
    Format(String),
    #[error("{name} failed: {output}")]
    Tool { name: String, output: String },
}

fn also_left(leftover: &Option<(PathBuf, io::Error)>) -> String {
    leftover.as_ref().map_or_else(String::new, |(path, e)| {
        format!(
            "; the previous version couldn't be removed either ({e}) and is at {}",
            path.display()
        )
    })
}
