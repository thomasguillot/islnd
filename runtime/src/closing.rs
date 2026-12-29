use islnd_core::Closed;
use objc2::{msg_send, runtime::NSObjectProtocol, sel};
use objc2_app_kit::NSView;

use crate::{
    input, questions,
    site::{change, change_site, read, read_site, show_active, top_row, view},
};

/// Closes a tab or pop-up, unless its page wants to ask first.
pub fn request(id: u32) {
    let last = read(|sites| {
        let tab = sites.tabs.all().iter().any(|tab| tab.id == id);
        Some(tab && sites.tabs.all().len() == 1)
    });
    let Some(view) = view(id) else { return };
    if last == Some(true) {
        return;
    }
    change_site(id, |site| site.closing = true);
    // Not public, but the only way to run the page's own check before it goes.
    if view.respondsToSelector(sel!(_tryClose)) {
        let now: bool = unsafe { msg_send![&view, _tryClose] };
        if !now {
            return;
        }
    }
    close(id);
}

pub fn is_closing(id: u32) -> bool {
    read_site(id, |site| site.closing) == Some(true)
}

pub fn keep_open(id: u32) {
    change_site(id, |site| site.closing = false);
}

/// Closes a tab or pop-up now. The last tab stays.
pub fn close(id: u32) {
    let Some(site) = change(|sites| {
        let index = sites.open.iter().position(|site| site.id == id)?;
        if sites.open[index].popup.is_none() && sites.tabs.close(id) == Closed::LastOne {
            sites.open[index].closing = false;
            return None;
        }
        Some(sites.open.remove(index))
    }) else {
        return;
    };
    let on_top_row = top_row().is_some_and(|row| {
        let responder = row.window().and_then(|window| window.firstResponder());
        let view = responder.and_then(|responder| responder.downcast::<NSView>().ok());
        view.is_some_and(|view| view.isDescendantOf(&row))
    });
    questions::forget(id);
    input::forget(id);
    drop(site.attached);
    let closed = site.webview.close();
    match site.popup {
        Some(window) => {
            let _ = window.destroy();
        }
        None => show_active(!on_top_row),
    }
    if let Err(e) = closed {
        eprintln!("can't close: {e}");
    }
}

/// Closes a window that only opened to start a download.
pub fn close_if_empty(id: u32) {
    if read_site(id, |site| site.attached.is_empty()) == Some(true) {
        close(id);
    }
}
