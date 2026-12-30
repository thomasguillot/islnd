use islnd_filters::{Problem, Source, check, sources};

/// 29 December 2026, 22:14 UTC.
const NOW: u64 = 1_798_582_440;
const DAY: u64 = 24 * 60 * 60;

fn easylist() -> Source {
    sources()[0].clone()
}

fn list(title: &str, version: &str, lines: usize) -> String {
    let head = format!("[Adblock Plus 2.0]\n! Version: {version}\n! Title: {title}\n");
    head + &"||ads.test^\n".repeat(lines - 3)
}

fn checked(text: &str) -> Result<u64, Problem> {
    check(&easylist(), text, None, NOW)
}

#[test]
fn a_good_list_gives_its_version() {
    assert_eq!(
        checked(&list("EasyList", "202612292214", 20_000)),
        Ok(202612292214)
    );
    let windows = list("EasyList", "202612292214", 20_000).replace('\n', "\r\n");
    assert_eq!(checked(&windows), Ok(202612292214));
    let privacy = list("EasyPrivacy", "202612292214", 20_000);
    assert_eq!(check(&sources()[1], &privacy, None, NOW), Ok(202612292214));
}

#[test]
fn what_is_not_a_list_is_refused() {
    let page = format!(
        "<!doctype html>\n{}",
        list("EasyList", "202612292214", 20_000)
    );
    for text in ["", "[Adblock", &page] {
        assert_eq!(checked(text), Err(Problem::NotAList));
    }
}

#[test]
fn the_other_list_is_refused() {
    for title in ["EasyPrivacy", "EasyList Germany", "easylist", ""] {
        let text = list(title, "202612292214", 20_000);
        assert_eq!(checked(&text), Err(Problem::OtherList), "{title}");
    }
    let untitled = list("EasyList", "202612292214", 20_000).replace("! Title", "! Name");
    assert_eq!(checked(&untitled), Err(Problem::OtherList));
}

#[test]
fn the_head_ends_with_the_first_rule() {
    let hidden =
        list("EasyList", "202612292214", 20_000).replace("! Version", "||ads.test^\n! Version");
    assert_eq!(checked(&hidden), Err(Problem::OtherList));
}

#[test]
fn a_version_that_is_not_a_time_is_refused() {
    for version in [
        "",
        "1",
        "20261229221",
        "2026122922140",
        "2026-2292214",
        "+02612292214",
        "٢٠٢٦١٢٢٩٢٢١٤",
        "202613292214",
        "202600292214",
        "202612322214",
        "202612002214",
        "202612292414",
        "202612292260",
        "202602291200",
    ] {
        let text = list("EasyList", version, 20_000);
        assert_eq!(checked(&text), Err(Problem::NoVersion), "{version}");
    }
}

#[test]
fn an_older_list_is_refused_and_the_same_one_is_not() {
    let text = list("EasyList", "202612292214", 20_000);
    let after = |before| check(&easylist(), &text, Some(before), NOW);
    assert_eq!(after(202612292213), Ok(202612292214));
    assert_eq!(after(202612292214), Ok(202612292214));
    assert_eq!(after(202612292215), Err(Problem::Older));
}

#[test]
fn a_list_more_than_a_day_ahead_is_refused() {
    let text = list("EasyList", "202612292214", 20_000);
    let at = |now| check(&easylist(), &text, None, now);
    assert_eq!(at(NOW - DAY), Ok(202612292214));
    assert_eq!(at(NOW - DAY - 1), Err(Problem::FromTheFuture));
    let leap = list("EasyList", "202802291200", 20_000);
    assert_eq!(checked(&leap), Err(Problem::FromTheFuture));
}

#[test]
fn a_list_with_few_lines_is_refused() {
    let text = list("EasyList", "202612292214", 19_999);
    assert_eq!(checked(&text), Err(Problem::TooShort(19_999)));
}
