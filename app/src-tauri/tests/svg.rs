//! Draws real files, so it needs a Mac with someone logged in and 2 seconds that aren't spent on
//! something else: `cargo test -p islnd-app --test svg -- --ignored --nocapture`

use std::{
    collections::BTreeSet,
    fs::{self, Permissions},
    io::{Cursor, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{self, Command},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use islnd_app::{ErrorCode, draw_svg};

const WHITE: [u8; 4] = [255; 4];
const CLEAR: [u8; 4] = [0; 4];
// White in the middle, clear in the corners.
const LOGO: &str = "<rect x='10' y='10' width='80' height='80' rx='18' fill='#0a7f5a'/>\
    <path d='M30 65L50 30 70 65Z' fill='#fff'/>";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Expect {
    Drawn(u32, u32),
    Refused,
    // Whichever this version of WebKit manages, as long as it ends in time.
    Either,
}
use Expect::{Drawn, Either, Refused};

fn svg(attributes: &str, inside: &str) -> String {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' \
         {attributes}>{inside}</svg>"
    )
}

fn square(inside: &str) -> String {
    svg("viewBox='0 0 100 100'", inside)
}

fn many(count: usize, one: impl Fn(usize) -> String) -> String {
    (0..count).map(one).collect()
}

fn plain() -> Vec<(&'static str, String, Expect)> {
    let rich = "<defs><linearGradient id='g' x2='1' y2='1'><stop stop-color='#f09'/>\
        <stop offset='1' stop-color='#30f'/></linearGradient>\
        <filter id='s' x='-20%' y='-20%' width='140%' height='140%'>\
        <feDropShadow dx='0' dy='3' stdDeviation='3' flood-opacity='.5'/></filter>\
        <mask id='m'><rect width='100' height='100' fill='#fff'/><circle cx='70' cy='35' r='13'/>\
        </mask></defs><g filter='url(#s)'><rect x='12' y='10' width='75' height='75' rx='17' \
        fill='url(#g)' mask='url(#m)'/></g><text x='50' y='70' font-family='Helvetica' \
        font-weight='700' font-size='24' text-anchor='middle' fill='#fff'>Abc</text>";
    let circle = "<circle cx='32' cy='32' r='30' fill='#f60' fill-opacity='.5'/>";
    let fill = "<rect width='210' height='100' fill='#639'/>";
    vec![
        (
            "plain",
            svg("width='100' height='100' viewBox='0 0 100 100'", LOGO),
            Drawn(824, 824),
        ),
        (
            "viewBox only",
            svg("viewBox='0 0 100 50'", LOGO),
            Drawn(824, 412),
        ),
        (
            "size only",
            svg("width='50px' height='100px'", fill),
            Drawn(412, 824),
        ),
        (
            "see-through",
            svg("viewBox='0 0 64 64'", circle),
            Drawn(824, 824),
        ),
        (
            "gradient, shadow, mask, text",
            square(rich),
            Drawn(824, 824),
        ),
        ("20:1", svg("viewBox='0 0 200 10'", fill), Drawn(824, 41)),
        ("21:1", svg("viewBox='0 0 210 10'", fill), Refused),
        ("no size", svg("", fill), Refused),
        ("empty", square(""), Refused),
    ]
}

fn hostile(server: &str) -> Vec<(&'static str, String, Expect)> {
    let uses = many(11, |i| {
        let one = format!("<use xlink:href='#a{i}'/>");
        format!("<g id='a{}'>{}</g>", i + 1, one.repeat(10))
    });
    let turbulence = many(400, |i| {
        format!(
            "<filter id='t{i}' x='0' y='0' width='1' height='1'><feTurbulence seed='{i}' \
             baseFrequency='.3' numOctaves='9'/></filter>\
             <rect width='800' height='800' filter='url(#t{i})'/>"
        )
    });
    let blur = "<rect width='100' height='100' fill='red' filter='url(#b)'/>".repeat(50);
    let points = many(40_000, |i| format!("{},{} ", i * 37 % 100, i * 91 % 100));
    let entities = many(11, |i| {
        let one = format!("&a{i};");
        format!("<!ENTITY a{} \"{}\">", i + 1, one.repeat(10))
    });
    let link = |kind: &str| format!("{server}/{kind}");
    let html = format!(
        "{LOGO}<foreignObject width='100' height='100'><body \
         xmlns='http://www.w3.org/1999/xhtml'><iframe src='{}'></iframe><img src='{}'/>\
         <object data='{}'></object><video autoplay='autoplay' src='{}'></video>\
         <script src='{}'></script></body></foreignObject>",
        link("iframe"),
        link("img"),
        link("object"),
        link("video"),
        link("html-script")
    );
    let script = format!(
        "{LOGO}<script>fetch('{0}/fetch');window.open('{0}/open');location='{0}/go';\
         document.documentElement.innerHTML='';for(;;);</script><script href='{0}/script'/>\
         <image href='x' onerror=\"fetch('{0}/onerror')\"/>\
         <animate attributeName='x' dur='1s' onbegin=\"fetch('{0}/onbegin')\"/>",
        server
    );
    let external = format!(
        "<style>@import url('{0}/import.css');@font-face{{font-family:x;src:url('{0}/font')}}\
         text{{font-family:x}}svg{{background:url('{0}/background')}}</style>{LOGO}\
         <image href='{0}/image' width='50' height='50'/><use href='{0}/use.svg#a'/>\
         <image href='file:///etc/hosts' width='50' height='50'/>\
         <filter id='f'><feImage href='{0}/feimage'/></filter>\
         <rect width='9' height='9' filter='url(#f)'/><text y='50'>T</text>\
         <link xmlns='http://www.w3.org/1999/xhtml' rel='stylesheet' href='{0}/link.css'/>",
        server
    );
    vec![
        (
            "nested use, 10^11",
            square(&format!(
                "<defs><path id='a0' d='M0 0L9 9 3 7z'/>{uses}</defs><use xlink:href='#a11'/>"
            )),
            Refused,
        ),
        (
            "endless use",
            square("<g id='a'><use xlink:href='#b'/></g><g id='b'><use xlink:href='#a'/></g>"),
            Refused,
        ),
        (
            "400 turbulence filters",
            svg("viewBox='0 0 800 800'", &turbulence),
            Refused,
        ),
        (
            "huge blurs",
            square(&format!(
                "<filter id='b' x='-10' y='-10' width='21' height='21'>\
                 <feGaussianBlur stdDeviation='5000'/></filter>{blur}"
            )),
            Either,
        ),
        (
            "marker on 40,000 points",
            square(&format!(
                "<marker id='m' markerWidth='99' markerHeight='99' overflow='visible'>\
                 <circle r='50' fill='red' opacity='.1'/></marker><polyline points='{points}' \
                 fill='none' stroke='#000' marker-mid='url(#m)'/>"
            )),
            Either,
        ),
        ("HTML inside", square(&html), Drawn(824, 824)),
        (
            "scripts",
            svg(
                &format!("viewBox='0 0 100 100' onload=\"fetch('{server}/onload')\""),
                &script,
            ),
            Drawn(824, 824),
        ),
        (
            "external files",
            format!(
                "<?xml-stylesheet href='{server}/sheet.css' type='text/css'?>{}",
                square(&external)
            ),
            Drawn(824, 824),
        ),
        (
            "entity expansion",
            format!(
                "<!DOCTYPE svg [<!ENTITY a0 'aaaaaaaaaa'>{entities}]>{}",
                square("<text>&a11;</text>")
            ),
            Refused,
        ),
        (
            "external entities",
            format!(
                "<!DOCTYPE svg SYSTEM '{server}/svg.dtd' [<!ENTITY x SYSTEM \
                 'file:///etc/hosts'><!ENTITY y SYSTEM '{server}/entity'>]>{}",
                square(&format!("{LOGO}<text>&x;&y;</text>"))
            ),
            Either,
        ),
        (
            "1,000,000 px",
            svg(
                "width='1000000' height='1000000' viewBox='0 0 100 100'",
                LOGO,
            ),
            Drawn(824, 824),
        ),
        (
            "broken XML",
            square(LOGO).replace("</svg>", "<g><rect"),
            Either,
        ),
        ("over 1 MB", square(&" ".repeat(1 << 20)), Refused),
    ]
}

// Answers every request with 404 and keeps its path.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::<Mutex<Vec<String>>>::default();
    let log = seen.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 1024];
            let length = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            log.lock().unwrap().push(request);
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
        }
    });
    (address, seen)
}

