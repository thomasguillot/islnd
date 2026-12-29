use std::{fs, process::Command};

use islnd_core::{IconPng, IconSet, pack_icns};

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

fn adler(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1, 0), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65521;
        (a, (b + a) % 65521)
    });
    b << 16 | a
}

fn chunk(png: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let body = [kind, data].concat();
    png.extend(&body);
    png.extend(crc(&body).to_be_bytes());
}

// An opaque gray square, stored uncompressed.
fn png(width: u32, height: u32) -> Vec<u8> {
    let raw: Vec<u8> = (0..height)
        .flat_map(|_| std::iter::once(0).chain([128, 128, 128, 255].repeat(width as usize)))
        .collect();
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.chunks(65535);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        zlib.push(u8::from(i == last));
        let length = block.len() as u16;
        zlib.extend(length.to_le_bytes());
        zlib.extend((!length).to_le_bytes());
        zlib.extend(block);
    }
    zlib.extend(adler(&raw).to_be_bytes());
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn image(pixels: u32) -> IconPng {
    IconPng {
        pixels,
        png: png(pixels, pixels),
    }
}

fn all() -> Vec<IconPng> {
    [16, 32, 64, 128, 256, 512, 1024].map(image).into()
}

fn entries(icns: &[u8]) -> Vec<(String, u32)> {
    let number = |at: usize| u32::from_be_bytes(icns[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(number(4), icns.len());
    let mut at = 8;
    let mut found = Vec::new();
    while at < icns.len() {
        let kind = String::from_utf8(icns[at..at + 4].to_vec()).unwrap();
        let data = &icns[at + 8..at + number(at + 4)];
        assert_eq!(&data[1..4], b"PNG");
        found.push((kind, u32::from_be_bytes(data[16..20].try_into().unwrap())));
        at += number(at + 4);
    }
    found
}

fn named(entries: &[(&str, u32)]) -> Vec<(String, u32)> {
    entries.iter().map(|&(k, p)| (k.to_owned(), p)).collect()
}

// What iconutil reads back, by file name.
fn extracted(icns: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("icon.icns");
    let out = dir.path().join("out.iconset");
    fs::write(&file, icns).unwrap();
    let done = Command::new("/usr/bin/iconutil")
        .args(["--convert", "iconset", "--output"])
        .arg(&out)
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let mut names: Vec<_> = fs::read_dir(out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn iconset(points: &[(u32, bool)]) -> Vec<String> {
    let mut names: Vec<_> = points
        .iter()
        .map(|&(points, double)| {
            let scale = if double { "@2x" } else { "" };
            format!("icon_{points}x{points}{scale}.png")
        })
        .collect();
    names.sort();
    names
}

const SHARED: [(u32, bool); 8] = [
    (16, true),
    (32, true),
    (128, false),
    (128, true),
    (256, false),
    (256, true),
    (512, false),
    (512, true),
];

#[test]
fn the_classic_set_has_every_entry() {
    let icns = pack_icns(&all(), IconSet::Classic).unwrap();
    assert_eq!(
        entries(&icns),
        named(&[
            ("icp4", 16),
            ("icp5", 32),
            ("ic11", 32),
            ("ic12", 64),
            ("ic07", 128),
            ("ic13", 256),
            ("ic08", 256),
            ("ic14", 512),
            ("ic09", 512),
            ("ic10", 1024),
        ])
    );
    let mut expected = SHARED.to_vec();
    expected.extend([(16, false), (32, false)]);
    assert_eq!(extracted(&icns), iconset(&expected));
}

#[test]
fn the_default_set_leaves_out_the_small_1x_entries() {
    let icns = pack_icns(&all(), IconSet::Default).unwrap();
    assert_eq!(
        entries(&icns),
        named(&[
            ("ic11", 32),
            ("ic12", 64),
            ("ic07", 128),
            ("ic13", 256),
            ("ic08", 256),
            ("ic14", 512),
            ("ic09", 512),
            ("ic10", 1024),
        ])
    );
    assert_eq!(extracted(&icns), iconset(&SHARED));
}

#[test]
fn images_that_cant_go_in_an_icon_are_refused() {
    let wrong_size = vec![image(48)];
    let not_what_it_says = vec![IconPng {
        pixels: 128,
        png: png(64, 64),
    }];
    let not_square = vec![IconPng {
        pixels: 128,
        png: png(128, 64),
    }];
    let not_png = vec![IconPng {
        pixels: 128,
        png: b"GIF89a, and then enough bytes to be long".to_vec(),
    }];
    let cut_short = vec![IconPng {
        pixels: 128,
        png: png(128, 128)[..20].to_vec(),
    }];
    let twice = vec![image(128), image(128)];
    let bad = [
        wrong_size,
        not_what_it_says,
        not_square,
        not_png,
        cut_short,
        twice,
        Vec::new(),
    ];
    for images in bad {
        assert!(pack_icns(&images, IconSet::Classic).is_err());
    }
    assert!(pack_icns(&[image(16)], IconSet::Default).is_err());
}

#[test]
fn a_png_has_to_be_whole() {
    let whole = png(128, 128);
    let end = whole.len();
    let mut after = whole.clone();
    after.push(0);
    let mut no_data = whole[..33].to_vec();
    chunk(&mut no_data, b"IEND", &[]);
    let mut overlong = whole.clone();
    overlong[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
    for bytes in [
        whole[..end - 12].to_vec(),
        whole[..end - 1].to_vec(),
        whole[..40].to_vec(),
        after,
        no_data,
        overlong,
    ] {
        let images = [IconPng {
            pixels: 128,
            png: bytes,
        }];
        assert!(pack_icns(&images, IconSet::Classic).is_err());
    }
    let mut claims_more = whole;
    claims_more[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let images = [IconPng {
        pixels: 65536,
        png: claims_more,
    }];
    assert!(pack_icns(&images, IconSet::Classic).is_err());
}
