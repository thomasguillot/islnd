use std::cmp::Reverse;

use html5ever::{driver, tendril::TendrilSink};
use islnd_core::parse_name;
use scraper::{ElementRef, Html, HtmlTreeSink, Selector};
use url::{Host, Url};

const LARGE: u32 = 180;
const NAME_LIMIT: usize = 64;
const NAME_BYTE_LIMIT: usize = 240;
const PARSE_STEP: usize = 512;
const SEPARATORS: [&str; 3] = [" | ", " - ", " : "];

#[derive(Debug, Clone, Copy)]
enum Size {
    Pixels(u32),
    Scalable,
    Unknown,
}

pub(crate) struct Candidate {
    pub url: Url,
    size: Size,
}

impl Candidate {
    /// Lower is tried first: the large ones by size, then drawings, unknowns and the small ones.
    pub fn rank(&self) -> (u8, Reverse<u32>) {
        match self.size {
            Size::Pixels(pixels) if pixels >= LARGE => (0, Reverse(pixels)),
            Size::Scalable => (1, Reverse(0)),
            Size::Unknown => (2, Reverse(0)),
            Size::Pixels(pixels) => (3, Reverse(pixels)),
        }
    }
}

#[derive(Default)]
pub(crate) struct Page {
    pub name: Option<String>,
    pub manifest: Option<Url>,
    pub icons: Vec<Candidate>,
}

pub(crate) fn parse(html: &str, address: &Url, give_up: &dyn Fn() -> bool) -> Page {
    let document = document(html, give_up);
    let all = |selector: &str| {
        let selector = Selector::parse(selector).expect("a fixed selector");
        document.select(&selector).collect::<Vec<_>>()
    };
    let base = all("base[href]")
        .first()
        .and_then(|base| address.join(base.attr("href")?).ok())
        .unwrap_or_else(|| address.clone());

    let metas = all("meta");
    let meta = |wanted: &str| {
        metas.iter().find_map(|meta| {
            let key = meta.attr("property").or_else(|| meta.attr("name"))?;
            key.eq_ignore_ascii_case(wanted)
                .then(|| meta.attr("content").and_then(clean))?
        })
    };
    let name = meta("og:site_name")
        .or_else(|| meta("application-name"))
        .or_else(|| {
            // An image in the page can have a title of its own.
            let titles = all("title");
            let in_head = |title: &&ElementRef| {
                let parent = title.parent().and_then(ElementRef::wrap);
                parent.is_some_and(|parent| parent.value().name() == "head")
            };
            let title = titles.iter().find(in_head).or(titles.first()).copied();
            title.and_then(from_title)
        });

    let mut page = Page {
        name,
        ..Page::default()
    };
    for link in all("link[href]") {
        let Some(url) = link.attr("href").and_then(|href| base.join(href).ok()) else {
            continue;
        };
        let rel = link.attr("rel").unwrap_or_default().to_ascii_lowercase();
        let rel: Vec<_> = rel.split_ascii_whitespace().collect();
        let touch =
            rel.contains(&"apple-touch-icon") || rel.contains(&"apple-touch-icon-precomposed");
        if rel.contains(&"manifest") {
            page.manifest.get_or_insert(url);
        } else if touch || rel.contains(&"icon") {
            let size = size(link.attr("sizes"), link.attr("type"), &url);
            let size = match size {
                Size::Unknown if touch => Size::Pixels(LARGE),
                size => size,
            };
            page.icons.push(Candidate { url, size });
        }
    }
    page
}

// The parser slows down badly on deep nesting, so it is fed in pieces and can be left half way.
// What it has read by then still counts.
fn document(mut html: &str, give_up: &dyn Fn() -> bool) -> Html {
    let sink = HtmlTreeSink::new(Html::new_document());
    let mut parser = driver::parse_document(sink, Default::default());
    while !html.is_empty() && !give_up() {
        let (piece, rest) = html.split_at(html.floor_char_boundary(PARSE_STEP));
        parser.process(piece.into());
        html = rest;
    }
    parser.finish()
}

pub(crate) fn manifest_icons(json: &[u8], address: &Url) -> Vec<Candidate> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(icons) = manifest["icons"].as_array() else {
        return Vec::new();
    };
    icons
        .iter()
        .filter(|icon| {
            let purpose = icon["purpose"].as_str().unwrap_or("any");
            purpose.split_ascii_whitespace().any(|p| p != "monochrome")
        })
        .filter_map(|icon| {
            let url = address.join(icon["src"].as_str()?).ok()?;
            let size = size(icon["sizes"].as_str(), icon["type"].as_str(), &url);
            Some(Candidate { url, size })
        })
        .collect()
}

pub(crate) fn host_name(url: &Url) -> Option<String> {
    match url.host()? {
        Host::Domain(name) => {
            let name = name.strip_suffix('.').unwrap_or(name);
            clean(name.strip_prefix("www.").unwrap_or(name))
        }
        Host::Ipv4(ip) => Some(ip.to_string()),
        Host::Ipv6(_) => None,
    }
}

fn size(sizes: Option<&str>, kind: Option<&str>, url: &Url) -> Size {
    let sizes = sizes.unwrap_or_default().to_ascii_lowercase();
    let drawing = kind.is_some_and(|kind| kind.eq_ignore_ascii_case("image/svg+xml"))
        || url.path().to_ascii_lowercase().ends_with(".svg")
        || sizes.split_ascii_whitespace().any(|size| size == "any");
    if drawing {
        return Size::Scalable;
    }
    sizes
        .split_ascii_whitespace()
        .filter_map(|size| {
            let (width, height) = size.split_once('x')?;
            Some(width.parse::<u32>().ok()?.min(height.parse().ok()?))
        })
        .max()
        .map_or(Size::Unknown, Size::Pixels)
}

fn from_title(title: ElementRef) -> Option<String> {
    let text: String = title.text().collect();
    // Padded, so that a separator at either end still counts.
    let words: Vec<_> = text.split_whitespace().collect();
    let mut parts = vec![format!(" {} ", words.join(" "))];
    for separator in SEPARATORS {
        parts = parts
            .iter()
            .flat_map(|part| part.split(separator).map(str::to_owned))
            .collect();
    }
    parts
        .iter()
        .filter_map(|part| clean(part))
        .min_by_key(|name| name.chars().count())
}

// What a name may not hold is asked of parse_name, so the two can't drift apart.
fn clean(text: &str) -> Option<String> {
    let spaced: String = text
        .chars()
        .map(|c| match parse_name(&format!("a{c}a")) {
            Ok(_) => c,
            Err(_) => ' ',
        })
        .collect();
    let words: Vec<_> = spaced.split_whitespace().collect();
    let mut name = String::new();
    for c in words
        .join(" ")
        .trim_start_matches(['.', ' '])
        .chars()
        .take(NAME_LIMIT)
    {
        if name.len() + c.len_utf8() > NAME_BYTE_LIMIT {
            break;
        }
        name.push(c);
    }
    parse_name(&name).ok()
}
