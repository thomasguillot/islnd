use icu_normalizer::ComposingNormalizerBorrowed;

use crate::record::is_direction_change;

const MAILBOXES: &[&str] = &[
    "inbox",
    "boîte de réception",
    "posteingang",
    "bandeja de entrada",
    "recibidos",
    "posta in arrivo",
    "postvak in",
    "caixa de entrada",
    "受信トレイ",
    "收件箱",
    "받은편지함",
];
const DASHES: [char; 6] = ['-', '–', '—', '|', '·', '•'];
const TITLE_LIMIT: usize = 300;
const NUMBER_LIMIT: usize = 16;
const DIGIT_LIMIT: usize = 6;
const BADGE_LIMIT: u32 = 999;

#[derive(Debug, Default)]
pub struct Unread {
    host: String,
    count: u32,
    // Once a mailbox count is known, a number in front is taken for the subject of an open
    // email, which its sender controls.
    mailbox: bool,
}

impl Unread {
    /// The number this title gives, or none if it says nothing about it.
    pub fn title(&mut self, host: &str, title: &str) -> Option<u32> {
        if host != self.host {
            *self = Self {
                host: host.to_owned(),
                ..Self::default()
            };
        }
        let title = tidy(title);
        if title.is_empty() {
            return None;
        }
        if let Some(count) = mailbox(&title) {
            (self.count, self.mailbox) = (count, true);
            return Some(count);
        }
        if self.mailbox {
            return None;
        }
        let count = front(&title);
        self.count = count.unwrap_or_default();
        count
    }

    pub fn count(&self) -> u32 {
        self.count
    }
}

pub fn badge(counts: impl Iterator<Item = u32>) -> Option<String> {
    match counts.max().unwrap_or_default() {
        0 => None,
        count if count > BADGE_LIMIT => Some(format!("{BADGE_LIMIT}+")),
        count => Some(count.to_string()),
    }
}

// The start of a title, with one plain space for any run of white space, no direction marks,
// and accents composed.
fn tidy(title: &str) -> String {
    let start: String = title
        .chars()
        .take(TITLE_LIMIT)
        .filter(|&c| c.is_whitespace() || !is_direction_change(c))
        .collect();
    let words: Vec<_> = start.split_whitespace().collect();
    ComposingNormalizerBorrowed::new_nfc()
        .normalize(&words.join(" "))
        .into_owned()
}

fn front(title: &str) -> Option<u32> {
    let (number, rest) = title.strip_prefix('(')?.split_once(')')?;
    let is_year = number.len() == 4
        && number
            .parse()
            .is_ok_and(|year: u32| (1900..=2099).contains(&year));
    if !rest.starts_with(' ') || is_year {
        return None;
    }
    count(number)
}

fn mailbox(title: &str) -> Option<u32> {
    let title = title.to_lowercase();
    let rest = MAILBOXES.iter().find_map(|word| title.strip_prefix(word))?;
    let (number, rest) = match rest.strip_prefix(" (") {
        Some(counted) => {
            let (number, rest) = counted.split_once(')')?;
            (count(number)?, rest)
        }
        None => (0, rest),
    };
    let ends = rest.is_empty()
        || rest
            .strip_prefix(' ')
            .and_then(|rest| rest.strip_prefix(DASHES))
            .is_some_and(|rest| rest.starts_with(' '));
    ends.then_some(number)
}

// "3", "99+", "1,234", "1.234" or "1 234", but not "12.5".
fn count(number: &str) -> Option<u32> {
    if number.len() > NUMBER_LIMIT {
        return None;
    }
    let number = number.strip_suffix('+').unwrap_or(number);
    let separator = number.chars().find(|c| matches!(c, ',' | '.' | ' '));
    let groups: Vec<_> = number.split(separator.unwrap_or(',')).collect();
    let grouped = groups.len() == 1
        || (groups[0].len() <= 3 && groups[1..].iter().all(|group| group.len() == 3));
    let digits = groups.concat();
    let plain = !digits.is_empty()
        && digits.len() <= DIGIT_LIMIT
        && groups.iter().all(|group| !group.is_empty())
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    (grouped && plain).then(|| digits.parse().ok()).flatten()
}
