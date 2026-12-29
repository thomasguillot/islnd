use std::{io, time::Duration};

use ureq::{Agent, Error, http::header::TRANSFER_ENCODING};

use crate::{Problem, Source};

const LINES: usize = 20_000;
const DAY: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub time: Duration,
    pub bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(30),
            bytes: 10_000_000,
        }
    }
}

pub fn fetch(source: &Source, limits: &Limits) -> Result<String, Problem> {
    let config = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(limits.time))
        .user_agent("islnd")
        .build();
    let agent = Agent::new_with_config(config);
    let mut answer = agent.get(source.url.as_str()).call().map_err(problem)?;
    if answer.status() != 200 {
        return Err(Problem::Status(answer.status().as_u16()));
    }
    let length = answer.body().content_length();
    // Without either, the end of the list and a lost connection look the same.
    if length.is_none() && !answer.headers().contains_key(TRANSFER_ENCODING) {
        return Err(Problem::CutShort);
    }
    let body = answer.body_mut().with_config().limit(limits.bytes);
    let bytes = body.read_to_vec().map_err(problem)?;
    if length.is_some_and(|length| length != bytes.len() as u64) {
        return Err(Problem::CutShort);
    }
    String::from_utf8(bytes).map_err(|_| Problem::NotAList)
}

fn problem(error: Error) -> Problem {
    match error {
        Error::BodyExceedsLimit(_) => Problem::TooLarge,
        Error::Io(error) if error.kind() == io::ErrorKind::UnexpectedEof => Problem::CutShort,
        error => Problem::Unreachable(error.to_string()),
    }
}

/// Gives the version. `before` is the version of the last list, `now` is in seconds since 1970.
pub fn check(source: &Source, text: &str, before: Option<u64>, now: u64) -> Result<u64, Problem> {
    if !text.starts_with("[Adblock Plus") {
        return Err(Problem::NotAList);
    }
    let head = || {
        text.lines()
            .skip(1)
            .map_while(|line| line.strip_prefix('!'))
    };
    let field = |name| head().find_map(|line| line.trim_start().strip_prefix(name));
    if field("Title:").map(str::trim) != Some(source.title) {
        return Err(Problem::OtherList);
    }
    let version = field("Version:").unwrap_or_default().trim();
    let made = time_of(version).ok_or(Problem::NoVersion)?;
    let version = version.parse().map_err(|_| Problem::NoVersion)?;
    if before.is_some_and(|before| version < before) {
        return Err(Problem::Older);
    }
    if made > now.saturating_add(DAY) {
        return Err(Problem::FromTheFuture);
    }
    match text.lines().count() {
        lines if lines < LINES => Err(Problem::TooShort(lines)),
        _ => Ok(version),
    }
}

/// Seconds since 1970 for a version such as 202612292214.
fn time_of(version: &str) -> Option<u64> {
    if version.len() != 12 || !version.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = |from: usize, to: usize| version[from..to].parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(4, 6)?, number(6, 8)?);
    let (hour, minute) = (number(8, 10)?, number(10, 12)?);
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    let february = if leap(year) { 29 } else { 28 };
    let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let days_in_month = *months.get(usize::try_from(month.checked_sub(1)?).ok()?)?;
    if year < 1970 || !(1..=days_in_month).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let years: u64 = (1970..year)
        .map(|year| if leap(year) { 366 } else { 365 })
        .sum();
    let before: u64 = months.iter().take(month as usize - 1).sum();
    Some(((years + before + day - 1) * 24 + hour) * 3600 + minute * 60)
}
