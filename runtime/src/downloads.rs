use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{Duration, Instant},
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
    NSArray, NSData, NSError, NSHTTPURLResponse, NSString, NSURL, NSURLResponse, NSUserDefaults,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};
use serde::Serialize;

use crate::{
    border::guarded,
    landing::{Landing, name, quarantine, remove_partial},
    later::later,
    row::push_row,
    site,
    text::text,
};

const SHOWN_FOR: Duration = Duration::from_secs(10);
/// How long the top row may ask for a finished file.
const KEPT_FOR: f64 = 300.0;
const MARK_EVERY: f64 = 0.05;
const MARK_TRIES: u32 = 100;
pub const UNFINISHED: &str = "UnfinishedDownloads";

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

#[derive(Default)]
struct Downloads {
    delegate: Option<Retained<Delegate>>,
    items: Vec<Item>,
    next: u32,
}

thread_local! {
    static DOWNLOADS: RefCell<Downloads> = RefCell::default();
}

pub fn follow(download: &WKDownload) {
    let mtm = MainThreadMarker::from(download);
    DOWNLOADS.with_borrow_mut(|all| {
        let delegate = all.delegate.get_or_insert_with(|| {
            let delegate = Delegate::alloc(mtm).set_ivars(());
            // SAFETY: the plain init of NSObject.
            unsafe { msg_send![super(delegate), init] }
        });
        // SAFETY: called on the main thread. `DOWNLOADS` keeps the delegate for as long as the app
        // runs.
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

pub fn under_way() -> usize {
    let going = |item: &&Item| matches!(item.state, State::Asked | State::Loading(_));
    DOWNLOADS.with_borrow(|all| all.items.iter().filter(going).count())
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

/// Removes what was left if the app didn't get to it the last time. The folder itself isn't
/// searched, as macOS would ask for access to it at every start.
pub fn tidy() {
    let defaults = NSUserDefaults::standardUserDefaults();
    let left = defaults.stringArrayForKey(&NSString::from_str(UNFINISHED));
    for path in left.iter().flatten() {
        remove_partial(Path::new(&path.to_string()));
    }
    defaults.removeObjectForKey(&NSString::from_str(UNFINISHED));
}

/// Removes what unfinished downloads left, before the app quits.
pub fn abandon() {
    let items = DOWNLOADS.with_borrow_mut(|all| std::mem::take(&mut all.items));
    for item in items {
        if let State::Loading(landing) = item.state {
            landing.discard();
        }
    }
    note_unfinished();
}

fn note_unfinished() {
    let paths: Vec<_> = DOWNLOADS.with_borrow(|all| {
        let loading = all.items.iter().filter_map(|item| match &item.state {
            State::Loading(landing) => Some(landing.partial.to_string_lossy()),
            _ => None,
        });
        loading.map(|path| NSString::from_str(&path)).collect()
    });
    let paths = NSArray::from_retained_slice(&paths);
    let defaults = NSUserDefaults::standardUserDefaults();
    // SAFETY: a list of texts is something the settings can hold.
    unsafe { defaults.setObject_forKey(Some(&paths), &NSString::from_str(UNFINISHED)) };
}

/// Marks the file as soon as the web engine has made it, not only when it is complete.
fn mark_early(file: PathBuf, tries: u32) {
    let loading = DOWNLOADS.with_borrow(|all| {
        all.items
            .iter()
            .any(|item| matches!(&item.state, State::Loading(landing) if landing.partial == file))
    });
    if loading && tries > 0 && quarantine(&file, &site::app_name()).is_err() {
        later(MARK_EVERY, move || mark_early(file, tries - 1));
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
    // SAFETY: NSObject has no rules for its subclasses, and this one has no Drop.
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
            let file = guarded(None, || begin(download, &text(suggested), refused));
            let given = file.is_some();
            let url = file.as_deref().map(file_url);
            let url = url
                .as_ref()
                .map_or(std::ptr::null_mut(), |url| Retained::as_ptr(url).cast_mut());
            handler.call((url,));
            guarded((), || {
                if let Some(file) = file {
                    mark_early(file, MARK_TRIES);
                }
                if given {
                    note_unfinished();
                    push_row();
                } else {
                    end(download, false);
                }
            });
        }

        #[unsafe(method(downloadDidFinish:))]
        fn finished(&self, download: &WKDownload) {
            guarded((), || end(download, true));
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn failed(&self, download: &WKDownload, _error: &NSError, _resume: Option<&NSData>) {
            guarded((), || end(download, false));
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
        match Landing::new(target) {
            Ok(landing) => {
                let file = landing.partial.clone();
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
    let id = DOWNLOADS.with_borrow_mut(|all| {
        let taken = all.taken();
        let item = all.item(download)?;
        item.download = None;
        let now = Instant::now();
        item.state = match std::mem::replace(&mut item.state, State::Failed(now)) {
            State::Loading(landing) if complete => match landing.settle(&taken, &agent) {
                Ok(path) => {
                    item.name = name(&path);
                    State::Saved(path, now)
                }
                Err(e) => {
                    eprintln!("can't keep the download: {e}");
                    State::Failed(now)
                }
            },
            State::Loading(landing) => {
                landing.discard();
                State::Failed(now)
            }
            _ => State::Failed(now),
        };
        Some(item.id)
    });
    note_unfinished();
    push_row();
    later(SHOWN_FOR.as_secs_f64() + 0.1, push_row);
    later(KEPT_FOR, move || {
        DOWNLOADS.with_borrow_mut(|all| all.items.retain(|item| Some(item.id) != id));
    });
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

fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&path.to_string_lossy()), false)
}

fn retained(download: &WKDownload) -> Retained<WKDownload> {
    objc2::Message::retain(download)
}
