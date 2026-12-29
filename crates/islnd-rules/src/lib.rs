use std::{cell::Cell, path::Path};

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::{NSError, NSString, NSURL};
pub use objc2_web_kit::WKContentRuleList;
use objc2_web_kit::WKContentRuleListStore;

type Answer = RcBlock<dyn Fn(*mut WKContentRuleList, *mut NSError)>;

/// Only on the main thread, which `then` runs on too.
pub fn compile(
    folder: &Path,
    id: &str,
    json: &str,
    then: impl FnOnce(Result<(), String>) + 'static,
) {
    let Some(store) = store(folder) else {
        return then(Err("WebKit can't use the folder".into()));
    };
    let done = answer(move |list, error| {
        then(match (list, error) {
            (Some(_), _) => Ok(()),
            (None, error) => Err(error.map_or_else(|| "unknown".into(), message)),
        });
    });
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&NSString::from_str(id)),
            Some(&NSString::from_str(json)),
            Some(&done),
        );
    }
}

/// Only on the main thread, which `then` runs on too. A file that is missing or
/// cut short gives None. WebKit doesn't notice other damage, and pages may then not load.
pub fn look_up(
    folder: &Path,
    id: &str,
    then: impl FnOnce(Option<Retained<WKContentRuleList>>) + 'static,
) {
    let Some(store) = store(folder) else {
        return then(None);
    };
    let done = answer(move |list, _| then(list));
    unsafe {
        store.lookUpContentRuleListForIdentifier_completionHandler(
            Some(&NSString::from_str(id)),
            Some(&done),
        );
    }
}

fn store(folder: &Path) -> Option<Retained<WKContentRuleListStore>> {
    let mtm = MainThreadMarker::new().expect("rules are compiled and opened on the main thread");
    let url = NSURL::from_directory_path(folder)?;
    unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }
}

fn answer(
    then: impl FnOnce(Option<Retained<WKContentRuleList>>, Option<Retained<NSError>>) + 'static,
) -> Answer {
    let then = Cell::new(Some(then));
    RcBlock::new(move |list, error| {
        if let Some(then) = then.take() {
            unsafe { then(Retained::retain(list), Retained::retain(error)) };
        }
    })
}

/// The description only gives a number, the help anchor says which rule it is.
fn message(error: Retained<NSError>) -> String {
    let help = error.helpAnchor();
    help.unwrap_or_else(|| error.localizedDescription())
        .to_string()
}
