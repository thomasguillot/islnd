//! Finds, downloads and installs newer versions of islnd itself.

mod memory;
mod notes;
mod place;
mod source;
#[cfg(debug_assertions)]
pub mod unattended;

use std::{
    error::Error as _,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use islnd_core::{log_error, macos_version};
use memory::{Kept, Memory};
use notes::{Note, version_of};
use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Runtime,
    async_runtime::{spawn, spawn_blocking},
};
use tauri_plugin_updater::{Config, Error, Update, UpdaterExt};

pub use source::Source;

use crate::{
    error::{ErrorCode, Failure},
    locked,
    maker::Maker,
};

const PROGRESS: &str = "update-progress";
const PROGRESS_PAUSE: Duration = Duration::from_millis(100);
// How long a download may stand still.
const STILL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub current: String,
    pub update: Option<NewVersion>,
    /// In how many seconds islnd may look by itself again, as it got no answer.
    pub retry_in: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVersion {
    pub version: String,
    /// Every version after the one installed, the newest first.
    pub notes: Vec<Note>,
    pub needs_password: bool,
}

#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    total: Option<u64>,
}

struct Package {
    update: Update,
    bytes: Vec<u8>,
}

type Stop = Box<dyn Fn() + Send>;

pub struct Updates {
    memory: Memory,
    /// None for a test run that asks nobody.
    source: Option<Source>,
    program: PathBuf,
    found: Mutex<Option<Update>>,
    package: Mutex<Option<Package>>,
    stop: Mutex<Option<Stop>>,
    is_replaced: AtomicBool,
}

impl Updates {
    pub fn new(data: &Path, source: Option<Source>, program: PathBuf) -> Self {
        Self {
            memory: Memory::new(data.join("updates.json")),
            source,
            program,
            found: Mutex::default(),
            package: Mutex::default(),
            stop: Mutex::default(),
            is_replaced: AtomicBool::default(),
        }
    }

    pub fn is_automatic(&self) -> bool {
        self.memory.read().automatic
    }

    /// Gives what it is then, which is as before when it can't be saved.
    pub fn set_automatic(&self, automatic: bool) -> bool {
        if let Err(e) = self.memory.change(|kept| kept.automatic = automatic) {
            log_error("can't save whether to look for updates", &e);
        }
        self.is_automatic()
    }

    pub fn skip(&self, version: &str) -> Result<(), Failure> {
        let version = version_of(version).ok_or(ErrorCode::InvalidRequest)?;
        Ok(self.memory.change(|kept| kept.skipped = Some(version))?)
    }

