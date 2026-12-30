use base64::{
    Engine,
    alphabet::STANDARD,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use percent_encoding::percent_decode_str;
use url::Url;

use crate::{ImageKind, SiteIcon};

pub(crate) fn from_data_url(url: &Url, limit: usize) -> Option<Vec<u8>> {
    let (kind, payload) = url.as_str().strip_prefix("data:")?.split_once(',')?;
    let mut bytes: Vec<u8> = percent_decode_str(payload).collect();
    if kind.to_ascii_lowercase().ends_with(";base64") {
        let config = GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true);
        bytes.retain(|byte| !byte.is_ascii_whitespace());
        bytes = GeneralPurpose::new(&STANDARD, config).decode(bytes).ok()?;
    }
    (bytes.len() <= limit).then_some(bytes)
}

/// The kind comes from the bytes, as servers often name it wrongly.
pub(crate) fn read(bytes: Vec<u8>) -> Option<SiteIcon> {
    let shorter = |sides: Option<(u32, u32)>| sides.map(|(width, height)| width.min(height));
    let (kind, pixels) = if let Some((kind, sides)) = bitmap(&bytes) {
        (kind, shorter(sides))
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        (ImageKind::Ico, ico_pixels(&bytes))
    } else if is_svg(&bytes) {
        (ImageKind::Svg, None)
    } else {
        return None;
    };
    Some(SiteIcon {
        bytes,
        kind,
        pixels,
    })
}

/// What a PNG, JPEG or WebP is, and the width and height it is shown with, if its header has them.
/// None for anything else.
pub fn bitmap(bytes: &[u8]) -> Option<(ImageKind, Option<(u32, u32)>)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((ImageKind::Png, png_sides(bytes)))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some((ImageKind::Jpeg, jpeg_sides(bytes)))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some((ImageKind::Webp, webp_sides(bytes)))
    } else {
        None
    }
}

fn png_sides(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at| Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?));
    number(16).zip(number(20))
}

fn jpeg_sides(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at| Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk()?));
    let mut lies_on_its_side = false;
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        match *bytes.get(at + 1)? {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD8 => at += 2,
            0xC0..=0xCF if !matches!(bytes[at + 1], 0xC4 | 0xC8 | 0xCC) => {
                let (height, width) = (number(at + 5)?.into(), number(at + 7)?.into());
                return Some(if lies_on_its_side {
                    (height, width)
                } else {
                    (width, height)
                });
            }
            0xE1 if bytes.get(at + 4..at + 10) == Some(b"Exif\0\0") => {
                lies_on_its_side |= matches!(orientation(&bytes[at + 10..]), Some(5..=8));
                at += 2 + usize::from(number(at + 2)?);
            }
            _ => at += 2 + usize::from(number(at + 2)?),
        }
    }
}

// How a camera was held, from the list at the start of what it wrote about the photo.
fn orientation(exif: &[u8]) -> Option<u16> {
    let is_little = exif.starts_with(b"II");
    let short = |at: usize| {
        let bytes = *exif.get(at..)?.first_chunk()?;
        Some(if is_little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let halves = (short(4)?, short(6)?);
    let (low, high) = if is_little {
        halves
    } else {
        (halves.1, halves.0)
    };
    let list = usize::from(high) << 16 | usize::from(low);
    (0..usize::from(short(list)?))
        .map(|entry| list + 2 + 12 * entry)
        .find(|&entry| short(entry) == Some(0x0112))
        .and_then(|entry| short(entry + 8))
}

// The shorter side of the largest of the images inside, where 0 stands for 256.
fn ico_pixels(bytes: &[u8]) -> Option<u32> {
    let count = u16::from_le_bytes(*bytes.get(4..)?.first_chunk()?);
    let side = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
    bytes
        .get(6..)?
        .as_chunks::<16>()
        .0
        .iter()
        .take(count.into())
        .map(|entry| side(entry[0]).min(side(entry[1])))
        .max()
}

fn webp_sides(bytes: &[u8]) -> Option<(u32, u32)> {
    let little = |at: usize, length: usize| {
        let part = bytes.get(at..at + length)?;
        Some(part.iter().rev().fold(0, |n, &b| n << 8 | u32::from(b)))
    };
    let (width, height) = match bytes.get(12..16)? {
        b"VP8X" => (little(24, 3)? + 1, little(27, 3)? + 1),
        b"VP8 " => (little(26, 2)? & 0x3FFF, little(28, 2)? & 0x3FFF),
        b"VP8L" => {
            let both = little(21, 4)?;
            ((both & 0x3FFF) + 1, (both >> 14 & 0x3FFF) + 1)
        }
        _ => return None,
    };
    Some((width, height))
}

// The first element has to be the drawing, so that a web page holding one is not taken for it.
fn is_svg(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let mut rest = text.trim_start_matches('\u{FEFF}').trim_start();
    loop {
        let end = if rest.starts_with("<!--") {
            "-->"
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            ">"
        } else {
            return rest.starts_with("<svg");
        };
        let Some((_, after)) = rest.split_once(end) else {
            return false;
        };
        rest = after.trim_start();
    }
}
