//! Draws real files, so it needs a Mac with someone logged in and 2 seconds that aren't spent on
//! something else: `cargo test -p islnd-app --test drawing -- --ignored --nocapture`
//! `ISLND_PROGRAM` takes the place of the debug build, and `ISLND_DRAWN` is a folder to keep the
//! pictures in.

use std::{
    collections::BTreeSet,
    env,
    fs::{self, Permissions},
    io::{Cursor, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use islnd_app::{ErrorCode, draw_picture};

const WHITE: [u8; 4] = [255; 4];
const CLEAR: [u8; 4] = [0; 4];
// White in the middle, clear in the corners.
const LOGO: &str = "<rect x='10' y='10' width='80' height='80' rx='18' fill='#0a7f5a'/>\
    <path d='M30 65L50 30 70 65Z' fill='#fff'/>";

// Its name, what is in it, and what should come of it.
type File = (&'static str, Vec<u8>, Expect);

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

fn plain() -> Vec<File> {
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
    let files: Vec<(_, String, _)> = vec![
        (
            "plain",
            svg("width='100' height='100' viewBox='0 0 100 100'", LOGO),
            Drawn(1024, 1024),
        ),
        (
            "viewBox only",
            svg("viewBox='0 0 100 50'", LOGO),
            Drawn(1024, 512),
        ),
        (
            "size only",
            svg("width='50px' height='100px'", fill),
            Drawn(512, 1024),
        ),
        (
            "see-through",
            svg("viewBox='0 0 64 64'", circle),
            Drawn(1024, 1024),
        ),
        (
            "gradient, shadow, mask, text",
            square(rich),
            Drawn(1024, 1024),
        ),
        ("20:1", svg("viewBox='0 0 200 10'", fill), Drawn(1024, 51)),
        ("21:1", svg("viewBox='0 0 210 10'", fill), Refused),
        ("no size", svg("", fill), Refused),
        ("empty", square(""), Refused),
    ];
    files
        .into_iter()
        .map(|(name, text, expected)| (name, text.into_bytes(), expected))
        .collect()
}

fn hostile(server: &str) -> Vec<File> {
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
    let files: Vec<(_, String, _)> = vec![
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
        ("HTML inside", square(&html), Drawn(1024, 1024)),
        (
            "scripts",
            svg(
                &format!("viewBox='0 0 100 100' onload=\"fetch('{server}/onload')\""),
                &script,
            ),
            Drawn(1024, 1024),
        ),
        (
            "external files",
            format!(
                "<?xml-stylesheet href='{server}/sheet.css' type='text/css'?>{}",
                square(&external)
            ),
            Drawn(1024, 1024),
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
            Drawn(1024, 1024),
        ),
        (
            "broken XML",
            square(LOGO).replace("</svg>", "<g><rect"),
            Either,
        ),
        (
            "30 vast pictures inside",
            square(&pictures(30, 8000)),
            Refused,
        ),
        ("over 1 MB", square(&" ".repeat(1 << 20)), Refused),
    ];
    files
        .into_iter()
        .map(|(name, text, expected)| (name, text.into_bytes(), expected))
        .collect()
}

fn pictures(count: usize, side: u32) -> String {
    many(count, |i| {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, side, side);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder.write_header().unwrap();
        let mut pixels = vec![0xFF; (side.div_ceil(8) * side) as usize];
        // Each a little different, so that none is decoded for two.
        pixels[0] = i as u8;
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        let png = STANDARD.encode(png);
        format!("<image width='100' height='100' href='data:image/png;base64,{png}'/>")
    })
}

// A picture of one color, the way an ICO holds it: 32 bits a pixel, blue first, then a mask.
fn dib(side: u32, [red, green, blue, alpha]: [u8; 4]) -> Vec<u8> {
    let mut dib = Vec::new();
    for number in [40, side, side * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        dib.extend(number.to_le_bytes());
    }
    dib.extend([blue, green, red, alpha].repeat((side * side) as usize));
    dib.extend(vec![0; (side.div_ceil(32) * 4 * side) as usize]);
    dib
}

fn png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let pixels = color.repeat((width * height) as usize);
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    png
}

fn ico(images: &[Vec<u8>]) -> Vec<u8> {
    let mut ico = [[0, 0], [1, 0], (images.len() as u16).to_le_bytes()].concat();
    let mut at = 6 + 16 * images.len();
    for image in images {
        // What the list says of the sides is wrong on purpose: the image itself decides.
        ico.extend([16, 16, 0, 0, 1, 0, 32, 0]);
        ico.extend((image.len() as u32).to_le_bytes());
        ico.extend((at as u32).to_le_bytes());
        at += image.len();
    }
    [ico, images.concat()].concat()
}

fn icns(entries: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let entry = |kind: &[u8], image: &[u8]| {
        let length = image.len() as u32 + 8;
        [kind, &length.to_be_bytes(), image].concat()
    };
    let parts: Vec<_> = entries
        .iter()
        .flat_map(|(kind, image)| entry(*kind, image))
        .collect();
    entry(b"icns", &parts)
}

// So many bytes of one value, the way an ICNS shortens them.
fn run(value: u8, count: u32) -> Vec<u8> {
    (0..count)
        .step_by(128)
        .flat_map(|at| match (count - at).min(128) {
            length @ 0..3 => [vec![length as u8 - 1], vec![value; length as usize]].concat(),
            length => vec![length as u8 + 125, value],
        })
        .collect()
}

fn colors(side: u32, [red, green, blue, _]: [u8; 4]) -> Vec<u8> {
    let all = side * side;
    [run(red, all), run(green, all), run(blue, all)].concat()
}

fn jpeg_2000(folder: &Path, png: &[u8]) -> Vec<u8> {
    let (from, to) = (folder.join("jp2.png"), folder.join("jp2.jp2"));
    fs::write(&from, png).unwrap();
    let status = Command::new("/usr/bin/sips")
        .args(["-s", "format", "jp2"])
        .args([&from, Path::new("--out"), &to])
        .stdout(Stdio::null())
        .status();
    assert!(status.unwrap().success());
    fs::read(to).unwrap()
}

// As Apple's own tool makes them.
fn from_iconutil(folder: &Path) -> Vec<u8> {
    let (set, file) = (folder.join("a.iconset"), folder.join("a.icns"));
    fs::create_dir(&set).unwrap();
    for side in [16, 32, 128, 256, 512] {
        for (scale, name) in [(1, ""), (2, "@2x")] {
            let name = format!("icon_{side}x{side}{name}.png");
            fs::write(set.join(name), png(side * scale, side * scale, GREEN)).unwrap();
        }
    }
    let status = Command::new("/usr/bin/iconutil")
        .args(["-c", "icns", "-o"])
        .args([&file, &set])
        .status();
    assert!(status.unwrap().success());
    fs::read(file).unwrap()
}

fn noise(side: u32) -> Vec<u8> {
    let mut state = 1_u32;
    let pixels: Vec<u8> = (0..side * side * 4)
        .map(|at| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if at % 4 == 3 { 255 } else { state as u8 }
        })
        .collect();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, side, side);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    png
}

