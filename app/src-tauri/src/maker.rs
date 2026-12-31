use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use islnd_core::{
    AppId, AppRecord, Error, Filters, IconSource, Installed, Paths, Running, SessionState,
    SiteData, Store, Template, Trash, blocks, change, check_design_color, clear_data, create,
    delete, installed, installed_all, is_current, known, lock_app, parse_address, parse_name,
    presets, repair, set_blocking, unrecorded,
};
use islnd_site::SiteInfo;
use serde_json::Value;
use tempfile::NamedTempFile;
use url::Url;

use crate::{
    changes::{Change, Changes, Pause},
    dto::{
        App, BlockLists, Deleted, Details, Detected, Draft, DraftIcon, Library, Set, Site, Status,
    },
    error::{ErrorCode, Failure},
    icons::{self, Icons},
    locked,
    look_ups::{self, LookUps},
    picture,
};

const TOKEN_LIMIT: usize = 128;
const NOTIFICATION_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension";
pub(crate) const QUIT_CHECK: Duration = Duration::from_millis(100);
// In seconds.
const OLD_LISTS: u64 = 3 * 7 * 24 * 60 * 60;

/// What the maker asks of the Mac, so that tests can stand in for it.
pub trait System: Running + Trash + Send + Sync {
    /// Says whether the app could be started.
    fn open(&self, app: &Path) -> bool;
    /// A quick answer for the list. Anything that changes an app asks `is_running`.
    fn is_open(&self, bundle_id: &str) -> bool;
    fn ask_to_quit(&self, bundle_id: &str);
    /// Says whether System Settings could be asked to show the address.
    fn open_settings(&self, address: &str) -> bool;
    fn look_up(&self, url: &Url, stop: &AtomicBool) -> SiteInfo;
    /// None when the person picked nothing.
    fn choose_picture(&self) -> Option<PathBuf>;
    /// Gives a PNG of an SVG or ICO.
    fn draw_picture(&self, picture: &[u8]) -> Result<Vec<u8>, Failure>;
}

pub struct Setup {
    pub paths: Paths,
    pub data: SiteData,
    pub template: PathBuf,
    pub macos: u32,
    pub quit_wait: Duration,
}

// A new icon for an app, and the file it is read from, which has to stay until it is built.
type NewIcon = (IconSource, Option<NamedTempFile>);

pub struct Maker {
    pub(crate) setup: Setup,
    pub(crate) system: Box<dyn System>,
    pub(crate) changes: Changes,
    pub(crate) waiting: Mutex<HashSet<AppId>>,
    pub(crate) refreshing: OnceLock<()>,
    pub look_ups: LookUps,
    made: Mutex<HashMap<String, AppId>>,
    picking: Mutex<()>,
    icons: Icons,
}

impl Maker {
    pub fn new(setup: Setup, system: Box<dyn System>) -> Self {
        Self {
            setup,
            system,
            changes: Changes::default(),
            waiting: Mutex::default(),
            refreshing: OnceLock::new(),
            look_ups: LookUps::default(),
            made: Mutex::default(),
            picking: Mutex::default(),
            icons: Icons::default(),
        }
    }

    /// For quitting: refuses any further change, waits for those under way, and says whether
    /// they all ended.
    pub fn stop_changes(&self, limit: Duration) -> bool {
        self.changes.stop(limit)
    }

