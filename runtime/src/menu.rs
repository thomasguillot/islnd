//! The menu bar.

use std::cell::{OnceCell, RefCell};

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Keys, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

use crate::actions::{self, Action};

const COMMAND: Keys = Keys::Command;
const SHIFT: Keys = Keys::Command.union(Keys::Shift);
const OPTION: Keys = Keys::Command.union(Keys::Option);

thread_local! {
    static TARGET: OnceCell<Retained<Target>> = const { OnceCell::new() };
}

struct Ivars {
    /// Each item's tag is its place in here.
    actions: RefCell<Vec<Action>>,
    new_tab: OnceCell<Retained<NSMenuItem>>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndMenuTarget"]
    #[ivars = Ivars]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(perform:))]
        fn perform(&self, item: &NSMenuItem) {
            if let Some(action) = self.action(item) {
                actions::perform(action);
            }
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate(&self, item: &NSMenuItem) -> bool {
            self.action(item).is_some_and(actions::is_available)
        }
    }
);

impl Target {
    fn action(&self, item: &NSMenuItem) -> Option<Action> {
        let index = usize::try_from(item.tag()).ok()?;
        self.ivars().actions.borrow().get(index).copied()
    }
}

/// With tabs off, the item goes and its shortcut reaches the page.
pub fn show_new_tab(shown: bool) {
    TARGET.with(|target| {
        if let Some(item) = target.get().and_then(|target| target.ivars().new_tab.get()) {
            item.setHidden(!shown);
        }
    });
}

pub fn install(name: &str, tabs_on: bool, mtm: MainThreadMarker) {
    let target = Target::alloc(mtm).set_ivars(Ivars {
        actions: RefCell::default(),
        new_tab: OnceCell::new(),
    });
    // SAFETY: the plain init of NSObject.
    let target: Retained<Target> = unsafe { msg_send![super(target), init] };
    let bar = Bar {
        menu: NSMenu::new(mtm),
        target: &target,
        mtm,
    };
    let app = NSApplication::sharedApplication(mtm);
    bar.app_menu(name, &app);
    bar.file_menu();
    bar.edit_menu();
    bar.view_menu();
    bar.history_menu();
    bar.window_menu(&app);
    app.setMainMenu(Some(&bar.menu));
    TARGET.with(|kept| {
        let _ = kept.set(target);
    });
    show_new_tab(tabs_on);
}

struct Bar<'a> {
    menu: Retained<NSMenu>,
    target: &'a Target,
    mtm: MainThreadMarker,
}

struct Menu<'a> {
    menu: Retained<NSMenu>,
    target: &'a Target,
}

