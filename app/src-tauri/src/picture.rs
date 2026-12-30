use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::{
    drawing::{LARGEST_FILE, can_be_drawn, is_too_large},
    error::{ErrorCode, Failure},
};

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
        .take(LARGEST_FILE as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads a picture the page was given, in base64.
pub fn decode(picture: &str) -> Result<Vec<u8>, Failure> {
    // Base64 writes 3 bytes as 4, so this is checked before anything is decoded.
    if picture.len() > (LARGEST_FILE / 3 + 1) * 4 {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    STANDARD
        .decode(picture)
        .map_err(|e| Failure::new(ErrorCode::PictureUnsupported, e))
}

/// Gives a picture as the page can draw it: the PNG that `draw` makes of it. Its contents decide
/// what it is, not its name.
pub fn for_page(
    picture: &[u8],
    draw: impl FnOnce(&[u8]) -> Result<Vec<u8>, Failure>,
) -> Result<String, Failure> {
    if !can_be_drawn(picture) {
        return Err(ErrorCode::PictureUnsupported.into());
    }
    if is_too_large(picture) {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    Ok(data_url("image/png", &draw(picture)?))
}
