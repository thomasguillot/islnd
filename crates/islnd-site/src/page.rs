use std::{borrow::Cow, cmp::Reverse, sync::Arc};

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use html5ever::{driver, tendril::TendrilSink};
use islnd_core::{NAME_BYTE_LIMIT, NAME_LIMIT, parse_name, readable_host};
use scraper::{ElementRef, Html, HtmlTreeSink, Selector};
use url::{Host, Url};

pub(crate) const LARGE: u32 = 180;
/// No icon is this large, so a size above it says nothing.
pub(crate) const PIXEL_LIMIT: u32 = 4096;
const ADDRESS_LIMIT: usize = 4096;
const CANDIDATE_LIMIT: usize = 100;
// Where a page may name its charset.
const PRESCAN_LIMIT: usize = 64 << 10;
const PARSE_STEP: usize = 512;
const SEPARATORS: [&str; 3] = [" | ", " - ", " : "];

#[derive(Debug, Clone, Copy)]
enum Size {
    Pixels(u32),
    Scalable,
    Unknown,
}

// The address stays as written until the icon is wanted: resolving every one against a long
// base takes far more memory than the page did.
pub(crate) struct Candidate {
    pub href: String,
    base: Arc<Url>,
    size: Size,
}

impl Candidate {
    fn new(href: &str, base: &Arc<Url>, size: Size) -> Option<Self> {
        let fits = is_data(href) || href.len() <= ADDRESS_LIMIT;
        fits.then(|| Self {
            href: href.to_owned(),
            base: base.clone(),
            size,
        })
    }

    pub fn url(&self) -> Option<Url> {
        resolve(&self.base, &self.href)
    }

    /// The size the page gives, which nothing has checked. 0 when it gives none.
    pub fn claim(&self) -> u32 {
        match self.size {
            Size::Pixels(pixels) => pixels,
            _ => 0,
        }
    }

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

fn is_data(href: &str) -> bool {
    let start = href.trim_start().get(..5);
    start.is_some_and(|start| start.eq_ignore_ascii_case("data:"))
}

// Data is held to the icon limit instead, when it is read.
fn resolve(base: &Url, href: &str) -> Option<Url> {
    if !is_data(href) && href.len() > ADDRESS_LIMIT {
        return None;
    }
    let url = base.join(href).ok()?;
    (url.scheme() == "data" || url.as_str().len() <= ADDRESS_LIMIT).then_some(url)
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
        .and_then(|base| resolve(address, base.attr("href")?))
        .filter(|base| base.scheme() != "data");
    let base = Arc::new(base.unwrap_or_else(|| address.clone()));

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
        let Some(href) = link.attr("href") else {
            continue;
        };
        let rel = link.attr("rel").unwrap_or_default().to_ascii_lowercase();
        let rel: Vec<_> = rel.split_ascii_whitespace().collect();
        let touch =
            rel.contains(&"apple-touch-icon") || rel.contains(&"apple-touch-icon-precomposed");
        if rel.contains(&"manifest") {
            page.manifest = page.manifest.or_else(|| resolve(&base, href));
        } else if (touch || rel.contains(&"icon")) && page.icons.len() < CANDIDATE_LIMIT {
            let size = size(link.attr("sizes"), link.attr("type"), href);
            let size = match size {
                Size::Unknown if touch => Size::Pixels(LARGE),
                size => size,
            };
            page.icons.extend(Candidate::new(href, &base, size));
        }
    }
    page
}

/// The header's charset counts first, then the page's own, then UTF-8.
pub(crate) fn decode<'a>(html: &'a [u8], content_type: Option<&str>) -> Cow<'a, str> {
    let header = content_type
        .and_then(charset)
        .and_then(|label| Encoding::for_label(label.as_bytes()));
    let encoding = header.or_else(|| meta_charset(html)).unwrap_or(UTF_8);
    encoding.decode(html).0
}

fn meta_charset(html: &[u8]) -> Option<&'static Encoding> {
    let start = &html[..html.len().min(PRESCAN_LIMIT)];
    let start = String::from_utf8_lossy(start).to_ascii_lowercase();
    let label = start.split("<meta").skip(1).find_map(|rest| {
        let tag = rest.split('>').next()?;
        // A description may talk about charsets without naming the page's.
        let declares = !tag.contains("content=") || tag.contains("http-equiv");
        declares.then(|| charset(tag))?
    })?;
    let encoding = Encoding::for_label(label.as_bytes())?;
    // A page that could be read this far is not in UTF-16.
    Some(if encoding == UTF_16LE || encoding == UTF_16BE {
        UTF_8
    } else {
        encoding
    })
}

fn charset(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let (_, rest) = lower.split_once("charset")?;
    let rest = rest.trim_start().strip_prefix('=')?;
    let label: String = rest
        .trim_start_matches([' ', '"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
        .collect();
    (!label.is_empty()).then_some(label)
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
    let base = Arc::new(address.clone());
    icons
        .iter()
        .filter(|icon| {
            let purpose = icon["purpose"].as_str().unwrap_or("any");
            purpose.split_ascii_whitespace().any(|p| p != "monochrome")
        })
        .filter_map(|icon| {
            let href = icon["src"].as_str()?;
            let size = size(icon["sizes"].as_str(), icon["type"].as_str(), href);
            Candidate::new(href, &base, size)
        })
        .take(CANDIDATE_LIMIT)
        .collect()
}

pub(crate) fn host_name(url: &Url) -> Option<String> {
    match url.host()? {
        Host::Domain(name) => {
            let name = name.strip_suffix('.').unwrap_or(name);
            clean(&readable_host(name.strip_prefix("www.").unwrap_or(name)))
        }
        Host::Ipv4(ip) => Some(ip.to_string()),
        Host::Ipv6(_) => None,
    }
}

fn size(sizes: Option<&str>, kind: Option<&str>, href: &str) -> Size {
    let sizes = sizes.unwrap_or_default().to_ascii_lowercase();
    let drawing = kind.is_some_and(|kind| kind.eq_ignore_ascii_case("image/svg+xml"))
        || href
            .split(['?', '#'])
            .next()
            .is_some_and(|path| path.to_ascii_lowercase().ends_with(".svg"))
        || sizes.split_ascii_whitespace().any(|size| size == "any");
    if drawing {
        return Size::Scalable;
    }
    sizes
        .split_ascii_whitespace()
        .filter_map(|size| {
            let (width, height) = size.split_once('x')?;
            let (width, height) = (width.parse::<u32>().ok()?, height.parse::<u32>().ok()?);
            (width.max(height) <= PIXEL_LIMIT).then_some(width.min(height))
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
    // Bytes that didn't fit the charset leave this mark.
    if text.contains(char::REPLACEMENT_CHARACTER) {
        return None;
    }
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
