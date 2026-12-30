//! Has pages start with the script that rejects cookie banners. It runs in a world of its own, so a
//! page can neither see it nor call it, and it never sends us anything.

use std::cell::{Cell, OnceCell};

use islnd_core::{AppRecord, SIGN_IN};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_foundation::{NSString, ns_string};
use objc2_web_kit::{WKContentWorld, WKUserScript, WKUserScriptInjectionTime};

use crate::pages;

// SAFETY, for the calls to the web engine: its views, frames and actions never leave the main
// thread, as their types make sure, and every argument is alive and of the kind the method takes.

// Made by packages/cookies/scripts/build.mjs.
const PAGE_RULES: &str = include_str!("../cookies/page-rules.js");
const FRAME_RULES: &str = include_str!("../cookies/frame-rules.js");
const SCRIPT: &str = include_str!("../cookies/reject.js");
const PLACES: &str = "\"__SIGN_IN__\"";

type Scripts = [Retained<WKUserScript>; 2];

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static SCRIPTS: OnceCell<Scripts> = const { OnceCell::new() };
}

pub fn start(record: &AppRecord) {
    ON.set(record.reject_cookies);
}

/// What a new page has to start with, in this order. Nothing while the switch is off.
pub fn scripts(mtm: MainThreadMarker) -> Vec<Retained<WKUserScript>> {
    if !ON.get() {
        return Vec::new();
    }
    SCRIPTS.with(|scripts| scripts.get_or_init(|| make(mtm)).to_vec())
}

/// Follows the person's setting, from the next load of each page on.
pub fn switch(record: &AppRecord) {
    if ON.replace(record.reject_cookies) == record.reject_cookies {
        return;
    }
    let mtm = MainThreadMarker::new().expect("settings are applied on the main thread");
    let ours = scripts(mtm);
    pages::change_scripts(|scripts| {
        scripts.retain(|script| !pages::starts_with(script, notice(FRAME_RULES)));
        scripts.extend_from_slice(&ours);
    });
}

/// What both parts begin with, and nothing else does.
fn notice(script: &str) -> &str {
    script.split("globalThis").next().unwrap_or_default()
}

fn make(mtm: MainThreadMarker) -> Scripts {
    // Only pages get the many rules, as a site can hold dozens of frames.
    [(PAGE_RULES, true), (&for_all(), false)].map(|(source, only_pages)| unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(source),
            WKUserScriptInjectionTime::AtDocumentEnd,
            only_pages,
            &WKContentWorld::worldWithName(ns_string!("islnd-cookies"), mtm),
        )
    })
}

fn for_all() -> String {
    let places: Vec<_> = SIGN_IN
        .iter()
        .map(|place| format!("\"{}\"", place.name()))
        .collect();
    let script = SCRIPT.replacen(PLACES, &places.join(","), 1);
    format!("{FRAME_RULES}{script}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_knows_where_people_sign_in() {
        assert_eq!(SCRIPT.matches(PLACES).count(), 1);
        let script = for_all();
        assert!(script.contains(r#"signInPlaces = ["accounts.google.com","#));
        assert!(script.contains(r#""github.com/login""#));
        for place in SIGN_IN {
            let name = place.name();
            assert!(!name.contains(['"', '\\']) && name.is_ascii(), "{name}");
        }
    }

    #[test]
    fn both_parts_are_told_apart_from_other_scripts_and_kept_small_by_the_web_engine() {
        assert_eq!(notice(PAGE_RULES), notice(FRAME_RULES));
        assert!(notice(FRAME_RULES).contains("Autoconsent"));
        assert!(PAGE_RULES.is_ascii() && for_all().is_ascii());
    }
}
