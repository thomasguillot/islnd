//! The pages of our own that stand in for one that can't be shown.

use objc2::rc::Retained;
use objc2_foundation::{
    NSError, NSString, NSURL, NSURLErrorCancelled, NSURLErrorDomain, NSURLErrorFailingURLErrorKey,
    NSURLErrorFailingURLPeerTrustErrorKey, NSURLErrorNotConnectedToInternet,
    NSURLErrorServerCertificateHasBadDate, NSURLErrorServerCertificateHasUnknownRoot,
    NSURLErrorServerCertificateNotYetValid, NSURLErrorServerCertificateUntrusted, NSURLRequest,
    ns_string,
};
use objc2_web_kit::WKWebView;

use crate::{address::readable_host, links, text::text};

fn failed_page(error: &NSError) -> Option<Retained<NSURL>> {
    // SAFETY: a constant that the framework provides.
    let network = unsafe { NSURLErrorDomain };
    if *error.domain() != *network || error.code() == NSURLErrorCancelled {
        return None;
    }
    // SAFETY: as above.
    let key = unsafe { NSURLErrorFailingURLErrorKey };
    let url = error
        .userInfo()
        .objectForKey(key)?
        .downcast::<NSURL>()
        .ok()?;
    links::is_web(&url).then_some(url)
}

fn is_certificate_problem(error: &NSError) -> bool {
    // SAFETY: as above.
    let key = unsafe { NSURLErrorFailingURLPeerTrustErrorKey };
    error.userInfo().objectForKey(key).is_some()
        || [
            NSURLErrorServerCertificateHasBadDate,
            NSURLErrorServerCertificateHasUnknownRoot,
            NSURLErrorServerCertificateNotYetValid,
            NSURLErrorServerCertificateUntrusted,
        ]
        .contains(&error.code())
}

/// A block list keeps the page itself from loading. The numbers are only named in old headers.
pub fn is_blocked(error: &NSError) -> bool {
    *error.domain() == *ns_string!("WebKitErrorDomain") && error.code() == 104
}

/// Says why a page failed to load, unless it was only given up for another one.
pub fn report(webview: &WKWebView, error: &NSError) {
    let Some(url) = failed_page(error) else {
        return;
    };
    if is_certificate_problem(error) {
        show_instead(webview, &url, not_private_page);
    } else if error.code() == NSURLErrorNotConnectedToInternet {
        show_instead(webview, &url, offline_page);
    } else {
        show_instead(webview, &url, unreachable_page);
    }
}

/// Shows a page of ours at the address it stands in for, so Reload tries that address again.
pub fn show_instead(webview: &WKWebView, url: &NSURL, page: fn(&str) -> String) {
    let host = url.host().map(|host| readable_host(&text(&host)));
    let page = NSString::from_str(&page(&host.unwrap_or_default()));
    let request = NSURLRequest::requestWithURL(url);
    // SAFETY: called on the main thread.
    unsafe { webview.loadSimulatedRequest_responseHTMLString(&request, &page) };
}

pub fn unreachable_page(host: &str) -> String {
    let text = format!(
        "Can't reach {host}. The site or your connection may be down. Reload to try again."
    );
    notice(host, &text, false)
}

fn offline_page(host: &str) -> String {
    let text = format!("Can't reach {host}, as this Mac is offline. Connect, then reload.");
    notice(host, &text, false)
}

pub fn not_private_page(host: &str) -> String {
    let text = format!(
        "This connection isn't private. {host} has a problem with its certificate, so the page \
         wasn't opened."
    );
    notice(host, &text, false)
}

pub fn stopped_page(host: &str) -> String {
    notice(host, "This page stopped working.", true)
}

fn notice(title: &str, text: &str, can_reload: bool) -> String {
    let reload = if can_reload {
        "<button type=\"button\" onclick=\"location.reload()\">Reload</button>"
    } else {
        ""
    };
    include_str!("notice.html")
        .replace(
            "{fonts}",
            include_str!(concat!(env!("OUT_DIR"), "/fonts.css")),
        )
        .replace("{tokens}", include_str!("../../packages/ui/tokens.css"))
        .replace("{glass}", include_str!("../ui/glass.css"))
        .replace("{reload}", reload)
        .replace("{title}", &escaped(title))
        .replace("{text}", &escaped(text))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_failure_page_names_the_host_as_text() {
        let page = unreachable_page("<b>&\"x");
        assert!(page.contains("Can't reach &lt;b&gt;&amp;&quot;x. The site or"));
        assert!(!page.contains("<b>"));
        assert!(!page.contains("{t") && !page.contains("{reload}"));
        assert!(page.contains("--bg:") && page.contains("--rim:"));
        assert!(!page.contains("{glass}"));
    }

    #[test]
    fn our_pages_carry_the_shared_font_as_nothing_else_serves_it_to_them() {
        let page = stopped_page("example.com");
        assert_eq!(page.matches("@font-face").count(), 2);
        assert_eq!(page.matches("url(\"data:font/woff2;base64,").count(), 2);
        assert!(!page.contains("./fonts/") && !page.contains("{fonts}"));
        assert!(page.contains("font-variation-settings: var(--unrounded)"));
    }

    #[test]
    fn only_a_mac_that_is_offline_is_told_to_connect() {
        assert!(offline_page("example.com").contains("Connect, then reload."));
        assert!(!unreachable_page("example.com").contains("Connect"));
    }

    #[test]
    fn a_certificate_problem_has_its_own_text() {
        let page = not_private_page("evil.net");
        assert!(page.contains(
            "This connection isn't private. evil.net has a problem with its certificate, so the \
             page wasn't opened."
        ));
        assert!(!page.contains("<button"));
    }

    #[test]
    fn a_stopped_page_can_be_reloaded() {
        let page = stopped_page("example.com");
        assert!(page.contains("This page stopped working."));
        assert!(page.contains(">Reload</button>"));
    }
}
