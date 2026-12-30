//! Runtime configuration. Site and endpoint settings live only in the
//! `app-config` directory (seeded from `app-config/config.json`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// Default configuration template embedded from `app-config/config.json`.
pub const DEFAULT_CONFIG_JSON: &str = include_str!("../../../app-config/config.json");

/// User-editable settings stored as JSON in the config directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// GitHub REST API base URL.
    pub github_api_base: String,
    /// GitLab REST API base URL.
    pub gitlab_api_base: String,
    /// GitLab web base used for raw README files.
    pub gitlab_web_base: String,
    /// When true, the app asks GitHub/GitLab for new releases on the first
    /// launch of each UTC day. Manual checks are always available.
    pub check_updates_on_startup: bool,
    /// Directory where installed AppImages are stored. `None` resolves to
    /// `~/.local/bin` on Linux and a per-user app directory elsewhere.
    pub apps_dir: Option<String>,
    /// Optional directory for downloaded screenshot/icon cache (reserved).
    pub cache_dir: Option<String>,
    /// Hard limit for one AppImage download.
    pub max_download_mb: u64,
    /// Hard limit for JSON metadata responses.
    pub max_metadata_kb: u64,
    /// Hard limit for an icon or screenshot download.
    pub max_image_kb: u64,
    /// Network timeout for metadata requests.
    pub request_timeout_secs: u64,
    /// Largest number of README screenshots stored per app.
    pub max_screenshots: usize,
    /// `system`, `dark`, or `light`.
    pub theme: String,
    /// Show apps as cards (`grid`) or compact rows (`list`).
    pub layout: String,
    /// Optional URL of an additional catalog feed. Reserved for future use and
    /// never fetched automatically.
    pub extra_catalog_url: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            github_api_base: "https://api.github.com".into(),
            gitlab_api_base: "https://gitlab.com/api/v4".into(),
            gitlab_web_base: "https://gitlab.com".into(),
            check_updates_on_startup: true,
            apps_dir: None,
            cache_dir: None,
            max_download_mb: 1024,
            max_metadata_kb: 2048,
            max_image_kb: 8192,
            request_timeout_secs: 25,
            max_screenshots: 6,
            theme: "system".into(),
            layout: "grid".into(),
            extra_catalog_url: None,
        }
    }
}

impl Config {
    /// Parse and validate configuration JSON.
    pub fn from_json(json: &str) -> Result<Self> {
        let config: Config = serde_json::from_str(json)?;
        config.validate()?;
        Ok(config)
    }

    /// Load `config.json`, or return defaults when the file does not exist.
    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        Self::from_json(&text)
    }

    pub fn validate(&self) -> Result<()> {
        if !is_http_url(&self.github_api_base) {
            return Err(AppError::Validation(
                "github_api_base must be an http(s) URL".into(),
            ));
        }
        if !is_http_url(&self.gitlab_api_base) {
            return Err(AppError::Validation(
                "gitlab_api_base must be an http(s) URL".into(),
            ));
        }
        if !is_http_url(&self.gitlab_web_base) {
            return Err(AppError::Validation(
                "gitlab_web_base must be an http(s) URL".into(),
            ));
        }
        if self.max_download_mb == 0 || self.max_download_mb > 8192 {
            return Err(AppError::Validation(
                "max_download_mb must be between 1 and 8192".into(),
            ));
        }
        if self.max_metadata_kb < 64 || self.max_metadata_kb > 32768 {
            return Err(AppError::Validation(
                "max_metadata_kb must be between 64 and 32768".into(),
            ));
        }
        if self.max_image_kb < 64 || self.max_image_kb > 65536 {
            return Err(AppError::Validation(
                "max_image_kb must be between 64 and 65536".into(),
            ));
        }
        if self.request_timeout_secs < 5 || self.request_timeout_secs > 300 {
            return Err(AppError::Validation(
                "request_timeout_secs must be between 5 and 300".into(),
            ));
        }
        if self.max_screenshots > 24 {
            return Err(AppError::Validation(
                "max_screenshots must be 24 or fewer".into(),
            ));
        }
        if !matches!(self.theme.as_str(), "system" | "dark" | "light") {
            return Err(AppError::Validation(
                "theme must be system, dark, or light".into(),
            ));
        }
        if !matches!(self.layout.as_str(), "grid" | "list") {
            return Err(AppError::Validation("layout must be grid or list".into()));
        }
        if let Some(url) = &self.extra_catalog_url {
            if !is_http_url(url) {
                return Err(AppError::Validation(
                    "extra_catalog_url must be an http(s) URL".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn max_download_bytes(&self) -> u64 {
        self.max_download_mb.saturating_mul(1024 * 1024)
    }

    pub fn max_metadata_bytes(&self) -> u64 {
        self.max_metadata_kb.saturating_mul(1024)
    }

    pub fn max_image_bytes(&self) -> u64 {
        self.max_image_kb.saturating_mul(1024)
    }
}

/// Loose URL check; only http(s) URLs with a host are accepted.
pub fn is_http_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    !authority.is_empty() && !authority.contains(char::is_whitespace)
}

/// True for URLs that are safe to hand to a downloader. Release assets and
/// user-facing links must be HTTPS; plain HTTP is only allowed for local test
/// endpoints configured as API bases.
pub fn is_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    !authority.is_empty() && !authority.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_defaults_are_valid() {
        let config = Config::from_json(DEFAULT_CONFIG_JSON).expect("embedded config must parse");
        assert_eq!(config.github_api_base, "https://api.github.com");
        assert_eq!(config.max_screenshots, 6);
        assert_eq!(config.theme, "system");
    }

    #[test]
    fn rejects_unsafe_settings() {
        let config = Config {
            github_api_base: "file:///etc/passwd".into(),
            ..Config::default()
        };
        assert!(config.validate().is_err());

        let config = Config {
            max_download_mb: 0,
            ..Config::default()
        };
        assert!(config.validate().is_err());

        let config = Config {
            theme: "neon".into(),
            ..Config::default()
        };
        assert!(config.validate().is_err());

        assert!(is_http_url("https://example.com/path"));
        assert!(!is_http_url("https://"));
        assert!(is_https_url("https://github.com/a/b"));
        assert!(!is_https_url("http://github.com/a/b"));
    }
}
