use std::collections::BTreeSet;

use islnd_filters::{Part, Problem, SIGN_IN, SignIn, Source, convert, sources};
use regex::Regex;
use serde_json::{Value, json};

const LIST: &str = "||ads.test^$script
||tracker.test^$third-party
@@||ads.test/needed.js
##.banner
fine.test#@#.banner
##+js(x)
/ad[0-9]{3}/
";
const VERSION: u64 = 202612292214;

fn converted(easylist: &str, easyprivacy: &str, sign_in: &[SignIn]) -> Result<Vec<Part>, Problem> {
    let [first, second] = sources();
    let lists: [(&Source, u64, &str); 2] = [
        (&first, VERSION, easylist),
        (&second, VERSION + 1, easyprivacy),
    ];
    convert(&lists, sign_in)
}

/// The names without the hash at their end.
fn names(parts: &[Part]) -> Vec<&str> {
    let name = |part: &'_ Part| part.id.len() - "-1a2b3c4d".len();
    parts.iter().map(|part| &part.id[..name(part)]).collect()
}

fn rules(part: &Part) -> Vec<Value> {
    let rules: Vec<Value> = serde_json::from_str(&part.json).unwrap();
    assert_eq!(rules.len(), part.rules);
    rules
}

fn rules_of(list: &str) -> Vec<Value> {
    let [first, _] = sources();
    let parts = convert(&[(&first, VERSION, list)], &[]).unwrap();
    assert_eq!(parts.len(), 1);
    rules(&parts[0])
}

fn kind(rule: &Value) -> &str {
    rule["action"]["type"].as_str().unwrap()
}

fn of_kind(list: &str, wanted: &str) -> Vec<Value> {
    let rules = rules_of(list).into_iter();
    rules.filter(|rule| kind(rule) == wanted).collect()
}

fn blocks(list: &str) -> Vec<Value> {
    of_kind(&format!("{list}\n||kept.test^"), "block")
        .into_iter()
        .filter(|rule| !filter(rule).contains("kept"))
        .collect()
}

fn hides(list: &str) -> Vec<Value> {
    of_kind(&format!("{list}\n||kept.test^"), "css-display-none")
}

fn filter(rule: &Value) -> &str {
    rule["trigger"]["url-filter"].as_str().unwrap()
}

fn asks_for(rules: &[Value], address: &str) -> bool {
    let matches = |rule| {
        Regex::new(&format!("(?i){}", filter(rule)))
            .unwrap()
            .is_match(address)
    };
    rules.iter().any(matches)
}

#[test]
fn each_kind_of_rule_becomes_what_webkit_knows() {
    let rules = rules_of(LIST);
    let blocks: Vec<&Value> = rules.iter().filter(|rule| kind(rule) == "block").collect();
    assert_eq!(blocks.len(), 2);
    let script = blocks
        .iter()
        .find(|rule| filter(rule).contains("ads"))
        .unwrap();
    assert_eq!(script["trigger"]["resource-type"], json!(["script"]));
    assert!(script["trigger"].get("load-type").is_none());
    assert!(script["trigger"].get("if-domain").is_none());
    let tracker = blocks
        .iter()
        .find(|rule| filter(rule).contains("tracker"))
        .unwrap();
    assert_eq!(tracker["trigger"]["load-type"], json!(["third-party"]));

    let hides: Vec<&Value> = rules
        .iter()
        .filter(|rule| kind(rule) == "css-display-none")
        .collect();
    assert_eq!(hides.len(), 1);
    assert_eq!(hides[0]["action"]["selector"], ".banner");
    assert_eq!(hides[0]["trigger"]["unless-domain"], json!(["*fine.test"]));

    let last = rules.last().unwrap();
    assert_eq!(kind(last), "ignore-previous-rules");
    assert!(asks_for(
        std::slice::from_ref(last),
        "https://ads.test/needed.js"
    ));
}

#[test]
fn a_part_is_named_after_its_list() {
    let parts = converted(LIST, LIST, &[]).unwrap();
    let ids = names(&parts);
    assert_eq!(
        ids,
        ["easylist-202612292214-1-0", "easyprivacy-202612292215-1-0"]
    );
}

