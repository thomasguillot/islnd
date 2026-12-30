mod server;

use std::{
    cell::RefCell,
    fs,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use block2::RcBlock;
use islnd_filters::{SignIn, convert, sources};
use islnd_rules::{WKContentRuleList, compile, look_up};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{
    NSDate, NSDefaultRunLoopMode, NSError, NSPoint, NSRect, NSRunLoop, NSSize, NSString, NSURL,
    NSURLRequest,
};
use objc2_web_kit::{
    WKNavigationAction, WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    WKWindowFeatures,
};
use server::Server;

/// The list of islnd-filters' test, with localhost as the site that serves the ads.
const LIST: &str = "||localhost^$script
@@||localhost^*/needed.js
##.banner
localhost#@#.banner
##+js(x)
/ad[0-9]{3}/
";
const BROKEN: &str = r#"[
{"action":{"type":"block"},"trigger":{"url-filter":"fine\\.js"}},
{"action":{"type":"block"},"trigger":{"url-filter":"(a|b)"}}
]"#;

// WebKit answers on the main thread, which the usual test runner doesn't give a test.
fn main() {
    let mtm = MainThreadMarker::new().unwrap();
    NSApplication::sharedApplication(mtm)
        .setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let tests: [(&str, fn()); 12] = [
        ("a compiled list opens again", a_compiled_list_opens_again),
        (
            "a missing or cut file gives none",
            a_missing_or_cut_file_gives_none,
        ),
        (
            "a rule webkit refuses leaves the others alone",
            a_refused_rule_leaves_the_others_alone,
        ),
        ("rules block, hide and allow", rules_block_hide_and_allow),
        (
            "third party rules leave a site's own files alone",
            third_party_rules_leave_own_files_alone,
        ),
        (
            "a site can be left out of hiding",
            a_site_can_be_left_out_of_hiding,
        ),
        (
            "a listed site still opens itself",
            a_listed_site_still_opens_itself,
        ),
        ("signing in is never blocked", signing_in_is_never_blocked),
        ("odd lines don't void a list", odd_lines_dont_void_a_list),
        (
            "as many rules for sites as allowed compile",
            as_many_rules_for_sites_as_allowed_compile,
        ),
        (
            "the deepest selector allowed compiles",
            the_deepest_selector_allowed_compiles,
        ),
        (
            "a ping rule stops beacons and link pings only",
            a_ping_rule_stops_beacons_and_link_pings_only,
        ),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

fn wait<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
    let slot = Rc::new(RefCell::new(None));
    let filled = slot.clone();
    start(Box::new(move |value| *filled.borrow_mut() = Some(value)));
    let started = Instant::now();
    loop {
        if let Some(value) = slot.borrow_mut().take() {
            return value;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "no answer");
        turn();
    }
}

fn turn() {
    let until = NSDate::dateWithTimeIntervalSinceNow(0.01);
    NSRunLoop::currentRunLoop().runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &until);
}

fn compiled(folder: &Path, id: &str, json: &str) -> Result<(), String> {
    wait(|then| compile(folder, id, json, then))
}

fn opened(folder: &Path, id: &str) -> Option<Retained<WKContentRuleList>> {
    wait(|then| look_up(folder, id, then))
}

fn file_of(folder: &Path, id: &str) -> std::path::PathBuf {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let named = |file: &std::path::PathBuf| file.to_string_lossy().ends_with(id);
    files.into_iter().find(named).unwrap()
}

fn a_compiled_list_opens_again() {
    let folder = tempfile::tempdir().unwrap();
    let inside = folder.path().join("not/made yet");
    assert_eq!(
        compiled(&inside, "easylist-202612292214-1-0", &rules(LIST)),
        Ok(())
    );
    assert!(opened(&inside, "easylist-202612292214-1-0").is_some());
}

fn a_missing_or_cut_file_gives_none() {
    let folder = tempfile::tempdir().unwrap();
    assert!(opened(folder.path(), "ads").is_none());
    assert!(opened(&folder.path().join("nothing"), "ads").is_none());

    assert_eq!(compiled(folder.path(), "ads", &rules(LIST)), Ok(()));
    let file = file_of(folder.path(), "ads");
    let whole = fs::read(&file).unwrap();
    for damaged in [&whole[..whole.len() / 2], &whole[..10], b"", b"not a list"] {
        fs::write(&file, damaged).unwrap();
        assert!(
            opened(folder.path(), "ads").is_none(),
            "{} bytes",
            damaged.len()
        );
    }
}