    /// For replacing islnd itself, whose template a change copies. None while one goes on.
    pub fn pause_changes(&self, limit: Duration) -> Option<Pause<'_>> {
        self.changes.pause(limit)
    }

    fn begin_change(&self) -> Result<Change<'_>, Failure> {
        self.changes
            .begin()
            .ok_or_else(|| Failure::new(ErrorCode::Unexpected, "islnd is quitting"))
    }

    fn icon_set(&self) -> Set {
        // From macOS 26 the system adds its own glass edge.
        if self.setup.macos >= 26 {
            Set::Default
        } else {
            Set::Classic
        }
    }

    pub fn list(&self) -> Result<Library, Failure> {
        let paths = &self.setup.paths;
        let (mut records, mut damaged) = (Vec::new(), Vec::new());
        let mut newer = HashSet::new();
        for (id, record) in Store::new(paths).load_all()? {
            match record {
                Ok(record) => records.push(record),
                Err(Error::NewerVersion) => match self.stand_in(&id) {
                    Ok(record) => {
                        newer.insert(id);
                        records.push(record);
                    }
                    Err(_) => damaged.push(id),
                },
                Err(_) => damaged.push(id),
            }
        }
        records.sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.as_str().to_owned()));
        let mut apps: Vec<_> = records
            .iter()
            .zip(installed_all(&records, paths))
            .map(|(record, installed)| {
                let app = self.summary(record, &installed);
                if !newer.contains(&record.id) {
                    return app;
                }
                App {
                    name: app.name,
                    icon: app.icon,
                    ..self.without_record(&record.id, Status::Newer)
                }
            })
            .collect();
        apps.extend(
            damaged
                .iter()
                .map(|id| self.without_record(id, Status::Damaged)),
        );
        apps.extend(unrecorded(paths).iter().map(|(id, bundle)| {
            App {
                name: bundle
                    .file_stem()
                    .map(|name| name.to_string_lossy().into_owned()),
                icon: self.icons.data_url(&bundle_icon(bundle)),
                ..self.without_record(id, Status::Unknown)
            }
        }));
        Ok(Library {
            icon_set: self.icon_set(),
            apps,
            block_lists: block_lists(&Filters::new(paths)),
        })
    }

    // The app as it is on disk now.
    fn current(&self, record: &AppRecord) -> App {
        self.summary(record, &installed(record, &self.setup.paths))
    }

    fn summary(&self, record: &AppRecord, installed: &Installed) -> App {
        let id = &record.id;
        let (status, bundle) = match installed {
            Installed::Whole(app) => (Status::Ok, Some(app)),
            Installed::Broken(_) => (Status::Broken, None),
            Installed::Missing => (Status::Missing, None),
        };
        // An app that isn't whole still has the icon it was made from.
        let icon = bundle.map_or_else(|| self.source_icon(record), |app| bundle_icon(app));
        let state = SessionState::load(&self.setup.paths, id);
        let detected = state.detected_at(&record.url);
        let known = known(&record.url);
        App {
            id: id.as_str().to_owned(),
            name: Some(record.name.clone()),
            url: Some(record.url.to_string()),
            status,
            open: self.system.is_open(&id.bundle_id()),
            last_opened: state.last_opened,
            toolbar: record.toolbar,
            tabs: record.tabs,
            notifications: record.notifications,
            unread_count: record.unread_count,
            blocking: blocks(record, &state),
            reject_cookies: record.reject_cookies,
            detected: Detected {
                notifications: detected.notifications || known.notifications,
                unread_count: detected.unread_count || known.unread_count,
            },
            notifications_refused: state.mac_refuses,
            icon: self.icons.data_url(&icon),
            waiting_for_update: locked(&self.waiting).contains(id),
        }
    }

    fn without_record(&self, id: &AppId, status: Status) -> App {
        App {
            id: id.as_str().to_owned(),
            name: None,
            url: None,
            status,
            open: self.system.is_open(&id.bundle_id()),
            last_opened: None,
            toolbar: false,
            tabs: false,
            notifications: false,
            unread_count: false,
            blocking: false,
            reject_cookies: false,
            detected: Detected::default(),
            notifications_refused: false,
            icon: None,
            waiting_for_update: false,
        }
    }

    fn source_icon(&self, record: &AppRecord) -> PathBuf {
        match &record.icon {
            IconSource::Preset(slug) => {
                let suffix = match self.icon_set() {
                    Set::Default => "",
                    Set::Classic => "-classic",
                };
                self.setup
                    .template
                    .join(format!("presets/{slug}{suffix}.icns"))
            }
            _ => self
                .setup
                .paths
                .data
                .join(format!("icons/{}.icns", record.id.as_str())),
        }
    }

    fn load(&self, id: &AppId) -> Result<AppRecord, Failure> {
        Store::new(&self.setup.paths)
            .load(id)
            .map_err(|error| match error {
                Error::Io(e) if e.kind() == ErrorKind::NotFound => ErrorCode::AppNotFound.into(),
                Error::Io(e) => e.into(),
                Error::NewerVersion => error.into(),
                e => Failure::new(ErrorCode::AppDamaged, e),
            })
    }

    // A newer islnd's record can't be taken at its word. Its name and ID are enough to find
    // the app, and so to show and open it.
    fn stand_in(&self, id: &AppId) -> Result<AppRecord, Failure> {
        let record = fs::read(Store::new(&self.setup.paths).file(id))?;
        let record: Value = serde_json::from_slice(&record).unwrap_or_default();
        let name = record["name"]
            .as_str()
            .and_then(|name| parse_name(name).ok());
        let name = name.unwrap_or_else(|| id.as_str().to_owned());
        let url = parse_address("example.com")?;
        let mut stand_in = AppRecord::new(&name, url, IconSource::Custom)?;
        stand_in.id = id.clone();
        Ok(stand_in)
    }

    pub(crate) fn template(&self) -> Result<Template, Failure> {
        let dir = &self.setup.template;
        let missing = |e: io::Error| Failure::new(ErrorCode::TemplateMissing, e);
        let runtime = dir.join("islnd-runtime");
        fs::metadata(&runtime).map_err(missing)?;
        let version = fs::read_to_string(dir.join("version")).map_err(missing)?;
        Ok(Template {
            runtime,
            presets: dir.join("presets"),
            version: version.trim().to_owned(),
            hash: Template::hash_in(dir),
            macos: self.setup.macos,
        })
    }

    // None keeps the app's icon.
    fn new_icon(&self, icon: &DraftIcon) -> Result<Option<NewIcon>, Failure> {
        match icon {
            DraftIcon::Keep(_) => Ok(None),
            DraftIcon::Preset { preset } => {
                if !presets().iter().any(|known| known.slug == preset) {
                    return Err(invalid("there is no such preset"));
                }
                Ok(Some((IconSource::Preset(preset.clone()), None)))
            }
            DraftIcon::Images { set, png } => {
                if *set != self.icon_set() {
                    let why = "the icon was drawn for another version of macOS";
                    return Err(Failure::new(ErrorCode::IconInvalid, why));
                }
                let file = icons::pack(*set, png)?;
                Ok(Some((IconSource::File(file.path().to_owned()), Some(file))))
            }
        }
    }

    pub fn make(&self, draft: &Draft) -> Result<App, Failure> {
        let token = &draft.token;
        if token.is_empty() || token.len() > TOKEN_LIMIT {
            return Err(invalid("the draft has no usable token"));
        }
        let _change = self.begin_change()?;
        // Held while the app is made, so a second press waits for the first and gets its app.
        let mut made = locked(&self.made);
        if let Some(id) = made.get(token) {
            return Ok(self.current(&self.load(id)?));
        }
        let name = parse_name(&draft.name)?;
        let url = parse_address(&draft.url)?;
        check_design(draft)?;
        let (icon, _file) = self
            .new_icon(&draft.icon)?
            .ok_or_else(|| invalid("a new app has no icon to keep"))?;
        let mut record = AppRecord::new(&name, url, icon)?;
        apply(draft, &mut record, &SessionState::default());
        record.icon_design.clone_from(&draft.icon_design);
        let (_, saved) = create(&record, &self.template()?, &self.setup.paths)?;
        made.insert(token.clone(), saved.id.clone());
        Ok(self.current(&saved))
    }

    pub fn change(&self, id: &str, draft: &Draft) -> Result<App, Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let _change = self.begin_change()?;
        // Says that a record is damaged, where the core would blame the name or address in it.
        self.load(&id)?;
        let name = parse_name(&draft.name)?;
        let url = parse_address(&draft.url)?;
        check_design(draft)?;
        let (icon, _file) = self.new_icon(&draft.icon)?.unzip();
        let template = self.template()?;
        // The core saves switches and the address of an open app, and refuses the rest.
        let changed = change(&id, &template, paths, &*self.system, |record| {
            record.name = name;
            record.url = url;
            apply(draft, record, &SessionState::load(paths, &id));
            if let Some(icon) = icon {
                record.icon = icon;
                record.icon_design.clone_from(&draft.icon_design);
            }
        });
        let (app, saved) = changed.map_err(|e| self.change_failure(&id, e))?;
        if is_current(&app, &saved, &template) {
            locked(&self.waiting).remove(&id);
        }
        Ok(self.current(&saved))
    }

    // The core finds no app to change in a broken bundle that doesn't say which it is.
    fn change_failure(&self, id: &AppId, error: Error) -> Failure {
        if let Error::NotInstalled(_) = error
            && let Ok(record) = self.load(id)
            && let Installed::Broken(app) = installed(&record, &self.setup.paths)
        {
            return Failure::new(ErrorCode::AppBroken, app.display());
        }
        error.into()
    }

    /// Builds the app again from its record, only ever because the person asked.
    pub fn repair(&self, id: &str) -> Result<App, Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let _change = self.begin_change()?;
        self.load(&id)?;
        let template = self.template()?;
        let (_, record) = repair(&id, &template, paths, &*self.system, &*self.system)?;
        locked(&self.waiting).remove(&id);
        Ok(self.current(&record))
    }

    pub fn delete(&self, id: &str, remove_data_anyway: bool) -> Result<Deleted, Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let _change = self.begin_change()?;
        // What a delete removes last, so without both there is nothing left to delete.
        let deleted = is_gone(&Store::new(paths).file(&id))
            && is_gone(&paths.data.join(format!("installed/{}.json", id.as_str())));
        let leftovers = if deleted {
            Vec::new()
        } else {
            delete(
                &id,
                &self.setup.data,
                paths,
                &*self.system,
                &*self.system,
                remove_data_anyway,
            )?
        };
        locked(&self.waiting).remove(&id);
        locked(&self.made).retain(|_, made| *made != id);
        Ok(Deleted {
            leftovers: leftovers
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
        })
    }

    pub fn clear_data(&self, id: &str) -> Result<(), Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let _change = self.begin_change()?;
        fs::symlink_metadata(Store::new(paths).file(&id)).map_err(|_| ErrorCode::AppNotFound)?;
        Ok(clear_data(&id, &self.setup.data, paths, &*self.system)?)
    }

    pub fn open(&self, id: &str) -> Result<(), Failure> {
        let id = AppId::parse(id)?;
        // So that the bundle isn't replaced while it is being started.
        let _turn = lock_app(&id, &self.setup.paths)?;
        let record = match self.load(&id) {
            Err(failure) if failure.code == ErrorCode::AppNewer => self.stand_in(&id)?,
            record => record?,
        };
        // Only a bundle that has this app's ID is ever whole.
        match installed(&record, &self.setup.paths) {
            Installed::Whole(app) if self.system.open(&app) => Ok(()),
            Installed::Whole(app) => Err(Failure::new(ErrorCode::OpenFailed, app.display())),
            Installed::Broken(app) => Err(Failure::new(ErrorCode::AppBroken, app.display())),
            Installed::Missing => Err(ErrorCode::AppNotFound.into()),
        }
    }

    pub fn quit(&self, id: &str) -> Result<(), Failure> {
        let id = AppId::parse(id)?;
        let bundle_id = id.bundle_id();
        let found = self.load(&id).map_or(Installed::Missing, |record| {
            installed(&record, &self.setup.paths)
        });
        let running = || match found.bundle() {
            Some(app) => self.system.is_running(&bundle_id, app),
            None => self.system.is_running_without_bundle(&bundle_id),
        };
        if !running() {
            return Ok(());
        }
        self.system.ask_to_quit(&bundle_id);
        let until = Instant::now() + self.setup.quit_wait;
        while running() {
            if Instant::now() >= until {
                return Err(ErrorCode::StillOpen.into());
            }
            thread::sleep(QUIT_CHECK.min(self.setup.quit_wait));
        }
        Ok(())
    }

    pub fn open_notification_settings(&self, id: &str) -> Result<(), Failure> {
        let id = AppId::parse(id)?;
        self.load(&id)?;
        let address = format!("{NOTIFICATION_SETTINGS}?id={}", id.bundle_id());
        if self.system.open_settings(&address) {
            Ok(())
        } else {
            Err(Failure::new(ErrorCode::Unexpected, address))
        }
    }

    /// The app that asked for its settings to be shown, if one just did.
    pub fn take_wanted_settings(&self) -> Option<String> {
        islnd_core::take_wanted_settings(&self.setup.paths).map(|id| id.as_str().to_owned())
    }

    pub fn details(&self, id: &str) -> Result<Details, Failure> {
        let id = AppId::parse(id)?;
        let record = self.load(&id)?;
        Ok(Details {
            app: self.current(&record),
            data_size: self.setup.data.size(&id),
            preset: match &record.icon {
                IconSource::Preset(slug) => Some(slug.clone()),
                _ => None,
            },
            icon_design: record.icon_design,
        })
    }

    pub fn look_up(&self, url: &Url, stop: &AtomicBool) -> Result<Site, Failure> {
        let found = self.system.look_up(url, stop);
        if stop.load(Ordering::SeqCst) {
            return Err(ErrorCode::LookUpCancelled.into());
        }
        Ok(look_ups::site(url, found))
    }

    pub fn choose_picture(&self) -> Result<Option<String>, Failure> {
        let _panel = match self.picking.try_lock() {
            Ok(panel) => panel,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(ErrorCode::Busy.into()),
        };
        self.system
            .choose_picture()
            .map(|path| self.for_page(&picture::read(&path)?))
            .transpose()
    }

    /// For a picture that was dropped or pasted, in base64.
    pub fn read_picture(&self, picture: &str) -> Result<String, Failure> {
        self.for_page(&picture::decode(picture)?)
    }

    fn for_page(&self, picture: &[u8]) -> Result<String, Failure> {
        picture::for_page(picture, |picture| self.system.draw_picture(picture))
    }
}

