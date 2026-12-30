use std::{
    cell::Cell,
    env,
    io::{self, Read, Write},
    mem::zeroed,
    process::exit,
    ptr::{self, NonNull},
    slice,
    sync::atomic::{AtomicI32, Ordering},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use block2::{DynBlock, RcBlock};
use islnd_site::bitmap;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBitmapImageFileType, NSBitmapImageRep,
    NSColorSpace, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect,
    NSRunLoop, NSSize, NSString, ns_string,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};

use super::{
    DRAW, ICNS_LIMIT, LONGEST_SIDE, READY, TOTAL_LIMIT, icns,
    sandbox::{Locked, lock_down},
    source,
};

const MEMORY_LIMIT: u64 = 1 << 30;
const MEMORY_CHECK: Duration = Duration::from_millis(20);

// WebKit's processes that decode and draw, once they are known.
static WORKERS: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];

/// Draws the picture on standard input and never returns, if that is what this process is for.
/// Anyone can start it that way, so it gives up everything else before it reads a thing.
pub fn run_if_asked() {
    let mut args = env::args_os().skip(1);
    if args.next().is_none_or(|first| first != DRAW) {
        return;
    }
    thread::spawn(|| {
        // Islnd ends this process in time. The limit here is for when Islnd itself is gone.
        let until = Instant::now() + TOTAL_LIMIT;
        while Instant::now() < until && WORKERS.iter().map(memory).sum::<u64>() < MEMORY_LIMIT {
            thread::sleep(MEMORY_CHECK);
        }
        exit(1);
    });
    let sides: Option<Vec<u32>> = args.map(|side| side.to_str()?.parse().ok()).collect();
    if let Some([width, height]) = sides.as_deref()
        && [width, height]
            .iter()
            .all(|side| (1..=LONGEST_SIDE).contains(*side))
    {
        lock_down().and_then(|locked| draw(&locked, *width, *height));
    }
    exit(1);
}

// 0 when it isn't running.
fn memory(process: &AtomicI32) -> u64 {
    // SAFETY: plain numbers, for which 0 is a value.
    let mut usage: libc::rusage_info_v4 = unsafe { zeroed() };
    let process = process.load(Ordering::Relaxed);
    // SAFETY: the buffer is of the kind that is asked for.
    let result =
        unsafe { libc::proc_pid_rusage(process, libc::RUSAGE_INFO_V4, (&raw mut usage).cast()) };
    if process > 0 && result == 0 {
        usage.ri_phys_footprint
    } else {
        0
    }
}

fn draw(_: &Locked, width: u32, height: u32) -> Option<()> {
    let mut picture = Vec::new();
    let limit = ICNS_LIMIT as u64 + 1;
    io::stdin().take(limit).read_to_end(&mut picture).ok()?;
    if picture.is_empty() || source::is_too_large_to_draw(&picture) {
        return None;
    }
    // Pixels stay sharp unless there are more of them than there is room for.
    let sides = bitmap(&picture).and_then(|(_, sides)| sides);
    let rendering = if sides.is_some_and(|sides| sides > (width, height)) {
        "auto"
    } else {
        "pixelated"
    };
    let is_icns = picture.starts_with(icns::MARK);
    let url = format!(
        "data:{};base64,{}",
        source::mime(&picture),
        STANDARD.encode(&picture)
    );
    // Not shown, only measured.
    let measured = if sides.is_some() {
        format!("<img hidden src={url}>")
    } else {
        String::new()
    };
    let page = NSString::from_str(&format!(
        "<!doctype html><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; \
         img-src data:; style-src 'unsafe-inline'\"><style>html{{height:100%;background:\
         url({url}) 0 0/100% 100% no-repeat;image-rendering:{rendering}}}</style>{measured}"
    ));

    let mtm = MainThreadMarker::new()?;
    // Keeps a second Islnd out of the Dock.
    NSApplication::sharedApplication(mtm)
        .setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let delegate = Delegate::new(mtm, page);
    // SAFETY: called on the main thread, and "drawsBackground" takes a boolean.
    let _view = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        // Not documented, so it may be gone one day. The picture would have a white background.
        if !config.respondsToSelector(sel!(_setDrawsBackground:)) {
            return None;
        }
        let _: () = msg_send![&config, _setDrawsBackground: false];
        if is_icns {
            // Not documented either. WebKit decodes this kind for nobody who doesn't ask for it.
            if !config.respondsToSelector(sel!(_setAdditionalSupportedImageTypes:)) {
                return None;
            }
            let types = NSArray::from_slice(&[ns_string!("com.apple.icns")]);
            let _: () = msg_send![&config, _setAdditionalSupportedImageTypes: &*types];
        }
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(width.into(), height.into()));
        let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config);
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // Starts WebKit's processes, so that the time that takes isn't counted as drawing.
        view.loadHTMLString_baseURL(ns_string!(""), None);
        view
    };
    NSRunLoop::mainRunLoop().run();
    None
}

