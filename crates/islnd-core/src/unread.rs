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
const DIGIT_LIMIT: usize = 6;
const BADGE_LIMIT: u32 = 999;

#[derive(Debug, Default)]
pub struct Unread {
    host: String,
    count: u32,
    // A mailbox's title turns into the subject when an email is open.
    kept: bool,
}

enum Reading {
    Front(u32),
    Mailbox(u32),
}

impl Unread {
    /// The number this title gives, or none if it says nothing about it.
    pub fn title(&mut self, host: &str, title: &str) -> Option<u32> {
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        if host != self.host {
            *self = Self {
                host: host.to_owned(),
                ..Self::default()
            };
        }
        match read(title) {
            Some(Reading::Front(count)) => {
                (self.count, self.kept) = (count, false);
                Some(count)
            }
            Some(Reading::Mailbox(count)) => {
                (self.count, self.kept) = (count, true);
                Some(count)
            }
            None => {
                if !self.kept {
                    self.count = 0;
                }
                None
            }
        }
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

fn read(title: &str) -> Option<Reading> {
    front(title)
        .map(Reading::Front)
        .or_else(|| mailbox(title).map(Reading::Mailbox))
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

// "3", "99+", "1,234" or "1.234", but not "12.5".
fn count(number: &str) -> Option<u32> {
    let number = number.strip_suffix('+').unwrap_or(number);
    let separator = if number.contains(',') { ',' } else { '.' };
    let groups: Vec<_> = number.split(separator).collect();
    let grouped = groups.len() == 1
        || (groups[0].len() <= 3 && groups[1..].iter().all(|group| group.len() == 3));
    let digits = groups.concat();
    let plain = !digits.is_empty()
        && digits.len() <= DIGIT_LIMIT
        && groups.iter().all(|group| !group.is_empty())
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    (grouped && plain).then(|| digits.parse().ok()).flatten()
}
