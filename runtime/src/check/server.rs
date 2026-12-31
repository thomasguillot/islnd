use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread::{self, sleep},
    time::Duration,
};

use super::signing_in;

const STRICT: &str = "Content-Security-Policy: default-src 'none'; \
                      script-src 'nonce-check'; frame-src http:; \
                      require-trusted-types-for 'script'\r\n";

pub static UP: AtomicBool = AtomicBool::new(true);
/// How often a form was sent.
pub static POSTS: AtomicUsize = AtomicUsize::new(0);
static PORT: AtomicUsize = AtomicUsize::new(0);

pub fn start(port: u16) {
    PORT.store(port.into(), SeqCst);
    let first = listen();
    thread::spawn(move || serve(first));
}

fn listen() -> TcpListener {
    let listener = TcpListener::bind(("127.0.0.1", PORT.load(SeqCst) as u16)).unwrap();
    listener.set_nonblocking(true).unwrap();
    listener
}

fn serve(first: TcpListener) {
    let mut listener = Some(first);
    let mut open: Vec<Weak<TcpStream>> = Vec::new();
    loop {
        if !UP.load(SeqCst) {
            listener = None;
            for stream in open.drain(..).filter_map(|stream| stream.upgrade()) {
                let _ = stream.shutdown(Shutdown::Both);
            }
        } else if listener.is_none() {
            listener = Some(listen());
        }
        match listener.as_ref().map(TcpListener::accept) {
            Some(Ok((stream, _))) => {
                let stream = Arc::new(stream);
                open.retain(|stream| stream.strong_count() > 0);
                open.push(Arc::downgrade(&stream));
                thread::spawn(move || {
                    let _ = answer(&stream);
                });
            }
            _ => sleep(Duration::from_millis(5)),
        }
    }
}

fn answer(mut stream: &TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    let mut reader = BufReader::new(stream);
    let mut lines = reader.by_ref().lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    let mut headers = HashMap::new();
    while let Some(line) = lines.next().transpose()?.filter(|line| !line.is_empty()) {
        if let Some((name, value)) = line.split_once(": ") {
            headers.insert(name.to_lowercase(), value.to_owned());
        }
    }
    // Closing with something unread cuts the answer off now and then.
    let size = headers
        .get("content-length")
        .and_then(|size| size.parse().ok());
    reader.read_exact(&mut vec![0; size.unwrap_or(0)])?;
    let address = request.split(' ').nth(1).unwrap_or_default();
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    if request.starts_with("POST") {
        POSTS.fetch_add(1, SeqCst);
    }
    if let Some(answer) = signing_in::answer(path, query, &headers) {
        return stream.write_all(answer.as_bytes());
    }
    let page = match path {
        "/" => include_str!("../../tests/fixtures/home.html"),
        "/two" => include_str!("../../tests/fixtures/two.html"),
        "/frame" => include_str!("../../tests/fixtures/frame.html"),
        "/tabs" => include_str!("../../tests/fixtures/tabs.html"),
        "/child" => include_str!("../../tests/fixtures/child.html"),
        "/popup" => include_str!("../../tests/fixtures/popup.html"),
        "/attack" => include_str!("../../tests/fixtures/attack.html"),
        "/pest" => include_str!("../../tests/fixtures/pest.html"),
        "/shop" => include_str!("../../tests/fixtures/shop.html"),
        "/words" => include_str!("../../tests/fixtures/words.html"),
        "/unsaved" => include_str!("../../tests/fixtures/unsaved.html"),
        "/listen" => include_str!("../../tests/fixtures/listen.html"),
        "/grab" => include_str!("../../tests/fixtures/grab.html"),
        "/junk.js" => include_str!("../../tests/fixtures/junk.js"),
        "/notify" => include_str!("../../tests/fixtures/notify.html"),
        "/notify-frame" => include_str!("../../tests/fixtures/notify-frame.html"),
        "/crash" => include_str!("../../tests/fixtures/crash.html"),
        "/crash-frame" => include_str!("../../tests/fixtures/crash-frame.html"),
        "/order" => include_str!("../../tests/fixtures/order.html"),
        "/sent" => "<!doctype html><title>Thank you</title>",
        "/sent-on" => {
            return write!(
                stream,
                "HTTP/1.1 303 See Other\r\nLocation: /two\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            );
        }
        "/sent-slowly" | "/slower" => {
            sleep(Duration::from_secs(12));
            "<!doctype html><title>Late</title>"
        }
        "/doors" => include_str!("../../tests/fixtures/doors.html"),
        "/door" => include_str!("../../tests/fixtures/door.html"),
        "/hop" => {
            "<!doctype html><title>Hop</title><script>location=location.search.slice(1)</script>"
        }
        "/away" => {
            return write!(
                stream,
                "HTTP/1.1 302 Found\r\nLocation: {query}\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            );
        }
        "/ads" => include_str!("../../tests/fixtures/ads.html"),
        "/cookies" | "/index.html" => include_str!("../../tests/fixtures/cookies.html"),
        "/ad.js" => "loaded.push('ad')",
        "/needed.js" => "loaded.push('needed')",
        "/file" => return file(stream, query),
        "/slow" => {
            sleep(Duration::from_secs(3));
            ""
        }
        _ => "",
    };
    let kind = if path.ends_with(".js") {
        "text/javascript"
    } else {
        "text/html"
    };
    let page = page.replace("{headers}", &serde_json::to_string(&headers).unwrap());
    // Without it, the web engine keeps the page for the way back.
    let store = if path == "/listen" {
        ""
    } else {
        "Cache-Control: no-store\r\n"
    };
    let policy = if path.starts_with("/notify") {
        STRICT
    } else {
        ""
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{store}{policy}\
         Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )
}

fn file(mut stream: &TcpStream, query: &str) -> std::io::Result<()> {
    let query: HashMap<_, _> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let status = query.get("status").unwrap_or(&"200 OK").replace('+', " ");
    let name = query.get("name").copied().unwrap_or("file");
    let kind = query.get("type").unwrap_or(&"application/octet-stream");
    // The web engine holds back a short start, so a file that never ends gets a longer one.
    let (start, promised) = match query.contains_key("cut") {
        true => ("abc".repeat(1000), 90_000),
        false => ("abc".to_owned(), 6),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {promised}\r\n\
         Content-Disposition: attachment; filename*=UTF-8''{name}\r\nConnection: close\r\n\r\n{start}"
    )?;
    stream.flush()?;
    let wait = query.get("wait").and_then(|wait| wait.parse().ok());
    sleep(Duration::from_millis(wait.unwrap_or(0)));
    if promised == 6 {
        stream.write_all(b"def")?;
    }
    Ok(())
}