fn icnses(folder: &Path) -> Vec<File> {
    let small = || (b"ic11", png(32, 32, RED));
    let drawing = jpeg_2000(folder, &png(512, 512, GREEN));
    let mut damaged = jpeg_2000(folder, &noise(512));
    damaged.truncate(damaged.len() / 2);
    // Where the image data starts.
    assert!(damaged.windows(2).any(|part| part == b"\xff\x93"));
    let mut vast_drawing = drawing.clone();
    let start = drawing
        .windows(4)
        .position(|part| part == b"\xff\x4f\xff\x51")
        .unwrap();
    vast_drawing[start + 8..start + 16].copy_from_slice(&[0x7F; 8]);
    // Only the box in front lies here, which isn't what is drawn.
    let mut vast_box = drawing.clone();
    let start = drawing.windows(4).position(|part| part == b"ihdr").unwrap();
    vast_box[start + 4..start + 12].copy_from_slice(&[0x7F; 8]);
    let mut vast_png = png(8, 8, RED);
    vast_png[16..24].copy_from_slice(&[0x7F; 8]);
    let argb = [b"ARGB".to_vec(), run(255, 1024), colors(32, GREEN)].concat();
    let whole = from_iconutil(folder);
    let cut = whole[..whole.len() - 9].to_vec();
    let mut long = icns(&[small()]);
    long.extend(b"ic10\xff\xff\xff\xff");
    vec![
        ("iconutil.icns", whole, Drawn(1024, 1024)),
        ("cut short.icns", cut, Either),
        (
            "noise.icns",
            icns(&[(b"ic10", noise(1024))]),
            Drawn(1024, 1024),
        ),
        (
            "JPEG 2000.icns",
            icns(&[(b"ic09", drawing.clone()), small()]),
            Drawn(512, 512),
        ),
        ("ARGB.icns", icns(&[(b"ic05", argb)]), Drawn(32, 32)),
        (
            "24 bits 128.icns",
            icns(&[
                (b"it32", [vec![0; 4], colors(128, GREEN)].concat()),
                (b"t8mk", vec![255; 128 * 128]),
            ]),
            Drawn(128, 128),
        ),
        (
            "24 bits 48.icns",
            icns(&[(b"h8mk", vec![128; 48 * 48]), (b"ih32", colors(48, GREEN))]),
            Drawn(48, 48),
        ),
        (
            "24 bits without a mask.icns",
            icns(&[
                (b"it32", [vec![0; 4], colors(128, GREEN)].concat()),
                small(),
            ]),
            Drawn(32, 32),
        ),
        (
            "24 bits cut short.icns",
            icns(&[(b"il32", vec![200, 1]), (b"l8mk", vec![255; 1024])]),
            Either,
        ),
        (
            "JPEG 2000 cut short.icns",
            icns(&[(b"ic09", damaged)]),
            Either,
        ),
        (
            "absurd JPEG 2000.icns",
            icns(&[(b"ic09", vast_drawing), small()]),
            Drawn(32, 32),
        ),
        (
            "garbage and a good one.icns",
            icns(&[
                (b"ic05", [b"ARGB".to_vec(), vec![7; 99]].concat()),
                (b"ic04", png(16, 16, GREEN)),
            ]),
            Drawn(16, 16),
        ),
        ("absurd box.icns", icns(&[(b"ic09", vast_box)]), Either),
        ("absurd PNG.icns", icns(&[(b"ic10", vast_png)]), Refused),
        ("absurd length.icns", long, Drawn(32, 32)),
        ("nothing inside.icns", icns(&[]), Refused),
        (
            "garbage inside.icns",
            icns(&[(b"ic05", [b"ARGB".to_vec(), vec![7; 99]].concat())]),
            Either,
        ),
    ]
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [10, 127, 90, 255];

fn icos() -> Vec<File> {
    // Says it is as large as can be, and has nothing to show for it.
    let mut vast_png = png(8, 8, RED);
    vast_png[16..24].copy_from_slice(&[0x7F, 0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF, 0xFF]);
    let mut vast_dib = dib(8, RED);
    vast_dib[4..12].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF, 0xFF, 0x7F]);
    let vast = [vast_png, vast_dib];
    let classic = ico(&[dib(16, RED), dib(48, GREEN), dib(32, RED)]);
    let cut = classic[..classic.len() / 3].to_vec();
    vec![
        ("classic.ico", classic, Drawn(48, 48)),
        (
            "PNG inside.ico",
            ico(&[dib(32, RED), png(256, 256, GREEN)]),
            Drawn(256, 256),
        ),
        (
            "large PNG inside.ico",
            ico(&[png(1648, 824, GREEN)]),
            Drawn(1024, 512),
        ),
        ("21 to 1.ico", ico(&[png(210, 10, RED)]), Refused),
        ("cut short.ico", cut, Drawn(16, 16)),
        ("only absurd sizes.ico", ico(&vast), Refused),
        (
            "absurd sizes and a good one.ico",
            ico(&[&vast[..], &[dib(32, GREEN)]].concat()),
            Drawn(32, 32),
        ),
        ("nothing inside.ico", ico(&[]), Refused),
        (
            "garbage inside.ico",
            ico(&[[dib(32, RED)[..40].to_vec(), vec![7; 99]].concat()]),
            Refused,
        ),
    ]
}

