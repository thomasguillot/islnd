use std::{
    cell::Cell,
    env,
    ffi::{CString, c_char, c_int},
    io::{self, Read, Write},
    process::exit,
    ptr, slice, thread,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained, runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBitmapImageFileType, NSBitmapImageRep,
    NSColorSpace, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
};
use objc2_foundation::{
    NSDictionary, NSError, NSNumber, NSObject, NSObjectNSKeyValueCoding, NSObjectProtocol, NSPoint,
    NSRect, NSRunLoop, NSSize, NSString, ns_string,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};

use super::{DRAW, LONGEST_SIDE, PICTURE_LIMIT, READY, TOTAL_LIMIT, source};

unsafe extern "C" {
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
}

/// Draws the picture on standard input and never returns, if that is what this process is for.
/// Anyone can start it that way, so it gives up everything else before it reads a thing.
pub fn run_if_asked() {
    let mut args = env::args_os().skip(1);
    if args.next().is_none_or(|first| first != DRAW) {
        return;
    }
    // Islnd ends this process in time. This is for when Islnd itself is gone.
    thread::spawn(|| {
        thread::sleep(TOTAL_LIMIT);
        exit(1);
    });
    let sides: Option<Vec<u32>> = args.map(|side| side.to_str()?.parse().ok()).collect();
    if let Some([width, height]) = sides.as_deref()
        && [width, height]
            .iter()
            .all(|side| (1..=LONGEST_SIDE).contains(*side))
    {
        draw(*width, *height);
    }
    exit(1);
}

fn draw(width: u32, height: u32) -> Option<()> {
    lock_down()?;
    let mut picture = Vec::new();
    let limit = PICTURE_LIMIT as u64 + 1;
    io::stdin().take(limit).read_to_end(&mut picture).ok()?;
    if picture.is_empty() || picture.len() > PICTURE_LIMIT {
        return None;
    }
    let kind = if picture.starts_with(source::PNG) {
        "png"
    } else if picture.starts_with(source::ICO) {
        "x-icon"
    } else {
        "svg+xml"
    };
    let page = NSString::from_str(&format!(
        "<!doctype html><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; \
         img-src data:; style-src 'unsafe-inline'\"><style>html{{height:100%;background:\
         url(data:image/{kind};base64,{}) 0 0/100% 100% no-repeat;image-rendering:pixelated}}</style>",
        STANDARD.encode(picture)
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
        config.setValue_forKey(
            Some(&NSNumber::new_bool(false)),
            ns_string!("drawsBackground"),
        );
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

// WebKit's processes have sandboxes of their own. This one is for what they talk to.
fn lock_down() -> Option<()> {
    let home = env::home_dir()?.canonicalize().ok()?;
    let profile = format!(
        "(version 1)(allow default)(deny network*)(deny process-fork)(deny process-exec*)\
         (deny file-write*)(deny file-read-data (subpath {:?}))",
        home.to_str()?
    );
    let profile = CString::new(profile).ok()?;
    // SAFETY: the profile is a C string, and the message is optional.
    (unsafe { sandbox_init(profile.as_ptr(), 0, ptr::null_mut()) } == 0).then_some(())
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
            let next = self.ivars().picture.take();
            let view = view.retain();
            let drawing = view.clone();
            let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
                if let Some(page) = &next {
                    send(&[READY]);
                    // SAFETY: called on the main thread.
                    unsafe { view.loadHTMLString_baseURL(page, None) };
                    return;
                }
                // SAFETY: WebKit gives an image or null.
                let image = unsafe { image.as_ref() };
                let Some(png) = image.and_then(|image| png(image, view.frame().size)) else {
                    exit(1);
                };
                send(&png);
                exit(0);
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
        let bytes = slice::from_raw_parts(pixels.bitmapData(), (width * height * 4) as usize);
        if bytes.iter().skip(3).step_by(4).all(|&alpha| alpha == 0) {
            return None;
        }
        let png = pixels
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?;
        Some(png.to_vec())
    }
}
