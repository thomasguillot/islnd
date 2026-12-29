use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::{
    drawing::ICO,
    error::{ErrorCode, Failure},
};

const LIMIT: usize = 3 << 20;

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

/// Reads a picture the person chose, as far as it can be one.
pub fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    // Asked before opening, which would wait for ever on a pipe.
    if !fs::metadata(path)?.is_file() {
        return Err(ErrorCode::PictureUnsupported.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads a picture the page was given, in base64.
pub fn decode(picture: &str) -> Result<Vec<u8>, Failure> {
    // Base64 writes 3 bytes as 4, so this is checked before anything is decoded.
    if picture.len() > (LIMIT / 3 + 1) * 4 {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    STANDARD
        .decode(picture)
        .map_err(|e| Failure::new(ErrorCode::PictureUnsupported, e))
}

/// Gives a picture as the page can draw it. Its contents decide what it is, not its name. An
/// SVG or ICO becomes the PNG that `draw` makes of it.
pub fn for_page(
    picture: &[u8],
    draw: impl FnOnce(&[u8]) -> Result<Vec<u8>, Failure>,
) -> Result<String, Failure> {
    if picture.len() > LIMIT {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    if is_svg(picture) || picture.starts_with(ICO) {
        return Ok(data_url("image/png", &draw(picture)?));
    }
    let mime = kind(picture).ok_or(ErrorCode::PictureUnsupported)?;
    Ok(data_url(mime, picture))
}

// The kinds the page can draw.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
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
