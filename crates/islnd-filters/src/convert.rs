use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hasher},
    panic::{AssertUnwindSafe, catch_unwind},
};

use adblock::{
    content_blocking::{
        CbResourceType, CbRule, CbRuleEquivalent, CbTrigger, CbType, ignore_previous_fp_documents,
    },
    filters::network::{NetworkFilter, NetworkFilterFeaturesMask, NetworkFilterMask},
    lists::{ParseOptions, ParsedLine, parse_filter},
};

use crate::{
    Problem, SignIn, Source,
    checks::{is_narrow, is_ordinary, may_be_ordinary, only_valid_sites},
    hiding::{Shown, hiding, unhidden_sites},
    sign_in::{allow, rules},
    sites,
};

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
/// For all lists and parts together. The real ones make 144,000 rules and 16 MB.
const ALL_RULES: usize = 400_000;
/// WebKit ends the whole program at 65,536 of them in one part.
const RULES_FOR_SITES: usize = 60_000;
const ALL_BYTES: usize = 50_000_000;
/// About what WebKit needs for it all, in microseconds on an M-series Mac. The real lists need
/// two thirds of it.
const ALL_WORK: usize = 8_000_000;
const WILDCARD_WORK: usize = 500;
const SEPARATOR_WORK: usize = 20;
const SITES_WORK: usize = 30;
/// The start of a pattern is cheap, as many rules share it.
const SHARED_LENGTH: usize = 30;
/// Far more than these take, as a good list has few or none of them.
const TRIED_WORK: usize = 500;
const PANIC_WORK: usize = 5000;

/// How the crate starts the pattern for a host.
const HOST_START: &str = r"^[^:]+:(//)?([^/]+\.)?";
const SEPARATOR: &str = "[^a-zA-Z0-9_.%-]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub id: String,
    pub rules: usize,
    pub json: String,
}

/// Cuts each list into parts that WebKit takes, all with the exceptions of every list and the
/// rules for signing in at the end, since an exception only holds inside its own part.
pub fn convert(lists: &[(&Source, u64, &str)], sign_in: &[SignIn]) -> Result<Vec<Part>, Problem> {
    sites::resolve();
    let found = Found::read(lists.iter().map(|(_, _, text)| *text))?;
    if found.exceptions.len() > EXCEPTIONS
        || found.exceptions.iter().flatten().count() > EXCEPTION_RULES
    {
        return Err(Problem::TooManyExceptions);
    }
    let sign_in = sign_in.iter().flat_map(rules).map(Rule::from);
    let end: Vec<Rule> = found
        .exceptions
        .into_iter()
        .flatten()
        .chain(sign_in)
        .collect();
    let unhidden = (!found.unhidden_sites.is_empty()).then(|| {
        Rule::from(allow(CbTrigger {
            url_filter: ".*".into(),
            if_domain: Some(found.unhidden_sites),
            ..CbTrigger::default()
        }))
    });
    let popups = allow(CbTrigger {
        url_filter: ".*".into(),
        resource_type: Some(HashSet::from([CbResourceType::Popup])),
        ..CbTrigger::default()
    });
    let around_work: usize = end.iter().chain(&unhidden).map(Rule::work).sum();
    let end = json(&end)?;
    let unhidden = json(&unhidden)?;
    let opened = json(&[ignore_previous_fp_documents().into(), popups.into()])?;

    let room = RULES - end.len() - unhidden.len() - opened.len();
    let around: usize = [&end, &unhidden, &opened]
        .map(|rules| bytes(rules))
        .iter()
        .sum();
    let mut total = Budget::default();
    total.work(found.work)?;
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
            let everywhere = json(group(Group::HideEverywhere))?;
            let blocks = json(group(Group::Block))?;
            let popups = json(group(Group::BlockPopup))?;
            let on_sites = json(group(Group::HideOnSites))?;
            let own = [&everywhere, &blocks, &popups, &on_sites].map(|rules| bytes(rules));
            total.size(
                RULES - room + rules.len(),
                around + own.iter().sum::<usize>(),
            )?;
            total.work(around_work + rules.iter().map(|(_, rule)| rule.work()).sum::<usize>())?;
            let all: Vec<&str> = [
                &everywhere,
                &unhidden,
                &blocks,
                &opened,
                &popups,
                &on_sites,
                &end,
            ]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
            let rules = all.len();
            let json = format!("[{}]", all.join(","));
            let hash = short_hash(&json);
            parts.push(Part {
                id: format!("{}-{version}-{FORMAT}-{number}-{hash}", source.name),
                rules,
                json,
            });
        }
    }
    Ok(parts)
}

/// A part also holds the exceptions of the other lists, so its version doesn't say all, and a
/// page that gets other rules under a name it knows ends up without any.
fn short_hash(json: &str) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(json.as_bytes());
    format!("{:08x}", hasher.finish() >> 32)
}

fn json<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> Result<Vec<String>, Problem> {
    let rules = rules.into_iter().map(Rule::json);
    rules
        .collect::<Result<_, _>>()
        .map_err(|_| Problem::NotConverted)
}

