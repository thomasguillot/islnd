//! Where people sign in. Nothing is blocked there, and no cookie banner is answered.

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
    /// A host that stands for its subdomains too, or one host with a path.
    pub fn name(&self) -> String {
        match self {
            Self::Host(host) => (*host).to_owned(),
            Self::Address(host, path) => format!("{host}{path}"),
        }
    }
}
