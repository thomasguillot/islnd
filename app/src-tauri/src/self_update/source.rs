use std::time::Duration;

use islnd_core::log_error;
use ureq::Agent;
use url::Url;

use super::notes::Release;

const RELEASES: &str = "https://api.github.com/repos/thomasguillot/islnd/releases?per_page=100";
const FILES: &str = "https://github.com/thomasguillot/islnd/releases/download/";
const LIMIT: u64 = 5_000_000;
pub const TIME: Duration = Duration::from_secs(30);
/// Stands in for the public key until there is one.
pub const NO_KEY: &str = "PLACEHOLDER-FOR-THE-PUBLIC-KEY-OF-ISLND-UPDATES";

/// Where updates come from.
#[derive(Debug, Clone)]
pub struct Source {
    pub latest: Url,
    pub releases: Url,
    /// How the address of every download starts.
    pub files: String,
    pub key: String,
}

impl Source {
    /// islnd's releases on GitHub, with the address and key of tauri.conf.json.
    pub fn github(latest: Url, key: &str) -> Self {
        Self {
            latest,
            releases: Url::parse(RELEASES).expect("it is an address"),
            files: FILES.to_owned(),
            key: key.to_owned(),
        }
    }

    /// Stands in for GitHub in tests.
    pub fn at(base: &Url, key: &str) -> Self {
        let at = |name| base.join(name).expect("a name fits any address");
        Self {
            latest: at("latest.json"),
            releases: at("releases"),
            files: at("files/").into(),
            key: key.to_owned(),
        }
    }

    pub fn has_key(&self) -> bool {
        self.key != NO_KEY
    }

    pub fn is_https(&self) -> bool {
        self.latest.scheme() == "https"
    }

    /// Empty when GitHub doesn't give the list. It has other notes to fall back on.
    pub fn releases(&self) -> Vec<Release> {
        let config = Agent::config_builder()
            .proxy(None)
            .https_only(self.is_https())
            .timeout_global(Some(TIME))
            .user_agent("islnd")
            .build();
        let answer = Agent::new_with_config(config)
            .get(self.releases.as_str())
            .header("Accept", "application/vnd.github+json")
            .call()
            .and_then(|mut answer| {
                let body = answer.body_mut().with_config().limit(LIMIT);
                body.read_to_vec()
            });
        match answer.map(|json| serde_json::from_slice(&json)) {
            Ok(Ok(releases)) => releases,
            Ok(Err(e)) => {
                log_error("the list of releases can't be read", &e);
                Vec::new()
            }
            Err(e) => {
                log_error("GitHub didn't give the list of releases", &e);
                Vec::new()
            }
        }
    }
}

/// What a test run says to ask instead of GitHub. With test folders and nothing to ask, islnd
/// asks nobody.
#[cfg(debug_assertions)]
pub fn for_tests() -> Option<Option<Source>> {
    let text = |name| std::env::var(name).ok();
    choose(
        std::env::var_os("ISLND_DATA").is_some(),
        text("ISLND_UPDATES").as_deref(),
        text("ISLND_UPDATES_KEY").as_deref(),
    )
}

#[cfg(debug_assertions)]
fn choose(test_folders: bool, base: Option<&str>, key: Option<&str>) -> Option<Option<Source>> {
    let Some(base) = base else {
        return test_folders.then_some(None);
    };
    let base = Url::parse(base)
        .ok()
        .filter(|base| base.scheme() == "http" && base.host_str() == Some("127.0.0.1"))
        .expect("ISLND_UPDATES must be http://127.0.0.1");
    Some(Some(Source::at(&base, key.unwrap_or(NO_KEY))))
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    #[test]
    fn a_test_run_never_asks_github() {
        assert!(choose(false, None, Some("key")).is_none());
        assert!(choose(true, None, Some("key")).unwrap().is_none());
        let source = choose(true, Some("http://127.0.0.1:81"), Some("key"))
            .unwrap()
            .unwrap();
        assert_eq!(source.latest.as_str(), "http://127.0.0.1:81/latest.json");
        assert_eq!(source.releases.as_str(), "http://127.0.0.1:81/releases");
        assert_eq!(source.files, "http://127.0.0.1:81/files/");
        assert_eq!(source.key, "key");
    }

    #[test]
    fn a_test_run_only_asks_this_mac() {
        for base in [
            "",
            "https://127.0.0.1:81",
            "http://localhost:81",
            "http://127.0.0.1.example.com",
            "http://127.0.0.1@example.com",
        ] {
            assert!(
                catch_unwind(|| choose(true, Some(base), None)).is_err(),
                "{base}"
            );
        }
    }
}
