//! What GitHub or latest.json says about a release, as pieces of plain text.

use std::collections::BTreeMap;

use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Note {
    pub version: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Block {
    pub kind: Kind,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Heading,
    Bullet,
    Paragraph,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub text: String,
    pub look: Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Plain,
    Strong,
    Code,
}

pub fn version_of(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// The notes of every version after `current` up to `offered`, the newest first. `own` is what
/// latest.json says about the one offered, for when GitHub's list doesn't have it.
pub fn since(
    current: &Version,
    offered: &Version,
    releases: &[Release],
    own: Option<&str>,
) -> Vec<Note> {
    let mut notes: BTreeMap<Version, Vec<Block>> = releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| Some((version_of(&release.tag_name)?, release)))
        .filter(|(version, _)| version > current && version <= offered)
        .map(|(version, release)| (version, blocks(release.body.as_deref().unwrap_or_default())))
        .collect();
    let newest = notes.entry(offered.clone()).or_default();
    if newest.is_empty() {
        *newest = blocks(own.unwrap_or_default());
    }
    notes
        .into_iter()
        .rev()
        .filter(|(_, blocks)| !blocks.is_empty())
        .map(|(version, blocks)| Note {
            version: version.to_string(),
            blocks,
        })
        .collect()
}

/// Leaves out what only matters before islnd is installed: how to install it, the macOS it
/// needs and the checksum of the download.
pub fn blocks(body: &str) -> Vec<Block> {
    let mut reader = Reader::default();
    for line in body.lines() {
        reader.read(line);
    }
    reader.end_paragraph();
    reader
        .found
        .into_iter()
        .map(|(kind, text)| Block {
            kind,
            parts: parts(&text),
        })
        .collect()
}

#[derive(Default)]
struct Reader {
    found: Vec<(Kind, String)>,
    paragraph: Vec<String>,
    is_installing: bool,
    is_in_bullet: bool,
}

impl Reader {
    fn read(&mut self, raw: &str) {
        let line = raw.trim();
        if let Some((level, text)) = heading(line) {
            return self.read_heading(level, text);
        }
        if self.is_installing {
            return;
        }
        if line.is_empty() {
            self.end_paragraph();
            self.is_in_bullet = false;
            return;
        }
        if is_noise(line) {
            return;
        }
        if let Some(text) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
            self.end_paragraph();
            self.found.push((Kind::Bullet, text.trim().to_owned()));
            self.is_in_bullet = true;
            return;
        }
        if self.is_in_bullet
            && raw.starts_with(char::is_whitespace)
            && let Some((_, bullet)) = self.found.last_mut()
        {
            bullet.push(' ');
            bullet.push_str(line);
            return;
        }
        self.is_in_bullet = false;
        self.paragraph.push(line.to_owned());
    }

    fn read_heading(&mut self, level: usize, text: &str) {
        self.end_paragraph();
        self.is_in_bullet = false;
        if level <= 2 {
            self.is_installing = text.to_lowercase().starts_with("install");
        }
        if !self.is_installing && !text.is_empty() {
            self.found.push((Kind::Heading, text.to_owned()));
        }
    }

    fn end_paragraph(&mut self) {
        if !self.paragraph.is_empty() {
            let text = self.paragraph.join(" ");
            self.found.push((Kind::Paragraph, text));
            self.paragraph.clear();
        }
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    let is_heading = level > 0 && (rest.is_empty() || rest.starts_with(' '));
    is_heading.then(|| (level, rest.trim()))
}

fn is_noise(line: &str) -> bool {
    let is_digest = line
        .strip_prefix('`')
        .and_then(|line| line.strip_suffix('`'))
        .is_some_and(|hex| hex.len() >= 32 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    is_digest
        || line.starts_with("**Requires macOS")
        || line.to_lowercase().starts_with("**dmg sha-256**")
}

/// Bold and code keep their look. Of a link only the words are left, as nothing here opens one.
fn parts(text: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let marked = between(rest, "**", "**")
            .map(|(inner, after)| (Look::Strong, words(inner), after))
            .or_else(|| {
                between(rest, "`", "`").map(|(inner, after)| (Look::Code, inner.into(), after))
            });
        if let Some((look, text, after)) = marked {
            push(&mut parts, Look::Plain, std::mem::take(&mut plain));
            push(&mut parts, look, text);
            rest = after;
        } else if let Some((name, after)) = link(rest) {
            plain.push_str(name);
            rest = after;
        } else {
            plain.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    push(&mut parts, Look::Plain, plain);
    parts
}

fn words(text: &str) -> String {
    parts(text).into_iter().map(|part| part.text).collect()
}

fn push(parts: &mut Vec<Part>, look: Look, text: String) {
    if !text.is_empty() {
        parts.push(Part { text, look });
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<(&'a str, &'a str)> {
    let (inner, after) = text.strip_prefix(start)?.split_once(end)?;
    (!inner.is_empty()).then_some((inner, after))
}

fn link(text: &str) -> Option<(&str, &str)> {
    let (name, after) = between(text, "[", "](")?;
    let (_, after) = after.split_once(')')?;
    (!name.contains(']')).then_some((name, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> Vec<(Kind, String)> {
        let text = |block: Block| block.parts.into_iter().map(|part| part.text).collect();
        blocks(body)
            .into_iter()
            .map(|block| (block.kind, text(block)))
            .collect()
    }

    fn release(tag: &str, body: &str) -> Release {
        Release {
            tag_name: tag.to_owned(),
            body: Some(body.to_owned()),
            draft: false,
            prerelease: false,
        }
    }

    fn notes(current: &str, offered: &str, releases: &[Release], own: Option<&str>) -> Vec<String> {
        let version = |text| Version::parse(text).unwrap();
        since(&version(current), &version(offered), releases, own)
            .into_iter()
            .map(|note| {
                let texts = note.blocks.iter().flat_map(|block| &block.parts);
                let text: String = texts.map(|part| part.text.as_str()).collect();
                format!("{}: {text}", note.version)
            })
            .collect()
    }

    #[test]
    fn headings_bullets_and_wrapped_lines_are_told_apart() {
        let body = "One line\r\nand more.\r\n\r\n## What's new\n\n- A bullet that\n  wraps\n* Another\nNot a bullet\n\n#hashtag";
        assert_eq!(
            read(body),
            [
                (Kind::Paragraph, "One line and more.".into()),
                (Kind::Heading, "What's new".into()),
                (Kind::Bullet, "A bullet that wraps".into()),
                (Kind::Bullet, "Another".into()),
                (Kind::Paragraph, "Not a bullet".into()),
                (Kind::Paragraph, "#hashtag".into()),
            ]
        );
    }

    #[test]
    fn what_only_matters_before_installing_is_left_out() {
        let digest = "22c32bf146a71783ce3623d6137bc4ed99d4afe5b8697627e14157cd0299a709";
        let body = format!(
            "- A change.\n\n## Install (unsigned app)\n\n1. Open it.\n\n### A step\n\nMore.\n\n## After\n\nKept.\n\n**Requires macOS 13 (Ventura) or later \u{b7} Apple silicon**.\n\n**DMG SHA-256**\n`{digest}`\n"
        );
        assert_eq!(
            read(&body),
            [
                (Kind::Bullet, "A change.".into()),
                (Kind::Heading, "After".into()),
                (Kind::Paragraph, "Kept.".into()),
            ]
        );
    }

    #[test]
    fn bold_and_code_keep_their_look_and_a_link_only_its_words() {
        let found = blocks(
            "- **Tabs.** Press `Command-T`, see [the **help**](https://example.com/a) <b>x</b> 2 * 3",
        );
        let part = |text: &str, look| Part {
            text: text.into(),
            look,
        };
        assert_eq!(
            found[0].parts,
            [
                part("Tabs.", Look::Strong),
                part(" Press ", Look::Plain),
                part("Command-T", Look::Code),
                part(", see the **help** <b>x</b> 2 * 3", Look::Plain),
            ]
        );
    }

    #[test]
    fn marks_that_are_never_closed_stay_as_they_are() {
        for text in [
            "**open", "a `b", "[a](b", "[a] (b)", "****", "``", "\u{e9}**",
        ] {
            assert_eq!(read(text), [(Kind::Paragraph, text.into())]);
        }
    }

    #[test]
    fn every_newer_version_is_told_about_with_the_newest_first() {
        let releases = [
            release("v1.9.0", "Nine"),
            release("v1.10.0", "Ten"),
            release("v1.0.0", "Installed"),
            release("v0.9.0", "Old"),
            release("v2.0.0", "Not offered yet"),
            release("nightly", "No version"),
        ];
        let found = notes("1.0.0", "1.10.0", &releases, Some("Own"));
        assert_eq!(found, ["1.10.0: Ten", "1.9.0: Nine"]);
    }

    #[test]
    fn drafts_and_prereleases_are_left_out() {
        let releases = [
            Release {
                draft: true,
                ..release("v1.3.0", "Draft")
            },
            Release {
                prerelease: true,
                ..release("v1.2.0", "Prerelease")
            },
            release("v1.1.0", "Real"),
        ];
        let found = notes("1.0.0", "1.3.0", &releases, None);
        assert_eq!(found, ["1.1.0: Real"]);
    }

    #[test]
    fn latest_json_speaks_for_the_version_github_has_no_notes_of() {
        assert_eq!(notes("1.0.0", "1.2.0", &[], Some("Own")), ["1.2.0: Own"]);
        let releases = [release("v1.2.0", ""), release("v1.1.0", "Before")];
        let found = notes("1.0.0", "1.2.0", &releases, Some("Own"));
        assert_eq!(found, ["1.2.0: Own", "1.1.0: Before"]);
        assert!(notes("1.0.0", "1.2.0", &[], None).is_empty());
    }
}
