use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    thread::{self, sleep},
    time::Duration,
};

pub static UP: AtomicBool = AtomicBool::new(true);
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
    loop {
        if !UP.load(SeqCst) {
            listener = None;
        } else if listener.is_none() {
            listener = Some(listen());
        }
        match listener.as_ref().map(TcpListener::accept) {
            Some(Ok((stream, _))) => {
                thread::spawn(move || {
                    let _ = answer(stream);
                });
            }
            _ => sleep(Duration::from_millis(5)),
        }
    }
}

fn answer(mut stream: std::net::TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    while lines
        .next()
        .transpose()?
        .is_some_and(|line| !line.is_empty())
    {}
    let page = match request.split(' ').nth(1) {
        Some("/") => include_str!("../../tests/fixtures/home.html"),
        Some("/two") => include_str!("../../tests/fixtures/two.html"),
        Some("/frame") => include_str!("../../tests/fixtures/frame.html"),
        _ => "",
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )
}