fn bytes(rules: &[String]) -> usize {
    rules.iter().map(|rule| rule.len() + 1).sum()
}

#[derive(Clone)]
struct Rule {
    rule: CbRule,
    /// WebKit's type "other", which the crate doesn't know. Its type "ping" lets beacons through.
    ping: bool,
}

impl From<CbRule> for Rule {
    fn from(rule: CbRule) -> Self {
        Self { rule, ping: false }
    }
}

impl Rule {
    fn json(&self) -> serde_json::Result<String> {
        let types = self.rule.trigger.resource_type.as_ref();
        if !self.ping && types.is_none_or(|types| types.len() < 2) {
            return serde_json::to_string(&self.rule);
        }
        let mut rule = serde_json::to_value(&self.rule)?;
        if let Some(types) = rule["trigger"]["resource-type"].as_array_mut() {
            types.extend(self.ping.then(|| "other".into()));
            // The crate gives them in another order each time.
            types.sort_by(|one, other| one.as_str().cmp(&other.as_str()));
        }
        serde_json::to_string(&rule)
    }

    fn is_for_sites(&self) -> bool {
        self.rule.trigger.if_domain.is_some() || self.rule.trigger.unless_domain.is_some()
    }

    /// About what it takes as JSON.
    fn size(&self) -> usize {
        let trigger = &self.rule.trigger;
        let selector = self.rule.action.selector.as_deref().unwrap_or_default();
        let sites = [&trigger.if_domain, &trigger.unless_domain];
        let sites = sites.into_iter().flatten().map(|sites| sites_size(sites));
        60 + trigger.url_filter.len() + selector.len() + sites.sum::<usize>()
    }

    fn work(&self) -> usize {
        let trigger = &self.rule.trigger;
        let url_filter = &trigger.url_filter;
        let length = url_filter
            .strip_prefix(HOST_START)
            .unwrap_or(url_filter)
            .len();
        let sites = [&trigger.if_domain, &trigger.unless_domain];
        let sites = sites
            .into_iter()
            .flatten()
            .map(|sites| SITES_WORK + 2 * sites_size(sites));
        length
            + length.saturating_sub(SHARED_LENGTH)
            + sites.sum::<usize>()
            + url_filter.matches(SEPARATOR).count() * SEPARATOR_WORK
            + wildcards(url_filter) * WILDCARD_WORK
    }
}

pub(crate) fn sites_size(sites: &[String]) -> usize {
    sites.iter().map(|site| site.len() + 3).sum()
}

/// Refuses while things are made, before they fill the memory or take too long.
#[derive(Default)]
pub(crate) struct Budget {
    rules: usize,
    for_sites: usize,
    bytes: usize,
    work: usize,
}

impl Budget {
    fn size(&mut self, rules: usize, bytes: usize) -> Result<(), Problem> {
        self.rules += rules;
        self.bytes += bytes;
        if self.rules > ALL_RULES || self.bytes > ALL_BYTES {
            return Err(Problem::TooLarge);
        }
        Ok(())
    }

    fn for_sites(&mut self, rules: &[Rule]) -> Result<(), Problem> {
        self.for_sites += rules.iter().filter(|rule| rule.is_for_sites()).count();
        if self.for_sites > RULES_FOR_SITES {
            return Err(Problem::TooLarge);
        }
        Ok(())
    }

    fn work(&mut self, work: usize) -> Result<(), Problem> {
        self.work += work;
        if self.work > ALL_WORK {
            return Err(Problem::TooSlow);
        }
        Ok(())
    }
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
    lists: Vec<Vec<(Group, Rule)>>,
    exceptions: Vec<Vec<Rule>>,
    /// Where rules that hide something on all sites don't hold.
    unhidden_sites: Vec<String>,
    /// Spent on odd lines.
    work: usize,
}

impl Found {
    fn read<'a>(texts: impl Iterator<Item = &'a str>) -> Result<Self, Problem> {
        let mut budget = Budget::default();
        let lists: Vec<Vec<(&str, ParsedLine)>> = texts
            .map(|text| {
                let lines = text.lines().map(str::trim);
                let rules = lines.map(|line| parsed(line, &mut budget));
                rules.filter_map(Result::transpose).collect()
            })
            .collect::<Result<_, _>>()?;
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
            let mut hidden = HashSet::new();
            for (line, rule) in list {
                let made = match rule {
                    ParsedLine::Network(rule)
                        if rule.is_badfilter() || cancelled.contains(&rule.get_id()) =>
                    {
                        continue;
                    }
                    ParsedLine::Network(rule) if rule.is_generic_hide() => {
                        found.unhidden_sites.extend(unhidden_sites(line));
                        continue;
                    }
                    ParsedLine::Network(rule) => requests(line, rule, &mut budget)?,
                    ParsedLine::Cosmetic(_) if line.contains("#@#") || !hidden.insert(line) => {
                        continue;
                    }
                    rule @ ParsedLine::Cosmetic(_) => {
                        let Some(rule) = hiding(line, rule, &mut budget)? else {
                            continue;
                        };
                        budget.size(0, shown.added(&rule))?;
                        shown.leave_out(rule).map(Rule::from).into_iter().collect()
                    }
                };
                budget.size(made.len(), made.iter().map(Rule::size).sum())?;
                budget.for_sites(&made)?;
                if made.is_empty() {
                    continue;
                }
                if line.starts_with("@@") {
                    found.exceptions.push(made);
                } else {
                    rules.extend(made.into_iter().map(|rule| (group(&rule.rule), rule)));
                }
            }
            found.lists.push(rules);
        }
        found.work = budget.work;
        Ok(found)
    }
}