fn output(program: &str, args: &[&str]) -> String {
    let output = Command::new(program).args(args).output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

// The process that draws, and those WebKit started for it, which launchd lists under it.
fn drawing_processes() -> Vec<String> {
    let children = output(
        "/usr/bin/pgrep",
        &["-P", &process::id().to_string(), "islnd"],
    );
    let mut found = Vec::new();
    for child in children.lines() {
        let services = output("/bin/launchctl", &["print", &format!("pid/{child}")]);
        found.extend(
            services
                .lines()
                .filter(|line| line.contains("com.apple.WebKit."))
                .filter_map(|line| line.split_whitespace().next())
                .filter(|id| id.parse().is_ok_and(|id: u32| id > 0))
                .map(str::to_owned),
        );
        found.push(child.to_owned());
    }
    found
}

fn draw(svg: String) -> (Result<Vec<u8>, ErrorCode>, Duration) {
    let start = Instant::now();
    let islnd = Path::new(env!("CARGO_BIN_EXE_islnd"));
    let drawn = draw_svg(islnd, svg.into_bytes()).map_err(|failure| failure.code);
    (drawn, start.elapsed())
}

// Also gives the processes it took, and those of them that are still there afterwards.
fn watched(svg: String) -> (Result<Vec<u8>, ErrorCode>, Duration, usize, Vec<String>) {
    let drawing = AtomicBool::new(true);
    let (drawn, time, used) = thread::scope(|scope| {
        let watch = scope.spawn(|| {
            let mut used = BTreeSet::new();
            while drawing.load(Ordering::SeqCst) {
                used.extend(drawing_processes());
                thread::sleep(Duration::from_millis(20));
            }
            used
        });
        let (drawn, time) = draw(svg);
        drawing.store(false, Ordering::SeqCst);
        (drawn, time, watch.join().unwrap())
    });
    let ended = Instant::now();
    let left = loop {
        let left: Vec<_> = used
            .iter()
            .filter(|id| !output("/bin/ps", &["-o", "pid=", "-p", id]).is_empty())
            .cloned()
            .collect();
        if left.is_empty() || ended.elapsed() > Duration::from_millis(500) {
            break left;
        }
    };
    (drawn, time, used.len(), left)
}

// The size, and the color at the middle and at the top left corner.
fn seen_in(png: &[u8]) -> (u32, u32, [u8; 4], [u8; 4]) {
    let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let at = |x: u32, y: u32| {
        let start = (y * info.width + x) as usize * 4;
        *pixels[start..].first_chunk().unwrap()
    };
    let (width, height) = (info.width, info.height);
    (width, height, at(width / 2, height / 2), at(0, 0))
}

#[test]
fn a_program_that_hangs_is_ended_and_the_next_one_waits_for_that() {
    let dir = tempfile::tempdir().unwrap();
    let (stuck, id) = (dir.path().join("stuck"), dir.path().join("id"));
    let script = format!("#!/bin/sh\necho $$ >> '{}'\nexec sleep 60\n", id.display());
    fs::write(&stuck, script).unwrap();
    fs::set_permissions(&stuck, Permissions::from_mode(0o755)).unwrap();

    let start = Instant::now();
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                // Too long for a pipe nobody reads.
                let failure = draw_svg(&stuck, square(&" ".repeat(900_000)).into_bytes());
                let code = failure.unwrap_err().code;
                assert!(matches!(
                    code,
                    ErrorCode::PictureUnsupported | ErrorCode::Busy
                ));
            });
        }
    });
    let time = start.elapsed();
    assert!(time >= Duration::from_secs(2) && time < Duration::from_secs(6));
    for id in fs::read_to_string(id).unwrap().lines() {
        assert_eq!(output("/bin/ps", &["-o", "pid=", "-p", id]), "");
    }
}