// Red on the left and green on the right.
const JPEG: &str = "/9j//gAQTGF2YzYzLjI0LjEwMAD/2wBDAAgQEBMQExYWFhYWFhoYGhsbGxoaGhobGxsdHR0iIiIdHR0bGx0dICAiIiUmJSMjIiMmJigoKDAwLi44ODpFRVP/xABQAAEBAQAAAAAAAAAAAAAAAAAAAQYBAQADAQAAAAAAAAAAAAAAAAABBggHEAEAAAAAAAAAAAAAAAAAAAAAEQEAAAAAAAAAAAAAAAAAAAAA/8AAEQgAEAAgAwESAAISAAMSAP/aAAwDAQACEQMRAD8AxYqY7+AAIJGSgAB//9k=";
const WEBP: &str = "UklGRiYAAABXRUJQVlA4TBkAAAAvH8ADAA9QwPmP+Q+DQCDJX3qABSL6H8ULAA==";

// What a camera writes about how it was held, big end first or little end first.
fn exif(orientation: u8, is_little: bool) -> Vec<u8> {
    if is_little {
        let start = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0";
        [&start[..], &[orientation, 0, 0, 0, 0, 0, 0, 0]].concat()
    } else {
        let start = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01";
        [&start[..], &[0, orientation, 0, 0, 0, 0, 0, 0]].concat()
    }
}

