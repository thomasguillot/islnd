use crate::Error;

const ENTRIES: [(&[u8; 4], u32); 10] = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
];

pub struct IconPng {
    pub pixels: u32,
    pub png: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSet {
    /// Leaves out the 16 and 32 pixel 1x entries: macOS 27 puts a gray plate behind them,
    /// and without them it scales down the 2x entries, with no plate.
    Default,
    Classic,
}

pub fn pack_icns(images: &[IconPng], set: IconSet) -> Result<Vec<u8>, Error> {
    for (index, image) in images.iter().enumerate() {
        let pixels = image.pixels;
        let refuse = |why: &str| Err(Error::InvalidIcon(format!("{why} ({pixels} pixels)")));
        if ENTRIES.iter().all(|&(_, size)| size != pixels) {
            return refuse("icons have no such size");
        }
        if images[..index].iter().any(|other| other.pixels == pixels) {
            return refuse("the size is given twice");
        }
        if png_size(&image.png) != Some((pixels, pixels)) {
            return refuse("it isn't a PNG of that size");
        }
    }

    let mut icns = b"icns\0\0\0\0".to_vec();
    for (kind, pixels) in ENTRIES {
        if set == IconSet::Default && matches!(kind, b"icp4" | b"icp5") {
            continue;
        }
        let Some(image) = images.iter().find(|image| image.pixels == pixels) else {
            continue;
        };
        icns.extend(kind);
        icns.extend(length(image.png.len() + 8)?);
        icns.extend(&image.png);
    }
    if icns.len() == 8 {
        return Err(Error::InvalidIcon("there is no image to use".to_owned()));
    }
    let total = length(icns.len())?;
    icns[4..8].copy_from_slice(&total);
    Ok(icns)
}

fn length(bytes: usize) -> Result<[u8; 4], Error> {
    u32::try_from(bytes)
        .map(u32::to_be_bytes)
        .map_err(|_| Error::InvalidIcon("it is too large".to_owned()))
}

fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let header = png.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR")?;
    let number = |at| Some(u32::from_be_bytes(*header.get(at..)?.first_chunk()?));
    // The header's other five bytes and its checksum follow the two sizes.
    header.get(16)?;
    Some((number(0)?, number(4)?))
}
