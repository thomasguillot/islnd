//! Stands in for the network, so that public addresses can be tried without leaving this Mac.

#[path = "../tests/server/mod.rs"]
mod server;

use std::{
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, atomic::AtomicBool},
};

use server::{Reply, Server, html};
use url::Url;

use crate::{
    SiteInfo, look_up_with,
    net::{Net, is_local, is_public},
};

#[derive(Clone)]
struct Fake {
    server: SocketAddr,
    hosts: Vec<(&'static str, &'static str)>,
    asked: Arc<Mutex<Vec<String>>>,
    routed: Arc<Mutex<Vec<IpAddr>>>,
}

impl Fake {
    fn new(server: &Server, hosts: &[(&'static str, &'static str)]) -> Self {
        Self {
            server: server.address,
            hosts: hosts.to_vec(),
            asked: Arc::default(),
            routed: Arc::default(),
        }
    }

    fn look_up(&self, address: &str) -> SiteInfo {
        let url = address.parse().unwrap();
        look_up_with(
            &url,
            "agent",
            &AtomicBool::new(false),
            self.clone(),
            |icon, _| Some(icon.bytes),
        )
    }
}

impl Net for Fake {
    fn resolve(&self, url: &Url) -> Vec<SocketAddr> {
        let host = url.host_str().unwrap();
        self.asked.lock().unwrap().push(host.to_owned());
        if host == "slow.example" {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        self.hosts
            .iter()
            .filter(|(name, _)| *name == host)
            .map(|(_, ip)| SocketAddr::new(ip.parse().unwrap(), 80))
            .collect()
    }

    fn route(&self, address: SocketAddr) -> SocketAddr {
        self.routed.lock().unwrap().push(address.ip());
        self.server
    }

    // The test server has no certificate, so these names may speak plain http.
    fn may_be_plain(&self, url: &Url, _: bool) -> bool {
        let host = url.host_str().unwrap();
        self.hosts.iter().any(|(name, _)| *name == host)
    }
}

const PUBLIC: (&str, &str) = ("public.example", "93.184.216.34");
const ROUTER: (&str, &str) = ("router.example", "192.168.0.1");

#[test]
fn a_public_address_is_reached_at_the_address_that_was_checked() {
    let server = Server::new(|path| match path {
        "/" => html("<title>Public</title>"),
        _ => Reply::Status(404),
    });
    let net = Fake::new(&server, &[("www.public.example", PUBLIC.1)]);
    let info = net.look_up("http://www.public.example/");
    assert_eq!(info.name.as_deref(), Some("Public"));
    // One lookup for each request, and each connection goes where that lookup said.
    assert_eq!(net.asked.lock().unwrap().len(), server.paths().len());
    let checked: IpAddr = PUBLIC.1.parse().unwrap();
    assert_eq!(*net.routed.lock().unwrap(), [checked, checked]);
}

#[test]
fn a_name_that_leads_nowhere_is_unreached() {
    let server = Server::new(|_| Reply::Status(404));
    let net = Fake::new(&server, &[PUBLIC]);
    assert!(net.look_up("https://no-such.example/").unreached);
}

#[test]
fn a_site_that_may_not_be_asked_is_not_called_unreached() {
    let server = Server::new(|_| Reply::Status(404));
    let net = Fake::new(&server, &[("public.example", "192.168.0.1")]);
    // A public name on this network, and plain http to a public name.
    for url in ["http://public.example/", "http://other.example/"] {
        assert!(!net.look_up(url).unreached, "{url}");
    }
    assert!(server.paths().is_empty());
}

#[test]
fn the_host_stands_in_for_a_name_without_www() {
    let server = Server::new(|_| Reply::Status(404));
    let net = Fake::new(&server, &[("www.public.example", PUBLIC.1)]);
    let info = net.look_up("http://www.public.example/");
    assert_eq!(info.name.as_deref(), Some("public.example"));
}

#[test]
fn a_host_that_stands_in_is_as_readable_as_in_the_top_row() {
    for (host, name) in [
        ("www.xn--e1afmkfd.xn--p1ai", "пример.рф"),
        ("xn--pple-43d.com", "xn--pple-43d.com"),
    ] {
        let server = Server::new(|_| Reply::Status(404));
        let net = Fake::new(&server, &[(host, PUBLIC.1)]);
        let info = net.look_up(&format!("http://{host}/"));
        assert_eq!(info.name.as_deref(), Some(name), "{host}");
    }
}

#[test]
fn a_public_name_that_leads_to_a_private_address_is_not_asked() {
    for ip in [
        "192.168.0.1",
        "127.0.0.1",
        "::1",
        "169.254.169.254",
        "fd00::1",
    ] {
        let server = Server::new(|_| html("<title>Private</title>"));
        let net = Fake::new(&server, &[("public.example", ip)]);
        let info = net.look_up("http://public.example/");
        assert_eq!(info.name.as_deref(), Some("public.example"), "{ip}");
        assert!(server.paths().is_empty(), "{ip}");
    }
}

#[test]
fn a_public_address_cannot_redirect_or_link_to_a_private_one() {
    let server = Server::new(|path| match path {
        "/" => Reply::To("http://router.example/secret".to_owned()),
        _ => Reply::Status(404),
    });
    let net = Fake::new(&server, &[PUBLIC, ROUTER]);
    net.look_up("http://public.example/");
    assert_eq!(server.paths(), ["/", "/favicon.ico"]);

    let server = Server::new(|path| match path {
        "/" => html(
            r#"<link rel="manifest" href="http://router.example/secret">
            <link rel="icon" href="http://router.example/secret.png">"#,
        ),
        "/favicon.ico" => Reply::To("http://router.example/secret.ico".to_owned()),
        _ => Reply::Status(404),
    });
    let net = Fake::new(&server, &[PUBLIC, ROUTER]);
    net.look_up("http://public.example/");
    assert_eq!(server.paths(), ["/", "/favicon.ico"]);
}

#[test]
fn a_local_address_may_stay_local_until_it_goes_public() {
    let server = Server::new(|path| match path {
        "/" => Reply::To("http://router.example/app".to_owned()),
        "/app" => Reply::To("http://public.example/out".to_owned()),
        "/out" => Reply::To("http://router.example/back".to_owned()),
        _ => Reply::Status(404),
    });
    let net = Fake::new(&server, &[PUBLIC, ROUTER, ("mine.test", "127.0.0.1")]);
    net.look_up("http://mine.test/");
    assert_eq!(server.paths(), ["/", "/app", "/out", "/favicon.ico"]);
}

#[test]
fn a_manifest_from_outside_cannot_point_back_in() {
    for manifest in ["http://public.example/m", "/m"] {
        let server = Server::new(move |path| match path {
            "/" => Reply::Ok(format!(r#"<link rel="manifest" href="{manifest}">"#).into_bytes()),
            // The local one sends on to the public one.
            "/m" => Reply::To("http://public.example/out".to_owned()),
            "/out" => Reply::Ok(
                br#"{"icons": [{"src": "http://router.example/secret", "sizes": "512x512"}]}"#
                    .to_vec(),
            ),
            _ => Reply::Status(404),
        });
        let net = Fake::new(&server, &[PUBLIC, ROUTER, ("mine.test", "127.0.0.1")]);
        net.look_up("http://mine.test/");
        let paths = server.paths();
        assert!(paths.contains(&"/out".to_owned()), "{paths:?}");
        assert!(!paths.contains(&"/secret".to_owned()), "{paths:?}");
    }
}

#[test]
fn a_name_that_is_slow_to_look_up_costs_only_its_own_icon() {
    let server = Server::new(|path| match path {
        "/" => html(r#"<link rel="apple-touch-icon" href="http://slow.example/icon">"#),
        "/favicon.ico" => Reply::Ok(b"<svg></svg>".to_vec()),
        _ => Reply::Status(404),
    });
    let net = Fake::new(&server, &[PUBLIC, ("slow.example", PUBLIC.1)]);
    let started = std::time::Instant::now();
    let info = net.look_up("http://public.example/");
    assert!(info.icon.is_some());
    assert!(started.elapsed() < std::time::Duration::from_millis(1600));
}

#[test]
fn local_addresses_are_recognized() {
    let local = [
        "http://localhost:3000/",
        "https://site.test./",
        "http://127.0.0.1/",
        "https://10.1.2.3/",
        "https://172.16.0.1/",
        "https://192.168.1.1/",
        "https://[::1]/",
    ];
    for address in local {
        assert!(is_local(&address.parse().unwrap()), "{address}");
    }
    let not = [
        "https://example.com/",
        "https://test.example.com/",
        "https://localhost.example.com/",
        "https://8.8.8.8/",
        "https://172.32.0.1/",
    ];
    for address in not {
        assert!(!is_local(&address.parse().unwrap()), "{address}");
    }
}

#[test]
fn only_addresses_out_on_the_internet_are_public() {
    let public = [
        "8.8.8.8",
        "93.184.216.34",
        "2606:4700::1111",
        "64:ff9b::808:808",
    ];
    for ip in public {
        assert!(is_public(ip.parse().unwrap()), "{ip}");
    }
    let not = [
        "0.0.0.0",
        "10.0.0.1",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.169.254",
        "172.31.255.255",
        "192.168.1.1",
        "198.18.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:127.0.0.1",
        "64:ff9b::7f00:1",
        "2002:7f00:1::1",
        "fc00::1",
        "fe80::1",
        "ff02::1",
    ];
    for ip in not {
        assert!(!is_public(ip.parse().unwrap()), "{ip}");
    }
}

#[test]
fn plain_http_is_only_for_local_addresses() {
    use crate::net::SystemNet;
    let local: Url = "http://site.test/".parse().unwrap();
    let public: Url = "http://example.com/".parse().unwrap();
    assert!(SystemNet.may_be_plain(&local, true));
    assert!(!SystemNet.may_be_plain(&local, false));
    assert!(!SystemNet.may_be_plain(&public, true));
}

// Deep nesting takes the parser minutes at this size.
#[test]
fn a_page_that_is_slow_to_parse_is_given_up_on() {
    use std::{
        sync::atomic::Ordering,
        time::{Duration, Instant},
    };

    let url: Url = "https://example.com/".parse().unwrap();
    let mut html = "<title>Early</title>".to_owned();
    html.push_str(&"<div>".repeat(200_000));
    let cancelled = AtomicBool::new(false);
    let started = Instant::now();
    let page = crate::page::parse(&html, &url, &|| {
        if started.elapsed() > Duration::from_millis(300) {
            cancelled.store(true, Ordering::Relaxed);
        }
        cancelled.load(Ordering::Relaxed)
    });
    assert_eq!(page.name.as_deref(), Some("Early"));
    assert!(started.elapsed() < Duration::from_secs(3));
}

fn kept(icons: &[crate::page::Candidate]) -> (usize, usize) {
    let longest = icons.iter().map(|icon| icon.href.len()).max();
    (icons.len(), longest.unwrap_or(0))
}

#[test]
fn a_page_keeps_few_and_short_icon_addresses() {
    let url: Url = "https://example.com/".parse().unwrap();
    let parse = |html: &str| crate::page::parse(html, &url, &|| false);
    let base = format!(r#"<base href="/{}/">"#, "a".repeat(200_000));
    let links: String = (0..6000)
        .map(|n| format!(r#"<link rel="icon" href="{n}">"#))
        .collect();
    let page = parse(&(base + &links));
    assert_eq!(kept(&page.icons), (100, 2));
    // The long base is refused, so these stay at the page's own address.
    assert_eq!(
        page.icons[0].url().unwrap().as_str(),
        "https://example.com/0"
    );

    let long = "b".repeat(5000);
    let data = format!("data:image/svg+xml,<svg>{long}</svg>");
    let page = parse(&format!(
        r#"<link rel="manifest" href="/{long}"><link rel="icon" href="/{long}">
        <link rel="icon" href='{data}'>"#
    ));
    assert_eq!(page.manifest, None);
    assert_eq!(kept(&page.icons), (1, data.len()));

    // Each part fits, and the two together do not.
    let half = "c".repeat(3000);
    let page = parse(&format!(
        r#"<base href="/{half}/"><link rel="manifest" href="{half}"><link rel="icon" href="{half}">"#
    ));
    assert_eq!(page.manifest, None);
    assert_eq!(page.icons[0].url(), None);
}

#[test]
fn a_manifest_keeps_few_and_short_icon_addresses() {
    let url: Url = format!("https://example.com/{}/m", "a".repeat(3000))
        .parse()
        .unwrap();
    let long = "b".repeat(5000);
    let icons: Vec<_> = std::iter::once(format!(r#"{{"src": "{long}"}}"#))
        .chain((0..6000).map(|n| format!(r#"{{"src": "{n}"}}"#)))
        .collect();
    let json = format!(r#"{{"icons": [{}]}}"#, icons.join(","));
    let icons = crate::page::manifest_icons(json.as_bytes(), &url);
    assert_eq!(kept(&icons), (100, 2));
}
