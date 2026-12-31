//! For scripts/check-update.sh: updates without a window or anyone to press a button.

use std::{env, fs::File, io::Write, path::PathBuf, process, sync::Arc, thread, time::Duration};

use tauri::{AppHandle, Runtime, async_runtime::block_on};

use super::Updates;
use crate::{error::Failure, maker::Maker, menu};

const REPORT: &str = "ISLND_UPDATES_REPORT";

pub fn is_wanted() -> bool {
    env::var_os(REPORT).is_some()
}

/// Adds how it went to the file that the test names.
pub fn run<R: Runtime>(app: &AppHandle<R>, updates: Arc<Updates>, maker: Arc<Maker>) {
    let Some(report) = env::var_os(REPORT).map(PathBuf::from) else {
        return;
    };
    let app = app.clone();
    thread::spawn(move || {
        let note = |text: String| {
            let mut file = File::options().create(true).append(true).open(&report);
            writeln!(file.as_mut().unwrap(), "{text}").unwrap();
        };
        note(format!(
            "opened {} {}",
            app.package_info().version,
            process::id()
        ));
        let ticks = [menu::turn_automatic(&app), menu::turn_automatic(&app)];
        note(format!("ticked {ticks:?}"));
        match update(&app, &updates, &maker) {
            Ok(true) => {
                note("installed".to_owned());
                app.exit(0);
            }
            Ok(false) => note("current".to_owned()),
            Err(failure) => note(format!("failed {failure}")),
        }
    });
}

fn update<R: Runtime>(
    app: &AppHandle<R>,
    updates: &Updates,
    maker: &Maker,
) -> Result<bool, Failure> {
    if block_on(updates.look(app, true))?.update.is_none() {
        return Ok(false);
    }
    block_on(updates.download(app))?;
    updates.install(maker, Duration::from_secs(15))?;
    Ok(true)
}
