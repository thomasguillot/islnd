use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use block2::DynBlock;
use islnd_core::free_name;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSArray, NSData, NSError, NSHTTPURLResponse, NSString, NSURL, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};
use serde::Serialize;

use crate::{
    input::{self, Use},
    later::later,
    questions::{self, Question},
    site,
};

const SHOWN_FOR: Duration = Duration::from_secs(10);
const WAITING_LIMIT: usize = 100;

/// What the top row says about the latest download.
#[derive(Serialize)]
pub struct Line {
    pub id: u32,
    pub name: String,
    pub state: &'static str,
}

enum State {
    Asked,
    Loading(Landing),
    Saved(PathBuf, Instant),
    Failed(Instant),
}

struct Item {
    id: u32,
    name: String,
    download: Option<Retained<WKDownload>>,
    state: State,
}

type Waiting = Vec<Box<dyn FnOnce(bool)>>;

enum Verdict {
    Asking(Waiting),
    Given(bool),
}

#[derive(Default)]
struct Downloads {
    delegate: Option<Retained<Delegate>>,
    items: Vec<Item>,
    next: u32,
    verdicts: HashMap<String, Verdict>,
}

thread_local! {
    static DOWNLOADS: RefCell<Downloads> = RefCell::default();
}

/// Lets a page have one download for each click or key press. For more it needs a yes, which is
/// asked for once per site.
pub fn allow(site: u32, host: Option<String>, decide: impl FnOnce(bool) + 'static) {
    if input::take(site, Use::Download).is_some() {
        return decide(true);
    }
    let key = host.clone().unwrap_or_else(|| format!("#{site}"));
    let mut decide: Option<Box<dyn FnOnce(bool)>> = Some(Box::new(decide));
    let given = DOWNLOADS.with_borrow_mut(|all| match all.verdicts.get_mut(&key) {
        Some(Verdict::Given(yes)) => Some(*yes),
        Some(Verdict::Asking(waiting)) if waiting.len() >= WAITING_LIMIT => Some(false),
        Some(Verdict::Asking(waiting)) => {
            waiting.extend(decide.take());
            Some(false)
        }
        None => {
            let waiting = decide.take().into_iter().collect();
            all.verdicts.insert(key.clone(), Verdict::Asking(waiting));
            None
        }
    });
    if let Some(yes) = given {
        if let Some(decide) = decide {
            decide(yes);
        }
        return;
    }
    let question = Question {
        title: format!(
            "Allow {} to download several files?",
            host.as_deref().unwrap_or("an embedded page")
        ),
        buttons: ["Don't Allow", "Allow"],
        careful: true,
        ..Question::default()
    };
    questions::ask(site, question, move |answer| {
        let yes = answer.button == Some(1);
        let asked = DOWNLOADS.with_borrow_mut(|all| {
            let asked = all.verdicts.remove(&key);
            if answer.button.is_some() {
                all.verdicts.insert(key, Verdict::Given(yes));
            }
            asked
        });
        if let Some(Verdict::Asking(waiting)) = asked {
            for decide in waiting {
                decide(yes);
            }
        }
    });
}

pub fn follow(download: &WKDownload) {
    let mtm = MainThreadMarker::from(download);
    DOWNLOADS.with_borrow_mut(|all| {
        let delegate = all.delegate.get_or_insert_with(|| {
            let delegate = Delegate::alloc(mtm).set_ivars(());
            unsafe { msg_send![super(delegate), init] }
        });
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&**delegate))) };
        all.next += 1;
        all.items.push(Item {
            id: all.next,
            name: String::new(),
            download: Some(retained(download)),
            state: State::Asked,
        });
    });
}

pub fn line() -> Option<Line> {
    DOWNLOADS.with_borrow(|all| {
        let recent = |at: &Instant| at.elapsed() < SHOWN_FOR;
        let done = all.items.iter().filter_map(|item| match &item.state {
            State::Saved(_, at) if recent(at) => Some((*at, item, "saved")),
            State::Failed(at) if recent(at) => Some((*at, item, "failed")),
            _ => None,
        });
        let done = done.max_by_key(|(at, ..)| *at);
        let (item, state) = done.map(|(_, item, state)| (item, state)).or_else(|| {
            let mut items = all.items.iter().rev();
            let loading = items.find(|item| matches!(item.state, State::Loading(_)));
            loading.map(|item| (item, "loading"))
        })?;
        Some(Line {
            id: item.id,
            name: item.name.clone(),
            state,
        })
    })
}

pub fn show(id: u32) {
    let path = DOWNLOADS.with_borrow(|all| {
        all.items.iter().find_map(|item| match &item.state {
            State::Saved(path, _) if item.id == id => Some(path.clone()),
            _ => None,
        })
    });
    let Some(path) = path else { return };
    let url = file_url(&path);
    #[cfg(debug_assertions)]
    if crate::check::intercepted(&url) {
        return;
    }
    let urls = NSArray::from_retained_slice(&[url]);
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
}

