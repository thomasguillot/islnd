use std::{
    env,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    process,
    ptr::NonNull,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
};

use block2::RcBlock;
use islnd_core::{
    Error, Running, SystemRunning, SystemTrash, Trash, safari_user_agent, safari_version,
};
use islnd_site::SiteInfo;
use objc2::{MainThreadMarker, runtime::AnyObject};
use objc2_app_kit::{
    NSAboutPanelOptionCredits, NSAboutPanelOptionVersion, NSApplication,
    NSApplicationActivationOptions, NSColor, NSEventModifierFlags, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSModalResponse, NSModalResponseOK, NSOpenPanel,
    NSRunningApplication, NSWindow, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceApplicationKey,
    NSWorkspaceDidTerminateApplicationNotification,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSMutableDictionary, NSNotification, NSString,
    NSURL, ns_string,
};
use objc2_uniform_type_identifiers::UTTypeImage;
use tauri::{AppHandle, Manager};
use url::Url;

use crate::{drawing, error::Failure, maker::System};

pub struct Mac {
    pub app: AppHandle,
    /// Set for test runs, so that nothing they delete reaches the real Trash.
    pub trash_folder: Option<PathBuf>,
}

impl Running for Mac {
    fn is_running(&self, bundle_id: &str, app: &Path) -> bool {
        SystemRunning.is_running(bundle_id, app)
    }

    fn is_running_without_bundle(&self, bundle_id: &str) -> bool {
        SystemRunning.is_running_without_bundle(bundle_id)
    }
}

impl Trash for Mac {
    fn trash(&self, path: &Path) -> Result<(), Error> {
        static TRASHED: AtomicU32 = AtomicU32::new(0);
        let Some(folder) = &self.trash_folder else {
            return SystemTrash.trash(path);
        };
        fs::create_dir_all(folder)?;
        let n = TRASHED.fetch_add(1, Ordering::Relaxed);
        Ok(fs::rename(
            path,
            folder.join(format!("{}-{n}", process::id())),
        )?)
    }
}

impl System for Mac {
    fn open(&self, app: &Path) -> bool {
        open_file(app)
    }

    fn is_open(&self, bundle_id: &str) -> bool {
        !running(bundle_id).is_empty()
    }

    fn ask_to_quit(&self, bundle_id: &str) {
        for app in running(bundle_id) {
            app.terminate();
        }
    }

    fn open_settings(&self, address: &str) -> bool {
        NSURL::URLWithString(&NSString::from_str(address))
            .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
    }

    fn look_up(&self, url: &Url, stop: &AtomicBool) -> SiteInfo {
        let agent = safari_user_agent(safari_version().as_deref());
        islnd_site::look_up(url, &agent, stop, |icon, stop| draw(&icon.bytes, stop).ok())
    }

    fn choose_picture(&self) -> Option<PathBuf> {
        let (chosen, choice) = mpsc::channel();
        let window = self.app.get_webview_window("main")?;
        let parent = window.clone();
        window
            .run_on_main_thread(move || {
                if let Ok(parent) = parent.ns_window() {
                    show_panel(parent, chosen);
                }
            })
            .ok()?;
        choice.recv().ok().flatten()
    }

    fn draw_picture(&self, picture: &[u8]) -> Result<Vec<u8>, Failure> {
        draw(picture, &AtomicBool::new(false))
    }
}

fn draw(picture: &[u8], stop: &AtomicBool) -> Result<Vec<u8>, Failure> {
    drawing::draw_picture(&env::current_exe()?, picture, stop)
}

fn running(bundle_id: &str) -> Vec<objc2::rc::Retained<NSRunningApplication>> {
    let id = NSString::from_str(bundle_id);
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&id).to_vec()
}

