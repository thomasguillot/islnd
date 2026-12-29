use url::Url;

use crate::Detected;

pub struct Preset {
    pub slug: &'static str,
    pub name: &'static str,
    pub url: &'static str,
}

const PRESETS: &[Preset] = &[
    Preset {
        slug: "gmail",
        name: "Gmail",
        url: "https://mail.google.com/",
    },
    Preset {
        slug: "docs",
        name: "Docs",
        url: "https://docs.google.com/",
    },
];

pub fn presets() -> &'static [Preset] {
    PRESETS
}

pub fn known(url: &Url) -> Detected {
    let host = url.host_str().unwrap_or_default();
    let (notifications, unread_count) = match host.strip_suffix('.').unwrap_or(host) {
        "mail.google.com" | "web.whatsapp.com" | "discord.com" => (true, true),
        "calendar.google.com" | "app.slack.com" | "outlook.office.com" => (true, false),
        _ => (false, false),
    };
    Detected {
        notifications,
        unread_count,
    }
}