struct Pages {
    // Taken once the empty page before it has been drawn.
    picture: Cell<Option<Retained<NSString>>>,
    allowed: Cell<u8>,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Pages]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl WKNavigationDelegate for Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _: &WKWebView,
            _: &WKNavigationAction,
            answer: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let left = self.ivars().allowed.get();
            self.ivars().allowed.set(left.saturating_sub(1));
            answer.call((if left == 0 {
                WKNavigationActionPolicy::Cancel
            } else {
                WKNavigationActionPolicy::Allow
            },));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            let Some(next) = self.ivars().picture.take() else {
                return turn(view);
            };
            let view = view.retain();
            let drawing = view.clone();
            let done = RcBlock::new(move |_: *mut NSImage, _: *mut NSError| {
                watch_memory(&view);
                send(&[READY]);
                // SAFETY: called on the main thread.
                unsafe { view.loadHTMLString_baseURL(&next, None) };
            });
            // SAFETY: called on the main thread.
            unsafe { drawing.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _: &WKWebView) {
            exit(1);
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, picture: Retained<NSString>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Pages {
            picture: Cell::new(Some(picture)),
            allowed: Cell::new(2),
        });
        // SAFETY: the plain init of NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

// A photo can say that the camera was held on its side, and WebKit shows it upright. Only WebKit
// knows for certain, as each kind of picture has its own ways to say so.
fn turn(view: &WKWebView) {
    let script =
        "(image => image ? image.naturalWidth - image.naturalHeight : 0)(document.images[0])";
    let view = view.retain();
    let asked = view.clone();
    let done = RcBlock::new(move |wider: *mut AnyObject, _: *mut NSError| {
        // SAFETY: WebKit gives an object or null.
        let wider = unsafe { wider.as_ref() }.and_then(|wider| wider.downcast_ref::<NSNumber>());
        let NSSize { width, height } = view.frame().size;
        if wider.map_or(0.0, NSNumber::doubleValue) * (width - height) < 0.0 {
            view.setFrameSize(NSSize::new(height, width));
        }
        draw_out(&view);
    });
    // SAFETY: called on the main thread, and WebKit copies the block.
    unsafe {
        asked.evaluateJavaScript_completionHandler(&NSString::from_str(script), Some(&done));
    }
}

fn draw_out(view: &WKWebView) {
    let drawing = view.retain();
    let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
        // SAFETY: WebKit gives an image or null.
        let image = unsafe { image.as_ref() };
        let Some(png) = image.and_then(|image| png(image, drawing.frame().size)) else {
            exit(1);
        };
        send(&png);
        exit(0);
    });
    // SAFETY: called on the main thread.
    unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &done) };
}

// Not documented either. Without it, only the time is limited.
fn watch_memory(view: &WKWebView) {
    let [web, gpu] = &WORKERS;
    // SAFETY: both take nothing and give a process ID.
    unsafe {
        if view.respondsToSelector(sel!(_webProcessIdentifier)) {
            web.store(msg_send![view, _webProcessIdentifier], Ordering::Relaxed);
        }
        if view.respondsToSelector(sel!(_gpuProcessIdentifier)) {
            gpu.store(msg_send![view, _gpuProcessIdentifier], Ordering::Relaxed);
        }
    }
}

fn send(bytes: &[u8]) {
    let mut out = io::stdout().lock();
    if out.write_all(bytes).and_then(|()| out.flush()).is_err() {
        exit(1);
    }
}

// Drawn again because a snapshot has as many pixels as the screen would show. None when it is
// empty, which is also what a broken SVG looks like.
fn png(image: &NSImage, size: NSSize) -> Option<Vec<u8>> {
    let (width, height) = (size.width as isize, size.height as isize);
    // SAFETY: AppKit makes the pixels, 4 bytes for each, and they live as long as `pixels`.
    unsafe {
        let pixels = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), ptr::null_mut(), width, height, 8, 4, true, false,
            NSDeviceRGBColorSpace, width * 4, 32,
        )?
        .bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&pixels)?;
        NSGraphicsContext::setCurrentContext(Some(&context));
        image.drawInRect(NSRect::new(NSPoint::ZERO, size));
        context.flushGraphics();
        let start = NonNull::new(pixels.bitmapData())?;
        let bytes = slice::from_raw_parts(start.as_ptr(), (width * height * 4) as usize);
        if bytes.iter().skip(3).step_by(4).all(|&alpha| alpha == 0) {
            return None;
        }
        let png = pixels
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?;
        Some(png.to_vec())
    }
}