#[test]
fn a_part_is_renamed_when_its_rules_change_and_only_then() {
    let many: String = (0..100_000).map(|n| format!("||ad{n}.test^\n")).collect();
    let privacy = "||t.test^$script,image,ping,font\n||u.test^$popup,script,media\n";
    let ids = |easylist: &str, easyprivacy: &str| -> Vec<String> {
        let parts = converted(easylist, easyprivacy, SIGN_IN).unwrap();
        parts.into_iter().map(|part| part.id).collect()
    };
    let changed = |before: &[String], after: &[String]| -> Vec<bool> {
        before
            .iter()
            .zip(after)
            .map(|(before, after)| before != after)
            .collect()
    };
    let list = format!("{many}||one.test^\n");
    let before = ids(&list, privacy);
    assert_eq!(before.len(), 3);
    for id in &before {
        let (_, hash) = id.rsplit_once('-').unwrap();
        assert_eq!(hash.len(), 8);
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        assert!(id.chars().all(allowed), "{id}");
    }
    assert_eq!(ids(&list, privacy), before);

    let block = ids(&format!("{many}||two.test^\n"), privacy);
    assert_eq!(changed(&before, &block), [false, true, false]);
    let privacy = ids(&list, &format!("{privacy}||v.test^\n"));
    assert_eq!(changed(&before, &privacy), [false, false, true]);
    let exception = ids(&format!("{list}@@||fine.test^\n"), "||t.test^");
    assert_eq!(changed(&before, &exception), [true, true, true]);
}

#[test]
fn many_rules_are_cut_into_parts_that_all_end_the_same() {
    let many: String = (0..250_000).map(|n| format!("||ad{n}.test^\n")).collect();
    let easylist = format!("{many}@@||one.test/fine.js\n");
    let parts = converted(
        &easylist,
        "||tracker.test^\n@@||two.test/fine.js\n",
        &[SignIn::Host("id.test")],
    )
    .unwrap();
    let ids = names(&parts);
    assert_eq!(
        ids,
        [
            "easylist-202612292214-1-0",
            "easylist-202612292214-1-1",
            "easylist-202612292214-1-2",
            "easyprivacy-202612292215-1-0"
        ]
    );
    let mut seen = BTreeSet::new();
    for part in &parts {
        let rules = rules(part);
        let end = &rules[rules.len() - 4..];
        assert!(filter(&end[0]).contains(r"one\.test"), "{}", part.id);
        assert!(filter(&end[1]).contains(r"two\.test"), "{}", part.id);
        assert!(filter(&end[2]).contains(r"id\.test"), "{}", part.id);
        assert_eq!(end[3]["trigger"]["if-domain"], json!(["*id.test"]));
        assert!(end.iter().all(|rule| kind(rule) == "ignore-previous-rules"));
        let blocks = rules.iter().filter(|rule| kind(rule) == "block");
        let before = seen.len();
        seen.extend(blocks.map(|rule| filter(rule).to_owned()));
        assert!(seen.len() - before <= 100_000);
    }
    assert_eq!(seen.len(), 250_001);
}

#[test]
fn a_part_never_holds_more_than_webkit_takes() {
    let many: String = (0..100_001).map(|n| format!("||ad{n}.test^\n")).collect();
    let exceptions: String = (0..50_000).map(|n| format!("@@||ok{n}.test^\n")).collect();
    let parts = converted(&(many + &exceptions), "||tracker.test^", SIGN_IN).unwrap();
    assert!(parts.iter().all(|part| part.rules <= 150_000));
    let blocks = parts
        .iter()
        .flat_map(rules)
        .filter(|rule| kind(rule) == "block")
        .count();
    assert_eq!(blocks, 100_002);
}

#[test]
fn too_many_exceptions_are_refused() {
    let some = |from: usize, to: usize| -> String {
        (from..to).map(|n| format!("@@||ok{n}.test^\n")).collect()
    };
    let half = "||ads.test^\n".to_owned() + &some(0, 25_000);
    assert!(converted(&half, &half, &[]).is_ok());
    let made = converted(&half, &(half.clone() + &some(0, 1)), &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooManyExceptions));
}

#[test]
fn exceptions_that_take_several_rules_leave_room_for_the_others() {
    let some: String = (0..40_000)
        .map(|n| format!("@@||ok{n}.test/a^$script,subdocument\n"))
        .collect();
    let made = converted(LIST, &(some + "||ads.test^"), &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooManyExceptions));
}

#[test]
fn a_list_without_a_single_rule_is_refused() {
    for empty in ["", "! nothing\n", "##+js(x)\n@@||ads.test^\n"] {
        assert_eq!(converted(LIST, empty, SIGN_IN), Err(Problem::NotConverted));
    }
}