fn block_lists(filters: &Filters) -> BlockLists {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |since| since.as_secs());
    let updated = filters.current().map(|current| current.checked);
    let failing = updated.is_some_and(|updated| {
        now.saturating_sub(updated) > OLD_LISTS
            && filters.tried().is_some_and(|tried| tried > updated)
    });
    BlockLists { updated, failing }
}

// Only a certain "not there": a file that can't be looked at still counts.
fn is_gone(file: &Path) -> bool {
    matches!(fs::symlink_metadata(file), Err(e) if e.kind() == ErrorKind::NotFound)
}

fn check_design(draft: &Draft) -> Result<(), Failure> {
    if let Some(design) = &draft.icon_design {
        check_design_color(design)?;
    }
    Ok(())
}

fn bundle_icon(app: &Path) -> PathBuf {
    app.join("Contents/Resources/icon.icns")
}

fn invalid(why: &str) -> Failure {
    Failure::new(ErrorCode::InvalidRequest, why)
}

fn apply(draft: &Draft, record: &mut AppRecord, state: &SessionState) {
    record.toolbar = draft.toolbar;
    record.tabs = draft.tabs;
    record.notifications = draft.notifications;
    record.unread_count = draft.unread_count;
    record.reject_cookies = draft.reject_cookies;
    if let Some(on) = draft.blocking {
        set_blocking(record, state, on);
    }
}
