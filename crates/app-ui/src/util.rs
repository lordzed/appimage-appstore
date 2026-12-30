//! Pure formatting and filtering helpers shared by views and tests.

use app_core::model::{parse_timestamp, AppEntry};
use chrono::{DateTime, Local, Utc};

use crate::state::SortBy;

/// Release version without a leading `v`/`V`. Tags in the wild are
/// inconsistent (`v3.70.2` and `2.0.4` both occur), so views that add their
/// own `v` prefix use this to avoid `vv3.70.2`.
pub fn bare_version(version: &str) -> &str {
    let trimmed = version.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if stripped.is_empty() {
        trimmed
    } else {
        stripped
    }
}

/// Human-readable version with exactly one leading `v`.
pub fn version_label(version: &str) -> String {
    format!("v{}", bare_version(version))
}

/// `47799` -> `47.8k`, `1200000` -> `1.2m`.
pub fn compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        let value = count as f64 / 1_000_000.0;
        if value >= 10.0 {
            format!("{value:.0}m")
        } else {
            format!("{value:.1}m")
        }
    } else if count >= 1_000 {
        let value = count as f64 / 1_000.0;
        if value >= 100.0 {
            format!("{value:.0}k")
        } else {
            format!("{value:.1}k")
        }
    } else {
        count.to_string()
    }
}

/// `221357823` -> `211.1 MB`.
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "Unknown size".into();
    }
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Time on disk in a human-friendly local format, e.g. `Dec 30, 2026 · 14:05`.
pub fn format_timestamp(value: &str) -> String {
    match parse_timestamp(value) {
        Some(utc) => {
            let local: DateTime<Local> = utc.with_timezone(&Local);
            local.format("%b %-d, %Y · %H:%M").to_string()
        }
        None if value.trim().is_empty() => "Unknown".into(),
        None => value.to_string(),
    }
}

/// Short date, e.g. `Dec 30, 2026`.
pub fn format_date(value: &str) -> String {
    match parse_timestamp(value) {
        Some(utc) => utc.format("%b %-d, %Y").to_string(),
        None => "Unknown".into(),
    }
}

/// How long ago something happened in friendly units.
pub fn time_ago(value: &str) -> String {
    let Some(utc) = parse_timestamp(value) else {
        return String::new();
    };
    let now = Utc::now();
    let delta = now.signed_duration_since(utc);
    let seconds = delta.num_seconds();
    if seconds < 0 {
        return format_date(value);
    }
    if seconds < 60 {
        return "just now".into();
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m ago");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    let days = hours / 24;
    if days == 1 {
        return "yesterday".into();
    }
    if days < 30 {
        return format!("{days}d ago");
    }
    let months = days / 30;
    if months < 12 {
        return format!("{months}mo ago");
    }
    format!("{}y ago", months / 12)
}

/// Short relative age for "Added ..." labels.
pub fn added_label(value: &str) -> String {
    let ago = time_ago(value);
    if ago.is_empty() {
        "Added recently".into()
    } else {
        format!("Added {ago}")
    }
}

/// Truncate to a character budget, appending an ellipsis. Never splits a word
/// in the middle when a space is available near the cut.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    if let Some(last_space) = out.rfind(' ') {
        if last_space > out.len() / 2 {
            out.truncate(last_space);
        }
    }
    while out.ends_with(char::is_whitespace) || out.ends_with(',') || out.ends_with('.') {
        out.pop();
    }
    out.push('…');
    out
}

/// Approximate character budget for `lines` lines of wrapped text at `width`
/// pixels and the given font size. Used to keep card summaries at two lines.
pub fn wrap_budget(width: f32, font_size: f32, lines: usize) -> usize {
    let per_line = ((width / (font_size * 0.52)).floor() as usize).max(8);
    per_line * lines
}

/// Summary shortened to fit a card preview.
pub fn card_summary(summary: &str, card_width: f32) -> String {
    let clean = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    let inner = (card_width - 28.0).max(120.0);
    truncate_chars(&clean, wrap_budget(inner, 12.5, 2))
}

/// Filter approved apps by search terms and category.
pub fn filter_apps<'a>(
    apps: &'a [AppEntry],
    search: &str,
    category: Option<&str>,
) -> Vec<&'a AppEntry> {
    let terms: Vec<String> = search
        .split_whitespace()
        .map(|term| term.to_ascii_lowercase())
        .collect();
    apps.iter()
        .filter(|app| {
            if let Some(category) = category {
                if app.category != category {
                    return false;
                }
            }
            if terms.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {} {} {} {} {} {}",
                app.name,
                app.summary,
                app.category,
                app.topics.join(" "),
                app.source.full_path(),
                app.source.provider.label(),
                app.source.provider.host(),
                app.license.clone().unwrap_or_default()
            )
            .to_ascii_lowercase();
            terms.iter().all(|term| haystack.contains(term))
        })
        .collect()
}

/// Search and filter, then apply the chosen sort order.
pub fn visible_apps<'a>(
    apps: &'a [AppEntry],
    search: &str,
    category: Option<&str>,
    sort: SortBy,
) -> Vec<&'a AppEntry> {
    let mut filtered = filter_apps(apps, search, category);
    sort_apps(&mut filtered, sort);
    filtered
}

