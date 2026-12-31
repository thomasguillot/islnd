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
        ("(1 234) Chat", 1234),
        ("Boîte de réception (1\u{a0}234) - me", 1234),
        ("Inbox (1\u{2009}234)", 1234),
        ("Inbox (1\u{202f}234) - me", 1234),
        ("Boîte de réception\u{a0}(3) - me", 3),
        ("Inbox (3)\u{a0}- me", 3),
        ("Inbox  (3) \t-  me", 3),
        ("\u{200e}(3) WhatsApp", 3),
        ("\u{200f}(3) WhatsApp", 3),
        ("(3)\u{200e} WhatsApp", 3),
        ("\u{202a}Inbox (3)\u{202c} - me", 3),
        ("Inbox \u{200e} (3)", 3),
        ("Boi\u{302}te de re\u{301}ception (3) - me", 3),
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
        "(1 23) Rate",
        "(1,234 567) Rate",
        "(1,2,3,4,5,6,7,8,9) x",
        "(+) x",
        "Lunch?",
        "",
    ] {
        assert_eq!(says(title), None, "{title:?}");
    }
}

#[test]
fn only_the_start_of_a_title_is_read() {
    let marks = |n| "\u{200e}".repeat(n);
    assert_eq!(says(&format!("{}(3) x", marks(295))), Some(3));
    assert_eq!(says(&format!("{}(3) x", marks(300))), None);
    assert_eq!(
        says(&format!("Inbox (3) - {}", "é".repeat(100_000))),
        Some(3)
    );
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
}

#[test]
fn an_email_subject_cannot_take_over_a_mailbox_count() {
    assert_eq!(
        counts(&[
            "Inbox (3) - me - Gmail",
            "(5) things to do - me - Gmail",
            "Lunch? - me - Gmail",
        ]),
        [3, 3, 3]
    );
    assert_eq!(
        counts(&["Inbox - me - Gmail", "(5) things to do - me - Gmail"]),
        [0, 0]
    );
    let mut unread = Unread::default();
    unread.title("mail.example.com", "Inbox (3)");
    assert_eq!(unread.title("mail.example.com", "(5) things"), None);
    assert_eq!(unread.title("chat.example.com", "(5) Chat"), Some(5));
    assert_eq!(unread.count(), 5);
}

#[test]
fn a_mailbox_takes_over_a_number_in_front() {
    assert_eq!(counts(&["(2) Chat", "Inbox (7)", "(2) Chat"]), [2, 7, 7]);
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
fn an_empty_title_changes_nothing_on_the_same_host() {
    assert_eq!(counts(&["(2) Chat", "", "  ", "\u{200e}"]), [2, 2, 2, 2]);
}

#[test]
fn an_empty_title_on_another_host_clears_the_count() {
    let mut unread = Unread::default();
    unread.title("mail.example.com", "Inbox (3)");
    assert_eq!(unread.title("example.com", ""), None);
    assert_eq!(unread.count(), 0);
    assert_eq!(unread.title("example.com", "(2) Chat"), Some(2));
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
