use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{
    AppId, Paths, Store,
    bundle::{discard, noted, scan},
    lifecycle::try_lock,
};

/// Removes builds that were never placed, of apps that have no record and that no one is making.
pub fn clear_unplaced_builds(paths: &Paths) {
    for entry in fs::read_dir(&paths.apps).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let id = name
            .to_str()
            .and_then(|name| name.strip_prefix(".islnd-")?.split_once('-'))
            .and_then(|(id, _)| AppId::parse(id).ok());
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if let Some(id) = id.filter(|_| is_folder)
            && let Some(_turn) = try_lock(&id, paths)
            && !has_record(&id, paths)
        {
            discard(&entry.path());
        }
    }
}

/// Apps that install put in place but that have no record, as a crash between the two leaves.
pub fn unrecorded(paths: &Paths) -> Vec<(AppId, PathBuf)> {
    let noted_ids: Vec<_> = fs::read_dir(paths.data.join("installed"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            AppId::parse(name.to_str()?.strip_suffix(".json")?).ok()
        })
        .filter(|id| !has_record(id, paths))
        .collect();
    if noted_ids.is_empty() {
        return Vec::new();
    }
    let mut scan = scan(&paths.apps);
    let mut found: Vec<_> = noted_ids
        .into_iter()
        .filter_map(|id| {
            // Asked again under the lock: an app being made has no record yet.
            let _turn = try_lock(&id, paths)?;
            if has_record(&id, paths) {
                return None;
            }
            let mut bundles = scan.ours.remove(&id).unwrap_or_default();
            bundles.extend(scan.unread.iter().cloned());
            let (app, _) = noted(&bundles, &id, paths)?;
            Some((id, app))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
    found
}

// Anything but a certain "no" counts as a record.
fn has_record(id: &AppId, paths: &Paths) -> bool {
    let file: &Path = &Store::new(paths).file(id);
    !matches!(fs::symlink_metadata(file), Err(e) if e.kind() == ErrorKind::NotFound)
}
