//! Version comparison and the once-a-day update-check policy.

use std::cmp::Ordering;

use chrono::{DateTime, Utc};

use crate::model::parse_timestamp;

/// Strip decoration around release tags so `v1.2.3` and `1.2.3` compare equal.
pub fn normalise_version(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).trim().to_string()
}

/// True when `latest` should be offered as an update over `current`.
///
/// Numeric versions (including pre-release suffixes such as `-beta.2`) are
/// compared semantically. Non-numeric tags such as `1.28b` fall back to a
/// simple inequality check so exotic release schemes still notify.
pub fn is_newer(current: &str, latest: &str) -> bool {
    let current = normalise_version(current);
    let latest = normalise_version(latest);
    if latest.is_empty() || current == latest {
        return false;
    }
    match compare_versions(&latest, &current) {
        Some(order) => order == Ordering::Greater,
        None => true,
    }
}

fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let a = parse_key(a)?;
    let b = parse_key(b)?;
    let len = a.numbers.len().max(b.numbers.len());
    for index in 0..len {
        let left = a.numbers.get(index).copied().unwrap_or(0);
        let right = b.numbers.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            other => return Some(other),
        }
    }
    match (&a.pre, &b.pre) {
        (None, None) => Some(Ordering::Equal),
        (None, Some(_)) => Some(Ordering::Greater),
        (Some(_), None) => Some(Ordering::Less),
        (Some(left), Some(right)) => Some(compare_prerelease(left, right)),
    }
}

struct VersionKey {
    numbers: Vec<u64>,
    pre: Option<String>,
}

fn parse_key(raw: &str) -> Option<VersionKey> {
    let clean = raw.trim().trim_start_matches(['v', 'V']).trim();
    if clean.is_empty() {
        return None;
    }
    let without_build = clean.split('+').next().unwrap_or(clean);
    let (core, pre) = match without_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre.to_ascii_lowercase())),
        None => (without_build, None),
    };
    if core.is_empty() {
        return None;
    }
    let mut numbers = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        numbers.push(part.parse::<u64>().ok()?);
    }
    if numbers.is_empty() {
        return None;
    }
    let pre = pre.filter(|pre| !pre.is_empty());
    Some(VersionKey { numbers, pre })
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let left: Vec<&str> = a.split(['.', '-']).filter(|s| !s.is_empty()).collect();
    let right: Vec<&str> = b.split(['.', '-']).filter(|s| !s.is_empty()).collect();
    for index in 0..left.len().max(right.len()) {
        match (left.get(index), right.get(index)) {
            (Some(l), Some(r)) => {
                let order = match (l.parse::<u64>(), r.parse::<u64>()) {
                    (Ok(ln), Ok(rn)) => ln.cmp(&rn),
                    // Numeric identifiers sort before alphanumeric ones.
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => l.cmp(r),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => break,
        }
    }
    Ordering::Equal
}

/// Automatic checks run on the first launch of each UTC day. A manual check
/// can always be triggered from the Updates page.
pub fn should_auto_check(last_check: Option<&str>, now: DateTime<Utc>) -> bool {
    match last_check.and_then(parse_timestamp) {
        Some(last) => last.date_naive() != now.date_naive(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn compares_numeric_versions() {
        assert!(is_newer("1.2.3", "1.3.0"));
        assert!(is_newer("v1.2.9", "v1.2.10"));
        assert!(is_newer("1.2", "1.2.1"));
        assert!(!is_newer("1.2.0", "1.2"));
        assert!(!is_newer("v1.2.3", "1.2.3"));
        assert!(!is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.0", ""));
        assert!(is_newer("1.0.0", "2.0.0+build.7"));
    }

    #[test]
    fn handles_prerelease_versions() {
        assert!(is_newer("2.0.0-beta.1", "2.0.0"));
        assert!(!is_newer("2.0.0", "2.0.0-beta.1"));
        assert!(is_newer("2.0.0-beta.1", "2.0.0-beta.2"));
        assert!(is_newer("2.0.0-beta.2", "2.0.0-beta.10"));
        assert!(is_newer("2.0.0-alpha", "2.0.0-beta"));
        assert!(!is_newer("2.0.0-beta", "2.0.0-beta"));
    }

    #[test]
    fn exotic_tags_notify_only_when_different() {
        assert!(is_newer("1.28b", "1.29b"));
        assert!(!is_newer("1.28b", "1.28b"));
        assert!(!is_newer("1.28b", "v1.28b"));
    }

    #[test]
    fn auto_check_runs_once_per_utc_day() {
        let now = Utc.with_ymd_and_hms(2026, 12, 30, 23, 59, 0).unwrap();
        assert!(should_auto_check(None, now));
        assert!(should_auto_check(Some("not a date"), now));
        assert!(!should_auto_check(Some("2026-12-30T00:00:01Z"), now));
        assert!(should_auto_check(Some("2026-12-29T23:59:59Z"), now));

        let next_day = Utc.with_ymd_and_hms(2026, 12, 31, 0, 1, 0).unwrap();
        assert!(should_auto_check(Some("2026-12-30T23:59:00Z"), next_day));
    }
}
