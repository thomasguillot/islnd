use std::{
    collections::HashMap,
    ffi::CString,
    fs,
    io::{self, ErrorKind},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirEntryExt, MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

use objc2_foundation::{NSProcessInfo, NSString, NSURL, NSURLVolumeUUIDStringKey};
use plist::{Dictionary, Value};
use serde::{Deserialize, Serialize};

use crate::{AppId, AppRecord, Error, IconSource, Paths, store::write_atomically};

pub(crate) const EXECUTABLE: &str = "islnd-runtime";
const ICON: &str = "icon.icns";
// Only an unplaced build ever has this name, which is what lets a later install delete it.
const BUILD: &str = "build.app";
const OUT: &str = "out.app";
const ICON_SET: &str = "IslndIconSet";
const LICENSES: &str = "THIRD-PARTY-LICENSES.txt";
// All that a made app may do beyond what the hardened runtime allows any program.
const ENTITLEMENTS: [&str; 2] = [
    "com.apple.security.device.camera",
    "com.apple.security.device.audio-input",
];
const VERSION: &str = "CFBundleShortVersionString";
const RUNTIME_HASH: &str = "IslndRuntimeHash";
const FORMAT_KEY: &str = "IslndFormat";
// Raise it when installed apps need their Info.plist written or their signature made again.
const FORMAT: u64 = 3;

pub struct Template {
    pub runtime: PathBuf,
    pub presets: PathBuf,
    pub version: String,
    /// Tells builds of the same version apart. Of the runtime before any app is signed.
    pub hash: Option<String>,
    /// The major version of macOS that apps are built for.
    pub macos: u32,
}

impl Template {
    /// The hash that a template folder says its runtime has. One made by hand has none.
    pub fn hash_in(dir: &Path) -> Option<String> {
        let hash = fs::read_to_string(dir.join("runtime-hash")).ok()?;
        Some(hash.trim().to_owned())
    }
}

pub fn macos_major() -> u32 {
    macos_version()[0]
}

/// The major, minor and patch version.
pub fn macos_version() -> [u32; 3] {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    [
        version.majorVersion,
        version.minorVersion,
        version.patchVersion,
    ]
    .map(|part| u32::try_from(part).unwrap_or_default())
}

// From macOS 26 the system adds its own glass edge, so presets come drawn both ways.
pub(crate) fn icon_set(icon: &IconSource, macos: u32) -> Option<&'static str> {
    match icon {
        IconSource::Preset(_) if macos >= 26 => Some("default"),
        IconSource::Preset(_) => Some("classic"),
        IconSource::Custom | IconSource::File(_) => None,
    }
}

/// Whether building the app again would change nothing.
pub fn is_current(app: &Path, record: &AppRecord, template: &Template) -> bool {
    let info = info(app).unwrap_or_default();
    let text = |key| info.get(key).and_then(Value::as_string);
    text(VERSION) == Some(&template.version)
        && text(RUNTIME_HASH) == template.hash.as_deref()
        && info.get(FORMAT_KEY).and_then(Value::as_unsigned_integer) == Some(FORMAT)
        && text(ICON_SET) == icon_set(&record.icon, template.macos)
}

// Moved aside and checked before deleting, so nothing else that took its place is lost.
pub(crate) fn take_back(record: &AppRecord, paths: &Paths) -> Result<(), (PathBuf, io::Error)> {
    let id = &record.id;
    let app = app_path(record, paths);
    let Some(new) = listed(id, paths).pop() else {
        return Err((app, io::Error::other("it isn't on record as ours")));
    };
    let staging = tempfile::Builder::new()
        .prefix(&staging_prefix(id))
        .tempdir_in(&paths.apps)
        .map_err(|e| (app.clone(), e))?
        .keep();
    let out = staging.join(OUT);
    let result = match rename(&app, &out, Rename::Exclusive) {
        Ok(()) if is_bundle(&out, new, id) => {
            fs::remove_dir_all(&out).map_err(|e| (out.clone(), e))
        }
        Ok(()) => Err(match rename(&out, &app, Rename::Exclusive) {
            Ok(()) => (app, io::Error::other("something else is there now")),
            Err(e) => (out.clone(), stranded(&app, &out, e)),
        }),
        Err(e) => Err((app, e)),
    };
    discard(&staging);
    if result.is_ok() {
        let _ = fs::remove_file(list_file(id, paths));
    }
    result
}

/// Builds the app for `record` and puts it in place. It takes no lock and keeps no copy of
/// a custom icon: use [`create`](crate::create) or [`update`](crate::update) to change an app.
pub fn install(record: &AppRecord, template: &Template, paths: &Paths) -> Result<PathBuf, Error> {
    install_over(record, record, template, paths, &|| Ok(()))
}

// `previous` is the record the installed app was built from, which finds it under its old name.
// `ready` has the last word before anything is replaced.
pub(crate) fn install_over(
    record: &AppRecord,
    previous: &AppRecord,
    template: &Template,
    paths: &Paths,
    ready: &dyn Fn() -> Result<(), Error>,
) -> Result<PathBuf, Error> {
    record.validate()?;
    let icon = icon_file(record, template, paths)?;
    fs::create_dir_all(&paths.apps)?;
    remove_leftovers(&record.id, &paths.apps);
    let target = app_path(record, paths);

    let staging = tempfile::Builder::new()
        .prefix(&staging_prefix(&record.id))
        .tempdir_in(&paths.apps)?
        .keep();
    let result = build(&staging.join(BUILD), record, template, &icon)
        .and_then(|()| ready())
        .and_then(|()| place(&staging, &target, previous, paths, rename));
    discard(&staging);
    result.map(|()| target)
}

