use islnd_core::readable_host;
use url::Url;

mod cases;

use cases::cases;

#[test]
fn a_host_in_one_script_is_readable() {
    for case in cases("readable") {
        let ascii = case[0].as_str().unwrap();
        assert_eq!(readable_host(ascii), case[1].as_str().unwrap());
    }
}

#[test]
fn a_host_that_could_mislead_stays_in_punycode() {
    for case in cases("punycode") {
        let lookalike = case.as_str().unwrap();
        let url = Url::parse(&format!("https://{lookalike}")).unwrap();
        let ascii = url.host_str().unwrap();
        assert!(ascii.contains("xn--"), "{lookalike}");
        assert_eq!(readable_host(ascii), ascii);
    }
}
