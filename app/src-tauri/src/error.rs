use std::{fmt::Display, io};

use islnd_core::Error;
use serde::Serialize;

macro_rules! codes {
    ($($code:ident),* $(,)?) => {
        /// Every way a command can fail. The page has the words for each.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum ErrorCode { $($code),* }

        impl ErrorCode {
            pub const ALL: &[Self] = &[$(Self::$code),*];
        }
    };
}

codes!(
    NameInvalid,
    NameTaken,
    AddressInvalid,
    InvalidRequest,
    IconInvalid,
    PictureUnsupported,
    PictureTooLarge,
    DesignInvalid,
    DesignTooLarge,
    AppOpen,
    StillOpen,
    AppNotFound,
    AppDamaged,
    AppNewer,
    AppBroken,
    AppUnidentified,
    Busy,
    Changing,
    TemplateMissing,
    BuildFailed,
    OpenFailed,
    NotSaved,
    NotRenamed,
    OldVersionLeft,
    FilesLeft,
    LookUpCancelled,
    FileError,
    Unexpected,
);

#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: ErrorCode,
    /// Technical, for a "Details" line.
    pub detail: Option<String>,
}

impl Failure {
    pub fn new(code: ErrorCode, detail: impl Display) -> Self {
        Self {
            code,
            detail: Some(detail.to_string()),
        }
    }
}

impl From<ErrorCode> for Failure {
    fn from(code: ErrorCode) -> Self {
        Self { code, detail: None }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::new(ErrorCode::FileError, error)
    }
}

/// Whether the record was written by a newer islnd. The only place that says how the core
/// tells.
pub fn is_newer(error: &Error) -> bool {
    matches!(error, Error::Format(why) if why.starts_with("unknown schema "))
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let code = match &error {
            e if is_newer(e) => ErrorCode::AppNewer,
            Error::InvalidName(_) => ErrorCode::NameInvalid,
            Error::InvalidAddress(_) => ErrorCode::AddressInvalid,
            Error::InvalidId | Error::AppNotFound | Error::RecordGone | Error::NotInstalled(_) => {
                ErrorCode::AppNotFound
            }
            Error::UnreadableDesign => ErrorCode::DesignInvalid,
            Error::DesignTooLarge => ErrorCode::DesignTooLarge,
            Error::InvalidIcon(_) => ErrorCode::IconInvalid,
            Error::NotRemovedFiles(_) => ErrorCode::FilesLeft,
            Error::NameTaken(_) => ErrorCode::NameTaken,
            Error::Unidentified(_) => ErrorCode::AppUnidentified,
            Error::Running => ErrorCode::AppOpen,
            Error::Changing => ErrorCode::Changing,
            Error::NotSaved { .. } => ErrorCode::NotSaved,
            Error::NotRenamed { .. } => ErrorCode::NotRenamed,
            Error::NotRemoved { .. } => ErrorCode::OldVersionLeft,
            Error::Io(_) => ErrorCode::FileError,
            Error::Format(_) => ErrorCode::AppDamaged,
            Error::Tool { .. } => ErrorCode::BuildFailed,
        };
        Self::new(code, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_is_being_changed_is_said_to_be() {
        assert_eq!(Failure::from(Error::Changing).code, ErrorCode::Changing);
    }
}
