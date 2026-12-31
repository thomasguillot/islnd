use std::{thread, time::Instant};

use islnd_core::{
    AppId, AppRecord, Error, Refreshed as Outcome, Store, Template, clear_unplaced_builds, log,
    log_error, refresh,
};

use crate::{
    dto::Refreshed,
    locked,
    maker::{Maker, QUIT_CHECK},
};

enum Update {
    Done(Outcome),
    /// Missing, or deleted meanwhile.
    Gone,
    Failed,
    /// islnd is quitting.
    Stopped,
}

impl Maker {
    /// True only the first time it is asked.
    pub fn claim_refresh(&self) -> bool {
        self.refreshing.set(()).is_ok()
    }

    /// Brings every closed app up to this version of islnd, one at a time.
    pub fn refresh_all(&self) -> Refreshed {
        let mut report = Refreshed::default();
        {
            let Some(_change) = self.changes.begin() else {
                return report;
            };
            clear_unplaced_builds(&self.setup.paths);
        }
        let records = Store::new(&self.setup.paths).list();
        if records.is_empty() {
            return report;
        }
        let template = match self.template() {
            Ok(template) => template,
            Err(_) => {
                log("the apps weren't updated, as the template can't be read");
                report.failed = records.len() as u32;
                return report;
            }
        };
        for record in records {
            match self.update_one(&record, &template) {
                Update::Done(Outcome::Updated) => report.updated += 1,
                Update::Done(Outcome::Deferred) => report.waiting += 1,
                Update::Done(Outcome::Current) | Update::Gone => {}
                Update::Failed => report.failed += 1,
                Update::Stopped => break,
            }
        }
        report
    }

    /// Brings an app that has just quit up to this version of islnd. Gives what to tell the
    /// page after every quit of one of the apps, as it then reads the list again.
    pub fn app_quit(&self, bundle_id: &str) -> Option<Refreshed> {
        let id = AppId::from_bundle_id(bundle_id)?;
        let record = Store::new(&self.setup.paths).load(&id).ok()?;
        let report = |updated, failed| {
            Some(Refreshed {
                updated,
                waiting: locked(&self.waiting).len() as u32,
                failed,
            })
        };
        let Ok(template) = self.template() else {
            return report(0, 0);
        };
        let until = Instant::now() + self.setup.quit_wait;
        let update = loop {
            // Refreshing defers for as long as anything of the app still runs.
            match self.update_one(&record, &template) {
                Update::Done(Outcome::Deferred) if Instant::now() < until => {
                    thread::sleep(QUIT_CHECK.min(self.setup.quit_wait));
                }
                update => break update,
            }
        };
        match update {
            Update::Done(Outcome::Updated) => report(1, 0),
            Update::Done(_) => report(0, 0),
            Update::Failed => report(0, 1),
            // Unless it was deleted, its row still has to stop saying that it is open.
            Update::Gone if Store::new(&self.setup.paths).file(&id).exists() => report(0, 0),
            Update::Gone | Update::Stopped => None,
        }
    }

    // Also keeps count of the apps that are waiting until they are closed.
    fn update_one(&self, record: &AppRecord, template: &Template) -> Update {
        let Some(_change) = self.changes.begin() else {
            return Update::Stopped;
        };
        let paths = &self.setup.paths;
        let update = match refresh(record, template, paths, &*self.system) {
            Ok(outcome) => Update::Done(outcome),
            Err(Error::NotInstalled(_)) => Update::Gone,
            Err(_) if !Store::new(paths).file(&record.id).exists() => Update::Gone,
            Err(e) => {
                log_error("an app wasn't updated", &e);
                return Update::Failed;
            }
        };
        match update {
            Update::Done(Outcome::Deferred) => locked(&self.waiting).insert(record.id.clone()),
            _ => locked(&self.waiting).remove(&record.id),
        };
        update
    }
}
