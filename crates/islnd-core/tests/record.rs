use islnd_core::{
    AppId, AppRecord, BUNDLE_PREFIX, Detected, Error, IconSource, SessionState, blocks, known,
    parse_address, parse_name, presets, set_blocking,
};
use url::Url;

mod cases;

use cases::cases;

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
fn names_fit_in_a_file_name() {
    assert!(parse_name(&"📬".repeat(60)).is_ok());
    for bad in ["📬".repeat(61), "📬".repeat(64)] {
        assert!(
            matches!(parse_name(&bad), Err(Error::InvalidName(_))),
            "{bad:?}"
        );
    }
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
fn rejects_invisible_and_direction_changing_names() {
    for c in [
        '\u{2028}', '\u{2029}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
        '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
    ] {
        let name = format!("a{c}b");
        assert!(parse_name(&name).is_err(), "{name:?}");
    }
    for bad in [
        "\u{200B}",
        "\u{200D}\u{2060}",
        "\u{FEFF} \u{200B}",
        "\u{3164}",
        "\u{FE0F}",
    ] {
        assert!(parse_name(bad).is_err(), "{bad:?}");
    }
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    assert_eq!(parse_name(family).unwrap(), family);
}

#[test]
fn address_errors_leave_out_credentials() {
    let url = Url::parse("https://user:pw@example.com/").unwrap();
    let errors = [
        parse_address("https://user:pw@example.com").unwrap_err(),
        parse_address("user:pw@example.com").unwrap_err(),
        parse_address("https://user:pw@exa mple.com").unwrap_err(),
        parse_address("https://user:p/pw@example.com").unwrap_err(),
        parse_address("https:/user:pw@ex ample.com").unwrap_err(),
        AppRecord::new("Mail", url, IconSource::Preset("gmail".into())).unwrap_err(),
    ];
    for error in errors {
        for text in [error.to_string(), format!("{error:?}")] {
            assert!(!text.contains("pw"), "{text}");
            assert!(!text.contains("user"), "{text}");
            assert!(text.contains("mple.com"), "{text}");
        }
    }
}

#[test]
fn accepts_addresses() {
    for case in cases("accepted") {
        let text = case[0].as_str().unwrap();
        let url = parse_address(text).map(String::from);
        assert_eq!(url.ok().as_deref(), case[1].as_str(), "{text:?}");
    }
}

#[test]
fn rejects_addresses() {
    for case in cases("refused") {
        let bad = case.as_str().unwrap();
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
        AppId::from_bundle_id("com.thomasguillot.islnd.site.nope"),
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
    assert!(record.tabs);
    assert!(!record.notifications);
    assert!(!record.unread_count);
    assert!(record.blocking);
    assert_eq!(record.blocking_asked, 0);
    assert!(record.reject_cookies);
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
        "https://localhost./",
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

// The TypeScript tests hold the page's presets against the same list.
#[test]
fn what_popular_sites_do_is_known() {
    let sites: Vec<(Url, bool, bool)> = serde_json::from_str(include_str!("known.json")).unwrap();
    for (url, notifications, unread_count) in sites {
        let expected = Detected {
            notifications,
            unread_count,
        };
        assert_eq!(known(&url), expected, "{url}");
    }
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

#[test]
fn a_record_from_before_blocking_blocks_and_leaves_cookie_banners() {
    let record: AppRecord = serde_json::from_str(
        r#"{"schema":1,"id":"abcdefgh","name":"Mail","url":"https://mail.google.com/",
            "icon":{"preset":"gmail"},"toolbar":true,"tabs":true,
            "notifications":false,"unread_count":false}"#,
    )
    .unwrap();
    assert!(record.blocking);
    assert_eq!(record.blocking_asked, 0);
    assert!(!record.reject_cookies);
}

fn mail() -> AppRecord {
    let url = Url::parse("https://mail.google.com/").unwrap();
    AppRecord::new("Mail", url, IconSource::Preset("gmail".into())).unwrap()
}

#[test]
fn a_refusal_holds_until_blocking_is_switched_on_again() {
    let mut record = mail();
    let mut state = SessionState::default();
    assert!(blocks(&record, &state));
    state.blocking_refused = Some(0);
    assert!(!blocks(&record, &state));
    set_blocking(&mut record, &state, true);
    assert!(record.blocking);
    assert_eq!(record.blocking_asked, 1);
    assert!(blocks(&record, &state));
    set_blocking(&mut record, &state, true);
    assert_eq!(record.blocking_asked, 1);
}

#[test]
fn blocking_can_be_switched_off_and_on() {
    let mut record = mail();
    let mut state = SessionState::default();
    set_blocking(&mut record, &state, false);
    assert!(!blocks(&record, &state));
    state.blocking_refused = Some(record.blocking_asked);
    set_blocking(&mut record, &state, true);
    assert!(blocks(&record, &state));
}

#[test]
fn some_sites_are_known_to_notify_and_count() {
    let found = |address: &str| known(&Url::parse(address).unwrap());
    let both = Detected {
        notifications: true,
        unread_count: true,
    };
    let notifications = Detected {
        notifications: true,
        unread_count: false,
    };
    for address in [
        "https://mail.google.com/mail/u/0/",
        "https://web.whatsapp.com/",
        "https://discord.com/app",
        "https://DISCORD.com./app",
    ] {
        assert_eq!(found(address), both, "{address}");
    }
    for address in [
        "https://calendar.google.com/",
        "https://app.slack.com/client",
        "https://outlook.office.com/mail/",
    ] {
        assert_eq!(found(address), notifications, "{address}");
    }
    for address in [
        "https://docs.google.com/",
        "https://google.com/",
        "https://slack.com/",
        "https://evil.discord.com.example.com/",
        "http://localhost:3000/",
    ] {
        assert_eq!(found(address), Detected::default(), "{address}");
    }
}

fn stored(switches: &str) -> Result<AppRecord, serde_json::Error> {
    serde_json::from_str(&format!(
        r#"{{"schema":1,"id":"abcdefgh","name":"Mail","url":"https://mail.google.com/",
            "icon":{{"preset":"gmail"}},{switches}}}"#
    ))
}

#[test]
fn a_damaged_switch_falls_back_to_its_default() {
    for damaged in [r#""yes""#, "null", "1", "[]", "{}"] {
        let switches = [
            "toolbar",
            "tabs",
            "notifications",
            "unread_count",
            "blocking",
            "blocking_asked",
            "reject_cookies",
        ]
        .map(|name| {
            let value = if name == "blocking_asked" && damaged == "1" {
                "1.0"
            } else {
                damaged
            };
            format!(r#""{name}":{value}"#)
        })
        .join(",");
        let record = stored(&switches).unwrap_or_else(|e| panic!("{damaged}: {e}"));
        assert!(
            record.toolbar && record.tabs && record.blocking,
            "{damaged}"
        );
        assert!(!record.notifications && !record.unread_count, "{damaged}");
        assert!(!record.reject_cookies, "{damaged}");
        assert_eq!(record.blocking_asked, 0, "{damaged}");
    }
    for asked in ["-1", "4294967296"] {
        let record = stored(&format!(r#""blocking_asked":{asked}"#)).unwrap();
        assert_eq!(record.blocking_asked, 0, "{asked}");
    }
}

#[test]
fn sound_switches_are_read_as_they_are() {
    let record = stored(
        r#""toolbar":false,"tabs":false,"notifications":true,"unread_count":true,
            "blocking":false,"blocking_asked":7,"reject_cookies":true"#,
    )
    .unwrap();
    assert!(!record.toolbar && !record.tabs && !record.blocking);
    assert!(record.notifications && record.unread_count && record.reject_cookies);
    assert_eq!(record.blocking_asked, 7);
}

#[test]
fn a_damaged_name_address_or_id_is_still_refused() {
    let good = serde_json::to_value(mail()).unwrap();
    for field in ["name", "url", "id"] {
        let mut damaged = good.clone();
        damaged[field] = 7.into();
        assert!(
            serde_json::from_value::<AppRecord>(damaged).is_err(),
            "{field}"
        );
    }
}
