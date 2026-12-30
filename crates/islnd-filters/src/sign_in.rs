use adblock::content_blocking::{CbAction, CbRule, CbTrigger, CbType};
use islnd_core::SignIn;

pub(crate) fn rules(place: &SignIn) -> Vec<CbRule> {
    let escaped = |text: &str| text.replace('.', r"\.");
    match place {
        SignIn::Host(host) => vec![
            allow(CbTrigger {
                url_filter: format!(r"^https?://([^/]+\.)?{}[:/]", escaped(host)),
                ..CbTrigger::default()
            }),
            allow(CbTrigger {
                url_filter: ".*".into(),
                if_domain: Some(vec![format!("*{host}")]),
                ..CbTrigger::default()
            }),
        ],
        SignIn::Address(host, path) => vec![allow(CbTrigger {
            url_filter: format!("^https?://{}{}", escaped(host), escaped(path)),
            ..CbTrigger::default()
        })],
    }
}

/// A rule that undoes those before it.
pub(crate) fn allow(trigger: CbTrigger) -> CbRule {
    CbRule {
        action: CbAction {
            typ: CbType::IgnorePreviousRules,
            selector: None,
        },
        trigger,
    }
}
