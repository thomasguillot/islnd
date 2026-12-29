mod helper;
mod source;

use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError, TryLockError, mpsc},
    thread,
    time::{Duration, Instant},
};

use crate::error::{ErrorCode, Failure};

pub use helper::run_if_asked;

const DRAW: &str = "--draw-picture";
// What the process that draws sends once WebKit has started, ahead of the PNG.
const READY: u8 = b'R';
const DRAWING_LIMIT: Duration = Duration::from_secs(2);
const TOTAL_LIMIT: Duration = Duration::from_secs(4);
const TURN_CHECK: Duration = Duration::from_millis(20);
const PICTURE_LIMIT: usize = 1 << 20;
const PNG_LIMIT: u64 = 3 << 20;
const LONGEST_SIDE: u32 = 824;

/// Turns an SVG or ICO nobody has checked into a PNG, in a process that is ended when it takes
/// too long. `islnd` is the program to start for it. Blocks, so not for the main thread.
pub fn draw_picture(islnd: &Path, picture: &[u8]) -> Result<Vec<u8>, Failure> {
    if picture.len() > PICTURE_LIMIT {
        return Err(ErrorCode::PictureTooLarge.into());
    }
    let source = source::read(picture).ok_or_else(|| refused("no usable size or proportions"))?;
    let _turn = turn()?;
    let until = Instant::now() + TOTAL_LIMIT;
    let mut child = Command::new(islnd)
        .args([DRAW, &source.width.to_string(), &source.height.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    let (ready, started) = mpsc::channel();
    let (send, drawn) = mpsc::channel();
    thread::spawn(move || {
        let (mut stdin, mut stdout) = pipes?;
        stdin.write_all(&source.bytes).ok()?;
        drop(stdin);
        let mut first = [0];
        stdout.read_exact(&mut first).ok()?;
        (first == [READY]).then(|| ready.send(()))?.ok()?;
        let mut png = Vec::new();
        stdout.take(PNG_LIMIT + 1).read_to_end(&mut png).ok()?;
        send.send(png).ok()
    });
    let left = || until.saturating_duration_since(Instant::now());
    let png = started
        .recv_timeout(left())
        .and_then(|()| drawn.recv_timeout(left().min(DRAWING_LIMIT)));
    // WebKit's own processes belong to this one, and macOS ends them with it.
    let _ = child.kill();
    let _ = child.wait();
    match png {
        Ok(png) if png.len() as u64 > PNG_LIMIT => Err(ErrorCode::PictureTooLarge.into()),
        Ok(png) if png.starts_with(source::PNG) => Ok(png),
        Ok(_) => Err(refused("nothing was drawn")),
        Err(_) => Err(refused("it couldn't be drawn in time")),
    }
}

fn refused(why: &str) -> Failure {
    Failure::new(ErrorCode::PictureUnsupported, why)
}

// One at a time. Whoever is before us is done within the limit.
fn turn() -> Result<MutexGuard<'static, ()>, Failure> {
    static TURN: Mutex<()> = Mutex::new(());
    let until = Instant::now() + TOTAL_LIMIT;
    loop {
        match TURN.try_lock() {
            Ok(turn) => return Ok(turn),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(PoisonError::into_inner(poisoned)),
            Err(TryLockError::WouldBlock) if Instant::now() < until => thread::sleep(TURN_CHECK),
            Err(TryLockError::WouldBlock) => return Err(ErrorCode::Busy.into()),
        }
    }
}
