//! The values `gui number`, `gui date` and `gui color` hold, read from
//! whatever a flag, a hook or a `gui debug` event gives them.
//!
//! - A number is an int when every number its flags gave was one, else a
//!   float, kept within `--min` and `--max`.
//! - A date is a Nushell date. One picked in the window is local midnight
//!   on that day, as `'2026-12-03' | into datetime` gives.
//! - A color is `#rrggbb`, or `#rrggbbaa` when it isn't opaque, in lowercase.
//!
//! Each is `null` while empty.

use chrono::{Datelike as _, Local, NaiveDate, TimeZone as _};
use nu_protocol::{Span, Value};

use super::session::slider_value;
use super::widget::NumberOptions;

/// `value` as `gui number` holds it.
///
/// # Arguments
///
/// * `value` - a number, its text, or `null`
/// * `opts` - the widget's range and whether it holds ints
///
/// # Returns
///
/// The number within the range, as an int or float, or `null` for `null`,
/// empty text or anything that isn't a number.
pub fn number(value: &Value, opts: &NumberOptions) -> Value {
    let n = match value {
        Value::Int { val, .. } => Some(*val as f64),
        Value::Float { val, .. } => Some(*val),
        Value::String { val, .. } => val.trim().parse::<f64>().ok(),
        _ => None,
    };
    match n.filter(|n| n.is_finite()) {
        Some(n) => slider_value(clamp(n, opts.min, opts.max), opts.ints),
        None => Value::nothing(Span::unknown()),
    }
}

/// `n` kept within whichever of `min` and `max` are given.
pub fn clamp(n: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    let n = min.map_or(n, |min| n.max(min));
    max.map_or(n, |max| n.min(max))
}

/// `value` as `gui date` holds it.
///
/// # Arguments
///
/// * `value` - a date, `YYYY-MM-DD` or RFC 3339 text, or `null`
///
/// # Returns
///
/// The date, `null` for `null` or empty text, and `None` for anything else.
pub fn date(value: &Value) -> Option<Value> {
    let span = Span::unknown();
    match value {
        Value::Date { val, .. } => Some(Value::date(*val, span)),
        Value::Nothing { .. } => Some(Value::nothing(span)),
        Value::String { val, .. } if val.trim().is_empty() => Some(Value::nothing(span)),
        Value::String { val, .. } => {
            let text = val.trim();
            if let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
                return local_midnight(day.year(), day.month(), day.day());
            }
            chrono::DateTime::parse_from_rfc3339(text)
                .ok()
                .map(|d| Value::date(d, span))
        }
        _ => None,
    }
}

/// The day a date falls on where it was written: in its own offset, so a
/// date read in another time zone shows the day it names.
///
/// # Returns
///
/// `(year, month, day)`, or `None` when `value` isn't a date.
pub fn day_of(value: &Value) -> Option<(i32, u32, u32)> {
    let Value::Date { val, .. } = value else {
        return None;
    };
    let day = val.date_naive();
    Some((day.year(), day.month(), day.day()))
}

/// Local midnight on a day, the date a date picker's day stands for.
///
/// # Returns
///
/// The date, or `None` when the day doesn't exist. Where midnight is
/// skipped for daylight saving, the first moment of the day.
pub fn local_midnight(year: i32, month: u32, day: u32) -> Option<Value> {
    let start = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(0, 0, 0)?;
    let local = Local.from_local_datetime(&start).earliest().or_else(|| {
        // Midnight fell in a gap; an hour later is on the same day.
        Local
            .from_local_datetime(&(start + chrono::Duration::hours(1)))
            .earliest()
    })?;
    Some(Value::date(local.fixed_offset(), Span::unknown()))
}

