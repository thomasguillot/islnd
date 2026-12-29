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
