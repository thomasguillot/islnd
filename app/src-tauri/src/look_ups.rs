use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use islnd_site::{ImageKind, SiteInfo};
use url::Url;

use crate::{
    dto::{Site, SiteImage},
    locked, picture,
};

/// Only one look up counts at a time: starting another cancels it.
#[derive(Default)]
pub struct LookUps(Mutex<Arc<AtomicBool>>);

impl LookUps {
    /// Gives the switch that stops the new one.
    pub fn next(&self) -> Arc<AtomicBool> {
        let stop = Arc::<AtomicBool>::default();
        std::mem::replace(&mut *locked(&self.0), stop.clone()).store(true, Ordering::SeqCst);
        stop
    }

    pub fn cancel(&self) {
        locked(&self.0).store(true, Ordering::SeqCst);
    }
}

pub fn site(url: &Url, found: SiteInfo) -> Site {
    Site {
        url: url.to_string(),
        name: found.name,
        // Drawn by now, which makes it a PNG. The page never gets one as it came.
        icon: found
            .icon
            .filter(|icon| icon.kind == ImageKind::Png)
            .map(|icon| SiteImage {
                data_url: picture::data_url("image/png", &icon.bytes),
                kind: "png",
            }),
        answered: !found.unreached,
    }
}
