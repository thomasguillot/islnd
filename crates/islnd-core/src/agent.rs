const FALLBACK_SAFARI: &str = "18.6";

/// What Safari sends, so that sites treat their app as they treat Safari.
pub fn safari_user_agent(version: Option<&str>) -> String {
    let version = version
        .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .unwrap_or(FALLBACK_SAFARI);
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
         (KHTML, like Gecko) Version/{version} Safari/605.1.15"
    )
}

/// The version of Safari on this Mac.
pub fn safari_version() -> Option<String> {
    plist::Value::from_file("/Applications/Safari.app/Contents/Info.plist")
        .ok()?
        .into_dictionary()?
        .remove("CFBundleShortVersionString")?
        .into_string()
}
