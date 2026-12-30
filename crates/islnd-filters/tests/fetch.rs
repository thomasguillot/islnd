use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use islnd_filters::{Limits, Problem, Source, fetch, sources};

const LIMITS: Limits = Limits {
    time: Duration::from_secs(10),
    bytes: 1000,
};

struct Server {
    port: u16,
    heads: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Server {
    fn new(answer: impl Fn(&mut TcpStream) + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let heads: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
        let seen = heads.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                seen.lock()
                    .unwrap()
                    .push(lines.take_while(|line| !line.is_empty()).collect());
                answer(&mut stream);
            }
        });
        Self { port, heads }
    }

    fn sending(answer: impl Into<Vec<u8>>) -> Self {
        let answer = answer.into();
        Self::new(move |stream| {
            let _ = stream.write_all(&answer);
        })
    }

    fn fetch(&self) -> Result<String, Problem> {
        self.fetch_within(&LIMITS)
    }

    fn fetch_within(&self, limits: &Limits) -> Result<String, Problem> {
        fetch(
            &source(&format!("http://127.0.0.1:{}/list.txt", self.port)),
            limits,
        )
    }
}

fn source(url: &str) -> Source {
    Source {
        name: "easylist",
        title: "EasyList",
        url: url.parse().unwrap(),
    }
}

fn whole(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn the_lists_come_from_easylist() {
    let urls = sources().map(|source| source.url.to_string());
    assert_eq!(
        urls,
        [
            "https://easylist.to/easylist/easylist.txt",
            "https://easylist.to/easylist/easyprivacy.txt"
        ]
    );
    let limits = Limits::default();
    assert_eq!((limits.time.as_secs(), limits.bytes), (30, 10_000_000));
}

#[test]
fn the_text_arrives_whole() {
    assert_eq!(Server::sending(whole("a\nü")).fetch().unwrap(), "a\nü");
    let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\na\nb\r\n0\r\n\r\n";
    assert_eq!(Server::sending(chunked).fetch().unwrap(), "a\nb");
}

#[test]
fn the_request_says_nothing_about_the_person() {
    let server = Server::sending(whole("a").replace(
        "\r\n\r\n",
        "\r\nSet-Cookie: id=1; Path=/\r\nETag: \"1\"\r\n\r\n",
    ));
    server.fetch().unwrap();
    server.fetch().unwrap();
    let heads = server.heads.lock().unwrap();
    assert_eq!(heads.len(), 2);
    for head in heads.iter() {
        let mut head: Vec<String> = head.iter().map(|line| line.to_lowercase()).collect();
        head.sort();
        assert_eq!(
            head,
            [
                "accept: */*".to_owned(),
                "get /list.txt http/1.1".to_owned(),
                format!("host: 127.0.0.1:{}", server.port),
                "user-agent: islnd".to_owned(),
            ]
        );
    }
}

#[test]
fn a_proxy_from_the_environment_is_not_used() {
    const INSIDE: &str = "ISLND_TEST_PROXY_PORT";
    if let Ok(port) = std::env::var(INSIDE) {
        let url = format!("http://127.0.0.1:{port}/list.txt");
        assert_eq!(fetch(&source(&url), &LIMITS).unwrap(), "a");
        return;
    }
    let server = Server::sending(whole("a"));
    let proxy = Server::sending(whole("from the proxy"));
    let address = format!("http://127.0.0.1:{}", proxy.port);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_proxy_from_the_environment_is_not_used"])
        .env(INSIDE, server.port.to_string())
        .env("ALL_PROXY", &address)
        .env("HTTP_PROXY", &address)
        .env("http_proxy", &address)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(proxy.heads.lock().unwrap().is_empty());
}

#[test]
fn only_status_200_counts() {
    let elsewhere = Server::sending(whole("a"));
    for status in [
        "204 No",
        "206 Part",
        "301 Moved",
        "302 Found",
        "304 Same",
        "404 No",
        "500 No",
    ] {
        let server = Server::sending(format!(
            "HTTP/1.1 {status}\r\nLocation: http://127.0.0.1:{}/\r\nContent-Length: 0\r\n\r\n",
            elsewhere.port
        ));
        let code = status[..3].parse().unwrap();
        assert_eq!(server.fetch(), Err(Problem::Status(code)));
    }
    assert!(elsewhere.heads.lock().unwrap().is_empty());
}

#[test]
fn a_body_that_is_cut_short_is_refused() {
    for answer in [
        "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n9\r\nabc",
        // Nobody can tell whether this one is whole.
        "HTTP/1.1 200 OK\r\n\r\nabc",
    ] {
        assert_eq!(
            Server::sending(answer).fetch(),
            Err(Problem::CutShort),
            "{answer}"
        );
    }
}

#[test]
fn a_list_over_the_limit_is_refused() {
    assert_eq!(
        Server::sending(whole(&"a".repeat(1000)))
            .fetch()
            .unwrap()
            .len(),
        1000
    );
    assert_eq!(
        Server::sending(whole(&"a".repeat(1001))).fetch(),
        Err(Problem::TooLarge)
    );
    let endless = Server::new(|stream| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n");
        while stream.write_all(b"5\r\naaaaa\r\n").is_ok() {}
    });
    assert_eq!(endless.fetch(), Err(Problem::TooLarge));
}

#[test]
fn a_server_that_stops_answering_is_given_up_on() {
    let limits = Limits {
        time: Duration::from_millis(500),
        ..LIMITS
    };
    for start in ["", "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc"] {
        let server = Server::new(move |stream| {
            let _ = stream.write_all(start.as_bytes());
            let _ = stream.read(&mut [0]);
        });
        let started = Instant::now();
        assert!(matches!(
            server.fetch_within(&limits),
            Err(Problem::Unreachable(_))
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}

#[test]
fn a_server_that_answers_drop_by_drop_is_given_up_on() {
    let limits = Limits {
        time: Duration::from_millis(500),
        ..LIMITS
    };
    let head = "HTTP/1.1 200 OK\r\nContent-Length: 900\r\n\r\n";
    for slowly in [head.to_owned(), "a".repeat(900)] {
        let server = Server::new(move |stream| {
            if !slowly.starts_with("HTTP") {
                let _ = stream.write_all(head.as_bytes());
            }
            for byte in slowly.bytes() {
                if stream.write_all(&[byte]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let started = Instant::now();
        assert!(matches!(
            server.fetch_within(&limits),
            Err(Problem::Unreachable(_))
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}

#[test]
fn text_that_is_not_utf_8_is_refused() {
    let server = Server::sending(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n\xff\xfe".to_vec());
    assert_eq!(server.fetch(), Err(Problem::NotAList));
}
