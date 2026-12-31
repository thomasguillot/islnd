mod server;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use islnd_site::{ImageKind, SiteIcon, SiteInfo, look_up};
use server::{Reply, Server, html};

const AGENT: &str = "Mozilla/5.0 (Macintosh) Version/1.0 Safari/605.1.15";
const MB: usize = 1 << 20;

fn keep(icon: SiteIcon, _: &AtomicBool) -> Option<Vec<u8>> {
    Some(icon.bytes)
}

fn find(server: &Server) -> SiteInfo {
    look_up(&server.url("/"), AGENT, &AtomicBool::new(false), keep)
}

fn png(side: u32) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(side.to_be_bytes());
    png.extend(side.to_be_bytes());
    png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    png
}

fn icon_side(info: &SiteInfo) -> Option<u32> {
    info.icon.as_ref()?.pixels
}

fn name_from(head: &'static str) -> Option<String> {
    let server = Server::new(move |path| match path {
        "/" => html(head),
        _ => Reply::Status(404),
    });
    find(&server).name
}

fn icon_from(
    head: &'static str,
    files: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> (Option<SiteIcon>, Vec<String>) {
    let server = Server::new(move |path| match path {
        "/" => html(head),
        _ => files(path).map_or(Reply::Status(404), Reply::Ok),
    });
    let icon = find(&server).icon;
    (icon, server.paths())
}

#[test]
fn the_name_is_the_site_name_then_the_application_name_then_the_title() {
    let all = r#"<meta property="og:site_name" content="Graph">
        <meta name="application-name" content="App"><title>A title</title>"#;
    assert_eq!(name_from(all).as_deref(), Some("Graph"));
    let two = r#"<meta name="application-name" content="App"><title>A title</title>"#;
    assert_eq!(name_from(two).as_deref(), Some("App"));
    assert_eq!(
        name_from("<title>A title</title>").as_deref(),
        Some("A title")
    );
    assert_eq!(name_from("").as_deref(), Some("127.0.0.1"));
}

#[test]
fn a_title_gives_its_shortest_part() {
    for (title, name) in [
        ("<title>Inbox (3) | Mail</title>", "Mail"),
        ("<title>Mail - The best mail there is</title>", "Mail"),
        ("<title>Your documents : Docs</title>", "Docs"),
        ("<title>Long part here - Mid part | Ab</title>", "Ab"),
        ("<title>Spider-Man: a-b|c</title>", "Spider-Man a-b|c"),
        ("<title> | Mail</title>", "Mail"),
    ] {
        assert_eq!(name_from(title).as_deref(), Some(name), "{title}");
    }
}

#[test]
fn names_are_cleaned_until_they_can_name_an_app() {
    let spaced = "<title>\n  My\t\n mail\u{202E}/box \n</title>";
    assert_eq!(name_from(spaced).as_deref(), Some("My mail box"));
    let hidden = r#"<meta property="og:site_name" content="&#x200B;">
        <meta name="application-name" content="..."><title>.Mail</title>"#;
    assert_eq!(name_from(hidden).as_deref(), Some("Mail"));
    let long = format!("<title>{}</title>", "é".repeat(200)).leak();
    assert_eq!(name_from(long), Some("é".repeat(64)));
    let wide = format!("<title>{}</title>", "\u{1F600}".repeat(200)).leak();
    assert_eq!(name_from(wide), Some("\u{1F600}".repeat(60)));
}

#[test]
fn the_largest_declared_icon_wins() {
    let head = r#"<link rel="shortcut icon" sizes="16x16 32x32" href="/small.png">
        <link rel="apple-touch-icon" href="/touch.png">
        <link rel="manifest" href="/app/site.webmanifest">
        <link rel="icon" sizes="192x192" href="/middle.png">"#;
    let (icon, paths) = icon_from(head, |path| match path {
        "/app/site.webmanifest" => Some(
            br#"{"icons": [
                {"src": "big.png", "sizes": "512x512", "type": "image/png"},
                {"src": "mono.png", "sizes": "1024x1024", "purpose": "monochrome"}
            ]}"#
            .to_vec(),
        ),
        "/app/big.png" => Some(png(512)),
        _ => Some(png(32)),
    });
    let icon = icon.unwrap();
    assert_eq!((icon.kind, icon.pixels), (ImageKind::Png, Some(512)));
    assert_eq!(icon.bytes, png(512));
    // The manifest and the best icon of the page are asked for together.
    let mut paths = paths;
    paths.sort();
    assert_eq!(
        paths,
        ["/", "/app/big.png", "/app/site.webmanifest", "/middle.png"]
    );
}

