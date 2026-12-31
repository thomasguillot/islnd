use islnd_core::safari_user_agent;

#[test]
fn the_user_agent_carries_the_safari_version() {
    let agent = safari_user_agent(Some("27.3.1"));
    assert_eq!(
        agent,
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
         (KHTML, like Gecko) Version/27.3.1 Safari/605.1.15"
    );
}

#[test]
fn the_user_agent_survives_a_missing_or_odd_version() {
    let fallback = safari_user_agent(None);
    assert!(fallback.ends_with("Version/18.6 Safari/605.1.15"));
    for odd in ["", " ", "beta", "27.3 (21)", "27\n"] {
        assert_eq!(safari_user_agent(Some(odd)), fallback);
    }
}
