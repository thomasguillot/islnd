use islnd_core::{Closed, SavedTab, TabList};
use url::Url;

fn url(name: &str) -> Url {
    Url::parse(&format!("https://{name}.test/")).unwrap()
}

fn names(tabs: &TabList) -> Vec<&str> {
    tabs.all()
        .iter()
        .map(|t| t.url.host_str().unwrap().strip_suffix(".test").unwrap())
        .collect()
}

fn active(tabs: &TabList) -> &str {
    tabs.active()
        .url
        .host_str()
        .unwrap()
        .strip_suffix(".test")
        .unwrap()
}

fn three() -> (TabList, u32, u32, u32) {
    let mut tabs = TabList::new(url("a"));
    let a = tabs.active().id;
    let b = tabs.open(url("b"), true);
    let c = tabs.open(url("c"), true);
    (tabs, a, b, c)
}

#[test]
fn a_new_list_has_one_active_tab_titled_after_its_host() {
    let tabs = TabList::new(url("a"));
    assert_eq!(tabs.all().len(), 1);
    assert_eq!(tabs.active().url, url("a"));
    assert_eq!(tabs.active().title, "a.test");
}

#[test]
fn a_new_tab_opens_to_the_right_of_the_current_one() {
    let (mut tabs, a, ..) = three();
    tabs.select(a);
    let d = tabs.open(url("d"), true);
    assert_eq!(names(&tabs), ["a", "d", "b", "c"]);
    assert_eq!(tabs.active().id, d);
}

#[test]
fn background_tabs_keep_the_order_they_were_opened_in() {
    let (mut tabs, a, ..) = three();
    tabs.select(a);
    tabs.open(url("d"), false);
    tabs.open(url("e"), false);
    tabs.open(url("f"), false);
    assert_eq!(names(&tabs), ["a", "d", "e", "f", "b", "c"]);
    assert_eq!(active(&tabs), "a");
}

#[test]
fn a_new_run_starts_after_the_active_tab_changes() {
    let (mut tabs, a, b, _) = three();
    tabs.select(a);
    tabs.open(url("d"), false);
    tabs.select(b);
    tabs.select(a);
    tabs.open(url("e"), false);
    assert_eq!(names(&tabs), ["a", "e", "d", "b", "c"]);
}

#[test]
fn selecting_the_current_tab_does_not_break_a_run() {
    let mut tabs = TabList::new(url("a"));
    let a = tabs.active().id;
    tabs.open(url("b"), false);
    tabs.select(a);
    tabs.open(url("c"), false);
    assert_eq!(names(&tabs), ["a", "b", "c"]);
}

#[test]
fn closing_a_tab_of_a_run_does_not_break_it() {
    let (mut tabs, a, ..) = three();
    tabs.select(a);
    tabs.open(url("d"), false);
    let e = tabs.open(url("e"), false);
    tabs.close(e);
    tabs.open(url("f"), false);
    assert_eq!(names(&tabs), ["a", "d", "f", "b", "c"]);
}

#[test]
fn moving_a_tab_starts_a_new_run() {
    let (mut tabs, a, ..) = three();
    tabs.select(a);
    let d = tabs.open(url("d"), false);
    tabs.move_to(d, 3);
    tabs.open(url("e"), false);
    assert_eq!(names(&tabs), ["a", "e", "b", "c", "d"]);
}

#[test]
fn closing_the_active_tab_shows_its_right_neighbor() {
    let (mut tabs, _, b, c) = three();
    tabs.select(b);
    assert_eq!(tabs.close(b), Closed::Now(c));
    assert_eq!(tabs.active().id, c);
    assert_eq!(names(&tabs), ["a", "c"]);
}

#[test]
fn closing_the_active_tab_at_the_end_shows_the_left_one() {
    let (mut tabs, _, b, c) = three();
    assert_eq!(tabs.close(c), Closed::Now(b));
    assert_eq!(tabs.active().id, b);
}

#[test]
fn closing_a_background_tab_keeps_the_current_one() {
    let (mut tabs, a, _, c) = three();
    assert_eq!(tabs.close(a), Closed::Now(c));
    assert_eq!(tabs.active().id, c);
    assert_eq!(names(&tabs), ["b", "c"]);
}

#[test]
fn closing_the_only_tab_keeps_it() {
    let mut tabs = TabList::new(url("a"));
    let a = tabs.active().id;
    assert_eq!(tabs.close(a), Closed::LastOne);
    assert_eq!(tabs.active().id, a);
}