fn jpeg(orientation: Option<u8>) -> Vec<u8> {
    let mut jpeg = STANDARD.decode(JPEG).unwrap();
    if let Some(orientation) = orientation {
        let exif = exif(orientation, false);
        let length = (exif.len() as u16 + 8).to_be_bytes();
        jpeg.splice(
            2..2,
            [b"\xff\xe1", &length[..], b"Exif\0\0", &exif].concat(),
        );
    }
    jpeg
}

fn turned_png(orientation: u8) -> Vec<u8> {
    let mut png = Vec::new();
    let mut info = png::Info::with_size(32, 16);
    info.color_type = png::ColorType::Rgba;
    info.exif_metadata = Some(exif(orientation, false).into());
    let encoder = png::Encoder::with_info(&mut png, info).unwrap();
    let mut writer = encoder.write_header().unwrap();
    let row = [RED.repeat(16), [0, 128, 0, 255].repeat(16)].concat();
    writer.write_image_data(&row.repeat(16)).unwrap();
    writer.finish().unwrap();
    assert!(png.windows(4).any(|part| part == b"eXIf"));
    png
}

fn turned_webp(orientation: u8) -> Vec<u8> {
    let webp = STANDARD.decode(WEBP).unwrap();
    let exif = exif(orientation, true);
    let head = b"VP8X\x0a\0\0\0\x08\0\0\0\x1f\0\0\x0f\0\0";
    let length = (exif.len() as u32).to_le_bytes();
    let parts = [&b"WEBP"[..], head, &webp[12..], b"EXIF", &length, &exif].concat();
    [b"RIFF", &(parts.len() as u32).to_le_bytes()[..], &parts].concat()
}

// Of 12 megapixels, as a phone takes them.
fn photo(folder: &Path) -> Vec<u8> {
    let (from, to) = (folder.join("photo.png"), folder.join("photo.jpg"));
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 4032, 3024);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..4032 * 3024_u32)
        .flat_map(|at| {
            let (x, y) = (at % 4032, at / 4032);
            [x / 16, y / 12, ((x / 9) ^ (y / 9)) & 127].map(|part| part as u8)
        })
        .collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    fs::write(&from, png).unwrap();
    let args = ["-s", "format", "jpeg", "-s", "formatOptions", "60"];
    let status = Command::new("/usr/bin/sips")
        .args(args)
        .args([&from, Path::new("--out"), &to])
        .stdout(Stdio::null())
        .status();
    assert!(status.unwrap().success());
    fs::read(to).unwrap()
}

