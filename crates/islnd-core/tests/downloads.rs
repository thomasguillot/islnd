use std::{fs, os::unix::fs::symlink, path::Path};

use islnd_core::free_name;

fn name_in(folder: &Path, suggested: &str) -> String {
    let path = free_name(folder, suggested, &[]);
    assert_eq!(path.parent(), Some(folder));
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

fn name_with(existing: &[&str], suggested: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    for name in existing {
        fs::write(folder.path().join(name), "").unwrap();
    }
    name_in(folder.path(), suggested)
}

#[test]
fn a_free_name_is_used_as_it_is() {
    assert_eq!(name_with(&[], "report.pdf"), "report.pdf");
}

#[test]
fn a_taken_name_gets_the_next_number() {
    assert_eq!(name_with(&["a.txt"], "a.txt"), "a 2.txt");
    assert_eq!(name_with(&["a.txt", "a 2.txt"], "a.txt"), "a 3.txt");
    assert_eq!(name_with(&["notes"], "notes"), "notes 2");
}

#[test]
fn compound_extensions_stay_together() {
    assert_eq!(name_with(&["a.tar.gz"], "a.tar.gz"), "a 2.tar.gz");
    assert_eq!(name_with(&["a.TAR.XZ"], "a.TAR.XZ"), "a 2.TAR.XZ");
    assert_eq!(name_with(&["v1.2.zip"], "v1.2.zip"), "v1.2 2.zip");
}

#[test]
fn a_dot_followed_by_words_is_not_an_extension() {
    assert_eq!(
        name_with(&["Dr. Jones notes"], "Dr. Jones notes"),
        "Dr. Jones notes 2"
    );
}

#[test]
fn paths_are_stripped() {
    assert_eq!(name_with(&[], "../../etc/passwd"), "passwd");
    assert_eq!(name_with(&[], "/etc/passwd"), "passwd");
    assert_eq!(name_with(&[], "..\\..\\evil.exe"), "evil.exe");
    assert_eq!(name_with(&[], "a/b\\c.txt"), "c.txt");
}

#[test]
fn hidden_and_unreadable_characters_are_removed() {
    assert_eq!(name_with(&[], "..profile"), "profile");
    assert_eq!(name_with(&[], " . .profile "), "profile");
    assert_eq!(name_with(&[], "a\0b\nc\u{7f}.txt"), "abc.txt");
    assert_eq!(name_with(&[], "\u{1}.hidden"), "hidden");
    assert_eq!(
        name_with(
            &[],
            "a\u{61c}\u{200e}\u{200f}\u{2028}\u{202e}\u{2066}\u{2069}fdp.exe"
        ),
        "afdp.exe"
    );
}

#[test]
fn an_empty_name_becomes_download() {
    for suggested in ["", ".", "..", "/", "a/", "\u{202e}", "   "] {
        assert_eq!(name_with(&[], suggested), "download", "{suggested:?}");
    }
    assert_eq!(name_with(&["download"], ""), "download 2");
}

#[test]
fn a_long_name_is_shortened_and_keeps_its_extension() {
    let long = format!("{}.tar.gz", "a".repeat(400));
    assert_eq!(name_with(&[], &long), format!("{}.tar.gz", "a".repeat(248)));
    let first = format!("{}.tar.gz", "a".repeat(248));
    assert_eq!(
        name_with(&[&first], &long),
        format!("{} 2.tar.gz", "a".repeat(246))
    );
}

#[test]
fn a_long_name_is_cut_between_characters() {
    let folder = tempfile::tempdir().unwrap();
    let long = format!("{}.txt", "é".repeat(200));
    let first = name_in(folder.path(), &long);
    assert_eq!(first, format!("{}.txt", "é".repeat(125)));
    fs::write(folder.path().join(&first), "").unwrap();
    let second = name_in(folder.path(), &long);
    assert_eq!(second, format!("{} 2.txt", "é".repeat(124)));
    fs::write(folder.path().join(&second), "").unwrap();
}

#[test]
fn an_extension_too_long_to_keep_is_shortened_too() {
    let folder = tempfile::tempdir().unwrap();
    let long = format!("a.{}", "b".repeat(300));
    let name = name_in(folder.path(), &long);
    assert_eq!(name.len(), 255);
    fs::write(folder.path().join(&name), "").unwrap();
    assert_eq!(name_in(folder.path(), &long).len(), 255);
}

#[test]
fn folders_and_broken_links_are_taken() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("a")).unwrap();
    symlink(folder.path().join("nowhere"), folder.path().join("b")).unwrap();
    assert_eq!(name_in(folder.path(), "a"), "a 2");
    assert_eq!(name_in(folder.path(), "b"), "b 2");
}

#[test]
fn letter_case_does_not_make_a_name_free() {
    assert_eq!(name_with(&["Report.PDF"], "report.pdf"), "report 2.pdf");
    assert_eq!(name_with(&["ÉTÉ", "été 2"], "été"), "été 3");
}

#[test]
fn a_missing_folder_leaves_the_name_free() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(name_in(&folder.path().join("gone"), "a.txt"), "a.txt");
}

fn name_while_downloading(downloading: &[&str], suggested: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    let taken: Vec<_> = downloading.iter().map(|n| folder.path().join(n)).collect();
    let path = free_name(folder.path(), suggested, &taken);
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

#[test]
fn downloads_in_progress_are_taken() {
    assert_eq!(name_while_downloading(&["a.txt"], "a.txt"), "a 2.txt");
    assert_eq!(
        name_while_downloading(&["a.txt", "a 2.txt"], "a.txt"),
        "a 3.txt"
    );
    assert_eq!(name_while_downloading(&["b.txt"], "a.txt"), "a.txt");
}

#[test]
fn downloads_in_progress_are_compared_as_macos_does() {
    assert_eq!(name_while_downloading(&["A.TXT"], "a.txt"), "a 2.txt");
    assert_eq!(
        name_while_downloading(&["\u{c9}t\u{e9}"], "e\u{301}te\u{301}"),
        "e\u{301}te\u{301} 2"
    );
}

#[test]
fn an_invisible_name_becomes_download() {
    for suggested in [
        "\u{200b}",
        "\u{3164} \u{2800}",
        "\u{200b}.\u{200b}",
        "\u{feff}.",
    ] {
        assert_eq!(name_with(&[], suggested), "download", "{suggested:?}");
    }
    assert_eq!(name_with(&[], "\u{200b}.pdf"), "download.pdf");
    assert_eq!(name_with(&[], ".\u{200b}.tar.gz"), "download.tar.gz");
    assert_eq!(
        name_with(&["download.pdf"], "\u{200b}.pdf"),
        "download 2.pdf"
    );
    let padded = format!("{}a.pdf", "\u{200b}".repeat(100));
    assert_eq!(name_with(&[], &padded), "download.pdf");
}

#[test]
fn joined_emoji_are_kept() {
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    assert_eq!(name_with(&[], family), family);
    let png = format!("{family}.png");
    assert_eq!(name_with(&[], &png), png);
}
