use std::{
    collections::{HashMap, HashSet},
    iter,
};

use adblock::{content_blocking::CbRule, lists::ParsedLine};

use crate::{
    Problem,
    checks::{is_valid, is_whole_site, only_valid_sites},
    convert::{Budget, converted, sites_size},
};

const WHOLE_PAGE: [&str; 4] = ["*", "html", "body", ":root"];
/// WebKit overflows its stack on thousands of nested brackets, which ends the program. The
/// longest real selector has 343.
const SELECTOR_LENGTH: usize = 1000;

pub(crate) fn hiding(
    line: &str,
    rule: ParsedLine,
    budget: &mut Budget,
) -> Result<Option<CbRule>, Problem> {
    let rule = converted(rule, budget)?.pop();
    Ok(rule.and_then(|rule| harmless(line, rule)))
}

fn harmless(line: &str, mut rule: CbRule) -> Option<CbRule> {
    let trigger = &mut rule.trigger;
    // The converter drops a site it can't read, and the rule would then hold everywhere.
    if !line.starts_with('#') && trigger.if_domain.is_none() && trigger.unless_domain.is_none() {
        return None;
    }
    only_valid_sites(trigger)?;
    let selector = rule.action.selector.as_deref()?;
    if selector.len() > SELECTOR_LENGTH {
        return None;
    }
    let whole_page = |part: &str| WHOLE_PAGE.contains(&part.trim().to_ascii_lowercase().as_str());
    (!selector.split(',').any(whole_page)).then_some(rule)
}

/// The sites of a line such as `@@||mail.test^$generichide`. A path isn't looked at.
pub(crate) fn unhidden_sites(line: &str) -> Vec<String> {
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
pub(crate) struct Shown(HashMap<String, Spared>);

#[derive(Default)]
struct Spared {
    sites: Vec<String>,
    names: HashSet<String>,
    /// All that the sites belong to, themselves included.
    around: HashSet<String>,
    everywhere: bool,
}

impl Shown {
    pub(crate) fn add(&mut self, line: &str) {
        let Some((sites, selector)) = line.split_once("#@#") else {
            return;
        };
        let spared = self.0.entry(selector.trim().to_owned()).or_default();
        for site in sites.split(',').map(str::trim) {
            let site = site.to_ascii_lowercase();
            let site = idna::domain_to_ascii(&site).map(|site| format!("*{site}"));
            match site {
                Ok(site) if is_valid(&site) => spared.add(site),
                _ => spared.everywhere = true,
            }
        }
    }

    /// How much `leave_out` adds to a rule.
    pub(crate) fn added(&self, rule: &CbRule) -> usize {
        let selector = rule.action.selector.as_deref().unwrap_or_default().trim();
        match self.0.get(selector) {
            Some(spared) if rule.trigger.if_domain.is_none() => sites_size(&spared.sites),
            _ => 0,
        }
    }

    pub(crate) fn leave_out(&self, mut rule: CbRule) -> Option<CbRule> {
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
            sites.retain(|site| !spared.overlaps(site));
            return (!sites.is_empty()).then_some(rule);
        }
        let unless = trigger.unless_domain.get_or_insert_default();
        unless.extend(spared.sites.iter().cloned());
        Some(rule)
    }
}

impl Spared {
    fn add(&mut self, site: String) {
        let name = site.trim_start_matches('*');
        if self.names.insert(name.to_owned()) {
            self.around.extend(with_parents(name).map(str::to_owned));
            self.sites.push(site);
        }
    }

    fn overlaps(&self, site: &str) -> bool {
        let name = site.trim_start_matches('*');
        self.around.contains(name) || with_parents(name).any(|parent| self.names.contains(parent))
    }
}

/// "a.b.test", "b.test" and "test".
fn with_parents(name: &str) -> impl Iterator<Item = &str> {
    iter::successors(Some(name), |name| {
        name.split_once('.').map(|(_, parent)| parent)
    })
}