fn bitmaps(folder: &Path) -> Vec<File> {
    let photo = photo(folder);
    println!("the photo has {} bytes", photo.len());
    let cut = photo[..photo.len() / 2].to_vec();
    let mut turned = photo.clone();
    let exif = &jpeg(Some(6))[2..38];
    turned.splice(2..2, exif.iter().copied());
    let mut vast = png(8, 8, RED);
    vast[16..24].copy_from_slice(&[0, 0, 0x10, 1, 0, 0, 0x10, 1]);
    vec![
        ("icon", png(180, 180, GREEN), Drawn(180, 180)),
        ("large icon", png(1024, 1024, GREEN), Drawn(1024, 1024)),
        ("jpeg", jpeg(None), Drawn(32, 16)),
        ("jpeg on its side", jpeg(Some(6)), Drawn(16, 32)),
        ("jpeg upside down", jpeg(Some(3)), Drawn(32, 16)),
        ("png on its side", turned_png(6), Drawn(16, 32)),
        ("png upside down", turned_png(3), Drawn(32, 16)),
        ("webp on its side", turned_webp(6), Drawn(16, 32)),
        ("webp upside down", turned_webp(3), Drawn(32, 16)),
        ("webp", STANDARD.decode(WEBP).unwrap(), Drawn(32, 16)),
        ("photo", photo, Drawn(1024, 768)),
        ("photo on its side", turned, Drawn(768, 1024)),
        ("photo cut short", cut, Either),
        ("empty jpeg", vec![0xFF, 0xD8, 0xFF, 0xE0], Refused),
        ("4097 px", vast, Refused),
        ("damaged png", png(64, 64, RED)[..50].to_vec(), Refused),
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

fn islnd() -> PathBuf {
    env::var_os("ISLND_PROGRAM").map_or_else(|| env!("CARGO_BIN_EXE_islnd").into(), PathBuf::from)
}

fn draw(picture: Vec<u8>) -> (Result<Vec<u8>, ErrorCode>, Duration) {
    let start = Instant::now();
    let drawn =
        draw_picture(&islnd(), &picture, &AtomicBool::new(false)).map_err(|failure| failure.code);
    (drawn, start.elapsed())
}

// Also gives the processes it took, and those of them that are still there afterwards.
fn watched(picture: Vec<u8>) -> (Result<Vec<u8>, ErrorCode>, Duration, usize, Vec<String>) {
    let drawing = AtomicBool::new(true);
    let used = Mutex::new(BTreeSet::new());
    let (drawn, time) = thread::scope(|scope| {
        scope.spawn(|| {
            while drawing.load(Ordering::SeqCst) {
                // Now and then launchctl gives no answer until the process it was asked about
                // is gone, so no look waits for the one before.
                scope.spawn(|| {
                    let found = drawing_processes();
                    used.lock().unwrap().extend(found);
                });
                thread::sleep(Duration::from_millis(50));
            }
        });
        let result = draw(picture);
        drawing.store(false, Ordering::SeqCst);
        result
    });
    let used = used.into_inner().unwrap();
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

// Drawings take turns, so tests that time them can't run side by side.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

// Stands in for Islnd. Notes its process ID, so that a test can see it go.
fn stand_in(folder: &Path, script: &str) -> PathBuf {
    let program = folder.join("program");
    let id = folder.join("id");
    let script = format!("#!/bin/sh\necho $$ >> '{}'\n{script}\n", id.display());
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    program
}

fn assert_gone(folder: &Path) {
    for id in fs::read_to_string(folder.join("id")).unwrap().lines() {
        assert_eq!(output("/bin/ps", &["-o", "pid=", "-p", id]), "");
    }
}

// As much of a PNG as Islnd looks at: the mark, and the sides.
fn png_header(side: u16) -> Vec<u8> {
    let [high, low] = side.to_be_bytes();
    let sides = [0, 0, high, low, 0, 0, high, low];
    [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", &sides[..]].concat()
}

fn printed(side: u16) -> String {
    let bytes = png_header(side);
    let octal: String = bytes.iter().map(|byte| format!("\\{byte:03o}")).collect();
    format!("printf '{octal}'")
}

fn timed(script: &str) -> (Result<Vec<u8>, ErrorCode>, u64) {
    let folder = tempfile::tempdir().unwrap();
    let program = stand_in(folder.path(), script);
    let start = Instant::now();
    let drawn = draw_picture(&program, square(LOGO).as_bytes(), &AtomicBool::new(false));
    let seconds = start.elapsed().as_secs();
    assert_gone(folder.path());
    (drawn.map_err(|failure| failure.code), seconds)
}

#[test]
fn a_slow_start_costs_nothing_but_a_slow_drawing_is_ended() {
    let _alone = alone();
    let refused = Err(ErrorCode::PictureUnsupported);
    let drawn = printed(1024);
    let png = png_header(1024);
    assert_eq!(
        timed(&format!("sleep 1.5; printf R; sleep 1; {drawn}")),
        (Ok(png), 2)
    );
    assert_eq!(timed("printf R; exec sleep 60"), (refused.clone(), 2));
    assert_eq!(timed("exec sleep 60"), (refused.clone(), 4));
    assert_eq!(
        timed("sleep 3; printf R; exec sleep 60"),
        (refused.clone(), 4)
    );
    // A picture before it is ready can't be one it drew.
    assert_eq!(timed(&drawn), (refused.clone(), 0));
    // Nor can one of another size be the one that was asked for.
    assert_eq!(timed(&format!("printf R; {}", printed(1023))), (refused, 0));
}

#[test]
fn what_cannot_be_drawn_gives_way_to_the_next_largest_png_in_the_same_time() {
    let _alone = alone();
    let images = [
        (b"ic07", png_header(128)),
        (b"ic10", png_header(1024)),
        (b"ic09", png_header(512)),
    ];
    let timed = |script: &str| {
        let folder = tempfile::tempdir().unwrap();
        let program = stand_in(folder.path(), script);
        let start = Instant::now();
        let drawn = draw_picture(&program, &icns(&images), &AtomicBool::new(false));
        let ids = fs::read_to_string(folder.path().join("id")).unwrap();
        assert_gone(folder.path());
        let drawn = drawn.map_err(|failure| failure.code);
        (drawn, ids.lines().count(), start.elapsed().as_secs())
    };
    let refused = Err(ErrorCode::PictureUnsupported);
    let second = format!("printf R; [ $2 = 512 ] && {}", printed(512));
    assert_eq!(timed(&second), (Ok(png_header(512)), 2, 0));
    assert_eq!(timed("exit 1"), (refused.clone(), 2, 0));
    assert_eq!(timed("printf R; exec sleep 60"), (refused, 2, 4));
}

#[test]
fn a_program_that_reads_nothing_is_ended_and_the_next_one_waits_for_that() {
    let _alone = alone();
    let folder = tempfile::tempdir().unwrap();
    let stuck = stand_in(folder.path(), "exec sleep 60");
    let never = AtomicBool::new(false);
    let start = Instant::now();
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                // Too long for a pipe nobody reads.
                let long = square(&" ".repeat(900_000));
                let failure = draw_picture(&stuck, long.as_bytes(), &never);
                assert_eq!(failure.unwrap_err().code, ErrorCode::PictureUnsupported);
            });
        }
    });
    let time = start.elapsed();
    assert!(time >= Duration::from_secs(8) && time < Duration::from_secs(12));
    assert_gone(folder.path());
}

