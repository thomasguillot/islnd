use std::{
    fs,
    path::{Path, PathBuf},
};

const NAME_BYTE_LIMIT: usize = 255;
const EXTENSION_BYTE_LIMIT: usize = 200;

pub fn free_name(folder: &Path, suggested: &str) -> PathBuf {
    let name = safe_name(suggested);
    let (stem, extension) = split_extension(&name);
    let existing: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
        .collect();
    let mut number = 1;
    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!(" {number}")
        };
        let room = NAME_BYTE_LIMIT - suffix.len() - extension.len();
        let candidate = format!("{}{suffix}{extension}", shorten(stem, room));
        let path = folder.join(&candidate);
        // The listing catches other letter case on volumes that tell it apart.
        if !existing.contains(&candidate.to_lowercase()) && path.symlink_metadata().is_err() {
            return path;
        }
        number += 1;
    }
}

fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let readable: String = last.chars().filter(|&c| !is_unsafe(c)).collect();
    let name = readable
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end();
    if name.is_empty() {
        "download".to_owned()
    } else {
        name.to_owned()
    }
}

fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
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
