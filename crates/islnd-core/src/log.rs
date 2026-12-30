//! Writes to macOS's unified log, as nobody sees the error output of an app opened from the Finder.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    fmt::{Debug, Display},
    panic,
    ptr::NonNull,
    sync::OnceLock,
};

const SUBSYSTEM: &CStr = c"com.thomasguillot.islnd";
const ERROR: u8 = 0x10;

#[unsafe(link_section = "__TEXT,__oslogstring,cstring_literals")]
static FORMAT: [u8; 11] = *b"%{public}s\0";

#[repr(C)]
struct Header([u8; 0]);

unsafe extern "C" {
    static __dso_handle: Header;
    fn os_log_create(subsystem: *const c_char, category: *const c_char) -> Option<NonNull<c_void>>;
    fn _os_log_impl(
        program: *const Header,
        log: *mut c_void,
        kind: u8,
        format: *const c_char,
        values: *const u8,
        size: u32,
    );
}

/// Notes what went wrong. Anyone who can read the log sees it, so it never says which site, page or
/// file it was about.
pub fn log(what: &'static str) {
    #[cfg(debug_assertions)]
    eprintln!("{what}");
    write(what);
}

/// [`log`] with the kind of an error. What the error quotes, like a path, stays out.
pub fn log_error(what: &'static str, error: &(impl Debug + Display + ?Sized)) {
    #[cfg(debug_assertions)]
    eprintln!("{what}: {error}");
    write(&format!("{what}: {}", unquoted(&format!("{error:?}"))));
}

/// Notes where the program panics from now on. The message may hold anything, so it stays out.
pub fn log_panics() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map_or_else(String::new, ToString::to_string);
        write(&format!("panicked at {place}"));
        before(info);
    }));
}

fn unquoted(text: &str) -> String {
    let mut kept = String::new();
    let mut quoted = false;
    let mut characters = text.chars();
    while let Some(c) = characters.next() {
        match c {
            '\\' if quoted => drop(characters.next()),
            '"' => {
                quoted = !quoted;
                if quoted {
                    kept.push('\u{2026}');
                }
            }
            _ if !quoted => kept.push(c),
            _ => {}
        }
    }
    kept
}

fn write(text: &str) {
    static LOG: OnceLock<usize> = OnceLock::new();
    // SAFETY: both strings are constants that end with a zero.
    let log = *LOG.get_or_init(|| unsafe {
        os_log_create(SUBSYSTEM.as_ptr(), c"errors".as_ptr()).map_or(0, |log| log.as_ptr() as usize)
    });
    let Ok(text) = CString::new(text.replace('\0', "")) else {
        return;
    };
    if log == 0 {
        return;
    }
    // One value that isn't a number: a public string, given as the 8 bytes of its address.
    let mut values = [2, 1, 0x22, 8, 0, 0, 0, 0, 0, 0, 0, 0];
    values[4..].copy_from_slice(&(text.as_ptr() as usize).to_ne_bytes());
    // SAFETY: the values match the format, and the text lives until the call has copied it.
    unsafe {
        _os_log_impl(
            &raw const __dso_handle,
            log as *mut c_void,
            ERROR,
            FORMAT.as_ptr().cast(),
            values.as_ptr(),
            values.len() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::{io, path::PathBuf};

    use super::*;
    use crate::Error;

    #[test]
    fn what_an_error_quotes_stays_out() {
        let secret = PathBuf::from("/Users/me/Work \"Mail\".app");
        let error = Error::NotRemovedFiles(vec![(secret, io::Error::other("https://me.test/"))]);
        let said = unquoted(&format!("{error:?}"));
        assert_eq!(
            said,
            "NotRemovedFiles([(\u{2026}, Custom { kind: Other, error: \u{2026} })])"
        );
        let missing = io::Error::from_raw_os_error(2);
        let said = unquoted(&format!("{missing:?}"));
        assert!(said.contains("code: 2, kind: NotFound"), "{said}");
    }
}
