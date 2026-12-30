use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use crate::{AppId, Paths, store::write_atomically};

/// A note that islnd didn't pick up by then isn't what someone is waiting for any more.
const GOOD_FOR: Duration = Duration::from_secs(60);

fn note(paths: &Paths) -> PathBuf {
    paths.data.join("settings-wanted")
}

/// Leaves a note for islnd to show the settings of an app, before the app opens islnd.
pub fn ask_for_settings(id: &AppId, paths: &Paths) -> io::Result<()> {
    write_atomically(&note(paths), id.as_str().as_bytes())
}

/// The app whose settings are asked for. The note only counts once.
pub fn take_wanted_settings(paths: &Paths) -> Option<AppId> {
    // Moved away first, so that one written meanwhile is left for the next time.
    let taken = paths.data.join("settings-taken");
    fs::rename(note(paths), &taken).ok()?;
    let written = fs::symlink_metadata(&taken).and_then(|meta| meta.modified());
    let id = fs::read_to_string(&taken);
    let _ = fs::remove_file(&taken);
    // A clock that was set back makes a note look as if it came from the future.
    let age = SystemTime::now().duration_since(written.ok()?).ok()?;
    (age <= GOOD_FOR).then_some(())?;
    AppId::parse(&id.ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            data: dir.path().join("data"),
            apps: dir.path().join("Applications"),
        };
        (dir, paths)
    }

    #[test]
    fn a_note_counts_once_and_the_last_one_wins() {
        let (_dir, paths) = paths();
        assert_eq!(take_wanted_settings(&paths), None);
        let (first, last) = (AppId::random(), AppId::random());
        ask_for_settings(&first, &paths).unwrap();
        ask_for_settings(&last, &paths).unwrap();
        assert_eq!(take_wanted_settings(&paths), Some(last));
        assert_eq!(take_wanted_settings(&paths), None);
    }

    #[test]
    fn a_note_that_is_old_or_makes_no_sense_is_dropped() {
        let (_dir, paths) = paths();
        ask_for_settings(&AppId::random(), &paths).unwrap();
        let old = SystemTime::now() - GOOD_FOR - Duration::from_secs(1);
        let file = fs::File::options().write(true).open(note(&paths)).unwrap();
        file.set_modified(old).unwrap();
        assert_eq!(take_wanted_settings(&paths), None);
        for text in ["", "../../etc", "\u{0}"] {
            fs::write(note(&paths), text).unwrap();
            assert_eq!(take_wanted_settings(&paths), None);
            assert!(!note(&paths).exists());
        }
    }
}
