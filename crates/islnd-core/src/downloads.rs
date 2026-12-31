use std::{
    fs,
    path::{Path, PathBuf},
};

use objc2_foundation::{NSComparisonResult, NSString};

use crate::record::{is_direction_change, is_invisible};

const NAME_BYTE_LIMIT: usize = 255;
const EXTENSION_BYTE_LIMIT: usize = 200;

pub fn free_name(folder: &Path, suggested: &str, taken: &[PathBuf]) -> PathBuf {
    let name = safe_name(suggested);
    let (stem, mut extension) = split_extension(&name);
    if !is_visible(stem) && !is_visible(extension.trim_start_matches('.')) {
        extension = "";
    }
    let listed = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name());
    let downloading = taken
        .iter()
        .filter_map(|path| path.file_name().map(ToOwned::to_owned));
    let existing: Vec<_> = listed
        .chain(downloading)
        .map(|name| NSString::from_str(&name.to_string_lossy()))
        .collect();
    let mut number = 1;
    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!(" {number}")
        };
        let room = NAME_BYTE_LIMIT - suffix.len() - extension.len();
        let mut short = shorten(stem, room);
        if !is_visible(short) {
            short = "download";
        }
        let candidate = format!("{short}{suffix}{extension}");
        let path = folder.join(&candidate);
        let wanted = NSString::from_str(&candidate);
        // Like APFS, this ignores letter case and how accented letters are composed.
        let listed = existing
            .iter()
            .any(|name| name.caseInsensitiveCompare(&wanted) == NSComparisonResult::Same);
        if !listed && path.symlink_metadata().is_err() {
            return path;
        }
        number += 1;
    }
}

fn is_visible(text: &str) -> bool {
    text.chars().any(|c| !c.is_whitespace() && !is_invisible(c))
}

fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let readable: String = last
        .chars()
        .filter(|&c| !c.is_control() && !is_direction_change(c))
        .collect();
    let name = readable
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end();
    if name.is_empty() {
        "download".to_owned()
    } else {
        name.to_owned()
    }
}

fn split_extension(name: &str) -> (&str, &str) {
    let Some(mut dot) = name.rfind('.') else {
        return (name, "");
    };
    let before = &name.as_bytes()[..dot];
    if before.len() > 4 && before[before.len() - 4..].eq_ignore_ascii_case(b".tar") {
        dot -= 4;
    }
    let (stem, extension) = name.split_at(dot);
    if extension.len() > EXTENSION_BYTE_LIMIT || extension.contains(char::is_whitespace) {
        (name, "")
    } else {
        (stem, extension)
    }
}

fn shorten(stem: &str, limit: usize) -> &str {
    if stem.len() <= limit {
        return stem;
    }
    stem[..stem.floor_char_boundary(limit)].trim_end()
}
