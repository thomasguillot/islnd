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
    let (kind, pixels) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageKind::Png, png_pixels(&bytes))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        (ImageKind::Jpeg, jpeg_pixels(&bytes))
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        (ImageKind::Ico, ico_pixels(&bytes))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        (ImageKind::Webp, webp_pixels(&bytes))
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

// All of these give the shorter side.
fn png_pixels(bytes: &[u8]) -> Option<u32> {
    let number = |at| Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?));
    Some(number(16)?.min(number(20)?))
}

fn jpeg_pixels(bytes: &[u8]) -> Option<u32> {
    let number = |at| Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk()?));
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        match *bytes.get(at + 1)? {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD8 => at += 2,
            0xC0..=0xCF if !matches!(bytes[at + 1], 0xC4 | 0xC8 | 0xCC) => {
                return Some(number(at + 5)?.min(number(at + 7)?).into());
            }
            _ => at += 2 + usize::from(number(at + 2)?),
        }
    }
}

// The largest of the images inside, where 0 stands for 256.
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

fn webp_pixels(bytes: &[u8]) -> Option<u32> {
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
    Some(width.min(height))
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
