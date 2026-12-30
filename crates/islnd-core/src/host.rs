pub fn readable_host(host: &str) -> String {
    let (readable, valid) = idna::domain_to_unicode(host);
    let mut scripts = readable
        .chars()
        .filter(|c| !matches!(c, '0'..='9' | '-' | '.'))
        .map(script);
    let first = scripts.next().flatten();
    if valid.is_ok() && first.is_some() && scripts.all(|script| script == first) {
        readable
    } else {
        host.to_owned()
    }
}

#[derive(PartialEq)]
enum Script {
    Latin,
    Greek,
    Cyrillic,
    Devanagari,
    Thai,
    EastAsian,
    Korean,
}

// Letters outside these ranges, and Latin ones that pass for others, keep a host in punycode. So
// do scripts written from right to left, where the end of a host isn't where it is looked for.
fn script(c: char) -> Option<Script> {
    Some(match c {
        'ı' | 'ĸ' | 'ŋ' | 'ſ' => return None,
        'a'..='z' | '\u{DF}'..='\u{F6}' | '\u{F8}'..='\u{17F}' => Script::Latin,
        '\u{386}'..='\u{3CE}' => Script::Greek,
        '\u{400}'..='\u{45F}' | '\u{490}'..='\u{4FF}' => Script::Cyrillic,
        '\u{904}'..='\u{939}' | '\u{93E}'..='\u{94D}' => Script::Devanagari,
        '\u{E01}'..='\u{E3A}' | '\u{E40}'..='\u{E4E}' => Script::Thai,
        '々' | '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー' => Script::EastAsian,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' => Script::EastAsian,
        '\u{AC00}'..='\u{D7A3}' => Script::Korean,
        _ => return None,
    })
}