fn show_panel(parent: *mut c_void, chosen: mpsc::Sender<Option<PathBuf>>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // SAFETY: the pointer is the window's own NSWindow, used on the main thread.
    let Some(parent) = (unsafe { parent.cast::<NSWindow>().as_ref() }) else {
        return;
    };
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    // SAFETY: a constant that the framework provides.
    let images = unsafe { UTTypeImage };
    panel.setAllowedContentTypes(&NSArray::from_slice(&[images]));
    let opened = panel.clone();
    let done = RcBlock::new(move |response: NSModalResponse| {
        let path = (response == NSModalResponseOK)
            .then(|| opened.URL()?.path())
            .flatten()
            .map(|path| PathBuf::from(path.to_string()));
        let _ = chosen.send(path);
    });
    panel.beginSheetModalForWindow_completionHandler(parent, &done);
}

/// Calls `quit` with the bundle ID of every app that ends from now on.
pub fn watch_quits(quit: impl Fn(String) + 'static) {
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: the notification is alive for the length of this call.
        let notification = unsafe { notification.as_ref() };
        // SAFETY: a constant that the framework provides.
        let key = unsafe { NSWorkspaceApplicationKey };
        let bundle_id = notification
            .userInfo()
            .and_then(|info| info.objectForKey(key))
            .and_then(|app| app.downcast::<NSRunningApplication>().ok())
            .and_then(|app| app.bundleIdentifier());
        if let Some(bundle_id) = bundle_id {
            quit(bundle_id.to_string());
        }
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the name is the framework's own, and with no queue the block runs where the
    // notification is posted, which for these is the main thread.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidTerminateApplicationNotification),
            None,
            None,
            &block,
        );
    }
}

/// Whether "Reduce transparency" is on, which WebKit doesn't tell a page.
pub fn is_transparency_reduced() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// Calls `change` whenever one of the display settings for accessibility changes.
pub fn watch_display_settings(change: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| change());
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the name is the framework's own, and with no queue the block runs where the
    // notification is posted, which for these is the main thread.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
            None,
            &block,
        );
    }
}

/// Keeps the window where it was left, the way macOS does for its own apps.
pub fn remember_place(window: *mut c_void) {
    // SAFETY: the pointer is a live NSWindow, and this runs on the main thread.
    let Some(window) = (unsafe { window.cast::<NSWindow>().as_ref() }) else {
        return;
    };
    let name = ns_string!("main");
    window.setFrameUsingName(name);
    window.setFrameAutosaveName(name);
}

/// Opens it as the Finder would.
pub fn open_file(path: &Path) -> bool {
    path.to_str().is_some_and(|path| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        NSWorkspace::sharedWorkspace().openURL(&url)
    })
}

/// Gives an item of the menu bar a shortcut of Command with a character.
pub fn set_shortcut(title: &str, character: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(menus) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return;
    };
    let title = NSString::from_str(title);
    let item = menus
        .itemArray()
        .iter()
        .filter_map(|menu| menu.submenu())
        .find_map(|menu| menu.itemWithTitle(&title));
    if let Some(item) = item {
        item.setKeyEquivalent(&NSString::from_str(character));
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    }
}

/// The standard panel, which takes the name, version and copyright from the bundle.
pub fn show_about(credits: Option<&str>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let options = NSMutableDictionary::<NSString, AnyObject>::new();
    // Or the version is followed by the same number again, in brackets.
    // SAFETY: a constant that the framework provides, with a value of its kind.
    unsafe { options.insert(NSAboutPanelOptionVersion, ns_string!("")) };
    if let Some(credits) = credits {
        // Without a color of its own the text stays black in dark mode.
        let color = NSColor::labelColor();
        let font = NSFont::systemFontOfSize(NSFont::smallSystemFontSize());
        // SAFETY: constants that the framework provides, each with a value of its kind.
        unsafe {
            let attributes = NSDictionary::from_slices::<NSString>(
                &[NSForegroundColorAttributeName, NSFontAttributeName],
                &[color.as_ref(), font.as_ref()],
            );
            let text =
                NSAttributedString::new_with_attributes(&NSString::from_str(credits), &attributes);
            options.insert(NSAboutPanelOptionCredits, &text);
        }
    }
    // SAFETY: each value in it is of the kind that its key asks for.
    unsafe { app.orderFrontStandardAboutPanelWithOptions(&options) };
}

/// Brings the islnd that is already running to the front.
pub fn bring_forward(process: i32) {
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(process) {
        app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    }
}
