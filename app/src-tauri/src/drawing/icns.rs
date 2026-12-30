use std::cmp::Reverse;

use super::source::{PNG, are_usable, png_sides};

pub const MARK: &[u8] = b"icns";

// A real one has about 20. More would only make looking for their masks slow.
const MOST_ENTRIES: usize = 100;
const JPEG_2000_FILE: &[u8] = b"\0\0\0\x0cjP  ";
const JPEG_2000: &[u8] = b"\xff\x4f\xff\x51";

type Image = (Vec<u8>, (u32, u32));

/// The largest image in the file, and the largest PNG besides, for when that one is damaged. Each
/// comes with nothing else around it: a PNG as it is, any other kind as an ICNS of its own.
/// Whatever is cut short or makes no sense counts as not being there.
pub fn largest(icns: &[u8]) -> Vec<Image> {
    let mut images: Vec<_> = entries(icns)
        .filter_map(|(kind, image)| Some((kind, image, sides(icns, kind, image)?)))
        .filter(|(_, _, sides)| are_usable(*sides))
        .collect();
    let is_png = |image: &[u8]| image.starts_with(PNG);
    images.sort_by_key(|(_, image, (width, height))| {
        Reverse((width * height, is_png(image), image.len()))
    });
    let mut images = images.into_iter();
    let first = images.next();
    let second = images.find(|(_, image, _)| is_png(image));
    let alone = |(kind, image, sides)| Some((alone(icns, kind, image)?, sides));
    first.into_iter().chain(second).filter_map(alone).collect()
}

fn alone(icns: &[u8], kind: &[u8], image: &[u8]) -> Option<Vec<u8>> {
    if image.starts_with(PNG) {
        return Some(image.to_owned());
    }
    let mut parts = entry(kind, image);
    if let Some((mask, _)) = mask(kind) {
        parts.extend(entry(mask, find(icns, mask)?));
    }
    Some(entry(MARK, &parts))
}

fn entries(icns: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = icns.get(8..).unwrap_or_default();
    std::iter::from_fn(move || {
        let (kind, after) = rest.split_at_checked(4)?;
        let length = u32::from_be_bytes(*after.first_chunk()?) as usize;
        let image = rest.get(8..length)?;
        rest = &rest[length..];
        Some((kind, image))
    })
    .take(MOST_ENTRIES)
}

fn entry(kind: &[u8], image: &[u8]) -> Vec<u8> {
    let length = image.len() as u32 + 8;
    [kind, &length.to_be_bytes(), image].concat()
}

fn find<'a>(icns: &'a [u8], wanted: &[u8]) -> Option<&'a [u8]> {
    let mut entries = entries(icns);
    entries.find_map(|(kind, image)| (kind == wanted).then_some(image))
}

// Only a PNG or JPEG 2000 says itself how large it is.
fn sides(icns: &[u8], kind: &[u8], image: &[u8]) -> Option<(u32, u32)> {
    if image.starts_with(PNG) {
        return png_sides(image);
    }
    let side = match kind {
        b"ic04" | b"icp4" => 16,
        b"icsb" => 18,
        b"ic05" | b"icp5" | b"ic11" => 32,
        b"icsB" => 36,
        b"icp6" | b"ic12" => 64,
        b"ic07" => 128,
        b"ic08" | b"ic13" => 256,
        b"ic09" | b"ic14" => 512,
        b"ic10" => 1024,
        _ => {
            let (mask, side) = mask(kind)?;
            let pixels = (side * side) as usize;
            return (find(icns, mask)?.len() == pixels).then_some((side, side));
        }
    };
    let is_whole = if image.starts_with(JPEG_2000_FILE) || image.starts_with(JPEG_2000) {
        jpeg_2000_sides(image)? == (side, side)
    } else {
        image.starts_with(b"ARGB")
    };
    is_whole.then_some((side, side))
}

// Colors without transparency, which is in an entry of its own, a byte for each pixel.
fn mask(kind: &[u8]) -> Option<(&'static [u8], u32)> {
    match kind {
        b"is32" => Some((b"s8mk", 16)),
        b"il32" => Some((b"l8mk", 32)),
        b"ih32" => Some((b"h8mk", 48)),
        b"it32" => Some((b"t8mk", 128)),
        _ => None,
    }
}

fn jpeg_2000_sides(image: &[u8]) -> Option<(u32, u32)> {
    let start = image
        .windows(JPEG_2000.len())
        .position(|part| part == JPEG_2000)?;
    let number = |at: usize| Some(u32::from_be_bytes(*image.get(start + at..)?.first_chunk()?));
    let side = |end, from| number(end)?.checked_sub(number(from)?);
    side(8, 16).zip(side(12, 20))
}

#[cfg(test)]
mod tests {
    use super::{MARK, entry, largest};

