use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

const PAGE: &str = r#"<!doctype html><title>page</title>
<div class="banner">Buy</div><div class="text">Read</div>
<script src="http://localhost:PORT/ad.js"></script>
<script src="http://localhost:PORT/needed.js"></script>
<script src="http://127.0.0.1:PORT/own.js"></script>"#;

pub struct Server {
    pub port: u16,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let seen = seen.clone();
                thread::spawn(move || {
                    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                    let Some(first) = lines.next() else { return };
                    while lines.next().is_some_and(|line| !line.is_empty()) {}
                    let path = first.split(' ').nth(1).unwrap().to_owned();
                    let (kind, body) = if path.ends_with(".js") {
                        (
                            "text/javascript",
                            format!("window.loaded = [...(window.loaded ?? []), '{path}']"),
                        )
                    } else {
                        ("text/html", PAGE.replace("PORT", &port.to_string()))
                    };
                    seen.lock().unwrap().push(path);
                    let _ = write!(
                        &stream,
                        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                });
            }
        });
        Self { port, asked }
    }

    pub fn take_asked(&self) -> Vec<String> {
        let mut asked = std::mem::take(&mut *self.asked.lock().unwrap());
        asked.sort();
        asked
    }
}
