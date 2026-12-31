use std::{fs, sync::Arc};

use tauri::{
    AppHandle, Manager, Runtime,
    menu::{
        CheckMenuItem, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
        WINDOW_SUBMENU_ID,
    },
};

use crate::{commands, mac, self_update::Updates};

const ABOUT: &str = "about";
const APP: &str = "app";
const UPDATE: &str = "update";
const AUTOMATIC: &str = "automatic-updates";
const HELP: &str = "help";
const HELP_TITLE: &str = "islnd Help";
const LICENSES: &str = "licenses";
// Only a packaged islnd has these. The texts are the template's own, which every made app gets.
const SHORT: &str = "About.txt";
const TEXTS: &str = "template/THIRD-PARTY-LICENSES.txt";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Entry {
    About,
    Update,
    AutomaticUpdates,
    Separator,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Zoom,
    Close,
    IslndHelp,
    Licenses,
}

use Entry::*;

const MENUS: [(&str, &[Entry]); 4] = [
    (
        "islnd",
        &[
            About,
            Update,
            AutomaticUpdates,
            Separator,
            Services,
            Separator,
            Hide,
            HideOthers,
            ShowAll,
            Separator,
            Quit,
        ],
    ),
    (
        "Edit",
        &[Undo, Redo, Separator, Cut, Copy, Paste, SelectAll],
    ),
    ("Window", &[Minimize, Zoom, Separator, Close]),
    ("Help", &[IslndHelp, Separator, Licenses]),
];

fn item<R: Runtime>(
    app: &AppHandle<R>,
    entry: Entry,
) -> tauri::Result<Box<dyn tauri::menu::IsMenuItem<R>>> {
    Ok(match entry {
        About => Box::new(MenuItem::with_id(
            app,
            ABOUT,
            "About islnd",
            true,
            None::<&str>,
        )?),
        Update => Box::new(MenuItem::with_id(
            app,
            UPDATE,
            "Check for Updates\u{2026}",
            true,
            None::<&str>,
        )?),
        AutomaticUpdates => Box::new(CheckMenuItem::with_id(
            app,
            AUTOMATIC,
            "Check for Updates Automatically",
            true,
            app.state::<Arc<Updates>>().is_automatic(),
            None::<&str>,
        )?),
        Separator => Box::new(PredefinedMenuItem::separator(app)?),
        Services => Box::new(PredefinedMenuItem::services(app, None)?),
        Hide => Box::new(PredefinedMenuItem::hide(app, Some("Hide islnd"))?),
        HideOthers => Box::new(PredefinedMenuItem::hide_others(app, None)?),
        ShowAll => Box::new(PredefinedMenuItem::show_all(app, None)?),
        Quit => Box::new(PredefinedMenuItem::quit(app, Some("Quit islnd"))?),
        Undo => Box::new(PredefinedMenuItem::undo(app, None)?),
        Redo => Box::new(PredefinedMenuItem::redo(app, None)?),
        Cut => Box::new(PredefinedMenuItem::cut(app, None)?),
        Copy => Box::new(PredefinedMenuItem::copy(app, None)?),
        Paste => Box::new(PredefinedMenuItem::paste(app, None)?),
        SelectAll => Box::new(PredefinedMenuItem::select_all(app, None)?),
        Minimize => Box::new(PredefinedMenuItem::minimize(app, None)?),
        Zoom => Box::new(PredefinedMenuItem::maximize(app, Some("Zoom"))?),
        Close => Box::new(PredefinedMenuItem::close_window(app, None)?),
        IslndHelp => Box::new(MenuItem::with_id(
            app,
            HELP,
            HELP_TITLE,
            true,
            None::<&str>,
        )?),
        Licenses => Box::new(MenuItem::with_id(
            app,
            LICENSES,
            "Licenses",
            true,
            None::<&str>,
        )?),
    })
}

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;
    for (title, entries) in MENUS {
        let submenu = match title {
            "islnd" => Submenu::with_id(app, APP, title, true)?,
            "Window" => Submenu::with_id(app, WINDOW_SUBMENU_ID, title, true)?,
            // macOS gives the menu with this ID its search field.
            "Help" => Submenu::with_id(app, HELP_SUBMENU_ID, title, true)?,
            _ => Submenu::new(app, title, true)?,
        };
        for entry in entries {
            submenu.append(&*item(app, *entry)?)?;
        }
        menu.append(&submenu)?;
    }
    Ok(menu)
}

/// Command-? on every keyboard. Tauri only takes keys by their place on a US one.
pub fn add_shortcuts() {
    mac::set_shortcut(HELP_TITLE, "?");
}

pub fn choose<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let file = |name| {
        app.path()
            .resource_dir()
            .ok()
            .map(|resources| resources.join(name))
    };
    if event.id() == ABOUT {
        let short = file(SHORT).and_then(|short| fs::read_to_string(short).ok());
        mac::show_about(short.as_deref());
    } else if event.id() == UPDATE {
        commands::show_update(app);
    } else if event.id() == AUTOMATIC {
        turn_automatic(app);
    } else if event.id() == HELP {
        commands::show_help(app);
    } else if event.id() == LICENSES
        && let Some(texts) = file(TEXTS)
    {
        mac::open_file(&texts);
    }
}

/// Gives whether the item is ticked then.
pub fn turn_automatic<R: Runtime>(app: &AppHandle<R>) -> Option<bool> {
    let updates = app.state::<Arc<Updates>>();
    let is_on = updates.set_automatic(!updates.is_automatic());
    let item = app.menu()?.get(APP)?.as_submenu()?.get(AUTOMATIC)?;
    let item = item.as_check_menuitem()?;
    // The menu ticks it by itself, also when it couldn't be saved.
    item.set_checked(is_on).ok()?;
    item.is_checked().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(title: &str) -> &'static [Entry] {
        MENUS.iter().find(|(name, _)| *name == title).unwrap().1
    }

    #[test]
    fn the_menus_are_the_app_menu_edit_window_and_help() {
        let titles: Vec<_> = MENUS.iter().map(|(title, _)| *title).collect();
        assert_eq!(titles, ["islnd", "Edit", "Window", "Help"]);
        assert_eq!(entries("islnd").first(), Some(&About));
        assert_eq!(entries("islnd").last(), Some(&Quit));
    }

    #[test]
    fn updates_are_right_below_about() {
        assert_eq!(entries("islnd")[..3], [About, Update, AutomaticUpdates]);
    }

    #[test]
    fn text_can_be_edited_with_the_usual_keys() {
        for entry in [Undo, Redo, Cut, Copy, Paste, SelectAll] {
            assert!(entries("Edit").contains(&entry), "{entry:?}");
        }
    }

    #[test]
    fn help_opens_the_help_and_the_license_texts() {
        assert_eq!(entries("Help"), [IslndHelp, Separator, Licenses]);
    }

    #[test]
    fn the_window_can_be_closed_from_the_keyboard() {
        assert!(entries("Window").contains(&Close));
    }
}