pub fn find_installed(record: &AppRecord, paths: &Paths) -> Option<PathBuf> {
    original(&record.id, Some(&record.name), paths).map(|(app, _)| app)
}

pub fn installed_version(app: &Path) -> Option<String> {
    info(app)?.get(VERSION)?.as_string().map(str::to_owned)
}

pub(crate) fn icon_file(
    record: &AppRecord,
    template: &Template,
    paths: &Paths,
) -> Result<PathBuf, Error> {
    let path = match &record.icon {
        IconSource::Preset(slug) => {
            let suffix = match icon_set(&record.icon, template.macos) {
                Some("classic") => "-classic",
                _ => "",
            };
            let path = template.presets.join(format!("{slug}{suffix}.icns"));
            return if path.is_file() {
                Ok(path)
            } else {
                Err(io::Error::new(
                    ErrorKind::NotFound,
                    format!("This preset's icon is missing: {}", path.display()),
                )
                .into())
            };
        }
        IconSource::Custom => paths.icon(&record.id),
        IconSource::File(path) => path.clone(),
    };
    let usable = path.is_absolute()
        && path.extension().is_some_and(|e| e == "icns")
        && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
    if usable {
        Ok(path)
    } else {
        Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("This isn't an .icns file: {}", path.display()),
        )
        .into())
    }
}

pub(crate) fn app_path(record: &AppRecord, paths: &Paths) -> PathBuf {
    named(&record.name, paths)
}

fn named(name: &str, paths: &Paths) -> PathBuf {
    paths.apps.join(format!("{name}.app"))
}

pub(crate) fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn bundle_id_of(app: &Path) -> Option<String> {
    info(app)?
        .get("CFBundleIdentifier")?
        .as_string()
        .map(str::to_owned)
}

// Symlinks are not followed, so a bundle can't borrow the identity of one stored elsewhere.
fn info(app: &Path) -> Option<Dictionary> {
    let contents = app.join("Contents");
    let file = contents.join("Info.plist");
    let real = fs::symlink_metadata(app).ok()?.is_dir()
        && fs::symlink_metadata(&contents).ok()?.is_dir()
        && fs::symlink_metadata(&file).ok()?.is_file();
    if real {
        Value::from_file(file).ok()?.into_dictionary()
    } else {
        None
    }
}

// A rename keeps the file number and a copy gets a new one, so a copy is never taken for ours.
pub(crate) fn inode(path: &Path) -> io::Result<u64> {
    Ok(fs::symlink_metadata(path)?.ino())
}

/// The same entry as was found, and not by now another app's.
pub(crate) fn still_ours(app: &Path, ino: u64, id: &AppId) -> bool {
    inode(app).is_ok_and(|found| found == ino)
        && bundle_id_of(app).is_none_or(|found| found == id.bundle_id())
}

fn has_bundle_id(app: &Path, id: &AppId) -> bool {
    bundle_id_of(app) == Some(id.bundle_id())
}

pub(crate) fn is_bundle(app: &Path, ino: u64, id: &AppId) -> bool {
    inode(app).is_ok_and(|found| found == ino) && has_bundle_id(app, id)
}

pub(crate) fn list_file(id: &AppId, paths: &Paths) -> PathBuf {
    paths.data.join(format!("installed/{}.json", id.as_str()))
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum List {
    // Written before the volume was noted.
    Bare(Vec<u64>),
    OnVolume {
        volume: Option<String>,
        files: Vec<u64>,
    },
}

// Added to the file numbers once we have put the app in the Trash. No file has this number.
pub(crate) const TRASHED: u64 = 0;

pub(crate) fn listed(id: &AppId, paths: &Paths) -> Vec<u64> {
    let list = fs::read(list_file(id, paths))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok());
    match list {
        Some(List::Bare(files)) => files,
        Some(List::OnVolume { volume, mut files }) => {
            // A list restored on another Mac would point at whatever has these numbers there.
            if volume.is_some() && volume != volume_id(&paths.apps) {
                files.retain(|file| *file == TRASHED);
            }
            files
        }
        None => Vec::new(),
    }
}

pub(crate) fn list(id: &AppId, paths: &Paths, inodes: &[u64]) -> Result<(), Error> {
    let list = List::OnVolume {
        volume: volume_id(&paths.apps),
        files: inodes.to_vec(),
    };
    let json = serde_json::to_vec(&list).map_err(|e| Error::Format(e.to_string()))?;
    Ok(write_atomically(&list_file(id, paths), &json)?)
}

fn volume_id(path: &Path) -> Option<String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    let mut value = None;
    // SAFETY: the key is a constant of Foundation.
    unsafe { url.getResourceValue_forKey_error(&mut value, NSURLVolumeUUIDStringKey) }.ok()?;
    Some(value?.downcast::<NSString>().ok()?.to_string())
}

// A file number only means something on its own volume, so mounted volumes are left out.
fn is_app_folder(path: &Path, meta: &fs::Metadata) -> bool {
    meta.is_dir()
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
}

fn bundles(apps_dir: &Path, device: u64, id: &AppId) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(apps_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let app = entry.path();
            let meta = fs::symlink_metadata(&app).ok()?;
            let ours =
                meta.dev() == device && is_app_folder(&app, &meta) && has_bundle_id(&app, id);
            ours.then_some((app, meta.ino()))
        })
        .collect()
}

pub(crate) fn original(id: &AppId, name: Option<&str>, paths: &Paths) -> Option<(PathBuf, u64)> {
    let device = fs::metadata(&paths.apps).ok()?.dev();
    pick(bundles(&paths.apps, device, id), id, name, paths)
}

