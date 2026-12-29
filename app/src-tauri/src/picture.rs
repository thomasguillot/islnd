use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::error::{ErrorCode, Failure};

const LIMIT: u64 = 3 << 20;

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

/// Reads a picture the person chose. Its contents decide what it is, not its name. An SVG
/// comes back as the PNG that `draw` makes of it.
pub fn read(
    path: &Path,
    draw: impl FnOnce(Vec<u8>) -> Result<Vec<u8>, Failure>,
) -> Result<String, Failure> {
    // Asked before opening, which would wait for ever on a pipe.
    if !fs::metadata(path)?.is_file() {
        return Err(ErrorCode::PictureUnsupported.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    if is_svg(&bytes) {
        return Ok(data_url("image/png", &draw(bytes)?));
    }
    let mime = kind(&bytes).ok_or(ErrorCode::PictureUnsupported)?;
    Ok(data_url(mime, &bytes))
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
