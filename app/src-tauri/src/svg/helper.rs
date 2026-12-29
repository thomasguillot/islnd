use std::{
    env,
    ffi::{CString, c_char, c_int},
    io::{self, Read, Write},
    path::Path,
    process::exit,
    ptr, slice, thread,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained, runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBitmapImageFileType, NSBitmapImageRep,
    NSColorSpace, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
};
use objc2_foundation::{
    NSDictionary, NSError, NSNumber, NSObject, NSObjectNSKeyValueCoding, NSObjectProtocol, NSPoint,
    NSRect, NSRunLoop, NSSize, NSString, NSURL, ns_string,
};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKWebView, WKWebViewConfiguration,
    WKWebsiteDataStore,
};

use super::{DRAW, TIME_LIMIT};

const BLOCK_ALL: &str = r#"[
    { "trigger": { "url-filter": ".*" }, "action": { "type": "block" } },
    { "trigger": { "url-filter": "^data:" }, "action": { "type": "ignore-previous-rules" } }
]"#;

unsafe extern "C" {
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
}

/// Draws the SVG on standard input and never returns, if that is what this process is for.
pub fn run_if_asked() {
    let mut args = env::args_os().skip(1);
    if args.next().is_none_or(|first| first != DRAW) {
        return;
    }
    // Islnd ends this process in time. This is for when Islnd itself is gone.
    thread::spawn(|| {
        thread::sleep(TIME_LIMIT);
        exit(1);
    });
    let mut side = || args.next()?.to_str()?.parse::<u32>().ok();
    let sides = side().zip(side());
    let folder = args.next();
    if let Some(((width, height), folder)) = sides.zip(folder) {
        draw(width, height, folder.as_ref());
    }
    exit(1);
}

fn draw(width: u32, height: u32, folder: &Path) -> Option<()> {
    let mut svg = Vec::new();
    io::stdin().read_to_end(&mut svg).ok()?;
    let folder = folder.to_str()?;

    let mtm = MainThreadMarker::new()?;
    // Keeps a second Islnd out of the Dock.
    NSApplication::sharedApplication(mtm)
        .setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let size = NSSize::new(width.into(), height.into());
    let page = NSString::from_str(&format!(
        "<!doctype html><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; \
         img-src data:; style-src 'unsafe-inline'\"><style>html{{height:100%;background:\
         url(data:image/svg+xml;base64,{}) 0 0/100% 100% no-repeat}}</style>",
        STANDARD.encode(svg)
    ));
    let delegate = Delegate::new(mtm);
    let start = RcBlock::new(move |rules: *mut WKContentRuleList, _: *mut NSError| {
        // SAFETY: WebKit gives a list or null.
        let Some(rules) = (unsafe { rules.as_ref() }) else {
            exit(1);
        };
        // Not before, as WebKit writes the rules to a file. Nothing has looked at the SVG yet.
        if lock_down().is_none() {
            exit(1);
        }
        // SAFETY: called on the main thread, and "drawsBackground" takes a boolean.
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            config
                .defaultWebpagePreferences()
                .setAllowsContentJavaScript(false);
            config.userContentController().addContentRuleList(rules);
            config.setValue_forKey(
                Some(&NSNumber::new_bool(false)),
                ns_string!("drawsBackground"),
            );
            let frame = NSRect::new(NSPoint::ZERO, size);
            let view =
                WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config);
            view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            view.loadHTMLString_baseURL(&page, None);
            // Has to last as long as this process.
            std::mem::forget(view);
        }
    });
    let folder = NSURL::fileURLWithPath(&NSString::from_str(folder));
    // SAFETY: called on the main thread with everything it asks for.
    unsafe {
        WKContentRuleListStore::storeWithURL(Some(&folder), mtm)?
            .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(ns_string!("block-all")),
                Some(&NSString::from_str(BLOCK_ALL)),
                Some(&start),
            );
    }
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

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = std::cell::Cell<bool>]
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
            answer.call((if self.ivars().replace(true) {
                WKNavigationActionPolicy::Cancel
            } else {
                WKNavigationActionPolicy::Allow
            },));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, view: &WKWebView, _: Option<&WKNavigation>) {
            let size = view.frame().size;
            let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
                // SAFETY: WebKit gives an image or null.
                let png = unsafe { image.as_ref() }.and_then(|image| png(image, size));
                let sent = png.is_some_and(|png| io::stdout().write_all(&png).is_ok());
                exit(i32::from(!sent));
            });
            // SAFETY: called on the main thread.
            unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _: &WKWebView) {
            exit(1);
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Default::default());
        // SAFETY: the plain init of NSObject.
        unsafe { msg_send![super(this), init] }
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
