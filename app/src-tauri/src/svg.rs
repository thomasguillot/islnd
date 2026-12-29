mod helper;

use std::{
    ffi::OsStr,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError, TryLockError, mpsc},
    thread,
    time::{Duration, Instant},
};

use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

use crate::error::{ErrorCode, Failure};

pub use helper::run_if_asked;

const DRAW: &str = "--draw-svg";
const TIME_LIMIT: Duration = Duration::from_secs(2);
const TURN_CHECK: Duration = Duration::from_millis(20);
const SVG_LIMIT: usize = 1 << 20;
const PNG_LIMIT: u64 = 3 << 20;
const LONGEST_SIDE: f64 = 824.0;
const MOST_STRETCHED: f64 = 20.0;

/// Turns an SVG nobody has checked into a PNG, in a process that is gone within 2 seconds.
/// `islnd` is the program to start for it. Blocks, so it is not for the main thread.
pub fn draw_svg(islnd: &Path, svg: Vec<u8>) -> Result<Vec<u8>, Failure> {
    if svg.len() > SVG_LIMIT {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    let (width, height) = size(&svg).ok_or_else(|| refused("no usable size or proportions"))?;
    let _turn = turn()?;
    let until = Instant::now() + TIME_LIMIT;
    let folder = tempfile::tempdir()?;
    let mut child = Command::new(islnd)
        .args([DRAW, &width.to_string(), &height.to_string()])
        .arg::<&OsStr>(folder.path().canonicalize()?.as_ref())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    let (send, drawn) = mpsc::channel();
    thread::spawn(move || {
        let (mut stdin, stdout) = pipes?;
        stdin.write_all(&svg).ok()?;
        drop(stdin);
        let mut png = Vec::new();
        stdout.take(PNG_LIMIT + 1).read_to_end(&mut png).ok()?;
        send.send(png).ok()
    });
    let png = drawn.recv_timeout(until.saturating_duration_since(Instant::now()));
    // WebKit's own processes belong to this one, and macOS ends them with it.
    let _ = child.kill();
    let _ = child.wait();
    match png {
        Ok(png) if png.len() as u64 > PNG_LIMIT => Err(ErrorCode::PictureTooLarge.into()),
        Ok(png) if png.starts_with(b"\x89PNG\r\n\x1a\n") => Ok(png),
        Ok(_) => Err(refused("nothing was drawn")),
        Err(_) => Err(refused("drawing took too long")),
    }
}

fn refused(why: &str) -> Failure {
    Failure::new(ErrorCode::PictureUnsupported, why)
}

// One at a time. Whoever is before us is done within the limit.
fn turn() -> Result<MutexGuard<'static, ()>, Failure> {
    static TURN: Mutex<()> = Mutex::new(());
    let until = Instant::now() + TIME_LIMIT;
    loop {
        match TURN.try_lock() {
            Ok(turn) => return Ok(turn),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(PoisonError::into_inner(poisoned)),
            Err(TryLockError::WouldBlock) if Instant::now() < until => thread::sleep(TURN_CHECK),
            Err(TryLockError::WouldBlock) => return Err(ErrorCode::Busy.into()),
        }
    }
}

// How large to draw it, from what its first element says.
fn size(svg: &[u8]) -> Option<(u32, u32)> {
    let mut reader = Reader::from_reader(svg);
    let root = loop {
        match reader.read_event().ok()? {
            Event::Start(root) | Event::Empty(root) => break root,
            Event::Eof => return None,
            _ => {}
        }
    };
    let side = |name| length(&attribute(&root, name)?);
    let (width, height) = side("width").zip(side("height")).or_else(|| {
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
    })?;
    let (long, short) = (width.max(height), width.min(height));
    let usable = |side: f64| side > 0.0 && side.is_finite();
    if !usable(width) || !usable(height) || long / short > MOST_STRETCHED {
        return None;
    }
    let pixels = |side: f64| (side / long * LONGEST_SIDE).round() as u32;
    Some((pixels(width), pixels(height)))
}

fn attribute(root: &BytesStart, name: &str) -> Option<String> {
    let value = root.try_get_attribute(name).ok()??.value;
    Some(value.trim().to_owned())
}

fn length(text: &str) -> Option<f64> {
    let units = [
        ("px", 1.0),
        ("pt", 4.0 / 3.0),
        ("pc", 16.0),
        ("in", 96.0),
        ("cm", 96.0 / 2.54),
        ("mm", 96.0 / 25.4),
        ("rem", 16.0),
        ("em", 16.0),
    ];
    let (number, scale) = units
        .iter()
        .find_map(|(unit, scale)| Some((text.strip_suffix(unit)?, *scale)))
        .unwrap_or((text, 1.0));
    Some(number.parse::<f64>().ok()? * scale)
}

#[cfg(test)]
mod tests {
    use super::size;

    fn of(attributes: &str) -> Option<(u32, u32)> {
        size(format!("<?xml version='1.0'?><!-- <a> --><svg {attributes}><rect/></svg>").as_bytes())
    }

    #[test]
    fn the_size_keeps_the_proportions() {
        assert_eq!(of("viewBox='0 0 100 50'"), Some((824, 412)));
        assert_eq!(of("viewBox=' -5,-5\n10 , 20 '"), Some((412, 824)));
        assert_eq!(of("width='50px' height='100'"), Some((412, 824)));
        assert_eq!(of("width='1in' height='2.54cm'"), Some((824, 824)));
        assert_eq!(of("width='1000000' height='1000000'"), Some((824, 824)));
        // Without both sides the view box decides, as it does in a browser.
        for sides in ["width='9'", "width='100%' height='100%'", "width='auto'"] {
            let attributes = format!("{sides} viewBox='0 0 100 50'");
            assert_eq!(of(&attributes), Some((824, 412)), "{sides}");
        }
    }

    #[test]
    fn an_svg_without_usable_proportions_is_refused() {
        assert_eq!(of("viewBox='0 0 200 10'"), Some((824, 41)));
        for attributes in [
            "",
            "width='9'",
            "width='100%' height='100%'",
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
}