#[test]
fn a_host_ends_where_the_list_says() {
    let rules = blocks("||t.co^");
    for address in ["https://t.co/x", "http://www.t.co:8080/", "wss://t.co/"] {
        assert!(asks_for(&rules, address), "{address}");
    }
    for address in [
        "https://t.company.com/",
        "https://nott.co/",
        "https://a.test/t.co/",
    ] {
        assert!(!asks_for(&rules, address), "{address}");
    }
}

#[test]
fn a_separator_is_the_end_or_anything_but_a_letter() {
    let rules = blocks("||a.test/ad^");
    for address in [
        "https://a.test/ad",
        "https://a.test/ad/1.png",
        "https://a.test/ad?x",
    ] {
        assert!(asks_for(&rules, address), "{address}");
    }
    assert!(!asks_for(&rules, "https://a.test/administration"));

    let rules = blocks("/ad^x^y.js");
    assert!(asks_for(&rules, "https://a.test/ad/x?y.js"));
    assert!(!asks_for(&rules, "https://a.test/adaxby.js"));
}

#[test]
fn a_page_or_a_window_opened_for_it_is_blocked_only_when_the_list_says_so() {
    let rules = rules_of("||site.test^\n||scam.test^$popup\n||page.test^$document\nx.test##.a");
    let at = |wanted: &dyn Fn(&Value) -> bool| rules.iter().position(wanted).unwrap();
    let block = at(&|rule| filter(rule).contains("site"));
    let page = at(&|rule| rule["trigger"]["resource-type"] == json!(["document"]));
    let window =
        at(&|rule| kind(rule) != "block" && rule["trigger"]["resource-type"] == json!(["popup"]));
    let popup = at(&|rule| filter(rule).contains("scam"));
    assert!(block < page && page < popup && block < window && window < popup);
    assert_eq!(rules[page]["trigger"]["load-type"], json!(["first-party"]));
    assert_eq!(kind(&rules[page]), "ignore-previous-rules");
    assert!(!rules.iter().any(|rule| filter(rule).contains("page")));
}

#[test]
fn an_exception_for_hiding_holds_only_on_its_site() {
    let only = hides("fine.test#@#.a");
    assert!(only.is_empty(), "{only:?}");

    let rules = hides("a.test,b.test##.a\nb.test#@#.a\n~c.test##.b\nd.test#@#.b");
    assert_eq!(rules.len(), 2);
    let with = |selector| {
        rules
            .iter()
            .find(|rule| rule["action"]["selector"] == selector)
            .unwrap()
    };
    assert_eq!(with(".a")["trigger"]["if-domain"], json!(["*a.test"]));
    assert_eq!(
        with(".b")["trigger"]["unless-domain"],
        json!(["*c.test", "*d.test"])
    );

    assert!(hides("a.test##.a\nwww.a.test#@#.a").is_empty());
    assert!(hides("www.a.test##.a\na.test#@#.a").is_empty());
    assert_eq!(hides("nota.test##.a\na.test#@#.a").len(), 1);
    assert!(hides("##.a\na.*#@#.a").is_empty());
}

#[test]
fn an_exception_for_hiding_in_one_list_holds_in_the_other() {
    let parts = converted("##.a\n", "||t.test^\nfine.test#@#.a\n", &[]).unwrap();
    let hide = rules(&parts[0])
        .into_iter()
        .find(|rule| kind(rule) == "css-display-none");
    assert_eq!(
        hide.unwrap()["trigger"]["unless-domain"],
        json!(["*fine.test"])
    );
}

#[test]
fn a_site_can_be_left_out_of_hiding_that_is_meant_for_all_sites() {
    let list = "||ads.test^\n##.a\nmail.test##.b\n@@||mail.test^$generichide
@@$generichide,domain=one.test|two.test\n@@||www.search.*/find?$generichide\n@@||com^$generichide\n@@||.^$generichide";
    let rules = rules_of(list);
    let at = |wanted: &dyn Fn(&Value) -> bool| rules.iter().position(wanted).unwrap();
    let everywhere = at(&|rule| rule["action"]["selector"] == ".a");
    let left_out =
        at(&|rule| rule["trigger"]["if-domain"] == json!(["*mail.test", "*one.test", "*two.test"]));
    let there = at(&|rule| rule["action"]["selector"] == ".b");
    let block = at(&|rule| kind(rule) == "block");
    assert_eq!(kind(&rules[left_out]), "ignore-previous-rules");
    assert!(everywhere < left_out && left_out < there && left_out < block);
}

