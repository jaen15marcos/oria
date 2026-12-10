//! Pay ranges (spec 7.4): from a board's structured fields when they are in Canadian dollars
//! a year, otherwise from the description's text ("$120,000 - $150,000", "$120K to $150K").
//! Hourly figures and US dollars are left out.

use crate::Pay;

pub const PAY_MIN: u64 = 20_000;
pub const PAY_MAX: u64 = 1_000_000;

/// A yearly range, if both ends are plausible yearly salaries (ends in either order).
pub fn yearly(a: u64, b: u64) -> Option<Pay> {
    let (min, max) = if a <= b { (a, b) } else { (b, a) };
    if min < PAY_MIN || max > PAY_MAX {
        return None;
    }
    Some(Pay {
        min: u32::try_from(min).ok()?,
        max: u32::try_from(max).ok()?,
    })
}

/// An amount starting at byte `at` (just after a `$`): digits with commas, an optional
/// decimal part and an optional `k`. Answers the value and where it ends.
fn amount(text: &str, at: usize) -> Option<(u64, usize)> {
    let bytes = text.as_bytes();
    let mut end = at;
    let mut digits = String::new();
    while end < bytes.len()
        && (bytes[end].is_ascii_digit() || (bytes[end] == b',' && !digits.is_empty()))
    {
        if bytes[end] != b',' {
            digits.push(bytes[end] as char);
        }
        end += 1;
    }
    if digits.is_empty() {
        return None;
    }
    let mut value: f64 = digits.parse().ok()?;
    if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
        end += 1;
        let start = end;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        value += format!("0.{}", &text[start..end]).parse::<f64>().ok()?;
    }
    if end < bytes.len() && matches!(bytes[end], b'k' | b'K') {
        value *= 1000.0;
        end += 1;
    }
    Some((value as u64, end))
}

/// The first "$a – $b" range in a text that is a yearly figure not in US dollars.
pub fn from_text(text: &str) -> Option<Pay> {
    let dollars: Vec<usize> = text.match_indices('$').map(|(at, _)| at + 1).collect();
    for pair in dollars.windows(2) {
        let (Some((low, low_end)), Some((high, high_end))) =
            (amount(text, pair[0]), amount(text, pair[1]))
        else {
            continue;
        };
        let between = text[low_end..pair[1] - 1].to_lowercase();
        // "CA$" and "C$" before the second amount, "CAD" after the first.
        let between = between
            .trim()
            .trim_end_matches("ca")
            .trim_end_matches('c')
            .trim();
        let between = between.trim_start_matches("cad").trim();
        let joined = matches!(between, "-" | "–" | "—" | "to" | "and");
        if !joined {
            continue;
        }
        // The few characters before the first `$` (characters, not bytes: a slice must not
        // cut one in half).
        let before: String = text[..pair[0] - 1]
            .chars()
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>()
            .to_lowercase();
        let after: String = text[high_end..]
            .chars()
            .take(24)
            .collect::<String>()
            .to_lowercase();
        if before.ends_with("us")
            || after.contains("usd")
            || after.contains("hour")
            || after.contains("/hr")
        {
            continue;
        }
        if let Some(pay) = yearly(low, high) {
            return Some(pay);
        }
    }
    None
}

/// Milliseconds since 1970 as RFC 3339 in UTC (Lever's `createdAt`).
pub fn rfc3339_from_millis(millis: i64) -> String {
    let seconds = millis.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read_from_text() {
        let pay = |text: &str| from_text(text).map(|p| (p.min, p.max));
        assert_eq!(
            pay("Salary: $120,000 - $150,000 a year"),
            Some((120_000, 150_000))
        );
        assert_eq!(pay("between $95K and $110K"), Some((95_000, 110_000)));
        assert_eq!(pay("CA$100,000 – CA$130,000"), Some((100_000, 130_000)));
        assert_eq!(pay("$85,000.50 to $90,000"), Some((85_000, 90_000)));
        assert_eq!(pay("$40 - $55 per hour"), None);
        assert_eq!(pay("US$150,000 - US$200,000"), None);
        assert_eq!(pay("$150,000 - $200,000 USD"), None);
        assert_eq!(pay("A $5,000 bonus and $2,000 for learning"), None);
        assert_eq!(pay("$ and $"), None);
        assert_eq!(pay("no money here"), None);
    }

    #[test]
    fn yearly_ranges_are_plausible_in_either_order() {
        assert_eq!(
            yearly(150_000, 120_000),
            Some(Pay {
                min: 120_000,
                max: 150_000
            })
        );
        assert_eq!(yearly(15, 20), None);
        assert_eq!(yearly(100_000, 5_000_000), None);
    }

    #[test]
    fn milliseconds_become_rfc_3339() {
        assert_eq!(rfc3339_from_millis(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            rfc3339_from_millis(1_796_223_600_000),
            "2026-12-02T15:00:00Z"
        );
        assert_eq!(rfc3339_from_millis(951_782_400_000), "2000-02-29T00:00:00Z");
    }
}
