use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use islnd_core::{IconPng, IconSet, pack_icns};
use tempfile::NamedTempFile;

use crate::{
    dto::Set,
    error::{ErrorCode, Failure},
    locked,
    picture::data_url,
};

const WEIGHT_LIMIT: usize = 8 << 20;

const FILE_LIMIT: u64 = 16 << 20;
// The 512 px entries first, which stay sharp on a Retina screen, then whatever comes closest.
const WANTED: [&[u8; 4]; 10] = [
    b"ic14", b"ic09", b"ic10", b"ic13", b"ic08", b"ic07", b"ic12", b"ic11", b"icp5", b"icp4",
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
        let mut known = locked(&self.0);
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

/// Packs the PNGs the page drew, in base64, into a temporary icns file.
pub fn pack(set: Set, png: &[String]) -> Result<NamedTempFile, Failure> {
    let refuse = |why: &str| Failure::new(ErrorCode::IconInvalid, why);
    // Base64 writes 3 bytes as 4, so this is checked before anything is decoded.
    if png.iter().map(String::len).sum::<usize>() > WEIGHT_LIMIT / 3 * 4 + 4 * png.len() {
        return Err(refuse("the images are too large"));
    }
    let images = png
        .iter()
        .map(|text| {
            let png = STANDARD.decode(text).ok()?;
            // The width, in the header that every PNG starts with.
            let pixels = u32::from_be_bytes(*png.get(16..)?.first_chunk()?);
            Some(IconPng { pixels, png })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| refuse("an image can't be read"))?;
    if images.iter().map(|image| image.png.len()).sum::<usize>() > WEIGHT_LIMIT {
        return Err(refuse("the images are too large"));
    }
    let (wanted, set): (&[u32], _) = match set {
        Set::Default => (&[32, 64, 128, 256, 512, 1024], IconSet::Default),
        Set::Classic => (&[16, 32, 64, 128, 256, 512, 1024], IconSet::Classic),
    };
    let mut sizes: Vec<_> = images.iter().map(|image| image.pixels).collect();
    sizes.sort_unstable();
    if sizes != wanted {
        return Err(refuse("the sizes aren't those of this set"));
    }
    let file = tempfile::Builder::new().suffix(".icns").tempfile()?;
    fs::write(file.path(), pack_icns(&images, set)?)?;
    Ok(file)
}