#[test]
fn unknown_ids_change_nothing() {
    let (mut tabs, ..) = three();
    let before = names(&tabs).join(" ");
    assert_eq!(tabs.close(99), Closed::NotFound);
    assert!(!tabs.select(99));
    assert!(!tabs.set_title(99, "x".into()));
    assert!(!tabs.set_url(99, url("x")));
    assert!(!tabs.move_to(99, 0));
    assert_eq!(names(&tabs).join(" "), before);
    assert_eq!(active(&tabs), "c");
}

#[test]
fn step_wraps_both_ways() {
    let (mut tabs, a, b, c) = three();
    assert_eq!(tabs.step(1), a);
    assert_eq!(tabs.step(-1), c);
    assert_eq!(tabs.step(-1), b);
    assert_eq!(tabs.step(7), c);
    assert_eq!(tabs.step(i32::MIN), a);
    assert_eq!(tabs.active().id, a);
}

#[test]
fn ids_are_never_reused() {
    let (mut tabs, a, b, c) = three();
    tabs.close(c);
    let d = tabs.open(url("d"), true);
    assert!(![a, b, c].contains(&d));
}

#[test]
fn a_tab_takes_a_new_title_and_address() {
    let (mut tabs, a, ..) = three();
    assert!(tabs.set_title(a, "Inbox".into()));
    assert!(tabs.set_url(a, url("z")));
    assert_eq!(tabs.all()[0].title, "Inbox");
    assert_eq!(tabs.all()[0].url, url("z"));
}

#[test]
fn titles_are_cut_and_cleaned() {
    let mut tabs = TabList::new(url("a"));
    let a = tabs.active().id;
    tabs.set_title(a, "a\nb\tc\u{0}d\u{9b}".into());
    assert_eq!(tabs.active().title, "a b c d ");
    tabs.set_title(a, "é".repeat(300));
    assert_eq!(tabs.active().title, "é".repeat(200));
}

#[test]
fn move_to_reorders_and_keeps_the_active_tab() {
    let (mut tabs, a, _, c) = three();
    assert!(tabs.move_to(c, 0));
    assert_eq!(names(&tabs), ["c", "a", "b"]);
    assert_eq!(tabs.active().id, c);
    assert!(tabs.move_to(a, 99));
    assert_eq!(names(&tabs), ["c", "b", "a"]);
    assert_eq!(tabs.active().id, c);
}

#[test]
fn restore_rebuilds_the_tabs() {
    let tabs = TabList::restore(vec![url("a"), url("b"), url("c")], 1).unwrap();
    assert_eq!(names(&tabs), ["a", "b", "c"]);
    assert_eq!(active(&tabs), "b");
    assert_eq!(tabs.all()[2].title, "c.test");
    let mut ids: Vec<_> = tabs.all().iter().map(|t| t.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
}

#[test]
fn restore_clamps_the_active_tab_and_refuses_an_empty_list() {
    let tabs = TabList::restore(vec![url("a"), url("b")], 9).unwrap();
    assert_eq!(active(&tabs), "b");
    assert!(TabList::restore(Vec::new(), 0).is_none());
}

#[test]
fn a_move_that_moves_nothing_keeps_the_run() {
    let mut tabs = TabList::new(url("a"));
    let b = tabs.open(url("b"), false);
    assert!(tabs.move_to(b, 1));
    assert!(tabs.move_to(b, 99));
    tabs.open(url("c"), false);
    assert_eq!(names(&tabs), ["a", "b", "c"]);
}

#[test]
fn saved_tabs_come_back_around_those_that_are_open() {
    let saved = |name: &str, title: &str| SavedTab {
        url: url(name),
        title: title.into(),
    };
    let (mut tabs, a, ..) = three();
    tabs.select(a);
    tabs.open(url("d"), false);
    let before = vec![saved("x", "Inbox"), saved("y", "")];
    tabs.surround(before, vec![saved("z", "")]);
    assert_eq!(names(&tabs), ["x", "y", "a", "d", "b", "c", "z"]);
    assert_eq!(tabs.active().id, a);
    let titles: Vec<_> = tabs.all().iter().map(|tab| tab.title.as_str()).collect();
    assert_eq!(titles[..2], ["Inbox", "y.test"]);
    tabs.open(url("e"), false);
    assert_eq!(names(&tabs), ["x", "y", "a", "d", "e", "b", "c", "z"]);
}
