//! Serialisable domain types stored in the JSON database.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// Categories offered by the store. The order is also the order shown in the UI.
pub const CATEGORIES: &[&str] = &[
    "Audio & Video",
    "Development",
    "Graphics",
    "Internet",
    "Office",
    "System",
    "Utilities",
    "Other",
];

/// Where an application's source code and releases live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    GitHub,
    GitLab,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
        }
    }

    pub fn host(self) -> &'static str {
        match self {
            Self::GitHub => "github.com",
            Self::GitLab => "gitlab.com",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A normalised repository reference parsed from a submitted URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoRef {
    pub provider: Provider,
    /// User or top-level group. GitLab sub-groups are kept with the project path.
    pub owner: String,
    pub repo: String,
    /// Canonical web URL of the repository.
    pub url: String,
}

impl RepoRef {
    /// Parse a GitHub or GitLab repository URL, or a shorthand `owner/repo`.
    pub fn parse(input: &str) -> Result<Self> {
        let raw = input.trim();
        if raw.is_empty() {
            return Err(AppError::InvalidSource(
                "enter a GitHub or GitLab repository URL".into(),
            ));
        }

        // Turn scp-like git remotes into https URLs first.
        let normalised = if let Some(rest) = raw.strip_prefix("git@github.com:") {
            format!("https://github.com/{}", rest.trim_start_matches('/'))
        } else if let Some(rest) = raw.strip_prefix("git@gitlab.com:") {
            format!("https://gitlab.com/{}", rest.trim_start_matches('/'))
        } else {
            raw.to_string()
        };

        let (provider, path) = if let Some(rest) = strip_host(&normalised, "github.com") {
            (Provider::GitHub, rest)
        } else if let Some(rest) = strip_host(&normalised, "gitlab.com") {
            (Provider::GitLab, rest)
        } else if !normalised.contains("://")
            && !normalised.starts_with("git@")
            && !normalised.contains(':')
        {
            (Provider::GitHub, normalised.as_str())
        } else {
            return Err(AppError::InvalidSource(
                "only github.com and gitlab.com repositories are supported".into(),
            ));
        };

        // Drop query/fragment, trailing slashes and `.git`.
        let clean = path
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim_matches('/')
            .trim_end_matches(".git")
            .trim_matches('/');
        let mut segments: Vec<&str> = clean.split('/').filter(|s| !s.is_empty()).collect();
        // Ignore common URL tails such as /tree/main or /-/tree/main.
        if let Some(pos) = segments
            .iter()
            .position(|s| matches!(*s, "-" | "tree" | "blob" | "releases" | "issues" | "pulls"))
        {
            segments.truncate(pos);
        }
        if segments.len() < 2 {
            return Err(AppError::InvalidSource(
                "expected a repository URL like https://github.com/owner/repo".into(),
            ));
        }
        for segment in &segments {
            if !valid_segment(segment) {
                return Err(AppError::InvalidSource(format!(
                    "`{segment}` is not a valid repository name"
                )));
            }
        }

        let repo = segments.pop().unwrap_or_default().to_string();
        let owner_path = segments.join("/");
        let owner = match provider {
            Provider::GitHub if segments.len() == 1 => owner_path,
            // A GitHub URL with extra path segments is normalised to its first two parts.
            Provider::GitHub => segments[0].to_string(),
            Provider::GitLab => owner_path,
        };
        if owner.is_empty() {
            return Err(AppError::InvalidSource(
                "repository owner is missing".into(),
            ));
        }
        let url = match provider {
            Provider::GitHub => format!("https://github.com/{owner}/{repo}"),
            Provider::GitLab => format!("https://gitlab.com/{owner}/{repo}"),
        };

        Ok(Self {
            provider,
            owner,
            repo,
            url,
        })
    }

    /// `owner/repo` or `group/subgroup/repo`.
    pub fn full_path(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// GitLab's API expects the project path URL-encoded as a single segment.
    pub fn encoded_full_path(&self) -> String {
        encode_path_segment(&self.full_path())
    }

    /// Case-insensitive identity for duplicate detection.
    pub fn key(&self) -> String {
        format!(
            "{}:{}",
            self.provider.label().to_ascii_lowercase(),
            self.full_path().to_ascii_lowercase()
        )
    }
}

impl fmt::Display for RepoRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.provider.label(), self.full_path())
    }
}

impl FromStr for RepoRef {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

fn strip_host<'a>(input: &'a str, host: &str) -> Option<&'a str> {
    let after_scheme = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))
        .unwrap_or(input);
    let (authority, path) = after_scheme.split_once('/')?;
    let host_matches = authority.eq_ignore_ascii_case(host)
        || authority.eq_ignore_ascii_case(&format!("www.{host}"));
    host_matches.then_some(path)
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 100
        && segment != "."
        && segment != ".."
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Percent-encode everything except RFC 3986 unreserved characters.
fn encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A downloadable AppImage attached to a release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub size: u64,
}

/// The most recent published release of an app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub asset: Option<ReleaseAsset>,
}

/// An approved application in the public catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    pub source: RepoRef,
    #[serde(default)]
    pub stars: u64,
    #[serde(default)]
    pub forks: u64,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub latest_release: Option<ReleaseInfo>,
    #[serde(default)]
    pub approved: bool,
    pub added_at: String,
    pub metadata_fetched_at: String,
}

impl AppEntry {
    pub fn version(&self) -> Option<&str> {
        self.latest_release
            .as_ref()
            .map(|release| release.version.as_str())
    }

    pub fn asset(&self) -> Option<&ReleaseAsset> {
        self.latest_release
            .as_ref()
            .and_then(|release| release.asset.as_ref())
    }
}

/// Whether a submitted app is waiting for, or has received, human review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionStatus {
    #[default]
    Pending,
    Approved,
    Rejected,
}