#[test]
fn a_cancelled_rule_is_left_out() {
    assert!(blocks("||a.test/x.js$script\n||a.test/x.js$script,badfilter").is_empty());
}

#[test]
fn a_rule_that_would_block_nearly_everything_is_left_out() {
    for list in [
        "*",
        "*$script",
        "|https://",
        "|http*",
        "://",
        "/",
        ".",
        "e",
        "||com^",
        "||co.uk^",
        ".com/",
        "www.",
        "*$third-party",
        "*.js$script",
        "|https://$domain=~a.test",
        "*$domain=com",
        "*$script,domain=a.*",
        "|wss://",
        "|ws://",
        "wss:",
        "|blob:",
        "|data:",
        "data:image",
        "|ftp://",
    ] {
        assert_eq!(blocks(list), [] as [Value; 0], "{list}");
    }
    assert_eq!(blocks("*$script,domain=a.test").len(), 1);
    assert_eq!(blocks("/ads.js").len(), 1);
}

#[test]
fn an_exception_that_would_allow_nearly_everything_is_left_out() {
    let blocked =
        |list: &str| of_kind(&format!("||ads.test^\n{list}"), "ignore-previous-rules").len();
    let usual = blocked("");
    for list in ["@@*", "@@|https://", "@@||com^", "@@*$domain=com", "@@.js"] {
        assert_eq!(blocked(list), usual, "{list}");
    }
    assert_eq!(blocked("@@||ok.test^"), usual + 1);
}

#[test]
fn a_rule_that_would_hide_the_whole_page_is_left_out() {
    for list in [
        "##*",
        "##body",
        "##HTML",
        "##.a, body",
        "##:root",
        "a.test##html",
        "com##.a",
    ] {
        assert!(hides(list).is_empty(), "{list}");
    }
}

#[test]
fn odd_lines_are_left_out_without_failing() {
    let odd = [
        "||ads.test^$domain=a b|*c(|x.test",
        "||ads.test^$domain=~a(b",
        "||ads.test^$domain=~a.*",
        "||ads.test^$domain=|",
        "||ads.test^$domain=~",
        "||ads.test^$",
        "||",
        "@@",
        "|",
        "^",
        "$",
        "$domain=",
        "||xn--a^",
        "||ads.test/é.js",
        "é.test##.a",
        "xn--\u{0}##.a",
        "a(b##.a",
        ",##.a",
        "##",
        "#@#",
        "##.é",
        "/a\\/",
        "\u{0}\u{1}\u{7f}",
        "\u{feff}||ads.test^",
        "||ads.test/$x$script,domain=a.test",
        "||[::1]^",
        "||a.test^$to=b.test",
        "@@||a.test^$to=b.test",
        "||a.test^$to=com",
        // The converter panics on this one: it reads the first "domain=", in the address.
        "||a.test/$domain=xn--\u{e9}$script,domain=a.test",
    ];
    let nested = format!("##{}.a{}", ":not(".repeat(12_000), ")".repeat(12_000));
    let mut together = LIST.to_owned();
    for line in odd.into_iter().chain([nested.as_str()]) {
        rules_of(&format!("{LIST}{line}"));
        together += line;
        together += "\n";
    }
    for rule in rules_of(&together) {
        assert!(rule.to_string().is_ascii());
        assert!(!filter(&rule).contains(char::is_control), "{rule}");
        let selector = rule["action"]["selector"].as_str().unwrap_or_default();
        assert!(selector.len() <= 1000);
        for key in ["if-domain", "unless-domain"] {
            for host in rule["trigger"][key].as_array().into_iter().flatten() {
                let host = host.as_str().unwrap().strip_prefix('*').unwrap();
                let allowed =
                    |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c);
                assert!(!host.is_empty() && host.chars().all(allowed), "{host}");
            }
        }
    }
}

#[test]
fn a_rule_the_converter_panics_on_costs_only_itself() {
    let panics = "||a.test/$domain=xn--\u{e9}$script,domain=a.test";
    assert_eq!(
        rules_of(&format!("{panics}\n||ads.test^")),
        rules_of("||ads.test^")
    );
}

