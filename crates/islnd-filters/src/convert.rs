use std::{
    collections::{HashMap, HashSet},
    panic::catch_unwind,
};

use adblock::{
    content_blocking::{
        CbResourceType, CbRule, CbRuleEquivalent, CbTrigger, CbType, ignore_previous_fp_documents,
    },
    lists::{ParseOptions, ParsedLine, parse_filter},
};
use regex::Regex;

use crate::{Problem, SignIn, Source, sign_in::allow};

/// Goes up when the same list gives other rules than before.
const FORMAT: u32 = 1;
const PART: usize = 100_000;
/// WebKit refuses a list with more.
const RULES: usize = 150_000;
const EXCEPTIONS: usize = 50_000;
/// One exception can take up to four.
const EXCEPTION_RULES: usize = 100_000;
// Both are well above what the real lists use.
const PATTERN_LENGTH: usize = 1000;
const WILDCARDS: usize = 5;
/// In all lists together. The real ones have about 900, and these many take WebKit seconds.
const ALL_WILDCARDS: usize = 10_000;

const SEPARATOR: &str = "[^a-zA-Z0-9_.%-]";
const WHOLE_PAGE: [&str; 4] = ["*", "html", "body", ":root"];
/// Ordinary addresses. A rule for all sites that matches one of them is a mistake or worse.
const ORDINARY: [&str; 8] = [
    "https://www.example.com/",
    "https://example.org/index.html",
    "http://docs.example.net/css/style.css",
    "https://example.io/app.js?v=1",
    "https://static.example.co.uk/images/logo.png",
    "https://api.example.de/v1/items",
    "https://www.example.com.au/news/2026/",
    "https://example.co.jp/video.mp4",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub id: String,
    pub rules: usize,
    pub json: String,
}

/// Cuts each list into parts that WebKit takes, all with the exceptions of every list and the
/// rules for signing in at the end, since an exception only holds inside its own part.
pub fn convert(lists: &[(&Source, u64, &str)], sign_in: &[SignIn]) -> Result<Vec<Part>, Problem> {
    // The lists come from elsewhere, and the converter unwraps in places.
    catch_unwind(|| parts(lists, sign_in)).unwrap_or(Err(Problem::NotConverted))
}

fn parts(lists: &[(&Source, u64, &str)], sign_in: &[SignIn]) -> Result<Vec<Part>, Problem> {
    let found = Found::read(lists.iter().map(|(_, _, text)| *text));
    let exceptions = found.exceptions.iter().flatten();
    if found.exceptions.len() > EXCEPTIONS || exceptions.clone().count() > EXCEPTION_RULES {
        return Err(Problem::TooManyExceptions);
    }
    let blocks = found.lists.iter().flatten().map(|(_, rule)| rule);
    if blocks.chain(exceptions).map(wildcards).sum::<usize>() > ALL_WILDCARDS {
        return Err(Problem::TooSlow);
    }
    let end: Vec<CbRule> = found
        .exceptions
        .into_iter()
        .flatten()
        .chain(sign_in.iter().flat_map(SignIn::rules))
        .collect();
    let end = json(&end)?;
    let unhidden = (!found.unhidden_sites.is_empty()).then(|| {
        allow(CbTrigger {
            url_filter: ".*".into(),
            if_domain: Some(found.unhidden_sites),
            ..CbTrigger::default()
        })
    });
    let popups = allow(CbTrigger {
        url_filter: ".*".into(),
        resource_type: Some(HashSet::from([CbResourceType::Popup])),
        ..CbTrigger::default()
    });
    let unhidden = json(unhidden.as_slice())?;
    let opened = json(&[ignore_previous_fp_documents(), popups])?;

    let room = RULES - end.len() - unhidden.len() - opened.len();
    let mut parts = Vec::new();
    for ((source, version, _), mut rules) in lists.iter().zip(found.lists) {
        if rules.is_empty() {
            return Err(Problem::NotConverted);
        }
        rules.sort_by_key(|(group, _)| *group);
        for (number, rules) in rules.chunks(room.min(PART)).enumerate() {
            let group = |wanted| {
                let rules = rules.iter().filter(move |(group, _)| *group == wanted);
                rules.map(|(_, rule)| rule)
            };
            let all: Vec<String> = [
                json(group(Group::HideEverywhere))?,
                unhidden.clone(),
                json(group(Group::Block))?,
                opened.clone(),
                json(group(Group::BlockPopup))?,
                json(group(Group::HideOnSites))?,
                end.clone(),
            ]
            .concat();
            parts.push(Part {
                id: format!("{}-{version}-{FORMAT}-{number}", source.name),
                rules: all.len(),
                json: format!("[{}]", all.join(",")),
            });
        }
    }
    Ok(parts)
}

fn json<'a>(rules: impl IntoIterator<Item = &'a CbRule>) -> Result<Vec<String>, Problem> {
    let rules = rules.into_iter().map(serde_json::to_string);
    rules
        .collect::<Result<_, _>>()
        .map_err(|_| Problem::NotConverted)
}