pub fn sort_apps(apps: &mut [&AppEntry], sort: SortBy) {
    match sort {
        SortBy::Stars => apps.sort_by(|a, b| {
            b.stars.cmp(&a.stars).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        }),
        SortBy::RecentlyAdded => apps.sort_by(|a, b| {
            b.added_at.cmp(&a.added_at).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        }),
        SortBy::RecentlyUpdated => apps.sort_by(|a, b| {
            let a_date = a
                .latest_release
                .as_ref()
                .map(|release| release.published_at.as_str())
                .unwrap_or("");
            let b_date = b
                .latest_release
                .as_ref()
                .map(|release| release.published_at.as_str())
                .unwrap_or("");
            b_date.cmp(a_date).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        }),
        SortBy::Name => apps.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        }),
    }
}

/// Newest apps first, used by Spotlight.
pub fn newest_apps(apps: &[AppEntry]) -> Vec<&AppEntry> {
    let mut sorted: Vec<&AppEntry> = apps.iter().collect();
    sort_apps(&mut sorted, SortBy::RecentlyAdded);
    sorted
}

/// Whether an app counts as "new" for a badge: added within `days` of the
/// newest catalog entry's timestamp, falling back to the current time.
pub fn is_new_app(app: &AppEntry, now: DateTime<Utc>, days: i64) -> bool {
    match parse_timestamp(&app.added_at) {
        Some(added) => now.signed_duration_since(added).num_days() <= days,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_core::model::Provider;
    use app_core::store;

    fn seed() -> Vec<AppEntry> {
        store::seed_apps().expect("seed catalog")
    }

    #[test]
    fn formats_counts_and_bytes() {
        assert_eq!(compact_count(0), "0");
        assert_eq!(compact_count(999), "999");
        assert_eq!(compact_count(1_000), "1.0k");
        assert_eq!(compact_count(47_799), "47.8k");
        assert_eq!(compact_count(107_397), "107k");
        assert_eq!(compact_count(1_250_000), "1.2m");
        assert_eq!(format_bytes(0), "Unknown size");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(221_357_823), "211.1 MB");
    }

    #[test]
    fn normalises_version_prefixes() {
        assert_eq!(version_label("v3.70.2"), "v3.70.2");
        assert_eq!(version_label("2.0.4"), "v2.0.4");
        assert_eq!(version_label("V1.0"), "v1.0");
        assert_eq!(version_label("v"), "vv");
        assert_eq!(bare_version("v3.70.2"), "3.70.2");
        assert_eq!(bare_version("2.0.4"), "2.0.4");
        assert_eq!(bare_version(""), "");
    }

    #[test]
    fn formats_dates_safely() {
        assert_eq!(format_date("2026-12-30T12:00:00Z"), "Dec 30, 2026");
        assert_eq!(format_date("garbage"), "Unknown");
        assert_eq!(format_timestamp(""), "Unknown");
        assert!(!format_timestamp("2026-12-30T12:00:00Z").is_empty());
    }

    #[test]
    fn truncates_cleanly() {
        assert_eq!(truncate_chars("Short", 10), "Short");
        assert_eq!(truncate_chars("", 0), "");
        let cut = truncate_chars("A long sentence that will be shortened", 18);
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= 18);
        assert!(!cut.contains("  "));
    }

    #[test]
    fn filters_by_search_terms_and_category() {
        let apps = seed();
        assert_eq!(filter_apps(&apps, "", None).len(), apps.len());
        let notes = filter_apps(&apps, "notes", Some("Office"));
        assert!(notes.iter().any(|app| app.id == "joplin"));
        assert!(notes.iter().all(|app| app.category == "Office"));
        // All terms must match.
        let precise = filter_apps(&apps, "zen browser", None);
        assert_eq!(precise.len(), 1);
        assert_eq!(precise[0].id, "zen-browser");
        // Search also covers repository path and provider.
        let gitlab = filter_apps(&apps, "gitlab", None);
        assert_eq!(gitlab.len(), 1);
        assert_eq!(gitlab[0].source.provider, Provider::GitLab);
        assert!(filter_apps(&apps, "zzzz-not-found", None).is_empty());
        assert!(filter_apps(&apps, "notes", Some("Internet")).is_empty());
    }

    #[test]
    fn sorts_views() {
        let apps = seed();
        let popular = visible_apps(&apps, "", None, SortBy::Stars);
        assert_eq!(popular[0].id, "localsend");
        assert!(popular
            .windows(2)
            .all(|pair| pair[0].stars >= pair[1].stars));

        let newest = newest_apps(&apps);
        assert_eq!(newest[0].id, "zen-browser");
        assert!(newest
            .windows(2)
            .all(|pair| pair[0].added_at >= pair[1].added_at));

        let by_name = visible_apps(&apps, "", None, SortBy::Name);
        let names: Vec<String> = by_name
            .iter()
            .map(|app| app.name.to_ascii_lowercase())
            .collect();
        let mut sorted_names = names.clone();
        sorted_names.sort();
        assert_eq!(names, sorted_names);

        let updated = visible_apps(&apps, "", None, SortBy::RecentlyUpdated);
        let dates: Vec<&str> = updated
            .iter()
            .map(|app| {
                app.latest_release
                    .as_ref()
                    .map(|release| release.published_at.as_str())
                    .unwrap_or("")
            })
            .collect();
        let mut sorted_dates = dates.clone();
        sorted_dates.sort_by(|a, b| b.cmp(a));
        assert_eq!(dates, sorted_dates);
    }

    #[test]
    fn category_filter_counts_cover_every_seed_app() {
        let apps = seed();
        let mut counted = 0;
        for category in app_core::model::CATEGORIES {
            counted += filter_apps(&apps, "", Some(category)).len();
        }
        assert_eq!(counted, apps.len());
    }
}