#[test]
fn a_rule_that_lists_where_requests_go_is_left_out() {
    for list in [
        "||a.test^$to=b.test",
        "||a.test^$to=~b.test",
        "||a.test^$to=com",
    ] {
        assert!(blocks(list).is_empty(), "{list}");
    }
}

#[test]
fn a_block_that_would_answer_with_something_else_still_blocks() {
    let rules = blocks("||a.test/x.js$redirect=noopjs,script");
    assert_eq!(rules, blocks("||a.test/x.js$script"));
    assert_eq!(rules.len(), 1);
    assert!(blocks("||a.test/x.js$redirect-rule=noopjs,script").is_empty());
    let usual = of_kind("||ads.test^", "ignore-previous-rules").len();
    let with = of_kind(
        "||ads.test^\n@@||ok.test^$redirect=noopjs,script",
        "ignore-previous-rules",
    );
    assert_eq!(with.len(), usual);
}

#[test]
fn a_ping_is_blocked_with_what_webkit_calls_other() {
    let types = |list: &str| {
        let rules = blocks(list);
        assert_eq!(rules.len(), 1, "{list}");
        let types: Vec<String> =
            serde_json::from_value(rules[0]["trigger"]["resource-type"].clone()).unwrap();
        types.into_iter().collect::<BTreeSet<_>>()
    };
    let set = |names: &[&str]| {
        names
            .iter()
            .map(ToString::to_string)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(types("||a.test^$ping"), set(&["other"]));
    assert_eq!(types("||a.test^$beacon"), set(&["other"]));
    assert_eq!(types("||a.test^$ping,script"), set(&["other", "script"]));
    assert_eq!(types("||a.test^$ping,font"), set(&["other", "font"]));
    assert_eq!(types("||a.test^$ping,xmlhttprequest"), set(&["raw"]));
    assert_eq!(types("*$ping,third-party"), set(&["other"]));
}

#[test]
fn repeated_hiding_rules_count_once() {
    assert_eq!(hides(&"##.a\n##.b\na.test##.a\n".repeat(50)).len(), 3);
}

#[test]
fn sites_spared_by_many_rules_are_refused_before_they_fill_the_memory() {
    let sites: Vec<String> = (0..3_000).map(|n| format!("site{n}.test")).collect();
    let hides: String = (0..10_000).map(|n| format!("~a{n}.test##.a\n")).collect();
    let list = format!("{}#@#.a\n{hides}", sites.join(","));
    let made = converted(LIST, &list, &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooLarge));
}