/// `value` as `gui color` holds it.
///
/// # Arguments
///
/// * `value` - `#rgb`, `#rrggbb` or `#rrggbbaa` text in any case, or `null`
///
/// # Returns
///
/// The color, `null` for `null` or empty text, and `None` for anything else.
pub fn color(value: &Value) -> Option<Value> {
    let span = Span::unknown();
    match value {
        Value::Nothing { .. } => Some(Value::nothing(span)),
        Value::String { val, .. } if val.trim().is_empty() => Some(Value::nothing(span)),
        Value::String { val, .. } => hex(val).map(|hex| Value::string(hex, span)),
        _ => None,
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa` as lowercase `#rrggbb`, with `aa` kept
/// only when the color isn't opaque.
pub fn hex(text: &str) -> Option<String> {
    let digits = text.trim().strip_prefix('#')?.to_ascii_lowercase();
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let full = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 => digits,
        8 if digits.ends_with("ff") => digits[..6].to_string(),
        8 => digits,
        _ => return None,
    };
    Some(format!("#{full}"))
}

/// What a color's `--value` takes, for errors.
pub const COLOR_HELP: &str = "use '#rrggbb', '#rrggbbaa' or '#rgb'";

/// What a date's `--value` takes, for errors.
pub const DATE_HELP: &str = "use a date, such as 2026-12-03 or (date now)";

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(min: Option<f64>, max: Option<f64>, ints: bool) -> NumberOptions {
        NumberOptions {
            min,
            max,
            step: 1.0,
            value: None,
            ints,
            placeholder: None,
            label: None,
        }
    }

    #[test]
    fn numbers_keep_to_their_range_and_kind() {
        let ints = opts(Some(0.0), Some(10.0), true);
        assert_eq!(number(&Value::test_int(4), &ints), Value::test_int(4));
        assert_eq!(
            number(&Value::test_string(" 12 "), &ints),
            Value::test_int(10)
        );
        assert_eq!(number(&Value::test_float(-3.5), &ints), Value::test_int(0));
        let floats = opts(None, None, false);
        assert_eq!(
            number(&Value::test_string("2.5"), &floats),
            Value::test_float(2.5)
        );
        for empty in ["", "-", ".", "abc"] {
            assert!(
                number(&Value::test_string(empty), &floats).is_nothing(),
                "{empty}"
            );
        }
    }

    #[test]
    fn a_date_shows_the_day_it_names_in_its_own_offset() {
        let late =
            chrono::DateTime::parse_from_rfc3339("2026-12-03T23:30:00-06:00").expect("valid date");
        assert_eq!(day_of(&Value::test_date(late)), Some((2026, 12, 3)));
        let early =
            chrono::DateTime::parse_from_rfc3339("2026-12-03T00:30:00+09:00").expect("valid date");
        assert_eq!(day_of(&Value::test_date(early)), Some((2026, 12, 3)));
    }

    #[test]
    fn a_written_day_is_local_midnight_on_it() {
        let picked = date(&Value::test_string("2026-12-03")).expect("a date");
        assert_eq!(day_of(&picked), Some((2026, 12, 3)));
        assert_eq!(Some(picked), local_midnight(2026, 12, 3));
        assert_eq!(date(&Value::test_string("")), Some(Value::test_nothing()));
        assert_eq!(date(&Value::test_string("Dec 3")), None);
        assert_eq!(local_midnight(2026, 2, 30), None);
    }

    #[test]
    fn colors_read_back_in_one_spelling() {
        assert_eq!(hex("#1E66F5").as_deref(), Some("#1e66f5"));
        assert_eq!(hex("#abc").as_deref(), Some("#aabbcc"));
        assert_eq!(hex("#1e66f5FF").as_deref(), Some("#1e66f5"));
        assert_eq!(hex("#1e66f580").as_deref(), Some("#1e66f580"));
        for bad in ["1e66f5", "#12345", "#12345g", "red"] {
            assert_eq!(hex(bad), None, "{bad}");
        }
        assert_eq!(color(&Value::test_nothing()), Some(Value::test_nothing()));
        assert_eq!(color(&Value::test_int(3)), None);
    }
}