#[test]
fn a_touch_icon_beats_a_small_icon_and_the_favicon() {
    let head = r#"<link rel="icon" sizes="32x32" href="/small.png">
        <link rel="apple-touch-icon-precomposed" href="/touch.png">"#;
    let (icon, paths) = icon_from(head, |path| {
        Some(png(if path == "/touch.png" { 180 } else { 32 }))
    });
    assert_eq!(icon.unwrap().pixels, Some(180));
    assert_eq!(paths, ["/", "/touch.png"]);
}

#[test]
fn what_an_icon_holds_counts_for_more_than_what_it_claims() {
    let head = r#"<link rel="icon" sizes="512x512" href="/claims.png">
        <link rel="icon" sizes="96x96" href="/larger.png">
        <link rel="icon" sizes="64x64" href="/missing.png">"#;
    let (icon, paths) = icon_from(head, |path| match path {
        "/claims.png" => Some(png(16)),
        "/larger.png" => Some(png(96)),
        "/favicon.ico" => Some(png(48)),
        _ => None,
    });
    assert_eq!(icon.unwrap().pixels, Some(96));
    assert_eq!(paths.last().unwrap(), "/favicon.ico");
}

#[test]
fn the_favicon_is_tried_without_any_link() {
    let ico = vec![
        0, 0, 1, 0, 2, 0, 16, 16, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 48, 0, 0, 1, 0,
        32, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let served = ico.clone();
    let (icon, paths) = icon_from("", move |_| Some(served.clone()));
    let icon = icon.unwrap();
    assert_eq!((icon.kind, icon.pixels), (ImageKind::Ico, Some(48)));
    assert_eq!(icon.bytes, ico);
    assert_eq!(paths, ["/", "/favicon.ico"]);
}

#[test]
fn every_kind_is_told_from_its_bytes() {
    let jpeg = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0, 200, 1, 0, 1, 1, 0x11, 0,
    ];
    let mut webp = b"RIFF\x16\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
    webp.extend([255, 0, 0, 199, 0, 0]);
    let svg =
        b"<?xml version=\"1.0\"?>\n<!-- x -->\n<svg xmlns=\"a\"><script>x</script></svg>".to_vec();
    for (bytes, kind, pixels) in [
        (jpeg, ImageKind::Jpeg, Some(200)),
        (webp, ImageKind::Webp, Some(200)),
        (svg, ImageKind::Svg, None),
    ] {
        let served = bytes.clone();
        let (icon, _) = icon_from("", move |_| Some(served.clone()));
        let expected = SiteIcon {
            bytes,
            kind,
            pixels,
        };
        assert_eq!(icon, Some(expected));
    }
    let page = b"<!doctype html><html><svg></svg></html>".to_vec();
    let (icon, _) = icon_from("", move |_| Some(page.clone()));
    assert_eq!(icon, None);
}

#[test]
fn an_icon_that_cannot_be_prepared_makes_way_for_the_next_one() {
    let head = r#"<link rel="icon" href="/a.svg"><link rel="icon" href="/b.svg">"#;
    let server = Server::new(move |path| match path {
        "/" => html(head),
        path => Reply::Ok(format!("<svg>{path}</svg>").into_bytes()),
    });
    let prepare = |icon: SiteIcon, _: &AtomicBool| {
        let usable = icon.bytes != b"<svg>/a.svg</svg>";
        usable.then(|| png(824))
    };
    let info = look_up(&server.url("/"), AGENT, &AtomicBool::new(false), prepare);
    let icon = info.icon.unwrap();
    assert_eq!((icon.kind, icon.pixels), (ImageKind::Png, Some(824)));
    assert_eq!(server.paths(), ["/", "/a.svg", "/b.svg"]);
}