#[test]
fn many_spared_sites_are_looked_up_quickly() {
    let sites = |name: &str| {
        (0..100_000)
            .map(|n| format!("{name}{n}.test"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let list = format!("{}##.a\n{}#@#.a", sites("a"), sites("b"));
    let started = std::time::Instant::now();
    assert_eq!(hides(&list).len(), 1);
    assert!(started.elapsed().as_secs() < 20);
}

#[test]
fn a_result_that_is_too_large_is_refused() {
    let hides = |to: usize| (0..to).map(|n| format!("##.a{n}\n")).collect::<String>();
    let made = |to| converted(LIST, &hides(to), &[]).map(|parts| parts.len());
    assert_eq!(made(390_000), Ok(5));
    assert_eq!(made(400_001), Err(Problem::TooLarge));
    let long = "a".repeat(900);
    let long: String = (0..60_000).map(|n| format!("##.b{n}{long}\n")).collect();
    let made = converted(LIST, &long, &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooLarge));
}

#[test]
fn rules_made_to_be_slow_are_left_out() {
    assert!(blocks(&format!("||a.test/{}", "x*".repeat(7))).is_empty());
    assert_eq!(blocks(&format!("||a.test/{}", "x".repeat(900))).len(), 1);
    assert!(blocks(&format!("||a.test/{}", "x".repeat(1000))).is_empty());
    assert!(blocks(&format!("||a.test/{}", "x^".repeat(100))).is_empty());
    assert_eq!(blocks("||a.test/a*b*c*d").len(), 1);
    assert_eq!(hides(&format!("##.{}", "a".repeat(999))).len(), 1);
    assert!(hides(&format!("##.{}", "a".repeat(1000))).is_empty());
}

#[test]
fn more_rules_for_sites_than_webkit_survives_are_refused() {
    let hides = |to: usize| {
        (0..to)
            .map(|n| format!("a{n}.test##.a\n"))
            .collect::<String>()
    };
    let blocks = |to: usize| {
        (0..to)
            .map(|n| format!("||a{n}.test^$domain=b.test\n"))
            .collect::<String>()
    };
    let made = |one: String, two: String| converted(&one, &two, &[]).map(|parts| parts.len());
    assert_eq!(made(hides(59_000), blocks(1_000)), Ok(2));
    assert_eq!(made(hides(59_000), blocks(1_001)), Err(Problem::TooLarge));
}

#[test]
fn a_list_that_is_slow_to_read_is_refused() {
    for line in [
        "/app\n",
        "||a.test/$domain=xn--\u{e9}$script,domain=a.test\n",
    ] {
        let made = |times| {
            let list = line.repeat(times) + "||ads.test^";
            converted(LIST, &list, &[]).map(|parts| parts.len())
        };
        assert_eq!(made(100), Ok(2), "{line}");
        assert_eq!(made(20_000), Err(Problem::TooSlow), "{line}");
    }
}

#[test]
fn a_list_made_to_be_slow_is_refused() {
    let wildcards =
        |rules: usize| -> String { (0..rules).map(|n| format!("/a{n}*b*c.js\n")).collect() };
    assert!(converted(LIST, &wildcards(4_900), &[]).is_ok());
    let made = converted(LIST, &wildcards(9_000), &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooSlow));
    let separators: String = (0..60_000)
        .map(|n| format!("/a{n}^b^c^d^e^f.js\n"))
        .collect();
    let made = converted(LIST, &separators, &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooSlow));
    let long: String = (0..60_000)
        .map(|n| format!("/{n}{}\n", "a".repeat(200)))
        .collect();
    let made = converted(LIST, &long, &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooSlow));
    let sites: String = (0..300_000)
        .map(|n| format!("@@||site{n}.test^$generichide\n"))
        .collect();
    let made = converted(LIST, &(sites + "##.a"), &[]).map(|parts| parts.len());
    assert_eq!(made, Err(Problem::TooSlow));
}

#[test]
fn signing_in_is_never_blocked() {
    let parts = converted(LIST, LIST, SIGN_IN).unwrap();
    let rules = rules(&parts[0]);
    let from = rules.len()
        - SIGN_IN
            .iter()
            .map(|at| if matches!(at, SignIn::Host(_)) { 2 } else { 1 })
            .sum::<usize>();
    let requests: Vec<Value> = rules[from..]
        .iter()
        .filter(|rule| filter(rule) != ".*")
        .cloned()
        .collect();
    for address in [
        "https://accounts.google.com/gsi/client",
        "https://accounts.youtube.com/accounts/SetSID",
        "https://login.microsoftonline.com/common/oauth2",
        "https://login.live.com/",
        "https://login.microsoft.com/",
        "https://aadcdn.msauth.net/shared/1.0/x.js",
        "https://aadcdn.msftauth.net/x.js",
        "https://appleid.apple.com/auth",
        "https://idmsa.apple.com/",
        "https://appleid.cdn-apple.com/x.js",
        "https://company.okta.com/",
        "https://ok1static.oktacdn.com/x.js",
        "https://company.eu.auth0.com/authorize",
        "https://company.onelogin.com/",
        "https://api-1.duosecurity.com/",
        "https://challenges.cloudflare.com/turnstile/v0/api.js",
        "https://github.com/login/oauth",
        "https://github.com/session",
        "https://www.google.com/recaptcha/api.js",
        "https://www.gstatic.com/recaptcha/releases/x.js",
    ] {
        assert!(asks_for(&requests, address), "{address}");
    }
    for address in [
        "https://ads.test/?next=https://accounts.google.com/",
        "https://accounts.google.com.ads.test/",
        "https://notokta.com/",
        "https://ads.test/okta.com/",
        "https://github.com/ads",
        "https://ads.test/recaptcha/api.js",
        "https://www.google.com/ads",
        "https://wwwxgoogle.com/recaptcha/",
    ] {
        assert!(!asks_for(&requests, address), "{address}");
    }
    let pages: BTreeSet<&str> = rules[from..]
        .iter()
        .filter(|rule| filter(rule) == ".*")
        .map(|rule| rule["trigger"]["if-domain"][0].as_str().unwrap())
        .collect();
    assert_eq!(pages.len(), 16);
    assert!(pages.contains("*okta.com") && !pages.contains("*github.com"));
}