/// What there is of an app in the apps folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    Whole(PathBuf),
    /// Ours, but with a part that is missing, empty or can't be read.
    Broken(PathBuf),
    Missing,
}

impl Installed {
    pub fn bundle(&self) -> Option<&Path> {
        match self {
            Self::Whole(app) | Self::Broken(app) => Some(app),
            Self::Missing => None,
        }
    }
}

pub fn installed(record: &AppRecord, paths: &Paths) -> Installed {
    state(&scan(&paths.apps), record, paths)
}

/// [`installed`] for several apps, reading the apps folder only once.
pub fn installed_all(records: &[AppRecord], paths: &Paths) -> Vec<Installed> {
    let scan = scan(&paths.apps);
    records
        .iter()
        .map(|record| state(&scan, record, paths))
        .collect()
}

fn state(scan: &Scan, record: &AppRecord, paths: &Paths) -> Installed {
    let ours = scan.ours.get(&record.id).cloned().unwrap_or_default();
    match pick(ours, &record.id, Some(&record.name), paths) {
        Some((app, _)) if is_whole(&app) => Installed::Whole(app),
        Some((app, _)) => Installed::Broken(app),
        None => noted(&scan.unread, &record.id, paths)
            .map_or(Installed::Missing, |(app, _)| Installed::Broken(app)),
    }
}

// Cheap enough for every listing, so signatures aren't checked.
fn is_whole(app: &Path) -> bool {
    let executable = format!("Contents/MacOS/{EXECUTABLE}");
    let icon = format!("Contents/Resources/{ICON}");
    ["Contents/Info.plist", &executable, &icon]
        .iter()
        .all(|part| {
            fs::symlink_metadata(app.join(part)).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
        })
}

/// The entries of the apps folder, on its own volume, as a file number only means something there.
#[derive(Default)]
pub(crate) struct Scan {
    pub(crate) ours: HashMap<AppId, Vec<(PathBuf, u64)>>,
    /// Those that don't say which app they are.
    pub(crate) unread: Vec<(PathBuf, u64)>,
}

pub(crate) fn scan(apps_dir: &Path) -> Scan {
    let mut scan = Scan::default();
    let folder = fs::metadata(apps_dir).and_then(|meta| Ok((meta.dev(), fs::read_dir(apps_dir)?)));
    let Ok((device, entries)) = folder else {
        return scan;
    };
    for entry in entries.flatten() {
        let app = entry.path();
        let Ok(meta) = fs::symlink_metadata(&app) else {
            continue;
        };
        if meta.dev() != device || !is_app_folder(&app, &meta) {
            continue;
        }
        match bundle_id_of(&app) {
            Some(bundle_id) => {
                if let Some(id) = AppId::from_bundle_id(&bundle_id) {
                    scan.ours.entry(id).or_default().push((app, meta.ino()));
                }
            }
            None => scan.unread.push((app, meta.ino())),
        }
    }
    scan
}

// Which of these was noted by install. The last noted wins.
fn noted_at(found: &[(PathBuf, u64)], listed: &[u64]) -> Option<usize> {
    found
        .iter()
        .enumerate()
        .filter_map(|(index, (_, ino))| {
            let rank = listed.iter().position(|known| known == ino)?;
            Some((rank, index))
        })
        .max()
        .map(|(_, index)| index)
}

pub(crate) fn noted(found: &[(PathBuf, u64)], id: &AppId, paths: &Paths) -> Option<(PathBuf, u64)> {
    if found.is_empty() {
        return None;
    }
    noted_at(found, &listed(id, paths)).map(|index| found[index].clone())
}

// The bundle install put in place, under whatever name it has now. The last listed wins.
// A restore or migration changes file numbers, so a lone bundle at the record's own name
// is adopted.
fn pick(
    mut found: Vec<(PathBuf, u64)>,
    id: &AppId,
    name: Option<&str>,
    paths: &Paths,
) -> Option<(PathBuf, u64)> {
    if found.is_empty() {
        return None;
    }
    if let Some(index) = noted_at(&found, &listed(id, paths)) {
        return Some(found.swap_remove(index));
    }
    if found.len() != 1 {
        return None;
    }
    // Looking the name up compares it the way the disk does.
    let named = inode(&named(name?, paths)).ok()?;
    found.pop().filter(|(_, ino)| *ino == named)
}

fn staging_prefix(id: &AppId) -> String {
    format!(".islnd-{}-", id.as_str())
}

// Removes only an unplaced build; a folder holding anything else stays.
pub(crate) fn discard(staging: &Path) {
    let _ = fs::remove_dir_all(staging.join(BUILD));
    let _ = fs::remove_dir(staging);
}

// What an earlier change couldn't remove: the bundles with this ID, and those that can't be told.
pub(crate) fn old_versions(id: &AppId, apps_dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut ours, mut unknown) = (Vec::new(), Vec::new());
    for out in staging_folders(id, apps_dir).map(|staging| staging.join(OUT)) {
        if !exists(&out).unwrap_or(true) {
            continue;
        }
        match bundle_id_of(&out) {
            Some(found) if found == id.bundle_id() => ours.push(out),
            Some(_) => {}
            None => unknown.push(out),
        }
    }
    (ours, unknown)
}

