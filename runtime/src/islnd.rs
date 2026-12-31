//! islnd itself, which made this app and can change it.

use std::path::{Path, PathBuf};

use islnd_core::{AppId, ask_for_settings, log_error};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSWorkspace};
use objc2_foundation::{NSBundle, NSString, NSURL, ns_string};

use crate::{paths, text::text, window};

#[cfg(debug_assertions)]
pub fn program() -> Option<PathBuf> {
    std::env::var_os("ISLND_PROGRAM").map(PathBuf::from)
}

#[cfg(not(debug_assertions))]
pub fn program() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    installed(&["/Applications".into(), home.join("Applications")])
}

// macOS would find any app that says it is islnd, wherever it lies.
#[cfg(any(not(debug_assertions), test))]
fn installed(folders: &[PathBuf]) -> Option<PathBuf> {
    folders.iter().find_map(|folder| {
        let app = NSURL::from_directory_path(folder.join("islnd.app"))?;
        let bundle = NSBundle::bundleWithURL(&app)?;
        let id = bundle.bundleIdentifier()?;
        let program = bundle.executablePath()?;
        (*id == *ns_string!("com.thomasguillot.islnd")).then(|| text(&program).into())
    })
}

/// The app that a program lies in, at its Contents/MacOS.
fn bundle_of(program: &Path) -> Option<&Path> {
    let bundle = program.ancestors().nth(3)?;
    bundle
        .extension()
        .is_some_and(|e| e == "app")
        .then_some(bundle)
}

/// Shows this app's settings in islnd. It isn't told by a link, as any website could open one.
pub fn show_settings(mtm: MainThreadMarker) {
    let id = NSBundle::mainBundle()
        .bundleIdentifier()
        .and_then(|id| AppId::from_bundle_id(&text(&id)));
    let program = program();
    let islnd = program.as_deref().and_then(bundle_of);
    let (Some(id), Some(islnd)) = (id, islnd) else {
        return explain(
            "islnd isn't in your Applications folder.",
            "Move it back there to change this app's settings.",
            mtm,
        );
    };
    if let Err(e) = ask_for_settings(&id, &paths()) {
        log_error("can't ask islnd for the settings", &e);
    }
    // As the Finder would: islnd starts, or comes to the front.
    let opened = NSURL::from_directory_path(islnd)
        .is_some_and(|islnd| NSWorkspace::sharedWorkspace().openURL(&islnd));
    if !opened {
        explain("islnd couldn't be opened.", "Try again in a moment.", mtm);
    }
}

fn explain(title: &str, message: &str, mtm: MainThreadMarker) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    alert.addButtonWithTitle(ns_string!("OK"));
    // Otherwise a forgotten message keeps the Mac from shutting down.
    alert
        .window()
        .setPreventsApplicationTerminationWhenModal(false);
    window::activate(mtm);
    alert.runModal();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_program_belongs_to_the_app_around_it() {
        let app = Path::new("/Applications/islnd.app");
        assert_eq!(bundle_of(&app.join("Contents/MacOS/islnd")), Some(app));
        assert_eq!(bundle_of(Path::new("/usr/local/bin/islnd")), None);
    }

    #[test]
    fn only_islnd_in_an_applications_folder_is_started() {
        let dir = tempfile::tempdir().unwrap();
        let folders = ["one", "two"].map(|name| dir.path().join(name));
        let make = |folder: &PathBuf, name: &str, id: &str| {
            let inside = folder.join(name).join("Contents");
            fs::create_dir_all(inside.join("MacOS")).unwrap();
            fs::write(inside.join("MacOS/program"), "").unwrap();
            let list = format!(
                "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string>\
                 <key>CFBundleExecutable</key><string>program</string></dict></plist>"
            );
            fs::write(inside.join("Info.plist"), list).unwrap();
        };
        assert_eq!(installed(&folders), None);
        make(&folders[0], "Other.app", "com.thomasguillot.islnd");
        make(&folders[0], "islnd.app", "com.example.islnd");
        assert_eq!(installed(&folders), None);
        make(&folders[1], "islnd.app", "com.thomasguillot.islnd");
        let program = installed(&folders).expect("the right one");
        assert!(program.ends_with("two/islnd.app/Contents/MacOS/program"));
    }
}
