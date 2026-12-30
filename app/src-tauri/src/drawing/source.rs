use islnd_site::{ImageKind, bitmap};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

use super::{ICNS_LIMIT, LONGEST_SIDE, PICTURE_LIMIT, icns};

pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const ICO: &[u8] = &[0, 0, 1, 0];

const MOST_STRETCHED: f64 = 20.0;
// More than this isn't worth decoding.
const PIXEL_LIMIT: u32 = 4096;
// An SVG or ICO of this size has no good reason to be.
const DRAWING_LIMIT: usize = 1 << 20;

/// What to draw, and how large.
pub struct Source {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Whether it is of a kind that can be drawn, going by its contents.
pub fn can_be_drawn(picture: &[u8]) -> bool {
    bitmap(picture).is_some()
        || picture.starts_with(ICO)
        || picture.starts_with(icns::MARK)
        || is_svg(picture)
}

pub fn is_too_large(picture: &[u8]) -> bool {
    exceeds(picture, PICTURE_LIMIT)
}

/// As above, for what `read` gave: a bitmap may have come out of an ICNS.
pub fn is_too_large_to_draw(picture: &[u8]) -> bool {
    exceeds(picture, ICNS_LIMIT)
}

fn exceeds(picture: &[u8], bitmap_limit: usize) -> bool {
    match bitmap(picture) {
        Some((_, sides)) => {
            let (width, height) = sides.unwrap_or_default();
            picture.len() > bitmap_limit || width.max(height) > PIXEL_LIMIT
        }
        None if picture.starts_with(icns::MARK) => picture.len() > ICNS_LIMIT,
        None => picture.len() > DRAWING_LIMIT,
    }
}

/// How a page names its kind.
pub fn mime(picture: &[u8]) -> &'static str {
    match bitmap(picture) {
        Some((ImageKind::Jpeg, _)) => "image/jpeg",
        Some((ImageKind::Webp, _)) => "image/webp",
        Some(_) => "image/png",
        None if picture.starts_with(ICO) => "image/x-icon",
        None if picture.starts_with(icns::MARK) => "image/x-icns",
        None => "image/svg+xml",
    }
}

/// What to draw, and what to try if that fails, which only an ICNS has. An SVG fills the longest
/// side. An ICO or ICNS gives its largest image. That and every other picture is only ever made
/// smaller.
pub fn read(picture: &[u8]) -> Vec<Source> {
    let images = if let Some((_, sides)) = bitmap(picture) {
        sides
            .map(|sides| (picture.to_owned(), sides))
            .into_iter()
            .collect()
    } else if picture.starts_with(ICO) {
        largest(picture).into_iter().collect()
    } else if picture.starts_with(icns::MARK) {
        icns::largest(picture)
    } else {
        let drawing = svg_size(picture).and_then(|sides| {
            let scale = f64::from(LONGEST_SIDE) / sides.0.max(sides.1);
            scaled(picture.to_owned(), sides, scale)
        });
        return drawing.into_iter().collect();
    };
    images
        .into_iter()
        .filter_map(|(image, (width, height))| {
            let scale = f64::from(LONGEST_SIDE) / f64::from(width.max(height));
            scaled(image, (width.into(), height.into()), scale.min(1.0))
        })
        .collect()
}

fn scaled(bytes: Vec<u8>, (width, height): (f64, f64), scale: f64) -> Option<Source> {
    let usable = |side: f64| side > 0.0 && side.is_finite();
    let stretched = width.max(height) / width.min(height);
    if !usable(width) || !usable(height) || stretched > MOST_STRETCHED {
        return None;
    }
    let pixels = |side: f64| (side * scale).round().max(1.0) as u32;
    Some(Source {
        bytes,
        width: pixels(width),
        height: pixels(height),
    })
}

// On its own, so that nothing else in the file is decoded: a PNG as it is, a bitmap as an ICO.
fn largest(ico: &[u8]) -> Option<(Vec<u8>, (u32, u32))> {
    let count = u16::from_le_bytes(*ico.get(4..)?.first_chunk()?);
    let entries = ico.get(6..)?.as_chunks::<16>().0;
    let (entry, image, (width, height)) = entries
        .iter()
        .take(count.into())
        .filter_map(|entry| {
            let start = little(entry, 12)? as usize;
            let image = ico.get(start..start.checked_add(little(entry, 8)? as usize)?)?;
            Some((entry, image, sides(image)?))
        })
        .filter(|(_, _, sides)| are_usable(*sides))
        .max_by_key(|(_, image, (width, height))| (width * height, image.len()))?;
    if image.starts_with(PNG) {
        return Some((image.to_owned(), (width, height)));
    }
    // 256 is written as 0.
    let mut alone = [ICO, &[1, 0, width as u8, height as u8], &entry[2..12]].concat();
    alone.extend(22_u32.to_le_bytes());
    alone.extend(image);
    Some((alone, (width, height)))
}