#[test]
fn a_drawing_nobody_waits_for_any_more_ends_at_once() {
    let _alone = alone();
    let folder = tempfile::tempdir().unwrap();
    let stuck = stand_in(folder.path(), "printf R; exec sleep 60");
    let stop = AtomicBool::new(false);
    let mut stopped = Instant::now();
    thread::scope(|scope| {
        // One that is being drawn, and one that waits for its turn.
        for _ in 0..2 {
            scope.spawn(|| {
                let failure = draw_picture(&stuck, square(LOGO).as_bytes(), &stop);
                assert_eq!(failure.unwrap_err().code, ErrorCode::LookUpCancelled);
            });
        }
        let until = Instant::now() + Duration::from_secs(2);
        while !folder.path().join("id").exists() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(200));
        stopped = Instant::now();
        stop.store(true, Ordering::SeqCst);
    });
    // Well before its own limit would have ended it.
    assert!(stopped.elapsed() < Duration::from_millis(1500));
    let ids = fs::read_to_string(folder.path().join("id")).unwrap();
    assert_eq!(ids.lines().count(), 1);
    assert_gone(folder.path());
}

// Inside another sandbox it can't enter its own.
#[test]
fn it_draws_nothing_when_it_cannot_lock_itself_down() {
    let mut child = Command::new("/usr/bin/sandbox-exec")
        .args(["-p", "(version 1)(allow default)"])
        .arg(islnd())
        .args(["--draw-picture", "824", "824"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child
        .stdin
        .take()
        .unwrap()
        .write_all(square(LOGO).as_bytes());
    let output = child.wait_with_output().unwrap();
    assert_eq!((output.status.code(), output.stdout), (Some(1), Vec::new()));
}

// Anyone can start it like this, so it must do no more than draw.
#[test]
fn started_by_hand_it_refuses_all_but_a_picture_and_its_size() {
    let logo = square(LOGO).into_bytes();
    let long = vec![b' '; (1 << 20) + 1];
    let mut long_icns = b"icns".to_vec();
    long_icns.resize((10 << 20) + 1, 0);
    let cases: [(&[&str], &[u8]); 10] = [
        (&[], &logo),
        (&["824"], &logo),
        (&["824", "824", "/etc/hosts"], &logo),
        (&["1025", "824"], &logo),
        (&["0", "824"], &logo),
        (&["4294967295", "4294967295"], &logo),
        (&["-1", "x"], &logo),
        (&["824", "824"], b""),
        (&["824", "824"], &long),
        (&["1024", "1024"], &long_icns),
    ];
    for (args, input) in cases {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(islnd())
            .arg("--draw-picture")
            .args(args)
            .env("HOME", home.path())
            .env("ISLND_DATA", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(input);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(output.stdout, b"", "{args:?}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0, "{args:?}");
    }
}

// One test, so that nothing else draws or starts processes meanwhile.
#[test]
#[ignore = "draws for real and depends on time"]
fn real_files_are_drawn_or_refused_in_time_and_leave_nothing_behind() {
    let _alone = alone();
    let (address, seen) = server();
    let out = tempfile::tempdir().unwrap();
    let folder = env::var_os("ISLND_DRAWN").map_or(out.path().to_owned(), Into::into);
    let mut wrong = Vec::new();
    let mut slowest_after = Duration::ZERO;
    for (hostile, files) in [
        (false, plain()),
        (false, icos()),
        (false, icnses(out.path())),
        (false, bitmaps(out.path())),
        (true, hostile(&address)),
    ] {
        for (name, picture, expected) in files {
            fs::write(folder.join(name.replace(':', "-")), &picture).unwrap();
            let (drawn, time, used, left) = watched(picture);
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
            let in_time = time < Duration::from_millis(4200);
            if !(expected == Either || result == expected) || !in_time || !left.is_empty() {
                wrong.push(format!("{name}: {result:?}, {time:?}, left {left:?}"));
            }
            // Without this, seeing nothing left would prove nothing.
            if time > Duration::from_secs(2) && used < 4 {
                wrong.push(format!("{name}: saw only {used} processes"));
            }
            if hostile {
                let (after, time) = draw(square(LOGO).into());
                slowest_after = slowest_after.max(time);
                if after.map(|png| seen_in(&png)) != Ok((1024, 1024, WHITE, CLEAR)) {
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