    /// `asked` is whether the person wants to know. If not, islnd looks once a day at most and
    /// only speaks of a version they haven't skipped.
    pub async fn look<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        asked: bool,
    ) -> Result<Answer, Failure> {
        let current = app.package_info().version.to_string();
        let update = match self.find(app, asked).await {
            Err(failure) if !asked => {
                log_error("can't look for updates", &failure);
                None
            }
            found => found?,
        };
        let retry_in = if asked {
            None
        } else {
            self.memory.read().retry_in(now())
        };
        Ok(Answer {
            current,
            update,
            retry_in,
        })
    }

    async fn find<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        asked: bool,
    ) -> Result<Option<NewVersion>, Failure> {
        let kept = self.memory.read();
        if !asked && !kept.is_due(now()) {
            return Ok(None);
        }
        let source = match &self.source {
            Some(source) if source.has_key() => source.clone(),
            _ if !asked => return Ok(None),
            Some(_) => return Err(ErrorCode::UpdateNoKey.into()),
            None => return Err(Failure::new(ErrorCode::UpdateCheckFailed, "this is a test")),
        };
        if asked {
            return self.offer(app, source, None).await;
        }
        self.memory.change(|kept| kept.tried = Some(now()))?;
        let found = self.offer(app, source, Some(&kept)).await;
        let is_answered = found
            .as_ref()
            .map_or_else(|e| e.code == ErrorCode::UpdateNeedsMacos, |_| true);
        if is_answered {
            self.memory.change(|kept| {
                kept.looked = Some(now());
                kept.tried = None;
            })?;
        }
        found
    }

    /// `kept` is given when nobody asked, and can hold a version that was skipped.
    async fn offer<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        source: Source,
        kept: Option<&Kept>,
    ) -> Result<Option<NewVersion>, Failure> {
        let Some(update) = self.ask(app, &source).await.map_err(not_checked)? else {
            return Ok(None);
        };
        let refused = |why| Failure::new(ErrorCode::UpdateCheckFailed, why);
        let version = version_of(&update.version).ok_or_else(|| refused("it has no version"))?;
        if kept.is_some_and(|kept| kept.skips(&version)) {
            return Ok(None);
        }
        if !update.download_url.as_str().starts_with(&source.files) {
            return Err(refused("the download isn't one of islnd's on GitHub"));
        }
        // Without this, an islnd that works would make way for one that can't be opened.
        let needed = needed_macos(&update.raw_json)
            .ok_or_else(|| refused("it doesn't say which macOS it needs"))?;
        if needed > macos_version() {
            let needed = needed.map(|part| part.to_string()).join(".");
            let why = format!("islnd {version} needs macOS {needed}");
            return Err(Failure::new(ErrorCode::UpdateNeedsMacos, why));
        }
        let current = app.package_info().version.clone();
        let own = update.body.clone();
        let notes = spawn_blocking(move || {
            notes::since(&current, &version, &source.releases(), own.as_deref())
        })
        .await
        .unwrap_or_default();
        let found = NewVersion {
            version: update.version.clone(),
            notes,
            // Where islnd can't be replaced, the download says so.
            needs_password: place::find(&self.program).is_ok_and(|place| place.needs_password),
        };
        *locked(&self.found) = Some(update);
        Ok(Some(found))
    }

    async fn ask<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        source: &Source,
    ) -> Result<Option<Update>, Error> {
        let only_https = source.is_https();
        app.updater_builder()
            .endpoints(vec![source.latest.clone()])?
            .pubkey(&source.key)
            .executable_path(self.program.canonicalize()?)
            .header("User-Agent", "islnd")?
            .timeout(source::TIME)
            .no_proxy()
            .configure_client(move |client| {
                client
                    .https_only(only_https)
                    .connect_timeout(source::TIME)
                    .read_timeout(STILL)
            })
            .build()?
            .check()
            .await
    }

    /// Ends once the whole download is here and its signature has been checked. Nothing is
    /// written to disk.
    pub async fn download<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), Failure> {
        self.cancel();
        place::find(&self.program)?;
        let update = locked(&self.found)
            .clone()
            .ok_or_else(|| Failure::new(ErrorCode::InvalidRequest, "there is no update"))?;
        let (app, wanted) = (app.clone(), update.clone());
        let download = spawn(async move {
            let (mut received, mut told) = (0, None::<Instant>);
            wanted
                .download(
                    |more, total| {
                        received += more as u64;
                        let is_soon = told.is_some_and(|told| told.elapsed() < PROGRESS_PAUSE);
                        if is_soon && total != Some(received) {
                            return;
                        }
                        told = Some(Instant::now());
                        let _ = app.emit(PROGRESS, Progress { received, total });
                    },
                    || {},
                )
                .await
        });
        let handle = download.inner().abort_handle();
        *locked(&self.stop) = Some(Box::new(move || handle.abort()));
        let bytes = match download.await {
            Ok(downloaded) => downloaded.map_err(not_downloaded)?,
            Err(e) => return Err(Failure::new(ErrorCode::UpdateCancelled, e)),
        };
        *locked(&self.package) = Some(Package { update, bytes });
        Ok(())
    }

    /// Stops a download and forgets what is there of it.
    pub fn cancel(&self) {
        if let Some(stop) = locked(&self.stop).take() {
            stop();
        }
        *locked(&self.package) = None;
    }

    /// Puts the download in the place of this islnd, which stays as it is if that fails. No app
    /// is made or changed meanwhile, or ever again by this islnd once it is replaced.
    pub fn install(&self, maker: &Maker, wait: Duration) -> Result<(), Failure> {
        let package = locked(&self.package);
        let package = package
            .as_ref()
            .ok_or_else(|| Failure::new(ErrorCode::InvalidRequest, "there is no download"))?;
        place::find(&self.program)?;
        let _pause = maker
            .pause_changes(wait)
            .ok_or(Failure::from(ErrorCode::UpdateBusy))?;
        package
            .update
            .install(&package.bytes)
            .map_err(not_installed)?;
        maker.stop_changes(Duration::ZERO);
        self.is_replaced.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Opens the new islnd if this one was replaced. It has to be the last thing this one does,
    /// after it has let go of the lock that keeps a second one from starting.
    pub fn open_new(&self) {
        if !self.is_replaced.load(Ordering::SeqCst) {
            return;
        }
        let place = match place::find(&self.program) {
            Ok(place) => place,
            Err(failure) => return log_error("the new islnd can't be opened", &failure),
        };
        let mut open = Command::new("/usr/bin/open");
        open.arg("-n").args(opening_for_tests()).arg(&place.bundle);
        match open.output() {
            Ok(done) if done.status.success() => {}
            Ok(done) => log_error("the new islnd wasn't opened", &done.status),
            Err(e) => log_error("the new islnd wasn't opened", &e),
        }
    }
}

