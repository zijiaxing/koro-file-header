//! Moment-compatible date formatting with an explicit UTC offset.
//!
//! WASI exposes no local timezone database, so the plugin formats timestamps
//! in UTC plus `koroFileHeader.timezoneOffsetMinutes` (default UTC+8, Beijing
//! time).

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn pad(n: i64, width: usize) -> String {
    let neg = n < 0;
    let digits = n.abs().to_string();
    let mut res = if neg { "-".to_string() } else { String::new() };
    for _ in digits.len()..width {
        res.push('0');
    }
    res.push_str(&digits);
    res
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const TOKENS: [&str; 27] = [
    "YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "D", "dddd", "ddd", "dd", "d", "HH", "H", "hh",
    "h", "mm", "m", "ss", "s", "SSS", "ZZ", "Z", "X", "x", "A", "a",
];

fn token_value(
    token: &str,
    secs: i64,
    offset_minutes: i64,
    year: i64,
    month: u32,
    day: u32,
    weekday: usize,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<String> {
    let value = match token {
        "YYYY" => pad(year, 4),
        "YY" => pad(year.rem_euclid(100), 2),
        "MMMM" => MONTHS[(month - 1) as usize].to_string(),
        "MMM" => MONTHS[(month - 1) as usize][..3].to_string(),
        "MM" => pad(month as i64, 2),
        "M" => month.to_string(),
        "DD" => pad(day as i64, 2),
        "D" => day.to_string(),
        "dddd" => WEEKDAYS[weekday].to_string(),
        "ddd" => WEEKDAYS[weekday][..3].to_string(),
        "dd" => WEEKDAYS[weekday][..2].to_string(),
        "d" => weekday.to_string(),
        "HH" => pad(hour, 2),
        "H" => hour.to_string(),
        "hh" => {
            let h = hour % 12;
            pad(if h == 0 { 12 } else { h }, 2)
        }
        "h" => {
            let h = hour % 12;
            (if h == 0 { 12 } else { h }).to_string()
        }
        "mm" => pad(minute, 2),
        "m" => minute.to_string(),
        "ss" => pad(second, 2),
        "s" => second.to_string(),
        "SSS" => "000".to_string(),
        "A" => if hour < 12 { "AM" } else { "PM" }.to_string(),
        "a" => if hour < 12 { "am" } else { "pm" }.to_string(),
        "Z" => {
            let sign = if offset_minutes < 0 { '-' } else { '+' };
            let abs = offset_minutes.abs();
            format!("{}{}{}", sign, pad(abs / 60, 2), pad(abs % 60, 2))
        }
        "ZZ" => {
            let sign = if offset_minutes < 0 { '-' } else { '+' };
            let abs = offset_minutes.abs();
            format!("{}{}:{}", sign, pad(abs / 60, 2), pad(abs % 60, 2))
        }
        "X" => secs.to_string(),
        "x" => format!("{}000", secs),
        _ => return None,
    };
    Some(value)
}

pub fn format_timestamp(unix_secs: i64, offset_minutes: i64, format: &str) -> String {
    let shifted = unix_secs + offset_minutes * 60;
    let days = shifted.div_euclid(86_400);
    let secs_of_day = shifted.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday = (days + 4).rem_euclid(7) as usize;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    let mut out = String::new();
    let mut chars = format.chars().peekable();
    let mut literal = String::new();
    while let Some(ch) = chars.next() {
        if ch == '[' {
            out.push_str(&literal);
            literal.clear();
            for c in chars.by_ref() {
                if c == ']' {
                    break;
                }
                out.push(c);
            }
            continue;
        }
        if ch == '\\' {
            out.push_str(&literal);
            literal.clear();
            if let Some(c) = chars.next() {
                out.push(c);
            }
            continue;
        }
        let mut matched = false;
        let rest: String = std::iter::once(ch).chain(chars.clone()).collect();
        for token in TOKENS {
            if rest.starts_with(token) {
                if let Some(v) = token_value(
                    token,
                    unix_secs,
                    offset_minutes,
                    year,
                    month,
                    day,
                    weekday,
                    hour,
                    minute,
                    second,
                ) {
                    out.push_str(&literal);
                    literal.clear();
                    out.push_str(&v);
                    for _ in 1..token.chars().count() {
                        chars.next();
                    }
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            literal.push(ch);
        }
    }
    out.push_str(&literal);
    out
}

pub fn format_now(unix_secs: i64, offset_minutes: i64, format: &str) -> String {
    format_timestamp(unix_secs, offset_minutes, format)
}