fn a_refused_rule_leaves_the_others_alone() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(compiled(folder.path(), "good", &rules(LIST)), Ok(()));
    let message = compiled(folder.path(), "broken", BROKEN).unwrap_err();
    assert!(
        message.contains("Rule list compilation failed"),
        "{message}"
    );
    assert!(opened(folder.path(), "broken").is_none());
    assert!(opened(folder.path(), "good").is_some());

    assert!(compiled(folder.path(), "good", BROKEN).is_err());
    assert!(opened(folder.path(), "good").is_some());
    assert!(compiled(folder.path(), "none", "not json").is_err());
}

fn rules_block_hide_and_allow() {
    let server = Server::new();
    let page = Page::open(&server, "127.0.0.1", LIST);
    assert_eq!(server.take_asked(), ["/", "/needed.js", "/own.js"]);
    assert_eq!(page.display(".banner"), "none");
    assert_eq!(page.display(".text"), "block");

    let fine = Page::open(&server, "localhost", LIST);
    assert_eq!(fine.display(".banner"), "block");
}

fn third_party_rules_leave_own_files_alone() {
    let server = Server::new();
    Page::open(&server, "127.0.0.1", "||localhost^$third-party");
    assert_eq!(server.take_asked(), ["/", "/own.js"]);
    Page::open(&server, "localhost", "||localhost^$third-party");
    assert_eq!(
        server.take_asked(),
        ["/", "/ad.js", "/needed.js", "/own.js"]
    );
}

fn a_site_can_be_left_out_of_hiding() {
    let server = Server::new();
    let list = format!("{LIST}@@||127.0.0.1^$generichide\n127.0.0.1##.text");
    let page = Page::open(&server, "127.0.0.1", &list);
    assert_eq!(server.take_asked(), ["/", "/needed.js", "/own.js"]);
    assert_eq!(page.display(".banner"), "block");
    assert_eq!(page.display(".text"), "none");
}

fn a_listed_site_still_opens_itself() {
    let server = Server::new();
    for list in [
        "||localhost^",
        "||localhost^$popup,subdocument,~third-party",
        "||localhost^$all",
    ] {
        Page::open(&server, "localhost", list);
    }
    let opens = |list| {
        let page = Page::open(&server, "127.0.0.1", list);
        let address = format!("http://localhost:{}/", server.port);
        page.ask(&format!("String(window.open('{address}') !== null)"))
    };
    assert_eq!(opens("||localhost^"), "true");
    assert_eq!(opens("||localhost^$popup"), "false");
    assert_eq!(opens("||localhost^$popup,script"), "false");
    assert_eq!(opens("||localhost^$all"), "false");
}

fn signing_in_is_never_blocked() {
    let server = Server::new();
    let list = "||localhost^\n||127.0.0.1^$script\n##.banner";
    let open =
        |host, sign_in: &[SignIn]| Page::open_with(&server, host, &rules_with(list, sign_in));
    open("127.0.0.1", &[]);
    assert_eq!(server.take_asked(), ["/"]);
    open("127.0.0.1", &[SignIn::Host("localhost")]);
    assert_eq!(server.take_asked(), ["/", "/ad.js", "/needed.js"]);
    let own = open("localhost", &[SignIn::Host("localhost")]);
    assert_eq!(
        server.take_asked(),
        ["/", "/ad.js", "/needed.js", "/own.js"]
    );
    assert_eq!(own.display(".banner"), "block");
}