#[test]
fn an_icon_counts_by_the_size_it_turns_out_to_have() {
    // Says 255 px, and holds 16.
    let ico = [&[0, 0, 1, 0, 1, 0, 255, 255][..], &[0; 14]].concat();
    let head = r#"<link rel="icon" href="/a.ico"><link rel="icon" href="/b.png">"#;
    let server = Server::new(move |path| match path {
        "/" => html(head),
        "/a.ico" => Reply::Ok(ico.clone()),
        _ => Reply::Ok(png(192)),
    });
    let prepare = |icon: SiteIcon, _: &AtomicBool| match icon.kind {
        ImageKind::Ico => Some(png(16)),
        _ => Some(icon.bytes),
    };
    let info = look_up(&server.url("/"), AGENT, &AtomicBool::new(false), prepare);
    assert_eq!(icon_side(&info), Some(192));
}

#[test]
fn an_icon_that_cannot_win_is_not_prepared() {
    let server = Server::new(|path| match path {
        "/" => html(
            r#"<link rel="icon" sizes="512x512" href="/claims.png">
            <link rel="icon" sizes="96x96" href="/larger.png">
            <link rel="icon" sizes="64x64" href="/small.png">"#,
        ),
        "/claims.png" => Reply::Ok(png(16)),
        "/larger.png" => Reply::Ok(png(96)),
        _ => Reply::Ok(png(64)),
    });
    let prepared = Arc::new(Mutex::new(Vec::new()));
    let seen = prepared.clone();
    // Made smaller, which costs it nothing.
    let prepare = move |icon: SiteIcon, _: &AtomicBool| {
        seen.lock().unwrap().push(icon.pixels.unwrap());
        Some(png(8))
    };
    let info = look_up(&server.url("/"), AGENT, &AtomicBool::new(false), prepare);
    assert_eq!(icon_side(&info), Some(8));
    assert_eq!(*prepared.lock().unwrap(), [16, 96]);
}

