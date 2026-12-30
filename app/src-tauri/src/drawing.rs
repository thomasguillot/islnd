mod helper;
mod icns;
mod sandbox;
mod source;

use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use islnd_site::bitmap;
use source::Source;

use crate::{
    error::{ErrorCode, Failure},
    locked,
};

pub use helper::run_if_asked;
pub use source::{can_be_drawn, is_too_large};

const DRAW: &str = "--draw-picture";
// What the process that draws sends once WebKit has started, ahead of the PNG.
const READY: u8 = b'R';
const DRAWING_LIMIT: Duration = Duration::from_secs(2);
const TOTAL_LIMIT: Duration = Duration::from_secs(4);
const STOP_CHECK: Duration = Duration::from_millis(50);
const PICTURE_LIMIT: usize = 3 << 20;
// An app's icon holds up to ten pictures, the largest often over 1 MB.
const ICNS_LIMIT: usize = 10 << 20;
/// Whatever a page is given is no larger, before base64.
pub const LARGEST_FILE: usize = ICNS_LIMIT;
// Enough for any picture of `LONGEST_SIDE`, even noise.
const PNG_LIMIT: u64 = 6 << 20;
// The tile of a Mac icon is 824 of these, and the page may cut away what is around it.
const LONGEST_SIDE: u32 = 1024;

/// Turns a picture nobody has checked into a PNG, in a process that is ended when it takes
/// too long or once `stop` is set. `islnd` is the program to start for it. Blocks, so not for
/// the main thread.
pub fn draw_picture(islnd: &Path, picture: &[u8], stop: &AtomicBool) -> Result<Vec<u8>, Failure> {
    static TURN: Mutex<()> = Mutex::new(());
    if is_too_large(picture) {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    let sources = source::read(picture);
    let _turn = locked(&TURN);
    let until = Instant::now() + TOTAL_LIMIT;
    let mut result = Err(refused("nothing that can be drawn"));
    for source in sources {
        result = draw(islnd, source, until, stop);
        if !matches!(&result, Err(failure) if failure.code == ErrorCode::PictureUnsupported) {
            break;
        }
    }
    result
}

fn draw(
    islnd: &Path,
    source: Source,
    mut until: Instant,
    stop: &AtomicBool,
) -> Result<Vec<u8>, Failure> {
    let sides = (source.width, source.height);
    let can_be_turned = bitmap(&source.bytes).is_some();
    let stopped = || stop.load(Ordering::SeqCst);
    if stopped() {
        return Err(ErrorCode::LookUpCancelled.into());
    }
    let mut child = Command::new(islnd)
        .args([DRAW, &sides.0.to_string(), &sides.1.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    // None once it is ready, and then the PNG.
    let (send, sent) = mpsc::channel();
    thread::spawn(move || {
        let (mut stdin, mut stdout) = pipes?;
        stdin.write_all(&source.bytes).ok()?;
        drop(stdin);
        let mut first = [0];
        stdout.read_exact(&mut first).ok()?;
        (first == [READY]).then(|| send.send(None))?.ok()?;
        let mut png = Vec::new();
        stdout.take(PNG_LIMIT + 1).read_to_end(&mut png).ok()?;
        send.send(Some(png)).ok()
    });
    let png = loop {
        let left = until.saturating_duration_since(Instant::now());
        match sent.recv_timeout(left.min(STOP_CHECK)) {
            Ok(None) => until = until.min(Instant::now() + DRAWING_LIMIT),
            Ok(Some(png)) => break Some(png),
            Err(RecvTimeoutError::Timeout) if !left.is_zero() && !stopped() => {}
            Err(_) => break None,
        }
    };
    // WebKit's own processes belong to this one, and macOS ends them with it.
    let _ = child.kill();
    let _ = child.wait();
    match png {
        Some(png) if png.len() as u64 > PNG_LIMIT => Err(ErrorCode::PictureTooLarge.into()),
        Some(png)
            if source::png_sides(&png).is_some_and(|(width, height)| {
                (width, height) == sides || can_be_turned && (height, width) == sides
            }) =>
        {
            Ok(png)
        }
        Some(_) => Err(refused("nothing was drawn")),
        None if stopped() => Err(ErrorCode::LookUpCancelled.into()),
        None => Err(refused("it couldn't be drawn in time")),
    }
}

fn refused(why: &str) -> Failure {
    Failure::new(ErrorCode::PictureUnsupported, why)
}