    fn icns(entries: &[(&[u8], &[u8])]) -> Vec<u8> {
        let parts: Vec<_> = entries
            .iter()
            .flat_map(|(kind, image)| entry(kind, image))
            .collect();
        entry(MARK, &parts)
    }

    fn png(side: u32) -> Vec<u8> {
        let side = side.to_be_bytes();
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", &side[..], &side].concat()
    }

    fn jpeg_2000(side: u32, offset: u32) -> Vec<u8> {
        let mut image = [super::JPEG_2000_FILE, super::JPEG_2000, &[0, 41, 0, 0]].concat();
        for number in [side + offset, side, offset, 0] {
            image.extend(number.to_be_bytes());
        }
        image
    }

    fn side(icns: &[u8]) -> Option<u32> {
        largest(icns).first().map(|(_, (width, _))| *width)
    }

    #[test]
    fn the_largest_image_is_taken_out_whatever_its_kind_and_place() {
        let (small, large) = (png(32), png(1024));
        let file = icns(&[(b"ic11", &small), (b"ic10", &large), (b"ic07", &png(128))]);
        assert_eq!(
            largest(&file),
            [(large, (1024, 1024)), (png(128), (128, 128))]
        );

        let drawing = jpeg_2000(512, 7);
        let file = icns(&[(b"ic09", &drawing), (b"ic11", &small)]);
        let alone = icns(&[(b"ic09", &drawing)]);
        assert_eq!(largest(&file), [(alone, (512, 512)), (small, (32, 32))]);

        let file = icns(&[(b"icsb", b"ARGB..."), (b"ic04", b"ARGB...")]);
        let alone = icns(&[(b"icsb", b"ARGB...")]);
        assert_eq!(largest(&file), [(alone, (18, 18))]);
    }

    #[test]
    fn an_older_image_comes_with_its_mask_or_not_at_all() {
        let mask = [255; 48 * 48];
        let file = icns(&[
            (b"TOC ", b"it32"),
            (b"h8mk", &mask),
            (b"it32", b"colors"),
            (b"ih32", b"colors"),
        ]);
        let alone = icns(&[(b"ih32", b"colors"), (b"h8mk", &mask)]);
        assert_eq!(largest(&file), [(alone, (48, 48))]);
        let file = icns(&[(b"ih32", b"colors"), (b"h8mk", &mask[1..])]);
        assert_eq!(largest(&file), []);
    }

    #[test]
    fn a_png_is_known_by_its_contents_and_goes_before_another_kind_of_its_size() {
        let drawing = jpeg_2000(512, 0);
        for kinds in [[b"ic09", b"ic14"], [b"ic14", b"ic09"]] {
            let file = icns(&[(kinds[0], &drawing), (kinds[1], &png(512))]);
            assert_eq!(largest(&file), [(png(512), (512, 512))]);
        }
        // Without the mask that colors of this kind would need.
        let file = icns(&[(b"it32", &png(128))]);
        assert_eq!(largest(&file), [(png(128), (128, 128))]);
    }

    #[test]
    fn an_image_that_lies_about_its_size_is_passed_over() {
        let good = png(32);
        for bad in [png(0), png(4097), png(u32::MAX)] {
            assert_eq!(side(&icns(&[(b"ic10", &bad), (b"ic11", &good)])), Some(32));
        }
        for bad in [jpeg_2000(513, 0), jpeg_2000(0, 9), jpeg_2000(u32::MAX, 0)] {
            assert_eq!(side(&icns(&[(b"ic09", &bad), (b"ic11", &good)])), Some(32));
        }
        assert_eq!(side(&icns(&[(b"ic09", b"neither")])), None);
    }

    #[test]
    fn lengths_that_are_wrong_end_the_file_and_nothing_else() {
        assert_eq!(side(&icns(&[])), None);
        assert_eq!(side(MARK), None);
        let good = icns(&[(b"ic11", &png(32))]);
        for length in [0, 7, 100, u32::MAX - 7, u32::MAX] {
            let mut file = good.clone();
            file.extend(b"ic10");
            file.extend(length.to_be_bytes());
            file.extend(png(1024));
            assert_eq!(side(&file), Some(32), "{length}");
        }
        // Nobody needs the length of the whole.
        let mut file = good.clone();
        file[4..8].copy_from_slice(&[0xFF; 4]);
        assert_eq!(side(&file), Some(32));
    }

    #[test]
    fn a_file_cut_anywhere_or_with_any_byte_changed_is_read_or_refused() {
        let file = icns(&[
            (b"is32", b"colors"),
            (b"s8mk", &[255; 256]),
            (b"ic09", &jpeg_2000(512, 0)),
            (b"ic11", &png(32)),
        ]);
        assert_eq!(side(&file), Some(512));
        for end in 0..file.len() {
            assert!([None, Some(16), Some(512)].contains(&side(&file[..end])));
        }
        for at in 0..file.len() {
            for byte in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut changed = file.clone();
                changed[at] = byte;
                let _ = largest(&changed);
            }
        }
    }
}