impl SubmissionStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending review",
            Self::Approved => "Approved",
            Self::Rejected => "Rejected",
        }
    }
}

/// A community submission. Metadata is fetched once at submission time and
/// the app only becomes visible after `status` becomes `Approved`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub id: String,
    /// The URL exactly as the submitter entered it.
    pub source_url: String,
    /// The fetched metadata, held privately until approved.
    pub metadata: AppEntry,
    #[serde(default)]
    pub notes: String,
    pub submitted_at: String,
    #[serde(default)]
    pub status: SubmissionStatus,
    #[serde(default)]
    pub reviewed_at: Option<String>,
    #[serde(default)]
    pub review_note: Option<String>,
}

/// A local comment attached to an approved app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub app_id: String,
    pub author: String,
    pub body: String,
    pub created_at: String,
}

/// An installed AppImage tracked by the store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub app_id: String,
    pub name: String,
    /// Version currently installed on disk.
    pub version: String,
    pub path: String,
    pub installed_at: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub release_url: String,
    /// Newest version discovered by the latest update check.
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub latest_download_url: Option<String>,
    #[serde(default)]
    pub latest_release_url: Option<String>,
    #[serde(default)]
    pub update_checked_at: Option<String>,
    #[serde(default)]
    pub update_available: bool,
}

/// Contents of `database/installed.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledStore {
    /// RFC 3339 timestamp of the last successful (or attempted) update check.
    #[serde(default)]
    pub last_update_check: Option<String>,
    #[serde(default)]
    pub apps: Vec<InstalledApp>,
}

impl InstalledStore {
    pub fn find(&self, app_id: &str) -> Option<&InstalledApp> {
        self.apps.iter().find(|app| app.app_id == app_id)
    }
}

/// Result of comparing installed apps against their repositories.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateReport {
    pub checked_at: String,
    pub checked: usize,
    pub updates_available: usize,
    #[serde(default)]
    pub errors: Vec<UpdateIssue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateIssue {
    pub app_id: String,
    pub message: String,
}

/// Normalise a category, falling back to `Other` for unknown values.
pub fn normalise_category(value: &str) -> String {
    let trimmed = value.trim();
    CATEGORIES
        .iter()
        .find(|category| category.eq_ignore_ascii_case(trimmed))
        .map(|category| (*category).to_string())
        .unwrap_or_else(|| "Other".to_string())
}

/// Parse an RFC 3339 timestamp, accepting the formats written by the store.
pub fn parse_timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .ok()
}

/// Current UTC time in the canonical storage format.
pub fn now_rfc3339() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Turn a free-form string into a URL and file-system friendly identifier.
pub fn slugify(value: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_urls_and_shorthand() {
        let a = RepoRef::parse("https://github.com/mifi/lossless-cut").unwrap();
        assert_eq!(a.provider, Provider::GitHub);
        assert_eq!(a.full_path(), "mifi/lossless-cut");
        assert_eq!(a.url, "https://github.com/mifi/lossless-cut");

        let b = RepoRef::parse("  github.com/LocalSend/LocalSend.git/ ").unwrap();
        assert_eq!(b.full_path(), "LocalSend/LocalSend");
        assert_eq!(b.key(), "github:localsend/localsend");

        let c = RepoRef::parse("owner/repo").unwrap();
        assert_eq!(c.provider, Provider::GitHub);
        assert_eq!(c.full_path(), "owner/repo");

        let d = RepoRef::parse("https://github.com/mifi/lossless-cut/tree/master/src").unwrap();
        assert_eq!(d.full_path(), "mifi/lossless-cut");

        let e = RepoRef::parse("git@github.com:owner/repo.git").unwrap();
        assert_eq!(e.url, "https://github.com/owner/repo");
    }

    #[test]
    fn parses_gitlab_nested_groups() {
        let a = RepoRef::parse("https://gitlab.com/mission-center-devs/mission-center").unwrap();
        assert_eq!(a.provider, Provider::GitLab);
        assert_eq!(a.owner, "mission-center-devs");
        assert_eq!(a.repo, "mission-center");

        let b = RepoRef::parse("https://gitlab.com/group/subgroup/project/-/releases").unwrap();
        assert_eq!(b.full_path(), "group/subgroup/project");
        assert_eq!(b.encoded_full_path(), "group%2Fsubgroup%2Fproject");
        assert_eq!(b.url, "https://gitlab.com/group/subgroup/project");

        let c = RepoRef::parse("git@gitlab.com:group/project.git").unwrap();
        assert_eq!(c.provider, Provider::GitLab);
        assert_eq!(c.full_path(), "group/project");
    }

    #[test]
    fn rejects_untrusted_hosts_and_bad_names() {
        assert!(RepoRef::parse("").is_err());
        assert!(RepoRef::parse("https://evil.example.com/owner/repo").is_err());
        assert!(RepoRef::parse("https://github.com/onlyowner").is_err());
        assert!(RepoRef::parse("https://github.com/owner/..").is_err());
        assert!(RepoRef::parse("ftp://github.com/owner/repo").is_err());
        assert!(RepoRef::parse("https://github.com.evil.com/owner/repo").is_err());
        assert!(RepoRef::parse("https://github.com/owner/repo with space").is_err());
        // Path traversal in a private URL must never be accepted.
        assert!(RepoRef::parse("https://github.com/../../etc/passwd").is_err());
    }

    #[test]
    fn slugifies_and_normalises() {
        assert_eq!(slugify("Lossless Cut!"), "lossless-cut");
        assert_eq!(slugify("  Hello___World  "), "hello-world");
        assert_eq!(slugify("???"), "app");
        assert_eq!(normalise_category("office"), "Office");
        assert_eq!(normalise_category("made-up"), "Other");
    }
}
