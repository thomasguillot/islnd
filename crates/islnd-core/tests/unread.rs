use islnd_core::{Unread, badge};

fn says(title: &str) -> Option<u32> {
    Unread::default().title("example.com", title)
}

fn counts(titles: &[&str]) -> Vec<u32> {
    let mut unread = Unread::default();
    titles
        .iter()
        .map(|title| {
            unread.title("example.com", title);
            unread.count()
        })
        .collect()
}

#[test]
fn a_number_in_front_or_after_the_mailbox_counts() {
    for (title, count) in [
        ("Inbox (3)", 3),
        ("(3) Name", 3),
        ("Inbox (1,234) - someone@example.com - Gmail", 1234),
        ("Posteingang (1.234) – a@b.de", 1234),
        ("(99+) Slack", 99),
        ("Inbox - someone@example.com - Gmail", 0),
        ("(0) Chat", 0),
        ("  INBOX (4) | Mail", 4),
        ("(2,026) Chat", 2026),
        ("(1899) Chat", 1899),
        ("(2100) Chat", 2100),
        ("(123456) Chat", 123_456),
        ("Inbox (2026)", 2026),
    ] {
        assert_eq!(says(title), Some(count), "{title}");
    }
}

#[test]
fn every_mailbox_word_is_known() {
    for word in [
        "Inbox",
        "Boîte de réception",
        "Posteingang",
        "Bandeja de entrada",
        "Recibidos",
        "Posta in arrivo",
        "Postvak IN",
        "Caixa de entrada",
        "受信トレイ",
        "收件箱",
        "받은편지함",
    ] {
        for word in [word.to_owned(), word.to_uppercase()] {
            assert_eq!(says(&word), Some(0), "{word}");
            assert_eq!(says(&format!("{word} (5)")), Some(5), "{word}");
            for dash in ['-', '–', '—', '|', '·', '•'] {
                let title = format!("{word} (5) {dash} me");
                assert_eq!(says(&title), Some(5), "{title}");
            }
        }
    }
}

#[test]
fn other_titles_say_nothing() {
    for title in [
        "Report (2026)",
        "(2026) Report",
        "(1900) Report",
        "Report (3) - Google Docs",
        "Re: Inbox (3) - me - Gmail",
        "Inboxes (3)",
        "Inbox zero",
        "Inbox (new)",
        "Inbox (3) unread",
        "Inbox -me",
        "(3)",
        "(12.5) Rate",
        "(1,23) Rate",
        "(1,234.567) Rate",
        "(call) me",
        "(1234567) x",
        "(+) x",
        "Lunch?",
        "",
    ] {
        assert_eq!(says(title), None, "{title:?}");
    }
}

#[test]
fn a_mailbox_count_stays_while_a_title_says_nothing() {
    assert_eq!(
        counts(&["Inbox (3) - me", "Lunch? - me", "Inbox - me"]),
        [3, 3, 0]
    );
}

#[test]
fn a_number_in_front_goes_with_it() {
    assert_eq!(counts(&["(2) Chat", "Chat"]), [2, 0]);
    assert_eq!(counts(&["Inbox (3)", "(2) Chat", "Chat"]), [3, 2, 0]);
}

#[test]
fn a_count_goes_on_another_host() {
    let mut unread = Unread::default();
    unread.title("mail.example.com", "Inbox (3)");
    assert_eq!(unread.count(), 3);
    assert_eq!(unread.title("example.com", "Lunch?"), None);
    assert_eq!(unread.count(), 0);
}

#[test]
fn an_empty_title_changes_nothing() {
    assert_eq!(counts(&["(2) Chat", "", "  "]), [2, 2, 2]);
    let mut unread = Unread::default();
    unread.title("mail.example.com", "Inbox (3)");
    unread.title("", "");
    assert_eq!(unread.count(), 3);
}

#[test]
fn the_badge_is_the_largest_count() {
    let of = |counts: &[u32]| badge(counts.iter().copied());
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[0, 0]), None);
    assert_eq!(of(&[3, 3]), Some("3".into()));
    assert_eq!(of(&[1, 999]), Some("999".into()));
    assert_eq!(of(&[1000]), Some("999+".into()));
}
