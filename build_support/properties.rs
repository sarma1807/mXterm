//! Parser and validation for `app.properties`, shared by `build.rs` and tests.

use std::collections::BTreeMap;

pub const KEYS: [&str; 6] = [
    "APP_COMPILE_NAME",
    "APP_DISPLAY_NAME",
    "APP_VERSION",
    "APP_VERSION_DATE",
    "APP_URL",
    "APP_ID",
];

const MONTHS: [&str; 12] =
    ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

/// Parses and validates the file, returning exactly the entries in [`KEYS`].
pub fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let (key, value) =
            line.split_once('=').ok_or_else(|| format!("line {number}: expected KEY=value"))?;
        let (key, value) = (key.trim(), value.trim());
        if !KEYS.contains(&key) {
            return Err(format!("line {number}: unknown key {key}"));
        }
        validate(key, value).map_err(|why| format!("line {number}: {key} {why}"))?;
        if values.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(format!("line {number}: {key} is set twice"));
        }
    }
    match KEYS.iter().find(|key| !values.contains_key(**key)) {
        Some(missing) => Err(format!("{missing} is missing")),
        None => Ok(values),
    }
}

fn validate(key: &str, value: &str) -> Result<(), &'static str> {
    let (valid, why) = match key {
        "APP_COMPILE_NAME" => (
            is_compile_name(value),
            "must start with a lowercase letter and use only letters, digits and hyphens",
        ),
        "APP_DISPLAY_NAME" => (
            !value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control),
            "must be 1 to 64 bytes of printable text",
        ),
        "APP_VERSION" => (is_version(value), "must look like 1.2.3"),
        "APP_ID" => (
            is_app_id(value),
            "must look like com.example.App: parts of letters, digits and underscores, \
             separated by dots and not starting with a digit",
        ),
        "APP_URL" => (is_url(value), "must be an https:// address without spaces"),
        _ => (is_date(value), "must be a real date written DD-MON-YYYY, such as 05-JAN-2026"),
    };
    if valid { Ok(()) } else { Err(why) }
}

fn is_compile_name(value: &str) -> bool {
    value.len() <= 64
        && value.starts_with(|c: char| c.is_ascii_lowercase())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_version(value: &str) -> bool {
    let is_number = |part: &str| {
        part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u32>().is_ok()
            && (part == "0" || !part.starts_with('0'))
    };
    value.split('.').count() == 3 && value.split('.').all(is_number)
}

/// The strictest common form accepted by D-Bus, GTK and desktop files.
fn is_app_id(value: &str) -> bool {
    let is_part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    value.len() <= 128 && value.contains('.') && value.split('.').all(is_part)
}

fn is_url(value: &str) -> bool {
    value.len() <= 200
        && value.strip_prefix("https://").is_some_and(|rest| !rest.is_empty())
        && value.chars().all(|c| c.is_ascii_graphic())
}

fn is_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let [day, month, year] = parts[..] else { return false };
    let number = |text: &str, length: usize| {
        let shaped = text.len() == length && text.bytes().all(|b| b.is_ascii_digit());
        if shaped { text.parse::<u32>().unwrap_or(0) } else { 0 }
    };
    let (day, year) = (number(day, 2), number(year, 4));
    let month = MONTHS.iter().position(|name| *name == month).map_or(0, |index| index + 1);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    year > 0 && (1..=days).contains(&day)
}
