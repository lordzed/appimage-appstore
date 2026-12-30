//! JSON persistence helpers with atomic writes and first-run seeding.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::config::DEFAULT_CONFIG_JSON;
use crate::error::{AppError, Result};
use crate::model::{AppEntry, Comment, InstalledStore, Submission};
use crate::paths::AppPaths;

/// Curated starter catalog. Embedded at compile time so a fresh installation
/// works offline on first launch, then copied into the user's data directory.
pub const SEED_APPS_JSON: &str = include_str!("../../../database/apps.json");

/// Parsed seed catalog. Kept as a function so tests can validate it and callers
/// cannot mutate a global.
pub fn seed_apps() -> Result<Vec<AppEntry>> {
    let apps: Vec<AppEntry> = serde_json::from_str(SEED_APPS_JSON)?;
    Ok(apps)
}

/// Create the directory layout and seed missing JSON files without touching
/// existing user data.
pub fn ensure_layout(paths: &AppPaths) -> Result<()> {
    for dir in [
        &paths.data_dir,
        &paths.config_dir,
        &paths.log_dir,
        &paths.apps_dir,
    ] {
        fs::create_dir_all(dir)?;
    }

    write_text_if_missing(&paths.apps_file(), SEED_APPS_JSON)?;
    // Guard against a future edit shipping malformed seed data.
    let apps: Vec<AppEntry> = serde_json::from_str(SEED_APPS_JSON).map_err(|err| {
        AppError::Validation(format!("embedded seed catalog is not valid JSON: {err}"))
    })?;
    let _ = apps;

    write_text_if_missing(&paths.config_file(), DEFAULT_CONFIG_JSON)?;
    if !paths.submissions_file().exists() {
        write_json(&paths.submissions_file(), &Vec::<Submission>::new())?;
    }
    if !paths.comments_file().exists() {
        write_json(&paths.comments_file(), &Vec::<Comment>::new())?;
    }
    if !paths.installed_file().exists() {
        write_json(&paths.installed_file(), &InstalledStore::default())?;
    }
    Ok(())
}

fn write_text_if_missing(path: &Path, text: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = temp_sibling(path);
    fs::write(&tmp, text)?;
    replace_file(&tmp, path)
}

/// Read a JSON file. A missing file returns `Ok(None)`; a corrupt file returns
/// a descriptive error instead of being silently overwritten.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|err| {
        AppError::Io(std::io::Error::new(
            err.kind(),
            format!("{}: {err}", path.display()),
        ))
    })?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let value = serde_json::from_str(&text).map_err(|err| {
        AppError::Validation(format!("{} contains invalid JSON: {err}", path.display()))
    })?;
    Ok(Some(value))
}

/// Pretty-print JSON to a temporary sibling and atomically replace the target.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    let tmp = temp_sibling(path);
    let write_result = (|| -> Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = replace_file(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn temp_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("data.json");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    path.with_file_name(format!(".{name}.tmp-{}-{nonce}", std::process::id()))
}

fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            if destination.exists() {
                fs::remove_file(destination)?;
                fs::rename(source, destination)?;
                Ok(())
            } else {
                Err(first_error.into())
            }
        }
    }
}

/// Generate an identifier that does not collide with any existing identifier.
pub fn unique_id(base: &str, existing: impl IntoIterator<Item = String>) -> String {
    let taken: Vec<String> = existing.into_iter().collect();
    if !taken.iter().any(|id| id == base) {
        return base.to_string();
    }
    for suffix in 2..10_000u32 {
        let candidate = format!("{base}-{suffix}");
        if !taken.iter().any(|id| id == &candidate) {
            return candidate;
        }
    }
    format!("{base}-{}", unix_nanos())
}

pub fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_catalog_is_valid_and_approved() {
        let apps = seed_apps().unwrap();
        assert!(apps.len() >= 8);
        let mut ids = std::collections::HashSet::new();
        for app in &apps {
            assert!(app.approved, "seed app {} must be approved", app.id);
            assert!(ids.insert(app.id.clone()), "duplicate seed id {}", app.id);
            assert!(!app.name.trim().is_empty());
            assert!(!app.summary.trim().is_empty());
            assert!(!app.description.trim().is_empty());
            assert!(crate::model::CATEGORIES.contains(&app.category.as_str()));
            assert!(
                app.asset().is_some(),
                "seed app {} needs an AppImage",
                app.id
            );
            assert!(app.asset().unwrap().url.starts_with("https://"));
            assert!(!app.screenshots.iter().any(|url| url.starts_with("http://")));
        }
        let has_github = apps
            .iter()
            .any(|app| app.source.provider == crate::model::Provider::GitHub);
        let has_gitlab = apps
            .iter()
            .any(|app| app.source.provider == crate::model::Provider::GitLab);
        assert!(
            has_github && has_gitlab,
            "seed should exercise both providers"
        );
    }

    #[test]
    fn round_trips_json_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested/data.json");
        assert!(read_json::<Vec<String>>(&file).unwrap().is_none());
        let value = vec!["one".to_string(), "two".to_string()];
        write_json(&file, &value).unwrap();
        let back: Vec<String> = read_json(&file).unwrap().unwrap();
        assert_eq!(back, value);
        // No temporary files left behind.
        let leftovers: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn invalid_json_is_reported_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("apps.json");
        fs::write(&file, "{ not json").unwrap();
        let err = read_json::<Vec<AppEntry>>(&file).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    }

    #[test]
    fn unique_ids_use_numeric_suffixes() {
        let taken = vec!["demo".to_string(), "demo-2".to_string()];
        assert_eq!(unique_id("demo", taken.clone()), "demo-3");
        assert_eq!(unique_id("other", taken), "other");
    }
}