/// In the order they need: an exception undoes all that comes before it, so what it must not
/// touch comes later.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    HideEverywhere,
    Block,
    BlockPopup,
    HideOnSites,
}

#[derive(Default)]
struct Found {
    lists: Vec<Vec<(Group, CbRule)>>,
    exceptions: Vec<Vec<CbRule>>,
    /// Where rules that hide something on all sites don't hold.
    unhidden_sites: Vec<String>,
}

impl Found {
    fn read<'a>(texts: impl Iterator<Item = &'a str>) -> Self {
        let lists: Vec<Vec<(&str, ParsedLine)>> = texts
            .map(|text| text.lines().map(str::trim).filter_map(parsed).collect())
            .collect();
        let mut cancelled = HashSet::new();
        let mut shown = Shown::default();
        for (line, rule) in lists.iter().flatten() {
            match rule {
                ParsedLine::Network(rule) if rule.is_badfilter() => {
                    cancelled.insert(rule.get_id());
                }
                ParsedLine::Network(_) => {}
                ParsedLine::Cosmetic(_) => shown.add(line),
            }
        }

        let mut found = Self::default();
        for list in lists {
            let mut rules = Vec::new();
            for (line, rule) in list {
                match rule {
                    ParsedLine::Network(rule) => {
                        if rule.is_badfilter() || cancelled.contains(&rule.get_id()) {
                            continue;
                        }
                        if rule.is_generic_hide() {
                            found.unhidden_sites.extend(unhidden_sites(line));
                            continue;
                        }
                        let made = requests(line, ParsedLine::Network(rule));
                        if line.starts_with("@@") {
                            found.exceptions.extend((!made.is_empty()).then_some(made));
                        } else {
                            rules.extend(made.into_iter().map(|rule| (group(&rule), rule)));
                        }
                    }
                    ParsedLine::Cosmetic(_) if line.contains("#@#") => {}
                    rule @ ParsedLine::Cosmetic(_) => {
                        let rule = hiding(line, rule).and_then(|rule| shown.leave_out(rule));
                        rules.extend(rule.map(|rule| (group(&rule), rule)));
                    }
                }
            }
            found.lists.push(rules);
        }
        found
    }
}

fn parsed(line: &str) -> Option<(&str, ParsedLine<'_>)> {
    if line.contains(char::is_control) {
        return None;
    }
    let rule = parse_filter(line, true, ParseOptions::default()).ok()?;
    Some((line, rule))
}

fn group(rule: &CbRule) -> Group {
    let trigger = &rule.trigger;
    let types = trigger.resource_type.as_ref();
    match rule.action.typ {
        CbType::CssDisplayNone if trigger.if_domain.is_none() => Group::HideEverywhere,
        CbType::CssDisplayNone => Group::HideOnSites,
        _ if types.is_some_and(|types| types.contains(&CbResourceType::Popup)) => Group::BlockPopup,
        _ => Group::Block,
    }
}

fn converted(rule: ParsedLine) -> Vec<CbRule> {
    let made = CbRuleEquivalent::try_from(rule).map(IntoIterator::into_iter);
    made.map(Iterator::collect).unwrap_or_default()
}

fn requests(line: &str, rule: ParsedLine) -> Vec<CbRule> {
    let pattern = line.strip_prefix("@@").unwrap_or(line);
    let pattern = pattern
        .rsplit_once('$')
        .map_or(pattern, |(pattern, _)| pattern);
    let made = converted(rule).into_iter();
    made.filter_map(|mut rule| {
        if rule.trigger.url_filter.len() > PATTERN_LENGTH || wildcards(&rule) > WILDCARDS {
            return None;
        }
        let trigger = &mut rule.trigger;
        // WebKit takes an empty list for everything. It comes from `$document`, which is about
        // opening the page itself.
        if trigger
            .resource_type
            .as_ref()
            .is_some_and(HashSet::is_empty)
        {
            return None;
        }
        only_valid_sites(trigger)?;
        // The converter leaves a separator out at the end and takes others for a plain "^".
        trigger.url_filter = trigger.url_filter.replace(r"\^", SEPARATOR);
        let ends = ends(pattern, &trigger.url_filter);
        if trigger.if_domain.is_none() && !is_narrow(pattern) && is_ordinary(&ends) {
            return None;
        }
        Some(ends.into_iter().map(move |url_filter| {
            let mut rule = rule.clone();
            rule.trigger.url_filter = url_filter;
            rule
        }))
    })
    .flatten()
    .collect()
}

fn wildcards(rule: &CbRule) -> usize {
    match rule.action.typ {
        CbType::CssDisplayNone => 0,
        _ => rule.trigger.url_filter.matches(".*").count(),
    }
}

/// WebKit has no "or", so a separator at the end that may also be the end takes two rules.
fn ends(pattern: &str, url_filter: &str) -> Vec<String> {
    let Some(before) = pattern.strip_suffix('^') else {
        return vec![url_filter.to_owned()];
    };
    let host = before
        .strip_prefix("||")
        .is_some_and(|host| !host.contains(['/', '^', '?']));
    if host {
        vec![format!("{url_filter}[:/]")]
    } else {
        vec![format!("{url_filter}{SEPARATOR}"), format!("{url_filter}$")]
    }
}