/// Removes what unfinished downloads left, before the app quits.
pub fn abandon() {
    let items = DOWNLOADS.with_borrow_mut(|all| std::mem::take(&mut all.items));
    for item in items {
        if let State::Loading(landing) = item.state {
            landing.discard();
        }
    }
}

fn folder() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("ISLND_DOWNLOADS") {
        return folder.into();
    }
    std::env::home_dir().unwrap_or_default().join("Downloads")
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndDownloadDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl WKDownloadDelegate for Delegate {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide(
            &self,
            download: &WKDownload,
            response: &NSURLResponse,
            suggested: &NSString,
            handler: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let refused = response
                .downcast_ref::<NSHTTPURLResponse>()
                .is_some_and(|response| response.statusCode() >= 400);
            let file = begin(download, &suggested.to_string(), refused);
            let given = file.is_some();
            let url = file.map(|file| file_url(&file));
            let url = url
                .as_ref()
                .map_or(std::ptr::null_mut(), |url| Retained::as_ptr(url).cast_mut());
            handler.call((url,));
            if given {
                site::push_row();
            } else {
                end(download, false);
            }
        }

        #[unsafe(method(downloadDidFinish:))]
        fn finished(&self, download: &WKDownload) {
            end(download, true);
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn failed(&self, download: &WKDownload, _error: &NSError, _resume: Option<&NSData>) {
            end(download, false);
        }
    }
);

fn begin(download: &WKDownload, suggested: &str, refused: bool) -> Option<PathBuf> {
    DOWNLOADS.with_borrow_mut(|all| {
        let folder = folder();
        let taken = all.taken();
        let item = all.item(download)?;
        let target = free_name(&folder, suggested, &taken);
        item.name = name(&target);
        if refused {
            return None;
        }
        match Landing::reserve(&folder, target, &taken) {
            Ok(landing) => {
                let file = landing.file();
                item.state = State::Loading(landing);
                Some(file)
            }
            Err(e) => {
                eprintln!("can't download to {}: {e}", folder.display());
                None
            }
        }
    })
}

fn end(download: &WKDownload, complete: bool) {
    let agent = site::app_name();
    DOWNLOADS.with_borrow_mut(|all| {
        let taken = all.taken();
        let Some(item) = all.item(download) else {
            return;
        };
        item.download = None;
        let now = Instant::now();
        item.state = match std::mem::replace(&mut item.state, State::Failed(now)) {
            State::Loading(landing) if complete => {
                match landing.settle(&taken, |file| quarantine(file, &agent)) {
                    Ok(path) => {
                        item.name = name(&path);
                        State::Saved(path, now)
                    }
                    Err(e) => {
                        eprintln!("can't keep the download: {e}");
                        State::Failed(now)
                    }
                }
            }
            State::Loading(landing) => {
                landing.discard();
                State::Failed(now)
            }
            _ => State::Failed(now),
        };
    });
    site::push_row();
    later(SHOWN_FOR.as_secs_f64() + 0.1, site::push_row);
}

impl Downloads {
    fn item(&mut self, download: &WKDownload) -> Option<&mut Item> {
        self.items
            .iter_mut()
            .find(|item| item.download.as_deref() == Some(download))
    }

    fn taken(&self) -> Vec<PathBuf> {
        let targets = self.items.iter().filter_map(|item| match &item.state {
            State::Loading(landing) => Some(landing.target.clone()),
            _ => None,
        });
        targets.collect()
    }
}

/// A download on its way to its final name. Until it is complete it sits in a folder of its
/// own, so half a file never passes for a whole one and nothing is ever overwritten.
struct Landing {
    target: PathBuf,
    folder: PathBuf,
}

