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
        icon: found.icon.and_then(|icon| {
            let (kind, mime) = match icon.kind {
                ImageKind::Png => ("png", "image/png"),
                ImageKind::Jpeg => ("jpeg", "image/jpeg"),
                // Drawn by now. The page never gets one as it came.
                ImageKind::Svg => return None,
                ImageKind::Ico => ("ico", "image/x-icon"),
                ImageKind::Webp => ("webp", "image/webp"),
            };
            Some(SiteImage {
                data_url: picture::data_url(mime, &icon.bytes),
                kind,
            })
        }),
    }
}
