use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use islnd_core::{
    AppId, AppRecord, Error, IconPng, IconSet, IconSource, Paths, Running, SessionState, SiteData,
    Store, Template, Trash, clear_data, create, delete, find_all_installed, find_installed,
    installed_version, pack_icns, parse_address, parse_name, presets, refresh, repair, update,
};
use islnd_site::{ImageKind, SiteInfo};
use tempfile::NamedTempFile;
use url::Url;

use crate::{
    dto::{
        App, Deleted, Details, Draft, DraftIcon, Library, Refreshed, Set, Site, SiteImage, Status,
    },
    error::{ErrorCode, Failure},
    icons::Icons,
    picture,
};

const WEIGHT_LIMIT: usize = 8 << 20;
const TOKEN_LIMIT: usize = 128;
const QUIT_CHECK: Duration = Duration::from_millis(100);

/// What the maker asks of the Mac, so that tests can stand in for it.
pub trait System: Running + Trash + Send + Sync {
    /// Says whether the app could be started.
    fn open(&self, app: &Path) -> bool;
    /// A quick answer for the list. Anything that changes an app asks `is_running`.
    fn is_open(&self, bundle_id: &str) -> bool;
    fn ask_to_quit(&self, bundle_id: &str);
    fn look_up(&self, url: &Url, stop: &AtomicBool) -> SiteInfo;
    /// None when the person picked nothing.
    fn choose_picture(&self) -> Option<PathBuf>;
}

pub struct Setup {
    pub paths: Paths,
    pub data: SiteData,
    pub template: PathBuf,
    pub macos: u32,
    pub quit_wait: Duration,
}

