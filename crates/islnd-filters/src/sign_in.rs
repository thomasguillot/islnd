use adblock::content_blocking::{CbAction, CbRule, CbTrigger, CbType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// A host with its subdomains: what is asked of it from anywhere, and all its own pages.
    Host(&'static str),
    /// Only what is asked of one host under a path, since the rest of it is an ordinary site.
    Address(&'static str, &'static str),
}

pub const SIGN_IN: &[SignIn] = &[
    SignIn::Host("accounts.google.com"),
    SignIn::Host("accounts.youtube.com"),
    SignIn::Host("login.microsoftonline.com"),
    SignIn::Host("login.live.com"),
    SignIn::Host("login.microsoft.com"),
    SignIn::Host("aadcdn.msauth.net"),
    SignIn::Host("aadcdn.msftauth.net"),
    SignIn::Host("appleid.apple.com"),
    SignIn::Host("idmsa.apple.com"),
    SignIn::Host("appleid.cdn-apple.com"),
    SignIn::Host("okta.com"),
    SignIn::Host("oktacdn.com"),
    SignIn::Host("auth0.com"),
    SignIn::Host("onelogin.com"),
    SignIn::Host("duosecurity.com"),
    SignIn::Host("challenges.cloudflare.com"),
    SignIn::Address("github.com", "/login"),
    SignIn::Address("github.com", "/session"),
    SignIn::Address("www.google.com", "/recaptcha/"),
    SignIn::Address("www.gstatic.com", "/recaptcha/"),
];

impl SignIn {
    pub(crate) fn rules(&self) -> Vec<CbRule> {
        let escaped = |text: &str| text.replace('.', r"\.");
        match self {
            Self::Host(host) => vec![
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
            Self::Address(host, path) => vec![allow(CbTrigger {
                url_filter: format!("^https?://{}{}", escaped(host), escaped(path)),
                ..CbTrigger::default()
            })],
        }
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