fn staging_folders(id: &AppId, apps_dir: &Path) -> impl Iterator<Item = PathBuf> {
    let prefix = staging_prefix(id);
    fs::read_dir(apps_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(move |entry| {
            entry.file_name().to_string_lossy().starts_with(&prefix)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
        })
        .map(|entry| entry.path())
}

pub(crate) fn remove_leftovers(id: &AppId, apps_dir: &Path) {
    for staging in staging_folders(id, apps_dir) {
        discard(&staging);
    }
}

fn build(app: &Path, record: &AppRecord, template: &Template, icon: &Path) -> Result<(), Error> {
    let contents = app.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    fs::create_dir_all(&macos)?;
    fs::create_dir_all(&resources)?;

    let executable = macos.join(EXECUTABLE);
    copy_bytes(&template.runtime, &executable, 0o755)?;
    // Signing the app would make a damaged program look whole.
    let verify = ["--verify", "--strict"];
    run("/usr/bin/codesign", &verify, &template.runtime)?;
    copy_bytes(icon, &resources.join(ICON), 0o644)?;
    let licenses = template.runtime.with_file_name(LICENSES);
    if licenses.is_file() {
        copy_bytes(&licenses, &resources.join(LICENSES), 0o644)?;
    }
    Value::Dictionary(info_plist(record, template))
        .to_file_xml(contents.join("Info.plist"))
        .map_err(|e| Error::Format(e.to_string()))?;

    run("/usr/bin/xattr", &["-dr", "com.apple.quarantine"], app)?;
    sign(app)?;
    run("/usr/bin/codesign", &verify, app)
}

fn sign(app: &Path) -> Result<(), Error> {
    let entitlements: Dictionary = ENTITLEMENTS
        .map(|key| (key.to_owned(), Value::from(true)))
        .into_iter()
        .collect();
    let file = tempfile::NamedTempFile::new()?;
    Value::Dictionary(entitlements)
        .to_file_xml(file.path())
        .map_err(|e| Error::Format(e.to_string()))?;
    let file = file
        .path()
        .to_str()
        .ok_or_else(|| io::Error::other("The path isn't valid text"))?;
    // The hardened runtime keeps other code, which could read the site's login, out of the app.
    let args = [
        "--force",
        "--sign",
        "-",
        "--options",
        "runtime",
        "--entitlements",
        file,
    ];
    run("/usr/bin/codesign", &args, app)
}

// fs::copy would bring permissions, flags and extended attributes along.
fn copy_bytes(from: &Path, to: &Path, mode: u32) -> io::Result<()> {
    fs::write(to, fs::read(from)?)?;
    fs::set_permissions(to, fs::Permissions::from_mode(mode))
}

fn info_plist(record: &AppRecord, template: &Template) -> Dictionary {
    let version = template.version.as_str();
    let bundle_id = record.id.bundle_id();
    let mut info: Dictionary = [
        ("CFBundleIdentifier", bundle_id.as_str()),
        ("CFBundleName", &record.name),
        ("CFBundleDisplayName", &record.name),
        ("CFBundleExecutable", EXECUTABLE),
        ("CFBundleIconFile", ICON),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        (VERSION, version),
        ("CFBundleVersion", version),
        ("LSMinimumSystemVersion", "13.0"),
        (
            "NSCameraUsageDescription",
            "This site wants to use your camera.",
        ),
        (
            "NSMicrophoneUsageDescription",
            "This site wants to use your microphone.",
        ),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), Value::from(value)))
    .collect();
    info.insert("NSHighResolutionCapable".to_owned(), true.into());
    info.insert(FORMAT_KEY.to_owned(), FORMAT.into());
    if let Some(hash) = &template.hash {
        info.insert(RUNTIME_HASH.to_owned(), hash.as_str().into());
    }
    // Lets the sites load over plain http, without relaxing anything for the app itself.
    let mut transport = Dictionary::new();
    transport.insert("NSAllowsArbitraryLoadsInWebContent".to_owned(), true.into());
    info.insert("NSAppTransportSecurity".to_owned(), transport.into());
    if let Some(set) = icon_set(&record.icon, template.macos) {
        info.insert(ICON_SET.to_owned(), set.into());
    }
    info
}