pub struct Maker {
    setup: Setup,
    system: Box<dyn System>,
    made: Mutex<HashMap<String, App>>,
    look_up: Mutex<Arc<AtomicBool>>,
    icons: Icons,
    waiting: Mutex<HashSet<AppId>>,
    refreshing: AtomicBool,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Maker {
    pub fn new(setup: Setup, system: Box<dyn System>) -> Self {
        Self {
            setup,
            system,
            made: Mutex::default(),
            look_up: Mutex::default(),
            icons: Icons::default(),
            waiting: Mutex::default(),
            refreshing: AtomicBool::new(false),
        }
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
        for (id, record) in Store::new(paths).load_all()? {
            match record {
                Ok(record) => records.push(record),
                Err(_) => damaged.push(id),
            }
        }
        records.sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.as_str().to_owned()));
        let installed = find_all_installed(&records, paths);
        let mut apps: Vec<_> = records
            .iter()
            .zip(installed)
            .map(|(record, app)| self.summary(record, app.as_deref()))
            .collect();
        apps.extend(damaged.iter().map(|id| self.damaged(id)));
        Ok(Library {
            icon_set: self.icon_set(),
            apps,
        })
    }

    fn summary(&self, record: &AppRecord, app: Option<&Path>) -> App {
        let id = &record.id;
        App {
            id: id.as_str().to_owned(),
            name: Some(record.name.clone()),
            url: Some(record.url.to_string()),
            status: match app {
                Some(_) => Status::Ok,
                None => Status::Missing,
            },
            open: self.system.is_open(&id.bundle_id()),
            last_opened: SessionState::load(&self.setup.paths, id).last_opened,
            toolbar: record.toolbar,
            tabs: record.tabs,
            notifications: record.notifications,
            unread_count: record.unread_count,
            icon: self.icon_of(record, app),
            waiting_for_update: locked(&self.waiting).contains(id),
        }
    }

    fn damaged(&self, id: &AppId) -> App {
        App {
            id: id.as_str().to_owned(),
            name: None,
            url: None,
            status: Status::Damaged,
            open: self.system.is_open(&id.bundle_id()),
            last_opened: None,
            toolbar: false,
            tabs: false,
            notifications: false,
            unread_count: false,
            icon: None,
            waiting_for_update: false,
        }
    }

    // A missing app still has the icon it was made from.
    fn icon_of(&self, record: &AppRecord, app: Option<&Path>) -> Option<String> {
        let file = match (app, &record.icon) {
            (Some(app), _) => app.join("Contents/Resources/icon.icns"),
            (None, IconSource::Preset(slug)) => {
                let suffix = match self.icon_set() {
                    Set::Default => "",
                    Set::Classic => "-classic",
                };
                self.setup
                    .template
                    .join(format!("presets/{slug}{suffix}.icns"))
            }
            (None, _) => self
                .setup
                .paths
                .data
                .join(format!("icons/{}.icns", record.id.as_str())),
        };
        self.icons.data_url(&file)
    }

    fn load(&self, id: &AppId) -> Result<AppRecord, Failure> {
        Store::new(&self.setup.paths)
            .load(id)
            .map_err(|error| match error {
                Error::Io(e) if e.kind() == ErrorKind::NotFound => ErrorCode::AppNotFound.into(),
                Error::Io(e) => e.into(),
                e => Failure::new(ErrorCode::AppDamaged, e),
            })
    }

    fn template(&self) -> Result<Template, Failure> {
        let dir = &self.setup.template;
        let missing = |e: io::Error| Failure::new(ErrorCode::TemplateMissing, e);
        let runtime = dir.join("islnd-runtime");
        fs::metadata(&runtime).map_err(missing)?;
        let version = fs::read_to_string(dir.join("version")).map_err(missing)?;
        Ok(Template {
            runtime,
            presets: dir.join("presets"),
            version: version.trim().to_owned(),
            macos: self.setup.macos,
        })
    }

    pub fn make(&self, draft: &Draft) -> Result<App, Failure> {
        let token = &draft.token;
        if token.is_empty() || token.len() > TOKEN_LIMIT {
            return Err(invalid("the draft has no usable token"));
        }
        // Held while the app is made, so a second press waits for the first and gets its result.
        let mut made = locked(&self.made);
        if let Some(app) = made.get(token) {
            return Ok(app.clone());
        }
        let name = parse_name(&draft.name)?;
        let url = parse_address(&draft.url)?;
        let (icon, file) = match &draft.icon {
            DraftIcon::Keep(_) => return Err(invalid("a new app has no icon to keep")),
            DraftIcon::Preset { preset } => (preset_icon(preset)?, None),
            DraftIcon::Images { set, png } => self.packed(*set, png)?,
        };
        let mut record = AppRecord::new(&name, url, icon)?;
        apply(draft, &mut record);
        record.icon_design.clone_from(&draft.icon_design);
        let (app, saved) = create(&record, &self.template()?, &self.setup.paths)?;
        drop(file);
        let summary = self.summary(&saved, Some(&app));
        made.insert(token.clone(), summary.clone());
        Ok(summary)
    }

    // The file has to stay until the app is built from it.
    fn packed(
        &self,
        set: Set,
        png: &[String],
    ) -> Result<(IconSource, Option<NamedTempFile>), Failure> {
        let refuse = |why: &str| Failure::new(ErrorCode::IconInvalid, why);
        if set != self.icon_set() {
            return Err(refuse("the icon was drawn for another version of macOS"));
        }
        // Base64 writes 3 bytes as 4, so this is checked before anything is decoded.
        if png.iter().map(String::len).sum::<usize>() > WEIGHT_LIMIT / 3 * 4 + 4 * png.len() {
            return Err(refuse("the images are too large"));
        }
        let images = png
            .iter()
            .map(|text| {
                let png = STANDARD.decode(text).ok()?;
                // The width, in the header that every PNG starts with.
                let pixels = u32::from_be_bytes(*png.get(16..)?.first_chunk()?);
                Some(IconPng { pixels, png })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| refuse("an image can't be read"))?;
        if images.iter().map(|image| image.png.len()).sum::<usize>() > WEIGHT_LIMIT {
            return Err(refuse("the images are too large"));
        }
        let (wanted, set): (&[u32], _) = match set {
            Set::Default => (&[32, 64, 128, 256, 512, 1024], IconSet::Default),
            Set::Classic => (&[16, 32, 64, 128, 256, 512, 1024], IconSet::Classic),
        };
        let mut sizes: Vec<_> = images.iter().map(|image| image.pixels).collect();
        sizes.sort_unstable();
        if sizes != wanted {
            return Err(refuse("the sizes aren't those of this set"));
        }
        let file = tempfile::Builder::new().suffix(".icns").tempfile()?;
        fs::write(file.path(), pack_icns(&images, set)?)?;
        Ok((IconSource::File(file.path().to_owned()), Some(file)))
    }

    pub fn change(&self, id: &str, draft: &Draft) -> Result<App, Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let stored = self.load(&id)?;
        let mut record = stored.clone();
        record.name = parse_name(&draft.name)?;
        record.url = parse_address(&draft.url)?;
        apply(draft, &mut record);
        let mut file = None;
        match &draft.icon {
            DraftIcon::Keep(_) => {}
            DraftIcon::Preset { preset } => {
                record.icon = preset_icon(preset)?;
                record.icon_design = None;
            }
            DraftIcon::Images { set, png } => {
                (record.icon, file) = self.packed(*set, png)?;
                record.icon_design.clone_from(&draft.icon_design);
            }
        }
        let template = self.template()?;
        let (app, saved) = update(&record, &template, paths, &*self.system)?;
        drop(file);
        if installed_version(&app).as_ref() == Some(&template.version) {
            locked(&self.waiting).remove(&id);
        }
        Ok(self.summary(&saved, find_installed(&saved, paths).as_deref()))
    }

    /// Builds the app again from its record, only ever because the person asked.
    pub fn repair(&self, id: &str) -> Result<App, Failure> {
        let id = AppId::parse(id)?;
        self.load(&id)?;
        let (app, record) = repair(&id, &self.template()?, &self.setup.paths, &*self.system)?;
        locked(&self.waiting).remove(&id);
        Ok(self.summary(&record, Some(&app)))
    }

    pub fn delete(&self, id: &str, remove_data_anyway: bool) -> Result<Deleted, Failure> {
        let id = AppId::parse(id)?;
        let paths = &self.setup.paths;
        let gone = |path: PathBuf| matches!(fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound);
        // What a delete removes last, so without both there is nothing left to delete.
        let deleted = gone(Store::new(paths).file(&id))
            && gone(paths.data.join(format!("installed/{}.json", id.as_str())));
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
        fs::symlink_metadata(Store::new(paths).file(&id)).map_err(|_| ErrorCode::AppNotFound)?;
        Ok(clear_data(&id, &self.setup.data, paths, &*self.system)?)
    }

    pub fn open(&self, id: &str) -> Result<(), Failure> {
        let record = self.load(&AppId::parse(id)?)?;
        // Only finds a bundle that has this app's ID.
        let app = find_installed(&record, &self.setup.paths).ok_or(ErrorCode::AppNotFound)?;
        if self.system.open(&app) {
            Ok(())
        } else {
            Err(Failure::new(ErrorCode::OpenFailed, app.display()))
        }
    }

    pub fn quit(&self, id: &str) -> Result<(), Failure> {
        let id = AppId::parse(id)?;
        let bundle_id = id.bundle_id();
        let app = self
            .load(&id)
            .ok()
            .and_then(|record| find_installed(&record, &self.setup.paths));
        let running = || match &app {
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

    pub fn details(&self, id: &str) -> Result<Details, Failure> {
        let id = AppId::parse(id)?;
        let record = self.load(&id)?;
        let app = find_installed(&record, &self.setup.paths);
        Ok(Details {
            app: self.summary(&record, app.as_deref()),
            data_size: self.setup.data.size(&id),
            preset: match &record.icon {
                IconSource::Preset(slug) => Some(slug.clone()),
                _ => None,
            },
            icon_design: record.icon_design,
        })
    }

    /// Cancels the look up in progress and gives the switch for the next one.
    pub fn next_look_up(&self) -> Arc<AtomicBool> {
        let stop = Arc::<AtomicBool>::default();
        std::mem::replace(&mut *locked(&self.look_up), stop.clone()).store(true, Ordering::SeqCst);
        stop
    }

    pub fn cancel_look_up(&self) {
        locked(&self.look_up).store(true, Ordering::SeqCst);
    }

    pub fn look_up(&self, url: &Url, stop: &AtomicBool) -> Result<Site, Failure> {
        let found = self.system.look_up(url, stop);
        if stop.load(Ordering::SeqCst) {
            return Err(ErrorCode::LookUpCancelled.into());
        }
        Ok(Site {
            url: url.to_string(),
            name: found.name,
            icon: found.icon.map(|icon| {
                let (kind, mime) = match icon.kind {
                    ImageKind::Png => ("png", "image/png"),
                    ImageKind::Jpeg => ("jpeg", "image/jpeg"),
                    ImageKind::Svg => ("svg", "image/svg+xml"),
                    ImageKind::Ico => ("ico", "image/x-icon"),
                    ImageKind::Webp => ("webp", "image/webp"),
                };
                SiteImage {
                    data_url: picture::data_url(mime, &icon.bytes),
                    kind,
                }
            }),
        })
    }

    pub fn choose_picture(&self) -> Result<Option<String>, Failure> {
        self.system
            .choose_picture()
            .map(|path| picture::read(&path))
            .transpose()
    }

    /// Brings an app that has just quit up to this version of Islnd. Gives what to report,
    /// if anything changed.
    pub fn app_quit(&self, bundle_id: &str) -> Option<Refreshed> {
        let id = AppId::from_bundle_id(bundle_id)?;
        let record = Store::new(&self.setup.paths).load(&id).ok()?;
        let template = self.template().ok()?;
        let until = Instant::now() + self.setup.quit_wait;
        let outcome = loop {
            // Refreshing waits for as long as anything of the app still runs.
            match refresh(&record, &template, &self.setup.paths, &*self.system) {
                Ok(islnd_core::Refreshed::Deferred) if Instant::now() < until => {
                    thread::sleep(QUIT_CHECK.min(self.setup.quit_wait));
                }
                outcome => break outcome,
            }
        };
        let mut waiting = locked(&self.waiting);
        let (updated, failed) = match outcome {
            Ok(islnd_core::Refreshed::Updated) => (1, 0),
            Ok(islnd_core::Refreshed::Current) if waiting.contains(&id) => (0, 0),
            Ok(_) | Err(Error::NotInstalled(_)) => return None,
            Err(e) => {
                eprintln!("{} wasn't updated: {e}", record.name);
                (0, 1)
            }
        };
        if failed == 0 {
            waiting.remove(&id);
        }
        Some(Refreshed {
            updated,
            waiting: waiting.len() as u32,
            failed,
        })
    }

    /// True only the first time it is asked.
    pub fn claim_refresh(&self) -> bool {
        !self.refreshing.swap(true, Ordering::SeqCst)
    }

    /// Brings every closed app up to this version of Islnd, one at a time.
    pub fn refresh_all(&self) -> Refreshed {
        let mut report = Refreshed::default();
        let records = Store::new(&self.setup.paths).list();
        if records.is_empty() {
            return report;
        }
        let template = match self.template() {
            Ok(template) => template,
            Err(failure) => {
                eprintln!("Apps weren't updated: {:?}", failure.detail);
                report.failed = records.len() as u32;
                return report;
            }
        };
        for record in records {
            match refresh(&record, &template, &self.setup.paths, &*self.system) {
                Ok(islnd_core::Refreshed::Updated) => {
                    report.updated += 1;
                    locked(&self.waiting).remove(&record.id);
                }
                Ok(islnd_core::Refreshed::Current) => {
                    locked(&self.waiting).remove(&record.id);
                }
                Ok(islnd_core::Refreshed::Deferred) => {
                    report.waiting += 1;
                    locked(&self.waiting).insert(record.id);
                }
                // Missing, or deleted while the others were updated.
                Err(Error::NotInstalled(_)) => {}
                Err(Error::Io(e)) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    eprintln!("{} wasn't updated: {e}", record.name);
                    report.failed += 1;
                }
            }
        }
        report
    }
}

fn invalid(why: &str) -> Failure {
    Failure::new(ErrorCode::InvalidRequest, why)
}

fn preset_icon(slug: &str) -> Result<IconSource, Failure> {
    if presets().iter().any(|preset| preset.slug == slug) {
        Ok(IconSource::Preset(slug.to_owned()))
    } else {
        Err(invalid("there is no such preset"))
    }
}

fn apply(draft: &Draft, record: &mut AppRecord) {
    record.toolbar = draft.toolbar;
    record.tabs = draft.tabs;
    record.notifications = draft.notifications;
    record.unread_count = draft.unread_count;
}
