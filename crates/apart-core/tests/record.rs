use apart_core::{
    AppId, AppRecord, BUNDLE_PREFIX, Error, IconSource, parse_address, parse_name, presets,
};
use url::Url;

#[test]
fn accepts_names() {
    assert_eq!(parse_name("  Work Gmail ").unwrap(), "Work Gmail");
    assert_eq!(
        parse_name("À Côté & \"Co\" 📬").unwrap(),
        "À Côté & \"Co\" 📬"
    );
    assert!(parse_name(&"é".repeat(64)).is_ok());
    assert!(parse_name(&format!("  {}  ", "x".repeat(64))).is_ok());
}

#[test]
fn rejects_names() {
    for bad in [
        "",
        "   ",
        "a/b",
        "a:b",
        ".hidden",
        " .hidden",
        "a\nb",
        "a\u{0}b",
        &"x".repeat(65),
    ] {
        assert!(
            matches!(parse_name(bad), Err(Error::InvalidName(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn accepts_addresses() {
    let ok = |input| parse_address(input).unwrap().to_string();
    assert_eq!(ok("mail.google.com"), "https://mail.google.com/");
    assert_eq!(
        ok("  docs.google.com/a?b=1 "),
        "https://docs.google.com/a?b=1"
    );
    assert_eq!(ok("HTTPS://Example.com"), "https://example.com/");
    assert_eq!(ok("localhost:3000"), "https://localhost:3000/");
    assert_eq!(ok("127.0.0.1:3000"), "https://127.0.0.1:3000/");
    assert_eq!(ok("//example.com"), "https://example.com/");
    assert_eq!(
        ok("example.com/?next=http://other.com"),
        "https://example.com/?next=http://other.com"
    );
    assert_eq!(ok("http://localhost:3000"), "http://localhost:3000/");
    assert_eq!(ok("http://127.0.0.1:8080"), "http://127.0.0.1:8080/");
    assert_eq!(ok("http://news.test/a"), "http://news.test/a");
}

#[test]
fn rejects_addresses() {
    for bad in [
        "",
        "   ",
        "http://example.com",
        "http://test",
        "http://.test",
        "http://news.test.example.com",
        "http://localhost.example.com",
        "file:///etc/passwd",
        "ftp://example.com",
        "javascript:alert(1)",
        "data:text/html,hi",
        "mailto:someone@example.com",
        "https://user:pw@example.com",
        "https://user@example.com",
        "user:pw@example.com",
        "gmail",
        "gmail.",
        "https://",
        "my site.com",
        "1234",
        "1234.",
        "1234/a.b",
        "http://1234",
        "0x7f000001",
    ] {
        assert!(
            matches!(parse_address(bad), Err(Error::InvalidAddress(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn ids_round_trip_through_bundle_ids() {
    let id = AppId::random();
    assert_eq!(id.as_str().len(), 8);
    assert_eq!(AppId::parse(id.as_str()).unwrap(), id);
    assert_eq!(id.bundle_id(), format!("{BUNDLE_PREFIX}{}", id.as_str()));
    assert_eq!(AppId::from_bundle_id(&id.bundle_id()), Some(id));
    assert_eq!(AppId::from_bundle_id("com.apple.mail"), None);
    assert_eq!(
        AppId::from_bundle_id("com.thomasguillot.apart.site.nope"),
        None
    );
    assert_ne!(AppId::random(), AppId::random());
}

#[test]
fn rejects_ids() {
    for bad in [
        "",
        "../../etc",
        "abcdefg",
        "abcdefghi",
        "ABCDEFGH",
        "abcdefg1",
        "abcdefg8",
        "abcdefé",
    ] {
        assert!(
            matches!(AppId::parse(bad), Err(Error::InvalidId)),
            "{bad:?}"
        );
    }
}

#[test]
fn ids_are_validated_when_deserialized() {
    assert!(serde_json::from_str::<AppId>("\"abcd2345\"").is_ok());
    assert!(serde_json::from_str::<AppId>("\"../../etc\"").is_err());
}

#[test]
fn new_records_have_default_switches() {
    let url = Url::parse("https://mail.google.com/").unwrap();
    let record = AppRecord::new(" Mail ", url.clone(), IconSource::Preset("gmail".into())).unwrap();
    assert_eq!(record.schema, 1);
    assert_eq!(record.name, "Mail");
    assert_eq!(record.url, url);
    assert!(record.toolbar);
    assert!(!record.notifications);
    assert!(!record.unread_count);
    assert!(AppRecord::new("a/b", url, IconSource::Preset("gmail".into())).is_err());
}

#[test]
fn new_records_reject_refused_urls() {
    for bad in [
        "http://example.com/",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "example.com:443",
        "https://user:pw@example.com/",
        "https://gmail/",
    ] {
        let url = Url::parse(bad).unwrap();
        let result = AppRecord::new("Mail", url, IconSource::Preset("gmail".into()));
        assert!(matches!(result, Err(Error::InvalidAddress(_))), "{bad:?}");
    }
}

#[test]
fn new_records_reject_unknown_presets() {
    let url = Url::parse("https://mail.google.com/").unwrap();
    for bad in ["", "Gmail", "../gmail"] {
        let result = AppRecord::new("Mail", url.clone(), IconSource::Preset(bad.into()));
        assert!(matches!(result, Err(Error::Format(_))), "{bad:?}");
    }
    assert!(AppRecord::new("Mail", url, IconSource::File("/tmp/a.png".into())).is_ok());
}

#[test]
fn has_presets() {
    let list: Vec<_> = presets().iter().map(|p| (p.slug, p.url)).collect();
    assert_eq!(
        list,
        [
            ("gmail", "https://mail.google.com/"),
            ("docs", "https://docs.google.com/")
        ]
    );
    for preset in presets() {
        assert_eq!(parse_address(preset.url).unwrap().as_str(), preset.url);
        assert_eq!(parse_name(preset.name).unwrap(), preset.name);
    }
}