#[test]
fn stopping_reaches_an_icon_that_is_being_prepared() {
    let server = Server::new(|path| match path {
        "/" => html(r#"<link rel="icon" href="/a.svg">"#),
        _ => Reply::Ok(b"<svg/>".to_vec()),
    });
    let (stop, told) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (stopping, telling) = (stop.clone(), told.clone());
    let prepare = move |_: SiteIcon, cancelled: &AtomicBool| {
        stopping.store(true, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(3);
        while !cancelled.load(Ordering::SeqCst) && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        telling.store(cancelled.load(Ordering::SeqCst), Ordering::SeqCst);
        None
    };
    look_up(&server.url("/"), AGENT, &stop, prepare);
    let until = Instant::now() + Duration::from_secs(1);
    while !told.load(Ordering::SeqCst) {
        assert!(Instant::now() < until, "it was never told");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn an_icon_can_be_written_into_the_page() {
    let head = r#"<link rel="icon" type="image/svg+xml"
        href="data:image/svg+xml,%3Csvg%20xmlns='a'%3E%3C/svg%3E">"#;
    let (icon, paths) = icon_from(head, |_| None);
    let icon = icon.unwrap();
    assert_eq!(icon.kind, ImageKind::Svg);
    assert_eq!(icon.bytes, b"<svg xmlns='a'></svg>");
    assert_eq!(paths, ["/"]);

    // A 200 pixel PNG header in base64.
    let head = r#"<link rel="icon" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAMgAAADICAYAAAAAAAAA">"#;
    let (icon, _) = icon_from(head, |_| None);
    assert_eq!(icon.unwrap().pixels, Some(200));
}

#[test]
fn an_icon_over_3_mb_is_passed_over() {
    let head = r#"<link rel="icon" sizes="512x512" href="/huge.png">
        <link rel="icon" sizes="256x256" href="/endless.png">
        <link rel="icon" sizes="200x200" href="/full.png">"#;
    let server = Server::new(move |path| {
        let padded = |side: u32, length: usize| {
            let mut bytes = png(side);
            bytes.resize(length, 0);
            bytes
        };
        match path {
            "/" => html(head),
            "/huge.png" => Reply::Ok(padded(512, 3 * MB + 1)),
            "/endless.png" => Reply::Endless(png(256)),
            "/full.png" => Reply::Ok(padded(200, 3 * MB)),
            _ => Reply::Status(404),
        }
    });
    let started = Instant::now();
    let info = find(&server);
    assert_eq!(icon_side(&info), Some(200));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn only_the_first_megabyte_of_a_page_is_read() {
    let server = Server::new(|path| match path {
        "/" => {
            let mut page = b"<title>Early</title>".to_vec();
            page.resize(MB, b' ');
            page.extend(br#"<meta property="og:site_name" content="Late">"#);
            Reply::Endless(page)
        }
        _ => Reply::Status(404),
    });
    let started = Instant::now();
    assert_eq!(find(&server).name.as_deref(), Some("Early"));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn five_redirects_are_followed_and_no_more() {
    for (hops, name) in [(5, "There"), (6, "127.0.0.1")] {
        let server = Server::new(move |path| {
            let hop: u32 = path.trim_start_matches("/hop/").parse().unwrap_or(0);
            match path {
                "/favicon.ico" => Reply::Status(404),
                _ if hop < hops => Reply::To(format!("/hop/{}", hop + 1)),
                _ => html("<title>There</title>"),
            }
        });
        assert_eq!(find(&server).name.as_deref(), Some(name), "{hops}");
    }
}

#[test]
fn redirects_that_leave_the_web_or_carry_a_password_are_not_followed() {
    let other = Server::new(|_| html("<title>Other</title>"));
    let port = other.address.port();
    for location in [
        "ftp://127.0.0.1/".to_owned(),
        "file:///etc/hosts".to_owned(),
        "data:text/html,<title>Data</title>".to_owned(),
        format!("http://user:secret@127.0.0.1:{port}/"),
    ] {
        let server = Server::new(move |path| match path {
            "/" => Reply::To(location.clone()),
            _ => Reply::Status(404),
        });
        assert_eq!(find(&server).name.as_deref(), Some("127.0.0.1"));
    }
    assert!(other.paths().is_empty());
}

#[test]
fn icons_are_found_next_to_the_page_the_redirect_led_to() {
    let server = Server::new(|path| match path {
        "/" => Reply::To("/app/".to_owned()),
        "/app/" => html(r#"<link rel="icon" href="icon.png">"#),
        "/app/icon.png" => Reply::Ok(png(200)),
        _ => Reply::Status(404),
    });
    assert_eq!(icon_side(&find(&server)), Some(200));
}

#[test]
fn only_the_user_agent_says_anything_about_us_and_no_cookie_is_returned() {
    let server = Server::new(|path| match path {
        "/" => Reply::To("/page".to_owned()),
        "/page" => html(r#"<link rel="icon" href="/icon.png">"#),
        _ => Reply::Ok(png(200)),
    });
    find(&server);
    let requests = server.headers();
    assert_eq!(requests.len(), 3);
    for headers in requests {
        let mut names: Vec<_> = headers.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["accept", "host", "user-agent"]);
        assert!(headers.contains(&("user-agent".to_owned(), AGENT.to_owned())));
        assert!(headers.contains(&("accept".to_owned(), "*/*".to_owned())));
    }
}

#[test]
fn a_look_up_takes_5_seconds_at_most_and_keeps_what_it_found() {
    let server = Server::new(|path| match path {
        "/" => {
            let links: String = (0..7)
                .map(|n| format!(r#"<link rel="icon" href="/{n}.png">"#))
                .collect();
            Reply::Stall(format!("<title>Slow</title>{links}").into_bytes())
        }
        _ => Reply::Silent,
    });
    let started = Instant::now();
    let info = find(&server);
    let took = started.elapsed();
    assert_eq!(info.name.as_deref(), Some("Slow"));
    assert!(took >= Duration::from_millis(4800), "{took:?}");
    assert!(took < Duration::from_millis(5400), "{took:?}");
}

#[test]
fn stopping_returns_at_once_and_hangs_up() {
    let server = Server::new(|path| match path {
        "/" => html(r#"<title>Kept</title><link rel="icon" href="/never.png">"#),
        _ => Reply::Silent,
    });
    let stop = AtomicBool::new(false);
    let (info, stopped, returned) = thread::scope(|scope| {
        let stopping = scope.spawn(|| {
            while !server.paths().iter().any(|path| path == "/never.png") {
                thread::sleep(Duration::from_millis(5));
            }
            let stopped = Instant::now();
            stop.store(true, Ordering::Relaxed);
            stopped
        });
        let info = look_up(&server.url("/"), AGENT, &stop, keep);
        let returned = Instant::now();
        (info, stopping.join().unwrap(), returned)
    });
    assert_eq!(info.name.as_deref(), Some("Kept"));
    let took = returned - stopped;
    assert!(took < Duration::from_millis(800), "{took:?}");

    thread::sleep(Duration::from_millis(500));
    let closed = server.hung_up().expect("the connection stayed open") - stopped;
    assert!(closed < Duration::from_millis(800), "{closed:?}");
    assert_eq!(server.paths(), ["/", "/never.png"]);
}

#[test]
fn nothing_is_asked_once_stopped() {
    let server = Server::new(|_| html("<title>Unseen</title>"));
    let info = look_up(&server.url("/"), AGENT, &AtomicBool::new(true), keep);
    assert_eq!(info.name.as_deref(), Some("127.0.0.1"));
    assert_eq!(info.icon, None);
    thread::sleep(Duration::from_millis(100));
    assert!(server.paths().is_empty());
}

#[test]
fn a_page_that_is_slow_to_parse_still_leaves_time_for_its_icon() {
    let server = Server::new(|path| match path {
        "/" => {
            let mut page = br#"<title>Deep</title><link rel="icon" href="/icon.png">"#.to_vec();
            page.extend("<div>".repeat(200_000).bytes());
            Reply::Ok(page)
        }
        "/icon.png" => Reply::Ok(png(200)),
        _ => Reply::Status(404),
    });
    let started = Instant::now();
    let info = find(&server);
    assert_eq!(info.name.as_deref(), Some("Deep"));
    assert_eq!(icon_side(&info), Some(200));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_manifest_that_hangs_costs_no_icon() {
    let server = Server::new(|path| match path {
        "/" => html(
            r#"<link rel="manifest" href="/never.json">
            <link rel="apple-touch-icon" href="/touch.png">"#,
        ),
        "/touch.png" => Reply::Ok(png(180)),
        _ => Reply::Silent,
    });
    let started = Instant::now();
    assert_eq!(icon_side(&find(&server)), Some(180));
    let took = started.elapsed();
    assert!(took < Duration::from_millis(1600), "{took:?}");
}

#[test]
fn a_dead_first_icon_leaves_time_for_the_favicon() {
    let server = Server::new(|path| match path {
        "/" => html(r#"<link rel="apple-touch-icon" href="/never.png">"#),
        "/favicon.ico" => Reply::Ok(png(48)),
        _ => Reply::Silent,
    });
    let started = Instant::now();
    assert_eq!(icon_side(&find(&server)), Some(48));
    let took = started.elapsed();
    assert!(took < Duration::from_millis(1600), "{took:?}");
}

#[test]
fn a_page_whose_body_never_ends_is_read_as_far_as_it_came() {
    let server = Server::new(|path| match path {
        "/" => {
            Reply::Stall(br#"<title>Partial</title><link rel="icon" href="/icon.png"><p>"#.to_vec())
        }
        "/icon.png" => Reply::Ok(png(200)),
        _ => Reply::Status(404),
    });
    let started = Instant::now();
    let info = find(&server);
    assert_eq!(info.name.as_deref(), Some("Partial"));
    assert_eq!(icon_side(&info), Some(200));
    let took = started.elapsed();
    assert!(took < Duration::from_millis(3500), "{took:?}");
}

fn name_of(kind: &'static str, page: &'static [u8]) -> Option<String> {
    let server = Server::new(move |path| match path {
        "/" => Reply::Typed(kind, page.to_vec()),
        _ => Reply::Status(404),
    });
    find(&server).name
}

#[test]
fn the_page_is_read_in_the_charset_it_names() {
    let cafe = Some("Caf\u{e9}".to_owned());
    let latin = b"<title>Caf\xE9</title>";
    assert_eq!(name_of("text/html; charset=windows-1252", latin), cafe);
    assert_eq!(name_of("text/html; Charset=\"ISO-8859-1\"", latin), cafe);
    let meta = b"<meta charset='windows-1252'><title>Caf\xE9</title>";
    assert_eq!(name_of("text/html", meta), cafe);
    let old = b"<META HTTP-EQUIV=Content-Type CONTENT=\"text/html; charset=Shift_JIS\">\
        <title>\x93\xfa\x96\x7b</title>";
    assert_eq!(
        name_of("text/html", old).as_deref(),
        Some("\u{65e5}\u{672c}")
    );
    // The header counts for more than the page.
    let both = b"<meta charset=windows-1252><title>Caf\xC3\xA9</title>";
    assert_eq!(name_of("text/html; charset=utf-8", both), cafe);
}

#[test]
fn a_name_that_was_not_read_right_is_not_used() {
    let broken = b"<meta property='og:site_name' content='Caf\xE9'><title>Mail</title>";
    assert_eq!(name_of("text/html", broken).as_deref(), Some("Mail"));
    let all = b"<title>Caf\xE9</title>";
    assert_eq!(name_of("text/html", all).as_deref(), Some("127.0.0.1"));
}

#[test]
fn an_icon_address_over_4_kb_is_not_asked_for() {
    let server = Server::new(|path| match path {
        "/" => {
            let long = "a".repeat(5000);
            Reply::Ok(
                format!(r#"<link rel="manifest" href="/{long}"><link rel="icon" href="/{long}">"#)
                    .into_bytes(),
            )
        }
        _ => Reply::Status(404),
    });
    find(&server);
    assert_eq!(server.paths(), ["/", "/favicon.ico"]);
}

#[test]
fn a_claim_of_a_huge_icon_is_not_believed() {
    let head = r#"<link rel="icon" sizes="99999x99999" href="/claims.png">
        <link rel="icon" sizes="512x512" href="/real.png">"#;
    let (icon, paths) = icon_from(head, |path| {
        Some(png(if path == "/real.png" { 512 } else { 100_000 }))
    });
    assert_eq!(icon.unwrap().pixels, Some(512));
    assert_eq!(paths, ["/", "/real.png"]);

    let head = r#"<link rel="icon" href="/huge.png"><link rel="icon" sizes="64x64" href="/a.png">"#;
    let (icon, _) = icon_from(head, |path| match path {
        "/huge.png" => Some(png(100_000)),
        "/a.png" => Some(png(64)),
        _ => None,
    });
    assert_eq!(icon.unwrap().pixels, Some(64));
}

#[test]
fn a_site_that_gives_no_http_answer_is_unreached() {
    let nobody = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap()
    };
    let silent = Server::new(|_| Reply::Silent);
    let plain = Server::new(|_| html("<title>Plain</title>"));
    let over_tls = format!("https://{}/", plain.address);
    for url in [
        format!("http://{nobody}/").parse().unwrap(),
        silent.url("/"),
        over_tls.parse().unwrap(),
    ] {
        let info = look_up(&url, AGENT, &AtomicBool::new(false), keep);
        assert!(info.unreached, "{url}");
    }
}

#[test]
fn any_http_answer_reaches_the_site() {
    for status in [404, 500] {
        let server = Server::new(move |_| Reply::Status(status));
        assert!(!find(&server).unreached, "{status}");
    }
    let bare = Server::new(|path| match path {
        "/" => html(""),
        _ => Reply::Status(404),
    });
    assert!(!find(&bare).unreached);
    let nowhere = Server::new(|_| Reply::To("http://127.0.0.1:1/".to_owned()));
    assert!(!find(&nowhere).unreached);
}

#[test]
fn a_slow_site_that_began_to_answer_is_reached() {
    let server = Server::new(|_| Reply::Stall(b"<!doctype html>".to_vec()));
    assert!(!find(&server).unreached);
}
