use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use islnd_site::SiteInfo;
use ureq::Agent;
use url::Url;

const WAIT: Duration = Duration::from_secs(5);

/// A look up, and whether the site answered at all.
pub struct Found {
    pub site: SiteInfo,
    pub answered: bool,
}

pub fn alongside(
    url: &Url,
    user_agent: &str,
    stop: &AtomicBool,
    look: impl FnOnce() -> SiteInfo,
) -> Found {
    let (send, asked) = mpsc::channel();
    let (address, agent) = (url.clone(), user_agent.to_owned());
    // Beside the look up, so that a site that is silent isn't waited for twice.
    thread::spawn(move || send.send(answers(&address, &agent)));
    let site = look();
    let answered = site.icon.is_some()
        || (!stop.load(Ordering::SeqCst) && asked.recv_timeout(WAIT).unwrap_or(false));
    Found { site, answered }
}

// The look up only tells what it found, so the address is asked again. Nothing is followed from
// it, so it can't lead anywhere the person didn't type.
fn answers(url: &Url, user_agent: &str) -> bool {
    let config = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(WAIT))
        .user_agent(user_agent)
        .build();
    Agent::new_with_config(config)
        .head(url.as_str())
        .call()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Instant,
    };

    use islnd_site::{ImageKind, SiteIcon};

    use super::*;

    // Says the same to whoever asks, and hands over what it was asked.
    fn server(reply: &'static str) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let (send, asked) = mpsc::channel();
        thread::spawn(move || {
            for mut peer in listener.incoming().flatten() {
                let mut piece = [0; 2048];
                let read = peer.read(&mut piece).unwrap_or(0);
                let _ = send.send(String::from_utf8_lossy(&piece[..read]).into_owned());
                let _ = peer.write_all(reply.as_bytes());
            }
        });
        (address, asked)
    }

    fn answered(url: &str) -> bool {
        let url = url.parse().unwrap();
        alongside(
            &url,
            "islnd-test",
            &AtomicBool::new(false),
            SiteInfo::default,
        )
        .answered
    }

    #[test]
    fn any_reply_is_an_answer_and_a_redirect_is_not_followed() {
        for reply in [
            "HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n",
            "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n",
            "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/\r\ncontent-length: 0\r\n\r\n",
        ] {
            let (address, asked) = server(reply);
            assert!(answered(&format!("http://{address}/start")), "{reply}");
            assert!(asked.recv().unwrap().starts_with("HEAD /start "));
        }
    }

    #[test]
    fn nobody_there_or_no_way_to_talk_is_no_answer() {
        let nobody = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().to_string()
        };
        assert!(!answered(&format!("https://{nobody}/")));
        assert!(!answered("https://no-such-host.invalid/"));
        // A plain server asked over https, as a local address typed without "http://" is.
        let (plain, _asked) = server("HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
        assert!(!answered(&format!("https://{plain}/")));
    }

    #[test]
    fn a_site_that_gave_an_icon_answered_and_is_not_waited_for() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let icon = SiteIcon {
            bytes: vec![0],
            kind: ImageKind::Png,
            pixels: None,
        };
        let start = Instant::now();
        let found = alongside(
            &url.parse().unwrap(),
            "islnd-test",
            &AtomicBool::new(false),
            || SiteInfo {
                name: None,
                icon: Some(icon),
            },
        );
        assert!(found.answered);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_stopped_look_up_is_not_waited_for() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let stop = AtomicBool::new(false);
        let start = Instant::now();
        alongside(&url.parse().unwrap(), "islnd-test", &stop, || {
            stop.store(true, Ordering::SeqCst);
            SiteInfo::default()
        });
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
