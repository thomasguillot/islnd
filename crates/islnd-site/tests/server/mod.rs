#![allow(dead_code)]

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub struct Request {
    pub path: String,
    /// Lowercased names with their values.
    pub headers: Vec<(String, String)>,
}

pub enum Reply {
    Ok(Vec<u8>),
    To(String),
    /// With this Content-Type.
    Typed(&'static str, Vec<u8>),
    Status(u16),
    /// Headers and the start of a body that then stops coming.
    Stall(Vec<u8>),
    /// Headers and then filler with no end.
    Endless(Vec<u8>),
    /// Says nothing until the other side hangs up.
    Silent,
}

pub fn html(head: &str) -> Reply {
    Reply::Ok(format!("<!doctype html><html><head>{head}</head><body></body></html>").into_bytes())
}

pub struct Server {
    pub address: SocketAddr,
    requests: Arc<Mutex<Vec<Request>>>,
    hung_up: Arc<Mutex<Option<Instant>>>,
}

impl Server {
    pub fn new(answer: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<Request>>> = Arc::default();
        let hung_up: Arc<Mutex<Option<Instant>>> = Arc::default();
        let (seen, closed) = (requests.clone(), hung_up.clone());
        let answer = Arc::new(answer);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (seen, closed, answer) = (seen.clone(), closed.clone(), answer.clone());
                thread::spawn(move || serve(stream, &seen, &closed, &*answer));
            }
        });
        Self {
            address,
            requests,
            hung_up,
        }
    }

    pub fn url(&self, path: &str) -> url::Url {
        format!("http://{}{path}", self.address).parse().unwrap()
    }

    pub fn paths(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|r| r.path.clone()).collect()
    }

    pub fn headers(&self) -> Vec<Vec<(String, String)>> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|r| r.headers.clone()).collect()
    }

    pub fn hung_up(&self) -> Option<Instant> {
        *self.hung_up.lock().unwrap()
    }
}

fn serve(
    mut stream: TcpStream,
    seen: &Mutex<Vec<Request>>,
    closed: &Mutex<Option<Instant>>,
    answer: &(dyn Fn(&str) -> Reply + Send + Sync),
) {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.lines();
    let path = lines.next().unwrap().split(' ').nth(1).unwrap().to_owned();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    seen.lock().unwrap().push(Request {
        path: path.clone(),
        headers,
    });

    let top = |status: &str| {
        format!("HTTP/1.1 {status}\r\nConnection: close\r\nSet-Cookie: seen=1; Path=/\r\n")
    };
    match answer(&path) {
        Reply::Ok(body) => {
            let head = format!("{}Content-Length: {}\r\n\r\n", top("200 OK"), body.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
        Reply::To(location) => {
            let head = format!(
                "{}Location: {location}\r\nContent-Length: 0\r\n\r\n",
                top("302 Found")
            );
            let _ = stream.write_all(head.as_bytes());
        }
        Reply::Status(status) => {
            let head = format!("{}Content-Length: 0\r\n\r\n", top(&format!("{status} No")));
            let _ = stream.write_all(head.as_bytes());
        }
        Reply::Typed(kind, body) => {
            let head = format!(
                "{}Content-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
                top("200 OK"),
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
        Reply::Stall(start) => {
            let _ = stream.write_all(format!("{}\r\n", top("200 OK")).as_bytes());
            let _ = stream.write_all(&start);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            let _ = stream.read(&mut byte);
        }
        Reply::Endless(start) => {
            let _ = stream.write_all(format!("{}\r\n", top("200 OK")).as_bytes());
            let _ = stream.write_all(&start);
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(20) {
                if stream.write_all(&[b' '; 65536]).is_err() {
                    break;
                }
            }
        }
        Reply::Silent => {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            if matches!(stream.read(&mut byte), Ok(0)) {
                *closed.lock().unwrap() = Some(Instant::now());
            }
        }
    }
}