/// islnd's own source, with what a test run says instead.
pub fn source(config: Option<&Value>) -> Option<Source> {
    #[cfg(debug_assertions)]
    if let Some(source) = source::for_tests() {
        return source;
    }
    let config: Config = serde_json::from_value(config?.clone()).ok()?;
    let latest = config.endpoints.into_iter().next()?;
    Some(Source::github(latest, &config.pubkey))
}

// An app that `open` starts gets nothing of this one's environment.
#[cfg(debug_assertions)]
fn opening_for_tests() -> Vec<String> {
    if std::env::var_os("ISLND_DATA").is_none() {
        return Vec::new();
    }
    let passed_on = std::env::vars()
        .filter(|(name, _)| name.starts_with("ISLND_"))
        .flat_map(|(name, value)| ["--env".to_owned(), format!("{name}={value}")]);
    ["-g".to_owned()].into_iter().chain(passed_on).collect()
}

#[cfg(not(debug_assertions))]
fn opening_for_tests() -> [&'static str; 0] {
    []
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// None when it can't be read.
fn needed_macos(latest: &Value) -> Option<[u32; 3]> {
    let mut version = [0; 3];
    for (at, part) in latest
        .get("minimumSystemVersion")?
        .as_str()?
        .split('.')
        .enumerate()
    {
        *version.get_mut(at)? = part.parse().ok()?;
    }
    Some(version)
}

fn not_checked(error: Error) -> Failure {
    Failure::new(ErrorCode::UpdateCheckFailed, reasons(&error))
}

fn not_downloaded(error: Error) -> Failure {
    let code = if is_untrusted(&error) {
        ErrorCode::UpdateNotTrusted
    } else {
        ErrorCode::UpdateDownloadFailed
    };
    Failure::new(code, reasons(&error))
}

fn not_installed(error: Error) -> Failure {
    let code = match &error {
        error if is_untrusted(error) => ErrorCode::UpdateNotTrusted,
        Error::Io(e) if e.kind() == ErrorKind::PermissionDenied => ErrorCode::UpdateNotAllowed,
        Error::PreviousAppNotRestored(_) => ErrorCode::UpdateNotRestored,
        _ => ErrorCode::UpdateNotInstalled,
    };
    Failure::new(code, reasons(&error))
}

fn is_untrusted(error: &Error) -> bool {
    matches!(
        error,
        Error::Minisign(_)
            | Error::Base64(_)
            | Error::SignatureUtf8(_)
            | Error::SignedVersionMismatch { .. }
            | Error::MissingSignedVersion
    )
}

// What really went wrong with a connection is only in the errors behind the first one.
fn reasons(error: &Error) -> String {
    let mut reasons = error.to_string();
    let mut behind = error.source();
    while let Some(error) = behind {
        let reason = error.to_string();
        if !reasons.contains(&reason) {
            reasons.push_str(": ");
            reasons.push_str(&reason);
        }
        behind = error.source();
    }
    reasons
}

#[cfg(test)]
mod tests {
    use std::io;

    use serde_json::json;

    use super::*;

    #[test]
    fn the_macos_an_update_needs_is_read_to_the_last_number() {
        let needed = |version: Value| needed_macos(&json!({ "minimumSystemVersion": version }));
        assert_eq!(needed(json!("26")), Some([26, 0, 0]));
        assert_eq!(needed(json!("26.2")), Some([26, 2, 0]));
        assert_eq!(needed(json!("26.2.1")), Some([26, 2, 1]));
        assert!(needed(json!("26.2")) > Some([26, 0, 9]));
        assert!(needed(json!("26.10")) > Some([26, 9, 0]));
        assert!(needed(json!("26.2")) < Some([27, 0, 0]));
        for unreadable in [
            json!(""),
            json!("26."),
            json!("26.x"),
            json!("26.1.2.3"),
            json!("-1"),
            json!(26.2),
            json!(null),
        ] {
            assert_eq!(needed(unreadable.clone()), None, "{unreadable}");
        }
        assert_eq!(needed_macos(&json!({})), None);
    }

    #[test]
    fn a_failed_install_says_what_to_do_about_it() {
        let code = |error| not_installed(error).code;
        let denied = io::Error::from(ErrorKind::PermissionDenied);
        assert_eq!(code(Error::Io(denied)), ErrorCode::UpdateNotAllowed);
        let full = io::Error::from(ErrorKind::StorageFull);
        assert_eq!(code(Error::Io(full)), ErrorCode::UpdateNotInstalled);
        let elsewhere = Error::PreviousAppNotRestored("/Users/me/islnd.app".into());
        let failure = not_installed(elsewhere);
        assert_eq!(failure.code, ErrorCode::UpdateNotRestored);
        assert!(failure.detail.unwrap().contains("/Users/me/islnd.app"));
    }
}