/// The crate unwraps in places, and one odd line must not cost the rest of the list.
fn unless_it_panics<T>(
    budget: &mut Budget,
    act: impl FnOnce() -> Option<T>,
) -> Result<Option<T>, Problem> {
    catch_unwind(AssertUnwindSafe(act)).or_else(|_| budget.work(PANIC_WORK).map(|()| None))
}

fn parsed<'a>(
    line: &'a str,
    budget: &mut Budget,
) -> Result<Option<(&'a str, ParsedLine<'a>)>, Problem> {
    if line.contains(char::is_control) {
        return Ok(None);
    }
    let parse = || parse_filter(line, true, ParseOptions::default()).ok();
    Ok(unless_it_panics(budget, parse)?.map(|rule| (line, rule)))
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

pub(crate) fn converted(rule: ParsedLine, budget: &mut Budget) -> Result<Vec<CbRule>, Problem> {
    let made = unless_it_panics(budget, || CbRuleEquivalent::try_from(rule).ok())?;
    Ok(made.into_iter().flatten().collect())
}

fn requests(
    line: &str,
    mut filter: NetworkFilter,
    budget: &mut Budget,
) -> Result<Vec<Rule>, Problem> {
    let exception = line.starts_with("@@");
    let line = line.trim_start_matches("@@");
    let (pattern, options) = line.rsplit_once('$').unwrap_or((line, ""));

    // An empty answer of our own isn't possible, blocking is.
    let blocks_too = NetworkFilterFeaturesMask::ALSO_BLOCK_REDIRECT;
    if !exception && filter.features_mask.contains(blocks_too) {
        filter
            .features_mask
            .remove(NetworkFilterFeaturesMask::IS_REDIRECT);
    }
    // The crate gives up on a rule for pings alone, so another type stands in for them.
    let ping = options
        .split(',')
        .any(|option| matches!(option, "ping" | "beacon"))
        && !filter.mask.contains(NetworkFilterMask::FROM_XMLHTTPREQUEST);
    let font = filter.mask.contains(NetworkFilterMask::FROM_FONT);
    let popup = filter.mask.contains(NetworkFilterMask::FROM_POPUP);
    if ping {
        filter.mask |= NetworkFilterMask::FROM_FONT;
    }

    let mut rules = Vec::new();
    for mut rule in converted(ParsedLine::Network(filter), budget)? {
        let trigger = &mut rule.trigger;
        let types = &mut trigger.resource_type;
        // Only the half that holds the stand-in, not the one for documents.
        let ping = ping
            && types
                .as_ref()
                .is_some_and(|types| types.contains(&CbResourceType::Font));
        if let Some(types) = types
            && ping
            && !font
        {
            types.remove(&CbResourceType::Font);
        }
        let empty = types.as_ref().is_some_and(HashSet::is_empty);
        // WebKit takes an empty list for everything. It comes from `$document`, which is about
        // opening the page itself.
        if empty && !ping || only_valid_sites(trigger).is_none() {
            continue;
        }
        // The converter leaves a separator out at the end and takes others for a plain "^".
        trigger.url_filter = trigger.url_filter.replace(r"\^", SEPARATOR);
        if trigger.url_filter.len() > PATTERN_LENGTH || wildcards(&trigger.url_filter) > WILDCARDS {
            continue;
        }
        let ends = ends(pattern, &trigger.url_filter);
        let harmless = is_narrow(pattern) || empty && !exception;
        if trigger.if_domain.is_none() && !harmless && may_be_ordinary(pattern) {
            budget.work(TRIED_WORK)?;
            if is_ordinary(&ends) {
                continue;
            }
        }
        for url_filter in ends {
            let mut rule = Rule {
                rule: rule.clone(),
                ping,
            };
            rule.rule.trigger.url_filter = url_filter;
            if popup && !exception {
                rules.extend(without_popups(rule));
            } else {
                rules.push(rule);
            }
        }
    }
    Ok(rules)
}

/// A rule for windows comes after the one that lets a page open itself. Whatever else the line
/// names has to stay before it.
fn without_popups(mut rule: Rule) -> Vec<Rule> {
    let popup = CbResourceType::Popup;
    let mut window = rule.rule.clone();
    window.trigger.resource_type = Some(HashSet::from([popup.clone()]));
    if let Some(types) = &mut rule.rule.trigger.resource_type {
        if !types.remove(&popup) {
            return vec![rule];
        }
        if types.is_empty() && !rule.ping {
            return vec![window.into()];
        }
    }
    vec![rule, window.into()]
}

fn wildcards(url_filter: &str) -> usize {
    match url_filter {
        ".*" => 0,
        _ => url_filter.matches(".*").count(),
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