fn run(tool: &str, args: &[&str], app: &Path) -> Result<(), Error> {
    let output = Command::new(tool).args(args).arg(app).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(Error::Tool {
        name: tool.rsplit('/').next().unwrap_or(tool).to_owned(),
        output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Rename {
    Plain,
    Exclusive,
    Swap,
}

fn rename(from: &Path, to: &Path, mode: Rename) -> io::Result<()> {
    let flags = match mode {
        Rename::Plain => return fs::rename(from, to),
        Rename::Exclusive => libc::RENAME_EXCL,
        Rename::Swap => libc::RENAME_SWAP,
    };
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both pointers come from CStrings that live until the call returns.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// Every step leaves a working app behind: the new one arrives before the old one leaves,
// and is listed before it arrives.
fn place(
    staging: &Path,
    target: &Path,
    record: &AppRecord,
    paths: &Paths,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    let id = &record.id;
    let original = original(id, Some(&record.name), paths);
    let taken = exists(target)?;
    if taken
        && !original
            .as_ref()
            .is_some_and(|(_, old)| is_bundle(target, *old, id))
    {
        return Err(Error::NameTaken(target.to_owned()));
    }

    if let Some((app, old)) = &original {
        let before = listed(id, paths);
        list(id, paths, &[*old])?;
        match refill(staging, app, target, *old, taken, id, &rename) {
            Ok(true) => return Ok(()),
            result @ (Ok(false) | Err(Error::NameTaken(_))) => {
                let _ = list(id, paths, &before);
                result?;
            }
            // Only the number still finds the app if it couldn't get its old name back.
            Err(e) => return Err(e),
        }
    }

    let new = inode(&staging.join(BUILD))?;
    let mut inodes: Vec<_> = original.iter().map(|(_, old)| *old).collect();
    inodes.push(new);
    let before = listed(id, paths);
    list(id, paths, &inodes)?;

    let result = match original {
        Some((app, old)) if taken => replace(staging, &app, target, old, id, rename),
        original => move_in(staging, target, original, id, rename),
    };
    // Failing to tidy the list is harmless, as the numbers left in it name nothing.
    match &result {
        Ok(()) => {
            let _ = list(id, paths, &[new]);
        }
        Err(_) if !inode(target).is_ok_and(|found| found == new) => {
            let _ = list(id, paths, &before);
        }
        Err(_) => {}
    }
    result
}

// Gives the app that is there its new name and contents. The Dock and aliases know an app by its
// folder, so that has to stay the same one. Says false, with everything as it was, if this can't be
// done and a new folder has to take its place.
fn refill(
    staging: &Path,
    app: &Path,
    target: &Path,
    old: u64,
    taken: bool,
    id: &AppId,
    rename: &impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<bool, Error> {
    let (build, out) = (staging.join(BUILD), staging.join(OUT));
    let (new, current) = (out.join("Contents"), target.join("Contents"));
    let ours = inode(&build.join("Contents"))?;
    let moves = app.file_name() != target.file_name();
    // A name that differs only in case or composition is there already.
    let mode = if taken {
        Rename::Plain
    } else {
        Rename::Exclusive
    };
    let undo = || -> Result<bool, Error> {
        if moves {
            rename(target, app, mode).map_err(|e| {
                io::Error::other(format!(
                    "{} is now called {} and couldn't get its name back ({e})",
                    app.display(),
                    target.display()
                ))
            })?;
        }
        Ok(false)
    };

    if moves && let Err(e) = rename(app, target, mode) {
        return match e.kind() {
            ErrorKind::AlreadyExists => Err(Error::NameTaken(target.to_owned())),
            _ => Ok(false),
        };
    }
    if !is_bundle(target, old, id) {
        return undo();
    }
    // The old contents must not end up under the name that cleanup deletes.
    if rename(&build, &out, Rename::Plain).is_err() {
        return undo();
    }
    if rename(&new, &current, Rename::Swap).is_ok() {
        if is_bundle(target, old, id) && has_bundle_id(&out, id) {
            clear_around(target, ours);
            return remove(&out, target).map(|()| true);
        }
        rename(&new, &current, Rename::Swap).map_err(|e| stranded(target, &out, e))?;
        // Only our build may go back under the name that cleanup deletes.
        if !inode(&new).is_ok_and(|found| found == ours) {
            return Err(appeared(target, &out).into());
        }
    }
    let _ = rename(&out, &build, Rename::Plain);
    undo()
}

fn replace(
    staging: &Path,
    app: &Path,
    target: &Path,
    old: u64,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    let (build, out) = (staging.join(BUILD), staging.join(OUT));
    let new = inode(&build)?;
    // The old bundle must not end up under the name that cleanup deletes.
    rename(&build, &out, Rename::Plain)?;
    if let Err(e) = rename(&out, target, Rename::Swap) {
        let _ = rename(&out, &build, Rename::Plain);
        return Err(e.into());
    }
    if !is_bundle(&out, old, id) {
        rename(&out, target, Rename::Swap).map_err(|e| stranded(target, &out, e))?;
        // Only our build may go back under the name that cleanup deletes.
        if !inode(&out).is_ok_and(|found| found == new) {
            return Err(appeared(target, &out).into());
        }
        let _ = rename(&out, &build, Rename::Plain);
        return Err(Error::NameTaken(target.to_owned()));
    }
    let removed = remove(&out, target);
    // The swap kept the old entry's name, which may differ in case or composition.
    if app.file_name() != target.file_name()
        && let Err(source) = rename(app, target, Rename::Plain)
    {
        let leftover = match removed {
            Err(Error::NotRemoved {
                leftover, source, ..
            }) => Some((leftover, source)),
            _ => None,
        };
        return Err(Error::NotRenamed {
            target: target.to_owned(),
            source,
            leftover,
        });
    }
    removed
}

fn move_in(
    staging: &Path,
    target: &Path,
    original: Option<(PathBuf, u64)>,
    id: &AppId,
    rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
) -> Result<(), Error> {
    rename(&staging.join(BUILD), target, Rename::Exclusive).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => Error::NameTaken(target.to_owned()),
        _ => e.into(),
    })?;
    let Some((app, old)) = original else {
        return Ok(());
    };
    let out = staging.join(OUT);
    match rename(&app, &out, Rename::Exclusive) {
        Ok(()) if is_bundle(&out, old, id) => remove(&out, target),
        Ok(()) => rename(&out, &app, Rename::Exclusive).map_err(|e| stranded(&app, &out, e).into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::NotRemoved {
            app: target.to_owned(),
            leftover: app,
            source,
        }),
    }
}

fn remove(old: &Path, app: &Path) -> Result<(), Error> {
    fs::remove_dir_all(old).map_err(|source| Error::NotRemoved {
        app: app.to_owned(),
        leftover: old.to_owned(),
        source,
    })
}

fn appeared(at: &Path, kept: &Path) -> io::Error {
    io::Error::other(format!(
        "Something else appeared at {} during the update. It is kept at {}",
        at.display(),
        kept.display()
    ))
}

// An icon pasted in Finder would hide the app's own, and spoils its signature.
fn clear_around(app: &Path, contents: u64) {
    let _ = run("/usr/bin/xattr", &["-c"], app);
    let entries: Vec<_> = fs::read_dir(app).into_iter().flatten().flatten().collect();
    // Told by its number, as the disk may spell its name another way.
    if !entries.iter().any(|entry| entry.ino() == contents) {
        return;
    }
    for entry in entries.iter().filter(|entry| entry.ino() != contents) {
        let _ = match entry.file_type() {
            Ok(kind) if kind.is_dir() => fs::remove_dir_all(entry.path()),
            _ => fs::remove_file(entry.path()),
        };
    }
}

fn stranded(from: &Path, now: &Path, cause: io::Error) -> io::Error {
    io::Error::other(format!(
        "Something else was at {} and couldn't be put back ({cause}). It is now at {}",
        from.display(),
        now.display()
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Setup {
        _dir: tempfile::TempDir,
        paths: Paths,
        staging: PathBuf,
        id: AppId,
    }

    impl Setup {
        fn path(&self, name: &str) -> PathBuf {
            self.paths.apps.join(name)
        }

        fn place(
            &self,
            name: &str,
            rename: impl Fn(&Path, &Path, Rename) -> io::Result<()>,
        ) -> Result<(), Error> {
            place(
                &self.staging,
                &self.path(name),
                &self.record(name.strip_suffix(".app").unwrap()),
                &self.paths,
                rename,
            )
        }

        fn apps(&self) -> Vec<(String, String)> {
            let mut apps: Vec<_> = fs::read_dir(&self.paths.apps)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "app"))
                .map(|p| {
                    let name = p.file_name().unwrap().to_str().unwrap().to_owned();
                    (name, marker(&p))
                })
                .collect();
            apps.sort();
            apps
        }

        fn record(&self, name: &str) -> AppRecord {
            let url = "https://mail.google.com/".parse().unwrap();
            let mut record = AppRecord::new(name, url, IconSource::Preset("gmail".into())).unwrap();
            record.id = self.id.clone();
            record
        }

        // No app has this name, so only the list can make one count as installed.
        fn found(&self) -> Option<String> {
            find_installed(&self.record("Nobody"), &self.paths).map(|app| marker(&app))
        }

        // Fails the test if any step leaves no app that counts as installed.
        fn checked(&self, from: &Path, to: &Path, mode: Rename) -> io::Result<()> {
            let result = rename(from, to, mode);
            assert!(self.found().is_some(), "no app after {mode:?}");
            result
        }
    }

    fn app(path: &Path, bundle_id: &str, marker: &str) {
        fs::create_dir_all(path.join("Contents")).unwrap();
        let mut info = Dictionary::new();
        info.insert("CFBundleIdentifier".into(), bundle_id.into());
        Value::Dictionary(info)
            .to_file_xml(path.join("Contents/Info.plist"))
            .unwrap();
        fs::write(path.join("Contents/marker"), marker).unwrap();
    }

    fn marker(app: &Path) -> String {
        fs::read_to_string(app.join("Contents/marker")).unwrap_or_default()
    }

    fn setup(old: &str) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        };
        let staging = paths.apps.join(".islnd-staging");
        let id = AppId::random();
        app(&staging.join(BUILD), &id.bundle_id(), "new");
        app(&paths.apps.join(old), &id.bundle_id(), "old");
        let ino = inode(&paths.apps.join(old)).unwrap();
        list(&id, &paths, &[ino]).unwrap();
        Setup {
            _dir: dir,
            paths,
            staging,
            id,
        }
    }

    fn owned(apps: &[(&str, &str)]) -> Vec<(String, String)> {
        apps.iter()
            .map(|(name, marker)| (name.to_string(), marker.to_string()))
            .collect()
    }

    fn denied() -> io::Error {
        io::Error::from(ErrorKind::PermissionDenied)
    }

    fn replace_with_foreign(path: &Path) {
        fs::remove_dir_all(path).unwrap();
        app(path, "com.example.mail", "foreign");
    }

    #[test]
    fn exclusive_rename_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        let error = rename(&from, &to, Rename::Exclusive).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert!(from.exists());
    }

    #[test]
    fn swap_exchanges_two_folders() {
        let s = setup("Mail.app");
        rename(&s.staging.join(BUILD), &s.path("Mail.app"), Rename::Swap).unwrap();
        assert_eq!(marker(&s.path("Mail.app")), "new");
        assert_eq!(marker(&s.staging.join(BUILD)), "old");
    }

    #[test]
    fn every_step_leaves_an_installed_app_and_the_list_ends_with_one() {
        for (old, new) in [
            ("Mail.app", "Mail.app"),
            ("Mail.app", "Work.app"),
            ("gmail.app", "Gmail.app"),
        ] {
            let s = setup(old);
            s.place(new, |f, t, m| s.checked(f, t, m)).unwrap();
            assert_eq!(s.apps(), owned(&[(new, "new")]));
            assert_eq!(listed(&s.id, &s.paths), [inode(&s.path(new)).unwrap()]);
            assert!(!s.staging.join(OUT).exists());
        }
    }

    #[test]
    fn the_new_app_is_listed_after_the_old_one_before_it_is_placed() {
        let s = setup("Mail.app");
        let old = inode(&s.path("Mail.app")).unwrap();
        let new = inode(&s.staging.join(BUILD)).unwrap();
        let placed = Cell::new(false);
        let _ = s.place("Work.app", |f, _, _| {
            if f.ends_with(BUILD) {
                placed.set(true);
                assert_eq!(listed(&s.id, &s.paths), [old, new]);
            }
            Err(denied())
        });
        assert!(placed.get());
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn a_failed_change_of_case_leaves_the_new_app_and_says_so() {
        let s = setup("gmail.app");
        let old = s.path("gmail.app");
        let error = s
            .place("Gmail.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .unwrap_err();
        assert!(error.to_string().contains("Gmail.app"), "{error}");
        assert_eq!(s.apps(), owned(&[("gmail.app", "new")]));
        assert_eq!(s.found(), Some("new".into()));
        assert!(!s.staging.join(OUT).exists());
    }

    #[test]
    fn something_appearing_at_a_new_name_is_not_overwritten() {
        let s = setup("Mail.app");
        let target = s.path("Work.app");
        let error = s
            .place("Work.app", |f, t, m| {
                if t == target {
                    fs::create_dir(t).unwrap();
                }
                s.checked(f, t, m)
            })
            .unwrap_err();
        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn an_app_keeps_its_folder_unless_its_contents_cannot_be_swapped() {
        for (old, new) in [
            ("Mail.app", "Mail.app"),
            ("Mail.app", "Work.app"),
            ("gmail.app", "Gmail.app"),
        ] {
            for refused in [false, true] {
                let s = setup(old);
                let folder = inode(&s.path(old)).unwrap();
                s.place(new, |f, t, m| {
                    if refused && f.ends_with("Contents") {
                        return Err(denied());
                    }
                    s.checked(f, t, m)
                })
                .unwrap();
                assert_eq!(s.apps(), owned(&[(new, "new")]));
                let now = inode(&s.path(new)).unwrap();
                assert_eq!(now == folder, !refused, "{old} to {new}");
                assert_eq!(listed(&s.id, &s.paths), [now]);
                assert!(!s.staging.join(OUT).exists());
            }
        }
    }

    #[test]
    fn contents_that_went_into_a_foreign_app_are_taken_out_again() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let target = s.path(name);
            let turned = Cell::new(false);
            let result = s.place(name, |f, t, m| {
                if f.ends_with("Contents") && !turned.replace(true) {
                    replace_with_foreign(&target);
                }
                rename(f, t, m)
            });
            assert!(turned.get());
            let foreign = ("Mail.app", "foreign");
            if name == "Mail.app" {
                assert!(matches!(result, Err(Error::NameTaken(_))), "{result:?}");
                assert_eq!(s.apps(), owned(&[foreign]));
            } else {
                assert!(result.is_ok(), "{result:?}");
                assert_eq!(s.apps(), owned(&[foreign, ("Work.app", "new")]));
            }
        }
    }

    #[test]
    fn an_app_that_cannot_get_its_name_back_is_still_found() {
        let s = setup("Mail.app");
        fs::remove_file(list_file(&s.id, &s.paths)).unwrap();
        let target = s.path("Work.app");
        let error = place(
            &s.staging,
            &target,
            &s.record("Mail"),
            &s.paths,
            |f, t, m| {
                if f.ends_with("Contents") || f == target {
                    Err(denied())
                } else {
                    rename(f, t, m)
                }
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("Work.app"), "{error}");
        assert_eq!(s.apps(), owned(&[("Work.app", "old")]));
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn foreign_contents_that_come_back_are_kept_and_not_installed() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let target = s.path(name);
            let swaps = Cell::new(0);
            let error = s
                .place(name, |f, t, m| {
                    if f.ends_with("Contents") {
                        replace_with_foreign(&target);
                        if swaps.replace(swaps.get() + 1) > 0 {
                            fs::write(target.join("Contents/marker"), "later").unwrap();
                        }
                    }
                    rename(f, t, m)
                })
                .unwrap_err();
            let held = s.staging.join(OUT);
            assert!(
                error.to_string().contains(held.to_str().unwrap()),
                "{error}"
            );
            discard(&s.staging);
            assert_eq!(marker(&held), "later");
        }
    }

    #[test]
    fn contents_spelled_another_way_are_not_cleared_away() {
        let s = setup("Mail.app");
        let app = s.path("Mail.app");
        fs::rename(app.join("Contents"), app.join("contents")).unwrap();
        fs::write(app.join("other"), "").unwrap();
        s.place("Mail.app", rename).unwrap();
        assert_eq!(s.found(), Some("new".into()));
        assert_eq!(fs::read_dir(&app).unwrap().count(), 1);
    }

    #[test]
    fn nothing_is_cleared_away_around_contents_that_are_not_ours() {
        let s = setup("Mail.app");
        let app = s.path("Mail.app");
        fs::write(app.join("other"), "").unwrap();
        clear_around(&app, 0);
        assert_eq!(fs::read_dir(&app).unwrap().count(), 2);
    }

    #[test]
    fn a_folder_that_appears_at_the_new_name_is_not_replaced() {
        let s = setup("Mail.app");
        let target = s.path("Work.app");
        let error = s
            .place("Work.app", |f, t, m| {
                if t == target && !target.exists() {
                    fs::create_dir(&target).unwrap();
                }
                rename(f, t, m)
            })
            .unwrap_err();
        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        assert_eq!(s.found(), Some("old".into()));
    }

    #[test]
    fn a_foreign_app_swapped_out_is_swapped_back() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let error = s
            .place("Mail.app", |f, t, m| {
                if f.ends_with("Contents") {
                    return Err(denied());
                }
                if m == Rename::Swap && marker(t) == "old" {
                    replace_with_foreign(t);
                }
                rename(f, t, m)
            })
            .unwrap_err();
        assert!(matches!(error, Error::NameTaken(_)), "{error}");
        assert_eq!(marker(&target), "foreign");
        assert_eq!(marker(&s.staging.join(BUILD)), "new");
    }

    #[test]
    fn a_foreign_app_that_cannot_be_swapped_back_is_kept_and_reported() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let swaps = Cell::new(0);
        let error = s
            .place("Mail.app", |f, t, m| {
                if m == Rename::Swap {
                    if swaps.replace(swaps.get() + 1) > 0 {
                        return Err(denied());
                    }
                    replace_with_foreign(&target);
                }
                rename(f, t, m)
            })
            .unwrap_err();
        let held = s.staging.join(OUT);
        assert!(
            error.to_string().contains(held.to_str().unwrap()),
            "{error}"
        );
        discard(&s.staging);
        assert_eq!(marker(&held), "foreign");
    }

    #[test]
    fn an_old_app_replaced_before_its_removal_is_not_removed() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        s.place("Work.app", |f, t, m| {
            if f == old {
                replace_with_foreign(f);
            }
            rename(f, t, m)
        })
        .unwrap();
        assert_eq!(
            s.apps(),
            owned(&[("Mail.app", "foreign"), ("Work.app", "new")])
        );
    }

    #[test]
    fn an_old_app_that_is_no_longer_ours_is_not_removed() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        s.place("Work.app", |f, t, m| {
            if f == old {
                let mut info = Dictionary::new();
                info.insert("CFBundleIdentifier".into(), "com.example.mail".into());
                Value::Dictionary(info)
                    .to_file_xml(f.join("Contents/Info.plist"))
                    .unwrap();
            }
            rename(f, t, m)
        })
        .unwrap();
        assert_eq!(s.apps(), owned(&[("Mail.app", "old"), ("Work.app", "new")]));
    }

    #[test]
    fn a_child_on_another_volume_is_skipped() {
        let s = setup("Mail.app");
        let device = fs::metadata(&s.paths.apps).unwrap().dev();
        assert_eq!(bundles(&s.paths.apps, device, &s.id).len(), 1);
        assert_eq!(bundles(&s.paths.apps, device + 1, &s.id), []);
    }

    #[test]
    fn an_old_app_that_cannot_be_moved_is_reported_and_the_new_one_works() {
        let s = setup("Mail.app");
        let old = s.path("Mail.app");
        let error = s
            .place("Work.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    s.checked(f, t, m)
                }
            })
            .unwrap_err();
        assert!(
            matches!(&error, Error::NotRemoved { leftover, .. } if *leftover == old),
            "{error}"
        );
        assert_eq!(s.apps(), owned(&[("Mail.app", "old"), ("Work.app", "new")]));
        assert_eq!(s.found(), Some("new".into()));
    }

    #[test]
    fn a_failed_placement_restores_the_list() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let old = inode(&s.path("Mail.app")).unwrap();
            s.place(name, |f, t, m| match m {
                Rename::Plain => rename(f, t, m),
                _ => Err(denied()),
            })
            .unwrap_err();
            assert_eq!(listed(&s.id, &s.paths), [old]);
        }
    }

    #[test]
    fn something_else_swapped_back_out_is_not_taken_for_the_build() {
        let s = setup("Mail.app");
        let target = s.path("Mail.app");
        let swaps = Cell::new(0);
        let error = s
            .place("Mail.app", |f, t, m| {
                if m == Rename::Swap {
                    replace_with_foreign(&target);
                    if swaps.replace(swaps.get() + 1) > 0 {
                        fs::write(target.join("Contents/marker"), "later").unwrap();
                    }
                }
                rename(f, t, m)
            })
            .unwrap_err();
        let held = s.staging.join(OUT);
        assert!(
            error.to_string().contains(held.to_str().unwrap()),
            "{error}"
        );
        assert!(!s.staging.join(BUILD).exists());
        discard(&s.staging);
        assert_eq!(marker(&held), "later");
    }

    #[test]
    fn a_failed_change_of_case_and_a_failed_removal_are_both_reported() {
        let s = setup("gmail.app");
        let old = s.path("gmail.app");
        let locked = old.join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("file"), "").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
        let error = s
            .place("Gmail.app", |f, t, m| {
                if f == old {
                    Err(denied())
                } else {
                    rename(f, t, m)
                }
            })
            .unwrap_err()
            .to_string();
        let held = s.staging.join(OUT);
        fs::set_permissions(held.join("locked"), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(error.contains("Gmail.app"), "{error}");
        assert!(error.contains(held.to_str().unwrap()), "{error}");
    }

    #[test]
    fn taking_back_an_app_that_is_not_there_to_remove_is_not_a_success() {
        for case in ["something else there", "nothing there", "no list"] {
            let s = setup("Mail.app");
            let target = s.path("Mail.app");
            match case {
                "something else there" => replace_with_foreign(&target),
                "nothing there" => fs::remove_dir_all(&target).unwrap(),
                _ => fs::remove_file(list_file(&s.id, &s.paths)).unwrap(),
            }
            let before = listed(&s.id, &s.paths);
            let result = take_back(&s.record("Mail"), &s.paths);
            assert!(result.is_err(), "{case}");
            assert_eq!(listed(&s.id, &s.paths), before, "{case}");
            if case == "something else there" {
                assert_eq!(marker(&target), "foreign");
            }
        }
    }

    #[test]
    fn a_disk_without_these_calls_is_left_alone() {
        for name in ["Mail.app", "Work.app"] {
            let s = setup("Mail.app");
            let error = s
                .place(name, |f, t, m| match m {
                    Rename::Plain => rename(f, t, m),
                    _ => Err(io::Error::from_raw_os_error(libc::ENOTSUP)),
                })
                .unwrap_err();
            assert!(matches!(error, Error::Io(_)), "{error}");
            assert_eq!(s.apps(), owned(&[("Mail.app", "old")]));
            assert_eq!(s.found(), Some("old".into()));
            discard(&s.staging);
            assert!(!s.staging.exists());
        }
    }
}