impl Bar<'_> {
    fn add(&self, title: &str) -> Menu<'_> {
        let title = NSString::from_str(title);
        let item = NSMenuItem::new(self.mtm);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(self.mtm), &title);
        item.setTitle(&title);
        item.setSubmenu(Some(&menu));
        self.menu.addItem(&item);
        Menu {
            menu,
            target: self.target,
        }
    }

    fn app_menu(&self, name: &str, app: &NSApplication) {
        let menu = self.add(name);
        menu.system(
            &format!("About {name}"),
            sel!(orderFrontStandardAboutPanel:),
            "",
            COMMAND,
        );
        menu.line();
        menu.own("Settings\u{2026}", Action::Settings, ",", COMMAND);
        menu.line();
        let services = NSMenu::new(self.mtm);
        let item = menu.system("Services", sel!(submenuAction:), "", COMMAND);
        item.setSubmenu(Some(&services));
        app.setServicesMenu(Some(&services));
        menu.line();
        menu.system(&format!("Hide {name}"), sel!(hide:), "h", COMMAND);
        menu.system("Hide Others", sel!(hideOtherApplications:), "h", OPTION);
        menu.system("Show All", sel!(unhideAllApplications:), "", COMMAND);
        menu.line();
        menu.system(&format!("Quit {name}"), sel!(terminate:), "q", COMMAND);
    }

    fn file_menu(&self) {
        let menu = self.add("File");
        let new_tab = menu.own("New Tab", Action::NewTab, "t", COMMAND);
        let _ = self.target.ivars().new_tab.set(new_tab);
        menu.own("Open Address\u{2026}", Action::OpenAddress, "l", COMMAND);
        menu.line();
        menu.own("Close Tab", Action::CloseTab, "w", COMMAND);
        menu.own("Close Window", Action::CloseWindow, "w", SHIFT);
        menu.line();
        menu.own("Open in Browser", Action::OpenInBrowser, "", COMMAND);
        menu.line();
        menu.own("Print\u{2026}", Action::Print, "p", COMMAND);
    }

    fn edit_menu(&self) {
        let menu = self.add("Edit");
        menu.system("Undo", sel!(undo:), "z", COMMAND);
        menu.system("Redo", sel!(redo:), "z", SHIFT);
        menu.line();
        menu.system("Cut", sel!(cut:), "x", COMMAND);
        menu.system("Copy", sel!(copy:), "c", COMMAND);
        menu.system("Paste", sel!(paste:), "v", COMMAND);
        menu.system(
            "Paste and Match Style",
            sel!(pasteAsPlainText:),
            "v",
            SHIFT.union(Keys::Option),
        );
        menu.system("Select All", sel!(selectAll:), "a", COMMAND);
        menu.line();
        menu.own("Find\u{2026}", Action::Find, "f", COMMAND);
        menu.own("Find Next", Action::FindNext, "g", COMMAND);
        menu.own("Find Previous", Action::FindPrevious, "g", SHIFT);
    }

    fn view_menu(&self) {
        let menu = self.add("View");
        menu.own("Reload", Action::Reload, "r", COMMAND);
        menu.line();
        menu.own("Actual Size", Action::ActualSize, "0", COMMAND);
        menu.own("Zoom In", Action::ZoomIn, "+", COMMAND);
        let without_shift = menu.own("Zoom In", Action::ZoomIn, "=", COMMAND);
        without_shift.setHidden(true);
        without_shift.setAllowsKeyEquivalentWhenHidden(true);
        menu.own("Zoom Out", Action::ZoomOut, "-", COMMAND);
        menu.line();
        menu.system("Enter Full Screen", sel!(toggleFullScreen:), "", COMMAND);
    }

    fn history_menu(&self) {
        let menu = self.add("History");
        menu.own("Back", Action::Back, "[", COMMAND);
        menu.own("Forward", Action::Forward, "]", COMMAND);
        menu.line();
        menu.own("Home", Action::Home, "h", SHIFT);
    }

    fn window_menu(&self, app: &NSApplication) {
        let menu = self.add("Window");
        menu.system("Minimize", sel!(performMiniaturize:), "m", COMMAND);
        menu.system("Zoom", sel!(performZoom:), "", COMMAND);
        menu.line();
        menu.own("Next Tab", Action::NextTab, "\t", Keys::Control);
        menu.own(
            "Previous Tab",
            Action::PreviousTab,
            "\t",
            Keys::Control.union(Keys::Shift),
        );
        for number in 1..=8 {
            menu.own(
                &format!("Tab {number}"),
                Action::ShowTab(number - 1),
                &number.to_string(),
                COMMAND,
            );
        }
        menu.own("Last Tab", Action::ShowLastTab, "9", COMMAND);
        menu.line();
        menu.system("Bring All to Front", sel!(arrangeInFront:), "", COMMAND);
        app.setWindowsMenu(Some(&menu.menu));
    }
}

impl Menu<'_> {
    fn line(&self) {
        let line = NSMenuItem::separatorItem(MainThreadMarker::from(self.target));
        self.menu.addItem(&line);
    }

    /// For whatever has the keyboard, or the app itself.
    fn system(&self, title: &str, act: Sel, key: &str, keys: Keys) -> Retained<NSMenuItem> {
        let (title, key) = (NSString::from_str(title), NSString::from_str(key));
        // SAFETY: the callers name actions that take the item, or nothing.
        let item = unsafe {
            self.menu
                .addItemWithTitle_action_keyEquivalent(&title, Some(act), &key)
        };
        item.setKeyEquivalentModifierMask(keys);
        item
    }

    fn own(&self, title: &str, action: Action, key: &str, keys: Keys) -> Retained<NSMenuItem> {
        let item = self.system(title, sel!(perform:), key, keys);
        // SAFETY: the target answers to `perform:`, and `TARGET` keeps it for as long as the app
        // runs.
        unsafe { item.setTarget(Some(self.target)) };
        let mut actions = self.target.ivars().actions.borrow_mut();
        item.setTag(actions.len() as isize);
        actions.push(action);
        item
    }
}