impl Landing {
    fn reserve(downloads: &Path, target: PathBuf, taken: &[PathBuf]) -> io::Result<Self> {
        fs::create_dir_all(downloads)?;
        let mut taken = taken.to_vec();
        for _ in 0..100 {
            let folder = free_name(downloads, &format!("{}.download", name(&target)), &taken);
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(Self { target, folder }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => taken.push(folder),
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    fn file(&self) -> PathBuf {
        self.folder.join(name(&self.target))
    }

    fn settle(
        self,
        taken: &[PathBuf],
        mark: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let kept = mark(&self.file()).and_then(|()| self.place(taken));
        self.discard();
        kept
    }

    fn place(&self, taken: &[PathBuf]) -> io::Result<PathBuf> {
        let downloads = self.target.parent().unwrap_or(Path::new("/"));
        let others: Vec<_> = taken
            .iter()
            .filter(|path| **path != self.target)
            .cloned()
            .collect();
        for _ in 0..100 {
            let target = free_name(downloads, &name(&self.target), &others);
            match move_to_free(&self.file(), &target) {
                Ok(()) => return Ok(target),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    fn discard(&self) {
        let _ = fs::remove_file(self.file());
        let _ = fs::remove_dir(&self.folder);
    }
}

// Unlike rename(2), this fails when something is already there.
fn move_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let [from, to] = [from, to].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (from, to) = (from?, to?);
    // SAFETY: both pointers come from CStrings that live until the call returns.
    match unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Marks a file as coming from the web, as Safari does, so macOS checks it before it is first
/// opened. Foundation can do this too, but left out the app's name.
fn quarantine(file: &Path, app: &str) -> io::Result<()> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mark = format!("0083;{now:08x};{};", app.replace(';', " "));
    let path = CString::new(file.as_os_str().as_bytes())?;
    // SAFETY: the pointers live until the call returns, and the length is that of the mark.
    let failed = unsafe {
        libc::setxattr(
            path.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            mark.as_ptr().cast(),
            mark.len(),
            0,
            0,
        )
    };
    match failed {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&path.to_string_lossy()), false)
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn retained(download: &WKDownload) -> Retained<WKDownload> {
    objc2::Message::retain(download)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(downloads: &Path, suggested: &str, taken: &[PathBuf], text: &str) -> Landing {
        let target = free_name(downloads, suggested, taken);
        let landing = Landing::reserve(downloads, target, taken).unwrap();
        fs::write(landing.file(), text).unwrap();
        landing
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_gets_its_name_only_when_it_is_complete() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "report.pdf", &[], "all of it");
        assert_eq!(names(folder.path()), ["report.pdf.download"]);
        let path = landing.settle(&[], |_| Ok(())).unwrap();
        assert_eq!(names(folder.path()), ["report.pdf"]);
        assert_eq!(fs::read_to_string(path).unwrap(), "all of it");
    }

    #[test]
    fn two_at_once_with_one_name_both_survive() {
        let folder = tempfile::tempdir().unwrap();
        let first = start(folder.path(), "a.txt", &[], "first");
        let taken = [first.target.clone()];
        let second = start(folder.path(), "a.txt", &taken, "second");
        second.settle(&taken, |_| Ok(())).unwrap();
        first.settle(&[], |_| Ok(())).unwrap();
        assert_eq!(names(folder.path()), ["a 2.txt", "a.txt"]);
        let read = |name| fs::read_to_string(folder.path().join(name)).unwrap();
        assert_eq!(
            (read("a.txt"), read("a 2.txt")),
            ("first".into(), "second".into())
        );
    }

    #[test]
    fn a_file_that_turned_up_meanwhile_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "a.txt", &[], "new");
        fs::write(folder.path().join("a.txt"), "mine").unwrap();
        let path = landing.settle(&[], |_| Ok(())).unwrap();
        assert_eq!(name(&path), "a 2.txt");
        let mine = fs::read_to_string(folder.path().join("a.txt")).unwrap();
        assert_eq!(mine, "mine");
    }

    #[test]
    fn moving_never_overwrites() {
        let folder = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| folder.path().join(name));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        let error = move_to_free(&from, &to).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
    }

    #[test]
    fn a_failed_download_leaves_nothing_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("a.txt.download")).unwrap();
        fs::write(folder.path().join("a.txt.download/keep"), "mine").unwrap();
        let landing = start(folder.path(), "a.txt", &[], "half");
        landing.discard();
        assert_eq!(names(folder.path()), ["a.txt.download"]);
        assert!(folder.path().join("a.txt.download/keep").exists());
    }

    #[test]
    fn a_file_that_cannot_be_marked_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let landing = start(folder.path(), "a.txt", &[], "text");
        let refused = landing.settle(&[], |_| Err(io::ErrorKind::PermissionDenied.into()));
        assert!(refused.is_err());
        assert!(names(folder.path()).is_empty());
    }

    #[test]
    fn a_marked_file_carries_the_quarantine_flag_and_the_apps_name() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.command");
        fs::write(&file, "echo").unwrap();
        let xattr = |arguments: &[&str]| {
            let output = std::process::Command::new("/usr/bin/xattr")
                .args(arguments)
                .arg(&file)
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout).unwrap()
        };
        xattr(&["-w", "com.apple.quarantine", "0083;6b3408f0;;"]);
        quarantine(&file, "Work Mail").unwrap();
        let mark = xattr(&["-p", "com.apple.quarantine"]);
        assert!(
            mark.starts_with("0083;") && mark.trim_end().ends_with(";Work Mail;"),
            "{mark}"
        );
    }
}
