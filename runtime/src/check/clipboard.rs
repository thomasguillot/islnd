use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};

use objc2::{
    ClassType, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSPasteboard, NSPasteboardNameGeneral, NSPasteboardTypeString};
use objc2_foundation::NSString;

static BY_NAME: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static CLIPBOARD: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());

// WebKit asks for the general pasteboard by name, so both ways in are covered. The user's
// own clipboard is never read or changed.
pub fn use_private() {
    unsafe extern "C-unwind" fn general(_: *const AnyClass, _: Sel) -> *mut AnyObject {
        CLIPBOARD.load(SeqCst)
    }
    unsafe extern "C-unwind" fn named(
        class: *const AnyClass,
        selector: Sel,
        name: *const NSString,
    ) -> *mut AnyObject {
        let general = unsafe { NSPasteboardNameGeneral };
        if unsafe { name.as_ref() }.is_some_and(|name| *name == *general) {
            return CLIPBOARD.load(SeqCst);
        }
        type Named =
            unsafe extern "C-unwind" fn(*const AnyClass, Sel, *const NSString) -> *mut AnyObject;
        let original: Named = unsafe { std::mem::transmute(BY_NAME.load(SeqCst)) };
        unsafe { original(class, selector, name) }
    }
    let class = NSPasteboard::class();
    let board: Retained<NSPasteboard> = unsafe { msg_send![class, pasteboardWithUniqueName] };
    CLIPBOARD.store(Retained::into_raw(board).cast(), SeqCst);
    let by_name = class
        .class_method(sel!(pasteboardWithName:))
        .unwrap()
        .implementation();
    BY_NAME.store(by_name as *mut (), SeqCst);
    for (selector, replacement) in [
        (sel!(generalPasteboard), general as *const ()),
        (sel!(pasteboardWithName:), named as *const ()),
    ] {
        unsafe {
            let method = ffi::class_getClassMethod(class, selector).cast_mut();
            let replacement = std::mem::transmute::<*const (), Imp>(replacement);
            ffi::method_setImplementation(method, replacement);
        }
    }
}

pub fn write(text: &str) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

pub fn read() -> String {
    let text = NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString });
    text.map_or_else(String::new, |text| text.to_string())
}