/// Whether the pattern names a host that is more than a suffix such as "co.uk".
fn is_narrow(pattern: &str) -> bool {
    let Some(rest) = pattern.strip_prefix("||") else {
        return false;
    };
    let host = rest
        .split(['/', '^', '?', '*', ':', '|'])
        .next()
        .unwrap_or_default();
    host.trim_matches('.').contains('.') && host.len() > 6
}

fn is_ordinary(url_filters: &[String]) -> bool {
    url_filters.iter().any(|url_filter| {
        let pattern = Regex::new(&format!("(?i){url_filter}"));
        pattern.map_or(true, |pattern| {
            ORDINARY.iter().any(|address| pattern.is_match(address))
        })
    })
}

/// One host that WebKit doesn't take would void the whole list.
fn is_valid(site: &str) -> bool {
    let host = site.strip_prefix('*').unwrap_or(site);
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'_')
    };
    !host.is_empty() && host.bytes().all(allowed)
}

/// More than "com", which would stand for every site under it.
fn is_whole_site(site: &str) -> bool {
    is_valid(site) && site.trim_matches(['*', '.']).contains('.')
}

/// None if no site is left to hold for, or one that is to be spared can't be named.
fn only_valid_sites(trigger: &mut CbTrigger) -> Option<()> {
    if let Some(sites) = &mut trigger.if_domain {
        sites.retain(|site| is_whole_site(site));
        if sites.is_empty() {
            return None;
        }
    }
    let mut spared = trigger.unless_domain.iter().flatten();
    spared.all(|site| is_valid(site)).then_some(())
}

fn hiding(line: &str, rule: ParsedLine) -> Option<CbRule> {
    let mut rule = converted(rule).pop()?;
    let trigger = &mut rule.trigger;
    // The converter drops a site it can't read, and the rule would then hold everywhere.
    if !line.starts_with('#') && trigger.if_domain.is_none() && trigger.unless_domain.is_none() {
        return None;
    }
    only_valid_sites(trigger)?;
    let selector = rule.action.selector.as_deref()?;
    let whole_page = |part: &str| WHOLE_PAGE.contains(&part.trim().to_ascii_lowercase().as_str());
    (!selector.split(',').any(whole_page)).then_some(rule)
}

/// The sites of a line such as `@@||mail.test^$generichide`. A path isn't looked at.
fn unhidden_sites(line: &str) -> Vec<String> {
    let Some((pattern, options)) = line.rsplit_once('$') else {
        return Vec::new();
    };
    let host = pattern
        .strip_prefix("@@||")
        .and_then(|rest| rest.split(['/', '^', '?', ':']).next());
    let listed = options
        .split(',')
        .find_map(|option| option.strip_prefix("domain="));
    let sites: Vec<&str> = match host {
        Some(host) => vec![host],
        None => listed
            .into_iter()
            .flat_map(|sites| sites.split('|'))
            .collect(),
    };
    let sites = sites
        .into_iter()
        .map(|site| format!("*{}", site.to_ascii_lowercase()));
    sites.filter(|site| is_whole_site(site)).collect()
}

/// What `fine.test#@#.banner` says. The converter makes a rule of it that hides the thing
/// everywhere else, even when nothing else does.
#[derive(Default)]
struct Shown(HashMap<String, Spared>);

#[derive(Default)]
struct Spared {
    sites: Vec<String>,
    everywhere: bool,
}

impl Shown {
    fn add(&mut self, line: &str) {
        let Some((sites, selector)) = line.split_once("#@#") else {
            return;
        };
        let spared = self.0.entry(selector.trim().to_owned()).or_default();
        for site in sites.split(',').map(str::trim) {
            let site = site.to_ascii_lowercase();
            let site = idna::domain_to_ascii(&site).map(|site| format!("*{site}"));
            match site {
                Ok(site) if is_valid(&site) => spared.sites.push(site),
                _ => spared.everywhere = true,
            }
        }
    }

    fn leave_out(&self, mut rule: CbRule) -> Option<CbRule> {
        let selector = rule.action.selector.as_deref()?.trim();
        let Some(spared) = self.0.get(selector) else {
            return Some(rule);
        };
        if spared.everywhere {
            return None;
        }
        let trigger = &mut rule.trigger;
        if let Some(sites) = &mut trigger.if_domain {
            // WebKit can't hold a rule to a site and spare a part of it.
            sites.retain(|site| !spared.sites.iter().any(|other| overlap(site, other)));
            return (!sites.is_empty()).then_some(rule);
        }
        let unless = trigger.unless_domain.get_or_insert_default();
        unless.extend(spared.sites.iter().cloned());
        Some(rule)
    }
}

fn overlap(one: &str, other: &str) -> bool {
    let (one, other) = (one.trim_start_matches('*'), other.trim_start_matches('*'));
    let within = |host: &str, site: &str| {
        host.strip_suffix(site)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    within(one, other) || within(other, one)
}
