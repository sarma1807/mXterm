#[path = "../build_support/properties.rs"]
mod properties;

use properties::parse;

const GOOD: &str = "APP_COMPILE_NAME=my-term2\nAPP_DISPLAY_NAME=My Term = 2\n\
                    APP_VERSION=1.20.3\nAPP_VERSION_DATE=29-FEB-2028\nAPP_URL=https://example.org/me\nAPP_ID=org.example.Term\n";

#[test]
fn accepts_comments_spaces_and_windows_line_endings() {
    let text = format!("# note\r\n\r\n{}", GOOD.replace('=', " = ").replace('\n', "\r\n"));
    let values = parse(&text).unwrap();
    assert_eq!(values["APP_COMPILE_NAME"], "my-term2");
    assert_eq!(values["APP_VERSION_DATE"], "29-FEB-2028");
    assert_eq!(parse(GOOD).unwrap()["APP_DISPLAY_NAME"], "My Term = 2");
}

#[test]
fn accepts_capitals_after_the_first_letter() {
    let text = GOOD.replace("my-term2", "mXterm");
    assert_eq!(parse(&text).unwrap()["APP_COMPILE_NAME"], "mXterm");
}

#[test]
fn the_shipped_file_is_valid() {
    parse(include_str!("../app.properties")).unwrap();
}

#[test]
fn rejects_bad_values_and_names_the_key() {
    for (good, bad) in [
        ("my-term2", "My-Term"),
        ("my-term2", "my term"),
        ("my-term2", "../evil"),
        ("my-term2", "2term"),
        ("My Term = 2", ""),
        ("1.20.3", "1.20"),
        ("1.20.3", "1.02.3"),
        ("1.20.3", "1.2.3-beta"),
        ("1.20.3", "1..3"),
        ("29-FEB-2028", "29-FEB-2027"),
        ("29-FEB-2028", "31-APR-2028"),
        ("29-FEB-2028", "00-FEB-2028"),
        ("29-FEB-2028", "01-XXX-2028"),
        ("29-FEB-2028", "29-Feb-2028"),
        ("29-FEB-2028", "2028-02-29"),
        ("29-FEB-2028", "9-FEB-2028"),
        ("org.example.Term", "Term"),
        ("org.example.Term", "org..Term"),
        ("org.example.Term", "org.2example.Term"),
        ("org.example.Term", "../evil"),
        ("org.example.Term", "org.example/Term"),
        ("https://example.org/me", "http://example.org/me"),
        ("https://example.org/me", "https://"),
        ("https://example.org/me", "https://example.org/a b"),
    ] {
        let error = parse(&GOOD.replace(good, bad)).unwrap_err();
        assert!(error.contains("APP_"), "{bad:?} gave {error:?}");
    }
}

#[test]
fn rejects_missing_duplicate_and_unknown_keys() {
    let missing = GOOD.replace("APP_VERSION=1.20.3\n", "");
    assert_eq!(parse(&missing).unwrap_err(), "APP_VERSION is missing");
    assert!(parse(&format!("{GOOD}APP_VERSION=1.0.0")).unwrap_err().contains("twice"));
    assert!(parse(&format!("{GOOD}APP_COLOR=red")).unwrap_err().contains("unknown"));
    assert!(parse("nonsense").unwrap_err().contains("line 1"));
}