pub fn are_usable((width, height): (u32, u32)) -> bool {
    [width, height]
        .iter()
        .all(|side| (1..=PIXEL_LIMIT).contains(side))
}

// The image's own word, as the list in front is often wrong. A bitmap counts its mask as well.
fn sides(image: &[u8]) -> Option<(u32, u32)> {
    if image.starts_with(PNG) {
        return png_sides(image);
    }
    let height = little(image, 8)?.cast_signed().unsigned_abs() / 2;
    (little(image, 0)? >= 40).then_some((little(image, 4)?, height))
}

pub fn png_sides(png: &[u8]) -> Option<(u32, u32)> {
    let side = |at| Some(u32::from_be_bytes(*png.get(at..)?.first_chunk()?));
    png.starts_with(PNG).then(|| side(16).zip(side(20)))?
}

fn little(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

fn is_svg(bytes: &[u8]) -> bool {
    let start = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let start = start.trim_ascii_start();
    let is_markup = start.starts_with(b"<?xml")
        || start.starts_with(b"<!--")
        || start.starts_with(b"<!DOCTYPE svg")
        || start.starts_with(b"<svg");
    is_markup
        && start[..start.len().min(4096)]
            .windows(4)
            .any(|w| w == b"<svg")
}

// From what its first element says.
fn svg_size(svg: &[u8]) -> Option<(f64, f64)> {
    let mut reader = Reader::from_reader(svg);
    let root = loop {
        match reader.read_event().ok()? {
            Event::Start(root) | Event::Empty(root) => break root,
            Event::Eof => return None,
            _ => {}
        }
    };
    let side = |name| length(&attribute(&root, name)?);
    side("width").zip(side("height")).or_else(|| {
        let view_box = attribute(&root, "viewBox")?;
        let numbers = view_box
            .split([' ', ',', '\t', '\r', '\n'])
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().ok())
            .collect::<Option<Vec<f64>>>()?;
        let [_, _, width, height] = numbers[..] else {
            return None;
        };
        Some((width, height))
    })
}

fn attribute(root: &BytesStart, name: &str) -> Option<String> {
    let value = root.try_get_attribute(name).ok()??.value;
    Some(value.trim().to_owned())
}

fn length(text: &str) -> Option<f64> {
    text.strip_suffix("px").unwrap_or(text).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::read;

    fn size(picture: &[u8]) -> Option<(u32, u32)> {
        read(picture)
            .first()
            .map(|source| (source.width, source.height))
    }

    fn of(attributes: &str) -> Option<(u32, u32)> {
        size(format!("<?xml version='1.0'?><!-- <a> --><svg {attributes}><rect/></svg>").as_bytes())
    }

    #[test]
    fn the_size_keeps_the_proportions() {
        assert_eq!(of("viewBox='0 0 100 50'"), Some((1024, 512)));
        assert_eq!(of("viewBox=' -5,-5\n10 , 20 '"), Some((512, 1024)));
        assert_eq!(of("width='50px' height='100'"), Some((512, 1024)));
        assert_eq!(of("width='1000000' height='1000000'"), Some((1024, 1024)));
        // Without both sides the view box decides, as it does in a browser.
        for sides in ["width='9'", "width='1in' height='1in'", "width='auto'"] {
            let attributes = format!("{sides} viewBox='0 0 100 50'");
            assert_eq!(of(&attributes), Some((1024, 512)), "{sides}");
        }
    }

    #[test]
    fn an_svg_without_usable_proportions_is_refused() {
        assert_eq!(of("viewBox='0 0 200 10'"), Some((1024, 51)));
        for attributes in [
            "",
            "width='9'",
            "width='100%' height='100%'",
            "width='1em' height='1em'",
            "width='0' height='0'",
            "width='-1' height='-1'",
            "width='NaN' height='5'",
            "width='inf' height='inf'",
            "viewBox='0 0 100'",
            "viewBox='0 0 201 10'",
            "width='10' height='201'",
        ] {
            assert_eq!(of(attributes), None, "{attributes}");
        }
        assert_eq!(size(b"<svg viewBox='0 0 1 1'"), None);
        assert_eq!(size(b""), None);
    }

    #[test]
    fn an_ico_cut_anywhere_or_with_any_byte_changed_is_read_or_refused() {
        let image = [
            &40_u32.to_le_bytes()[..],
            &[1, 0, 0, 0, 2, 0, 0, 0],
            &[0; 36],
        ]
        .concat();
        let mut ico = vec![0, 0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 0, 32, 0];
        ico.extend((image.len() as u32).to_le_bytes());
        ico.extend(22_u32.to_le_bytes());
        ico.extend(&image);
        assert_eq!(size(&ico), Some((1, 1)));
        for end in 0..ico.len() {
            assert_eq!(size(&ico[..end]), None);
        }
        for at in 0..ico.len() {
            for byte in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut changed = ico.clone();
                changed[at] = byte;
                let _ = size(&changed);
            }
        }
    }
}
