//! Follows the app's record while the app runs.

use std::{path::Path, thread};

use islnd_core::{AppRecord, Paths, Store, log_error};
use tauri::AppHandle;

use crate::{
    blocking, cookies, menu, notifier, row::push_row, session, site, watcher::watch, window,
};

pub fn follow(app: AppHandle, paths: &Paths, record: AppRecord) {
    let store = Store::new(paths);
    thread::spawn(move || {
        let file = store.file(&record.id);
        let folder = file.parent().unwrap_or(Path::new("/"));
        let mut last = record;
        let result = watch(folder, || {
            if let Some(record) = changed(&store, &last) {
                last = record.clone();
                site::on_main(&app, move || apply(&record));
            }
        });
        if let Err(e) = result {
            log_error("can't follow the settings", &e);
        }
    });
}

/// The new record. One that is missing or damaged changes nothing.
fn changed(store: &Store, last: &AppRecord) -> Option<AppRecord> {
    let record = store.load(&last.id).ok()?;
    (record != *last).then_some(record)
}

fn apply(record: &AppRecord) {
    site::change(|sites| {
        if sites.home.host_str() != record.url.host_str() {
            for site in &mut sites.open {
                site.is_from_before = true;
            }
        }
        sites.toolbar = record.toolbar;
        sites.tabs_on = record.tabs;
        sites.unread_on = record.unread_count;
        sites.home = record.url.clone();
        if record.tabs {
            sites.aside.bring_back(&mut sites.tabs);
        }
        Some(())
    });
    session::keep(|state| state.move_to(&record.url));
    window::arrange();
    menu::show_new_tab(record.tabs);
    notifier::switch(record.notifications);
    blocking::switch(record);
    cookies::switch(record);
    push_row();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use islnd_core::IconSource;

    use super::*;

    fn store() -> (tempfile::TempDir, Store, AppRecord) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(&Paths {
            data: dir.path().into(),
            apps: dir.path().join("Applications"),
        });
        let url = "https://example.com".parse().unwrap();
        let record = AppRecord::new("Mail", url, IconSource::Preset("gmail".into())).unwrap();
        store.save(&record).unwrap();
        (dir, store, record)
    }

    #[test]
    fn a_damaged_or_missing_record_changes_nothing() {
        let (_dir, store, mut record) = store();
        assert_eq!(changed(&store, &record), None);
        let before = record.clone();
        record.tabs = false;
        store.save(&record).unwrap();
        assert_eq!(changed(&store, &before), Some(record));
        fs::write(store.file(&before.id), "{\"schema\":").unwrap();
        assert_eq!(changed(&store, &before), None);
        fs::remove_file(store.file(&before.id)).unwrap();
        assert_eq!(changed(&store, &before), None);
    }
}