fn odd_lines_dont_void_a_list() {
    let odd =
        "||a.test^$domain=a b|*c(|x.test\n||a.test^$domain=~a(b\n||a.test^$domain=|\n||\n|\n^\n$
||xn--a^\n||a.test/é.js\na(b##.a\n,##.a\n##<\n##.a:has-text(x)\n##.a{}\n##.a,\n/a\\/\n||[::1]^
/a+(b){2}|c^\n\u{0}\u{1}\u{7f}\n||a.test/\t\"b\n||a.test/a*b^c$match-case\n*x*y*\n||a.test/|";
    let server = Server::new();
    let page = Page::open(&server, "127.0.0.1", &format!("{odd}\n{LIST}"));
    assert_eq!(server.take_asked(), ["/", "/needed.js", "/own.js"]);
    assert_eq!(page.display(".banner"), "none");
}

fn as_many_rules_for_sites_as_allowed_compile() {
    let folder = tempfile::tempdir().unwrap();
    let list: String = (0..60_000).map(|n| format!("a{n}.test##.a\n")).collect();
    assert_eq!(compiled(folder.path(), "sites", &rules(&list)), Ok(()));
}

fn the_deepest_selector_allowed_compiles() {
    let folder = tempfile::tempdir().unwrap();
    for kind in [":not(", ":is("] {
        let levels = 998 / (kind.len() + 1);
        let list = format!("##{}.a{}", kind.repeat(levels), ")".repeat(levels));
        let json = rules(&format!("##.b\n{list}"));
        assert!(json.contains(kind));
        assert_eq!(compiled(folder.path(), "deep", &json), Ok(()));
    }
}

fn a_ping_rule_stops_beacons_and_link_pings_only() {
    let server = Server::new();
    let asked = |list| {
        let page = Page::open(&server, "127.0.0.1", list);
        server.take_asked();
        let there = format!("http://localhost:{}", server.port);
        page.ask(&format!(
            "navigator.sendBeacon('{there}/beacon');
            const link = document.createElement('a');
            link.href = '#here';
            link.ping = '{there}/ping';
            document.body.append(link);
            link.click();
            fetch('{there}/fetch', {{ mode: 'no-cors' }});
            new Image().src = '{there}/image';
            ''"
        ));
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(1) {
            turn();
        }
        server.take_asked()
    };
    assert_eq!(asked("||a.test^"), ["/beacon", "/fetch", "/image", "/ping"]);
    assert_eq!(asked("||localhost^$ping"), ["/fetch", "/image"]);
}

fn rules(list: &str) -> String {
    rules_with(list, &[])
}

fn rules_with(list: &str, sign_in: &[SignIn]) -> String {
    let parts = convert(&[(&sources()[0], 202612292214, list)], sign_in).unwrap();
    parts[0].json.clone()
}

struct Page {
    view: Retained<WKWebView>,
    // The view doesn't keep it.
    _windows: Retained<Windows>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Windows;

    unsafe impl NSObjectProtocol for Windows {}

    unsafe impl WKUIDelegate for Windows {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn open(
            &self,
            _: &WKWebView,
            configuration: &WKWebViewConfiguration,
            _: &WKNavigationAction,
            _: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            Some(view(configuration))
        }
    }
);

fn view(configuration: &WKWebViewConfiguration) -> Retained<WKWebView> {
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(400.0, 300.0));
    let new = WKWebView::alloc(configuration.mtm());
    unsafe { WKWebView::initWithFrame_configuration(new, frame, configuration) }
}

impl Page {
    fn open(server: &Server, host: &str, list: &str) -> Self {
        Self::open_with(server, host, &rules(list))
    }

    fn open_with(server: &Server, host: &str, rules: &str) -> Self {
        let mtm = MainThreadMarker::new().unwrap();
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(compiled(folder.path(), "rules", rules), Ok(()));
        let list = opened(folder.path(), "rules").unwrap();
        let address = format!("http://{host}:{}/", server.port);
        let view = unsafe {
            let configuration = WKWebViewConfiguration::new(mtm);
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            configuration
                .userContentController()
                .addContentRuleList(&list);
            configuration
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(true);
            view(&configuration)
        };
        let url = NSURL::URLWithString(&NSString::from_str(&address)).unwrap();
        unsafe { view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
        let windows: Retained<Windows> = unsafe { msg_send![Windows::alloc(mtm), init] };
        unsafe { view.setUIDelegate(Some(ProtocolObject::from_ref(&*windows))) };
        let page = Self {
            view,
            _windows: windows,
        };
        let started = Instant::now();
        while page.ask("document.title + document.readyState") != "pagecomplete" {
            assert!(started.elapsed() < Duration::from_secs(20), "no page");
        }
        page
    }

    fn display(&self, selector: &str) -> String {
        self.ask(&format!(
            "getComputedStyle(document.querySelector('{selector}')).display"
        ))
    }

    fn ask(&self, script: &str) -> String {
        wait(|then| {
            let then = std::cell::Cell::new(Some(then));
            let done = RcBlock::new(move |answer: *mut AnyObject, _: *mut NSError| {
                let answer =
                    unsafe { answer.as_ref() }.and_then(|found| found.downcast_ref::<NSString>());
                if let Some(then) = then.take() {
                    then(answer.map(ToString::to_string).unwrap_or_default());
                }
            });
            unsafe {
                self.view
                    .evaluateJavaScript_completionHandler(&NSString::from_str(script), Some(&done))
            };
        })
    }
}
