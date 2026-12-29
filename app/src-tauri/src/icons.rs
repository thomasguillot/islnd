use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use crate::picture::data_url;

const FILE_LIMIT: u64 = 16 << 20;
// The 256 px entries first, then whatever comes closest to them.
const WANTED: [&[u8; 4]; 10] = [
    b"ic13", b"ic08", b"ic14", b"ic09", b"ic07", b"ic10", b"ic12", b"ic11", b"icp5", b"icp4",
];

type Stamp = (SystemTime, u64);

/// The icons read so far, so that listing the apps again reads only what changed.
#[derive(Default)]
pub struct Icons(Mutex<HashMap<PathBuf, (Stamp, Option<String>)>>);

impl Icons {
    pub fn data_url(&self, file: &Path) -> Option<String> {
        let meta = fs::symlink_metadata(file).ok()?;
        if !meta.is_file() || meta.len() > FILE_LIMIT {
            return None;
        }
        let stamp = (meta.modified().ok()?, meta.len());
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((seen, url)) = known.get(file)
            && *seen == stamp
        {
            return url.clone();
        }
        let url = fs::read(file)
            .ok()
            .and_then(|icns| Some(data_url("image/png", png_in(&icns)?)));
        known.insert(file.to_owned(), (stamp, url.clone()));
        url
    }
}

fn png_in(icns: &[u8]) -> Option<&[u8]> {
    let mut rest = icns.strip_prefix(b"icns")?.get(4..)?;
    let mut found = Vec::new();
    while let Some(header) = rest.first_chunk::<8>() {
        let length = u32::from_be_bytes(*header.last_chunk()?) as usize;
        let Some(body) = rest.get(8..length) else {
            break;
        };
        if body.starts_with(b"\x89PNG") {
            found.push((header.first_chunk::<4>()?, body));
        }
        rest = &rest[length..];
    }
    WANTED.iter().find_map(|wanted| {
        found
            .iter()
            .find(|(kind, _)| kind == wanted)
            .map(|(_, body)| *body)
    })
}
