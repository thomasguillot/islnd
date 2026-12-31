//! Remembers the window and its tabs for the next time.

use std::{cell::RefCell, time::SystemTime};

use islnd_core::{AppId, AppRecord, Paths, SessionState, log_error};
use tauri::Url;

use crate::{later::later, site, window, zoom};

const DELAY: f64 = 2.0;

struct Keeper {
    paths: Paths,
    id: AppId,
    saved: SessionState,
    planned: bool,
}

thread_local! {
    static KEEPER: RefCell<Option<Keeper>> = const { RefCell::new(None) };
}

/// Reads what was saved last time and notes that the app was opened now.
pub fn start(paths: Paths, id: AppId, home: &Url) -> SessionState {
    let mut saved = SessionState::load(&paths, &id);
    saved.open_at(home);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    saved.last_opened = now.ok().map(|now| now.as_secs());
    let keeper = Keeper {
        paths,
        id,
        saved: saved.clone(),
        planned: false,
    };
    keeper.write();
    KEEPER.set(Some(keeper));
    saved
}

/// Saves soon. Many changes in a row are saved once.
pub fn note() {
    let first = KEEPER.with_borrow_mut(|keeper| {
        let keeper = keeper.as_mut()?;
        (!std::mem::replace(&mut keeper.planned, true)).then_some(())
    });
    if first.is_some() {
        later(DELAY, || save(differs));
    }
}

/// Changes what is known about the site, and saves it at once if it is new.
pub fn keep(change: impl FnOnce(&mut SessionState)) {
    KEEPER.with_borrow_mut(|keeper| {
        let Some(keeper) = keeper else { return };
        let mut now = keeper.saved.clone();
        change(&mut now);
        if now != keeper.saved {
            keeper.saved = now;
            keeper.write();
        }
    });
}

pub fn was_told_refused() -> bool {
    KEEPER.with_borrow(|keeper| {
        keeper
            .as_ref()
            .is_some_and(|keeper| keeper.saved.told_refused)
    })
}

/// Whether ads are to be blocked, by the setting and what was chosen in the app since.
pub fn blocks(record: &AppRecord) -> bool {
    KEEPER.with_borrow(|keeper| {
        keeper
            .as_ref()
            .is_some_and(|keeper| islnd_core::blocks(record, &keeper.saved))
    })
}

/// Saves before the app quits.
pub fn finish() {
    save(|now, saved| now != saved);
}

fn save(is_worth_it: fn(&SessionState, &SessionState) -> bool) {
    let Some((tabs, active)) = site::saved_tabs() else {
        return;
    };
    KEEPER.with_borrow_mut(|keeper| {
        let Some(keeper) = keeper else { return };
        keeper.planned = false;
        let now = SessionState {
            frame: window::frame().or(keeper.saved.frame),
            tabs,
            active,
            zoom: zoom::now(),
            ..keeper.saved.clone()
        };
        if is_worth_it(&now, &keeper.saved) {
            keeper.saved = now;
            keeper.write();
        }
    });
}

// Some pages change their title every second, which alone isn't worth a write.
fn differs(now: &SessionState, saved: &SessionState) -> bool {
    let addresses =
        |state: &SessionState| -> Vec<_> { state.tabs.iter().map(|tab| tab.url.clone()).collect() };
    now.frame != saved.frame
        || now.active != saved.active
        || now.zoom != saved.zoom
        || addresses(now) != addresses(saved)
}

impl Keeper {
    fn write(&self) {
        if let Err(e) = self.saved.save(&self.paths, &self.id) {
            log_error("can't save the window", &e);
        }
    }
}

#[cfg(test)]
mod tests {
    use islnd_core::SavedTab;

    use super::*;

    fn state(url: &str, title: &str) -> SessionState {
        SessionState {
            tabs: vec![SavedTab {
                url: url.parse().unwrap(),
                title: title.into(),
            }],
            ..SessionState::default()
        }
    }

    #[test]
    fn what_was_found_is_saved_once() {
        let dir = tempfile::tempdir().unwrap();
        let paths = || Paths {
            data: dir.path().into(),
            apps: dir.path().join("Applications"),
        };
        let id = AppId::random();
        let file = dir.path().join(format!("state/{}.json", id.as_str()));
        let home = |host| Url::parse(&format!("https://{host}.test/")).unwrap();
        start(paths(), id.clone(), &home("old"));
        keep(|state| state.detected.notifications = true);
        assert!(SessionState::load(&paths(), &id).detected.notifications);
        std::fs::remove_file(&file).unwrap();
        keep(|state| state.detected.notifications = true);
        assert!(!file.exists());
        keep(|state| state.told_refused = true);
        assert!(was_told_refused());
        let saved = SessionState::load(&paths(), &id);
        assert!(saved.detected.notifications && saved.told_refused);
        assert!(saved.last_opened.is_some());
        assert!(
            start(paths(), id.clone(), &home("old"))
                .detected
                .notifications
        );
        assert!(!start(paths(), id, &home("new")).detected.notifications);
    }

    #[test]
    fn a_new_address_is_in_front_and_saved_as_soon_as_the_app_starts() {
        let dir = tempfile::tempdir().unwrap();
        let paths = || Paths {
            data: dir.path().into(),
            apps: dir.path().join("Applications"),
        };
        let id = AppId::random();
        let home = |host| Url::parse(&format!("https://{host}.test/")).unwrap();
        start(paths(), id.clone(), &home("old"));
        keep(|state| state.tabs = self::state("https://old.test/page", "Page").tabs);
        keep(|state| state.move_to(&home("new")));
        assert_eq!(SessionState::load(&paths(), &id).tabs.len(), 1);

        let saved = start(paths(), id.clone(), &home("new"));
        assert_eq!(saved.tabs[saved.active].url, home("new"));
        assert_eq!(saved.tabs.len(), 2);
        assert_eq!(SessionState::load(&paths(), &id), saved);
    }

    #[test]
    fn a_new_title_alone_waits_for_the_next_change() {
        let saved = state("https://example.com/", "Inbox");
        assert!(!differs(
            &state("https://example.com/", "Inbox (1)"),
            &saved
        ));
        assert!(differs(&state("https://example.com/2", "Inbox"), &saved));
        let zoomed = SessionState {
            zoom: 1.5,
            ..saved.clone()
        };
        assert!(differs(&zoomed, &saved));
    }
}