// One test, so that nothing else draws or starts processes meanwhile.
#[test]
#[ignore = "draws for real and depends on time"]
fn real_files_are_drawn_or_refused_in_time_and_leave_nothing_behind() {
    let (address, seen) = server();
    let out = tempfile::tempdir().unwrap();
    let folder = std::env::var_os("ISLND_DRAWN").map_or(out.path().to_owned(), Into::into);
    let mut wrong = Vec::new();
    let mut slowest_after = Duration::ZERO;
    for (hostile, files) in [(false, plain()), (true, hostile(&address))] {
        for (name, svg, expected) in files {
            fs::write(folder.join(format!("{name}.svg").replace(':', "-")), &svg).unwrap();
            let (drawn, time, used, left) = watched(svg);
            let result = match &drawn {
                Ok(png) => {
                    let file = format!("{name}.png").replace(':', "-");
                    fs::write(folder.join(file), png).unwrap();
                    let (width, height, middle, corner) = seen_in(png);
                    println!("{name}: middle {middle:?}, corner {corner:?}");
                    Drawn(width, height)
                }
                Err(_) => Refused,
            };
            println!(
                "{name} | {result:?} {:?} | {time:?} | {used} processes",
                drawn.err()
            );
            let in_time = time < Duration::from_millis(2200);
            if !(expected == Either || result == expected) || !in_time || !left.is_empty() {
                wrong.push(format!("{name}: {result:?}, {time:?}, left {left:?}"));
            }
            // Without this, seeing nothing left would prove nothing.
            if time > Duration::from_secs(2) && used < 4 {
                wrong.push(format!("{name}: saw only {used} processes"));
            }
            if hostile {
                let (after, time) = draw(square(LOGO));
                slowest_after = slowest_after.max(time);
                if after.map(|png| seen_in(&png)) != Ok((824, 824, WHITE, CLEAR)) {
                    wrong.push(format!("a plain logo after {name}"));
                }
            }
        }
    }
    println!("slowest plain logo after a hostile file: {slowest_after:?}");
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(*seen.lock().unwrap(), Vec::<String>::new());
    // The server does hear what reaches it.
    let mut stream = TcpStream::connect(address.strip_prefix("http://").unwrap()).unwrap();
    stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    stream.read_to_end(&mut Vec::new()).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1);
}
