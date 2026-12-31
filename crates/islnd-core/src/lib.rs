use std::{io, path::PathBuf};

mod agent;
mod bundle;
mod downloads;
mod filters;
mod host;
mod icns;
mod leftovers;
mod lifecycle;
mod log;
mod paths;
mod presets;
mod record;
mod remove;
mod session;
mod sign_in;
mod store;
mod tabs;
mod unread;
mod visit;

pub use agent::{safari_user_agent, safari_version};
pub use bundle::{
    Installed, Template, find_installed, install, installed, installed_all, installed_version,
    is_current, macos_major, macos_version,
};
pub use downloads::free_name;
pub use filters::{Current, Filters, wants_filters};
pub use host::readable_host;
pub use icns::{IconPng, IconSet, pack_icns};
pub use leftovers::{clear_unplaced_builds, unrecorded};
pub use lifecycle::{
    Refreshed, Running, SystemRunning, change, create, lock as lock_app, refresh, repair, update,
};
pub use log::{log, log_error, log_panics};
pub use paths::Paths;
pub use presets::{Preset, known, presets};
pub use record::{
    AppId, AppRecord, BUNDLE_PREFIX, IconSource, NAME_BYTE_LIMIT, NAME_LIMIT, blocks,
    check_design_color, is_direction_change, is_invisible, parse_address, parse_name, set_blocking,
};
pub use remove::{SiteData, SystemTrash, Trash, clear_data, delete, hold_open};
pub use session::{Detected, Frame, SavedTab, SessionState};
pub use sign_in::{SIGN_IN, SignIn};
pub use store::{Store, write_atomically};
pub use tabs::{Closed, Tab, TabList};
pub use unread::{Unread, badge};
pub use visit::{ask_for_settings, take_wanted_settings};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("\"{0}\" can't be used as an app name.")]
    InvalidName(String),
    #[error("\"{0}\" isn't a web address that can be used.")]
    InvalidAddress(String),
    #[error("This isn't a valid app ID.")]
    InvalidId,
    #[error("The app itself couldn't be found, so nothing was removed.")]
    AppNotFound,
    #[error("The app isn't in the list any more, so nothing was changed.")]
    RecordGone,
    #[error("The icon design can't be saved, as it couldn't be read again.")]
    UnreadableDesign,
    #[error("The icon design is too large to save.")]
    DesignTooLarge,
    #[error("This image can't be used in an icon: {0}.")]
    InvalidIcon(String),
    #[error("Some of the app's files couldn't be removed: {}", listed(.0))]
    NotRemovedFiles(Vec<(PathBuf, io::Error)>),
    #[error(
        "There's already an app called {}. Choose another name.",
        .0.file_stem().unwrap_or_default().to_string_lossy()
    )]
    NameTaken(PathBuf),
    #[error(
        "{} can't be told apart from another app, so it was left alone.",
        .0.display()
    )]
    Unidentified(PathBuf),
    #[error("The app is running. Quit it and try again.")]
    Running,
    #[error("islnd is changing this app. Try again in a moment.")]
    Changing,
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
    #[error("This app was made with a newer islnd. Update islnd.")]
    NewerVersion,
    #[error("The app's data couldn't be read: {0}")]
    Format(String),
    #[error("{name} failed: {output}")]
    Tool { name: String, output: String },
}

fn listed(left: &[(PathBuf, io::Error)]) -> String {
    let items: Vec<_> = left
        .iter()
        .map(|(path, e)| format!("{} ({e})", path.display()))
        .collect();
    items.join(", ")
}

fn also_left(leftover: &Option<(PathBuf, io::Error)>) -> String {
    leftover.as_ref().map_or_else(String::new, |(path, e)| {
        format!(
            "; the previous version couldn't be removed either ({e}) and is at {}",
            path.display()
        )
    })
}
