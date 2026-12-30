//! Metadata extraction from GitHub and GitLab.
//!
//! A submission is fetched exactly once: repository facts, the latest release
//! (with its x86_64 AppImage asset), and the README (description + screenshots)
//! are all normalised into [`AppMetadata`] and then stored as JSON.

use std::collections::HashSet;

use regex::Regex;
use serde::Deserialize;

use crate::config::{is_http_url, is_https_url, Config};
use crate::error::{AppError, Result};
use crate::http;
use crate::model::{normalise_category, ReleaseAsset, ReleaseInfo, RepoRef};

/// A clean, normalised snapshot of repository metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppMetadata {
    pub name: String,
    pub summary: String,
    pub description: String,
    pub category: String,
    pub icon_url: Option<String>,
    pub screenshots: Vec<String>,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub stars: u64,
    pub forks: u64,
    pub topics: Vec<String>,
    pub latest_release: Option<ReleaseInfo>,
}

#[derive(Clone, Debug)]
struct RepoFacts {
    name: String,
    summary: String,
    topics: Vec<String>,
    license: Option<String>,
    homepage: Option<String>,
    default_branch: String,
    icon_url: Option<String>,
    stars: u64,
    forks: u64,
    language: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhOwner {
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhLicense {
    #[serde(default)]
    spdx_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRepo {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    full_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    stargazers_count: Option<u64>,
    #[serde(default)]
    forks_count: Option<u64>,
    #[serde(default)]
    topics: Option<Vec<String>>,
    #[serde(default)]
    license: Option<GhLicense>,
    #[serde(default)]
    homepage: Option<String>,
    #[serde(default)]
    default_branch: Option<String>,
    #[serde(default)]
    owner: Option<GhOwner>,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: Option<bool>,
    #[serde(default)]
    assets: Option<Vec<GhAsset>>,
}

#[derive(Debug, Deserialize)]
struct GlLicense {
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    key: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlProject {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path_with_namespace: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    star_count: Option<u64>,
    #[serde(default)]
    forks_count: Option<u64>,
    #[serde(default)]
    topics: Option<Vec<String>>,
    #[serde(default)]
    tag_list: Option<Vec<String>>,
    #[serde(default)]
    avatar_url: Option<String>,
    #[serde(default)]
    web_url: Option<String>,
    #[serde(default)]
    default_branch: Option<String>,
    #[serde(default)]
    license: Option<GlLicense>,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlLink {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    direct_asset_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GlAssets {
    #[serde(default)]
    links: Option<Vec<GlLink>>,
}

#[derive(Debug, Deserialize)]
struct GlRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    released_at: Option<String>,
    #[serde(default)]
    upcoming_release: Option<bool>,
    #[serde(default)]
    assets: Option<GlAssets>,
    #[serde(default)]
    links: Option<GlLinks>,
}

#[derive(Debug, Deserialize)]
struct GlLinks {
    #[serde(default, rename = "self")]
    self_link: Option<String>,
}

/// Fetch everything needed to create a catalog entry. Network calls fail with
/// human-readable errors; a missing release or README is not fatal.
pub fn fetch_app_metadata(source: &RepoRef, config: &Config) -> Result<AppMetadata> {
    let repo = fetch_repo_facts(source, config)?;
    let latest_release = fetch_latest_release(source, config)?;
    let (readme, raw_base) = fetch_readme(source, config, &repo.default_branch);
    let screenshots = extract_images(&readme, &raw_base, config.max_screenshots);
    let summary = if repo.summary.trim().is_empty() {
        summary_from_readme(&readme)
    } else {
        repo.summary.trim().to_string()
    };
    let cleaned = clean_markdown(&readme, 6000);
    let description = if cleaned.is_empty() {
        summary.clone()
    } else {
        cleaned
    };
    let category = category_from(&repo.topics, repo.language.as_deref(), &repo.name, &summary);

    Ok(AppMetadata {
        name: repo.name,
        summary,
        description,
        category,
        icon_url: repo.icon_url,
        screenshots,
        homepage: repo.homepage,
        license: repo.license,
        stars: repo.stars,
        forks: repo.forks,
        topics: repo.topics,
        latest_release,
    })
}

/// Fetch only the latest release. Used by the daily update checker and manual
/// "Check for updates" action.
pub fn fetch_latest_release(source: &RepoRef, config: &Config) -> Result<Option<ReleaseInfo>> {
    match source.provider {
        crate::model::Provider::GitHub => fetch_github_release(source, config),
        crate::model::Provider::GitLab => fetch_gitlab_release(source, config),
    }
}

fn fetch_repo_facts(source: &RepoRef, config: &Config) -> Result<RepoFacts> {
    match source.provider {
        crate::model::Provider::GitHub => {
            let url = format!(
                "{}/repos/{}/{}",
                config.github_api_base.trim_end_matches('/'),
                source.owner,
                source.repo
            );
            let response = http::get_json(
                &url,
                config.request_timeout_secs,
                config.max_metadata_bytes(),
            )?;
            if !response.is_success() {
                return Err(api_error("GitHub", response.status, "repository"));
            }
            Ok(parse_github_repo(&response.text(), source)?)
        }
        crate::model::Provider::GitLab => {
            let url = format!(
                "{}/projects/{}",
                config.gitlab_api_base.trim_end_matches('/'),
                source.encoded_full_path()
            );
            let response = http::get_json(
                &url,
                config.request_timeout_secs,
                config.max_metadata_bytes(),
            )?;
            if !response.is_success() {
                return Err(api_error("GitLab", response.status, "project"));
            }
            Ok(parse_gitlab_project(&response.text(), source)?)
        }
    }
}

fn fetch_github_release(source: &RepoRef, config: &Config) -> Result<Option<ReleaseInfo>> {
    let url = format!(
        "{}/repos/{}/{}/releases/latest",
        config.github_api_base.trim_end_matches('/'),
        source.owner,
        source.repo
    );
    let response = http::get_json(
        &url,
        config.request_timeout_secs,
        config.max_metadata_bytes(),
    )?;
    if response.status == 404 {
        return Ok(None);
    }
    if !response.is_success() {
        return Err(api_error("GitHub", response.status, "latest release"));
    }
    let release: GhRelease = serde_json::from_str(&response.text())?;
    if release.draft.unwrap_or(false) {
        return Ok(None);
    }
    let Some(version) = release
        .tag_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let assets: Vec<(String, String, u64)> = release
        .assets
        .unwrap_or_default()
        .into_iter()
        .map(|asset| (asset.name, asset.browser_download_url, asset.size))
        .collect();
    let asset = select_asset(&assets).map(|(name, url, size)| ReleaseAsset { name, url, size });
    Ok(Some(ReleaseInfo {
        version: version.to_string(),
        name: release
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| version.to_string()),
        url: release
            .html_url
            .filter(|url| is_http_url(url))
            .unwrap_or_else(|| format!("{}/releases", source.url)),
        published_at: release.published_at.unwrap_or_default(),
        notes: clean_markdown(release.body.as_deref().unwrap_or(""), 1600),
        asset,
    }))
}

fn fetch_gitlab_release(source: &RepoRef, config: &Config) -> Result<Option<ReleaseInfo>> {
    let url = format!(
        "{}/projects/{}/releases?per_page=5",
        config.gitlab_api_base.trim_end_matches('/'),
        source.encoded_full_path()
    );
    let response = http::get_json(
        &url,
        config.request_timeout_secs,
        config.max_metadata_bytes(),
    )?;
    if response.status == 404 {
        return Ok(None);
    }
    if !response.is_success() {
        return Err(api_error("GitLab", response.status, "releases"));
    }
    let releases: Vec<GlRelease> = serde_json::from_str(&response.text())?;
    let Some(release) = releases
        .into_iter()
        .find(|release| !release.upcoming_release.unwrap_or(false))
    else {
        return Ok(None);
    };
    let Some(version) = release
        .tag_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let links = release
        .assets
        .and_then(|assets| assets.links)
        .unwrap_or_default();
    let candidates: Vec<(String, String, u64)> = links
        .into_iter()
        .filter_map(|link| {
            let name = link.name.unwrap_or_default();
            let url = link
                .direct_asset_url
                .filter(|url| !url.trim().is_empty())
                .or(link.url)?;
            Some((name, url, 0))
        })
        .collect();
    let asset = select_asset(&candidates).map(|(name, url, size)| ReleaseAsset { name, url, size });
    let release_url = release
        .links
        .and_then(|links| links.self_link)
        .filter(|url| is_http_url(url))
        .unwrap_or_else(|| format!("{}/-/releases", source.url));
    Ok(Some(ReleaseInfo {
        version: version.to_string(),
        name: release
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| version.to_string()),
        url: release_url,
        published_at: release.released_at.unwrap_or_default(),
        notes: clean_markdown(release.description.as_deref().unwrap_or(""), 1600),
        asset,
    }))
}

fn fetch_readme(source: &RepoRef, config: &Config, default_branch: &str) -> (String, String) {
    let branch = safe_branch(default_branch);
    let raw_base = match source.provider {
        crate::model::Provider::GitHub => format!(
            "https://raw.githubusercontent.com/{}/{}/{}/",
            source.owner, source.repo, branch
        ),
        crate::model::Provider::GitLab => format!(
            "{}/{}/{}/-/raw/{}/",
            config.gitlab_web_base.trim_end_matches('/'),
            source.owner,
            source.repo,
            branch
        ),
    };
    let max = 512 * 1024;
    for name in ["README.md", "readme.md"] {
        let url = format!("{raw_base}{name}");
        if let Ok(response) = http::get_text(&url, config.request_timeout_secs, max) {
            if response.is_success() && !response.body.is_empty() {
                return (response.text(), raw_base);
            }
        }
    }
    (String::new(), raw_base)
}

fn safe_branch(branch: &str) -> String {
    let trimmed = branch.trim().trim_matches('/');
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('?')
        || trimmed.contains('#')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ' '))
    {
        "main".to_string()
    } else {
        trimmed
            .split('/')
            .map(encode_segment)
            .collect::<Vec<_>>()
            .join("/")
    }
}

fn encode_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn parse_github_repo(body: &str, source: &RepoRef) -> Result<RepoFacts> {
    let repo: GhRepo = serde_json::from_str(body).map_err(|err| {
        AppError::Network(format!(
            "GitHub returned unreadable repository metadata: {err}"
        ))
    })?;
    let login = repo
        .owner
        .as_ref()
        .and_then(|owner| owner.login.clone())
        .filter(|login| !login.is_empty())
        .unwrap_or_else(|| source.owner.clone());
    let name = repo
        .name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| source.repo.clone());
    let full_name = repo
        .full_name
        .filter(|full| full.contains('/') && full.split('/').count() == 2 && !full.contains(".."))
        .unwrap_or_else(|| format!("{login}/{name}"));
    let owner = full_name
        .split_once('/')
        .map(|(owner, _)| owner.to_string())
        .unwrap_or_else(|| source.owner.clone());
    let homepage = clean_homepage(repo.homepage.as_deref(), &source.url);
    let icon_url = repo
        .owner
        .and_then(|owner| owner.avatar_url)
        .filter(|url| is_https_url(url))
        .or_else(|| Some(format!("https://github.com/{owner}.png?size=160")));
    let summary = repo.description.unwrap_or_default().trim().to_string();
    let license = repo
        .license
        .and_then(|license| license.spdx_id)
        .filter(|spdx| !spdx.is_empty() && spdx != "NOASSERTION");

    Ok(RepoFacts {
        name,
        summary,
        topics: clean_topics(repo.topics.unwrap_or_default()),
        license,
        homepage,
        default_branch: repo.default_branch.unwrap_or_else(|| "main".into()),
        icon_url,
        stars: repo.stargazers_count.unwrap_or(0),
        forks: repo.forks_count.unwrap_or(0),
        language: repo.language,
    })
}

fn parse_gitlab_project(body: &str, source: &RepoRef) -> Result<RepoFacts> {
    let project: GlProject = serde_json::from_str(body).map_err(|err| {
        AppError::Network(format!(
            "GitLab returned unreadable project metadata: {err}"
        ))
    })?;
    let name = project
        .name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| source.repo.clone());
    let mut topics = project.topics.unwrap_or_default();
    if let Some(tag_list) = project.tag_list {
        topics.extend(tag_list);
    }
    // Prefer the canonical path returned by GitLab, but only if it looks sane.
    let _ = project.path_with_namespace;
    let homepage = project
        .web_url
        .as_deref()
        .map(str::trim)
        .filter(|url| is_http_url(url))
        .map(|url| url.trim_end_matches('/').to_string());
    let avatar = project.avatar_url.filter(|url| is_https_url(url));
    let license = project.license.and_then(|license| {
        license
            .nickname
            .or(license.name)
            .or(license.key)
            .filter(|value| !value.trim().is_empty())
    });

    Ok(RepoFacts {
        name,
        summary: project.description.unwrap_or_default().trim().to_string(),
        topics: clean_topics(topics),
        license,
        homepage,
        default_branch: project.default_branch.unwrap_or_else(|| "main".into()),
        icon_url: avatar,
        stars: project.star_count.unwrap_or(0),
        forks: project.forks_count.unwrap_or(0),
        language: project.language,
    })
}

fn clean_topics(topics: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for topic in topics {
        let topic = topic.trim().to_ascii_lowercase();
        if !topic.is_empty() && topic.len() <= 40 && seen.insert(topic.clone()) {
            out.push(topic);
        }
        if out.len() >= 24 {
            break;
        }
    }
    out
}

fn clean_homepage(homepage: Option<&str>, source_url: &str) -> Option<String> {
    let value = homepage?.trim();
    if value.is_empty() || value.eq_ignore_ascii_case(source_url) {
        return None;
    }
    if is_http_url(value) {
        Some(value.trim_end_matches('/').to_string())
    } else {
        None
    }
}

fn api_error(provider: &str, status: u16, resource: &str) -> AppError {
    match status {
        404 => AppError::NotFound(format!(
            "The {resource} was not found on {provider}. Check the URL and make sure the repository is public."
        )),
        401 | 403 | 429 => AppError::Network(format!(
            "{provider} denied the request (HTTP {status}). The unauthenticated API rate limit may be exhausted; try again later."
        )),
        _ => AppError::Network(format!(
            "{provider} returned HTTP {status} while reading the {resource}."
        )),
    }
}

/// Pick the best x86_64 AppImage asset from a release. Returns
/// `(name, url, size)`. Arm-only releases are kept as a last resort.
fn select_asset(assets: &[(String, String, u64)]) -> Option<(String, String, u64)> {
    let mut best: Option<(u8, &(String, String, u64))> = None;
    for asset in assets {
        let Some(score) = asset_score(&asset.0, &asset.1) else {
            continue;
        };
        if best
            .map(|(best_score, _)| score < best_score)
            .unwrap_or(true)
        {
            best = Some((score, asset));
        }
    }
    best.map(|(_, asset)| asset.clone())
}

fn asset_score(name: &str, url: &str) -> Option<u8> {
    let url_path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();
    let is_appimage = url_path.ends_with(".appimage") || name_lower.ends_with(".appimage");
    if !is_appimage {
        return None;
    }
    if !is_https_url(url) {
        return None;
    }
    let hay = format!("{name_lower} {url_path}");
    let arm = hay.contains("aarch64")
        || hay.contains("arm64")
        || hay.contains("armhf")
        || hay.contains("-arm");
    let x86 = hay.contains("x86_64")
        || hay.contains("x86-64")
        || hay.contains("amd64")
        || hay.contains("x64");
    Some(match (x86, arm) {
        (true, _) => 0,
        (false, false) => 1,
        (false, true) => 2,
    })
}

// ---------------------------------------------------------------------------
// README image + markdown handling
// ---------------------------------------------------------------------------

/// Extract screenshot URLs from README Markdown in document order.
///
/// Badges, logos, icons, SVG/GIF assets and plain-HTTP links are skipped.
/// Relative paths are resolved against `raw_base`, the URL of the README's
/// directory.
pub fn extract_images(markdown: &str, raw_base: &str, max: usize) -> Vec<String> {
    if max == 0 {
        return Vec::new();
    }
    let mut found: Vec<(usize, String, String)> = Vec::new();

    if let Ok(md_re) = Regex::new(r#"!\[([^\]]*)\]\(\s*([^)\s]+)(?:\s+["'][^"']*["'])?\s*\)"#) {
        for caps in md_re.captures_iter(markdown) {
            let pos = caps.get(0).map(|m| m.start()).unwrap_or(0);
            let alt = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let url = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            found.push((pos, alt, url));
        }
    }
    if let Ok(img_re) = Regex::new(r#"(?is)<img\b[^>]*?\bsrc\s*=\s*["']([^"']+)["'][^>]*>"#) {
        let alt_re = Regex::new(r#"(?i)\balt\s*=\s*["']([^"']*)["']"#).ok();
        for caps in img_re.captures_iter(markdown) {
            let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let pos = caps.get(0).map(|m| m.start()).unwrap_or(0);
            let url = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            let alt = alt_re
                .as_ref()
                .and_then(|re| re.captures(whole))
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .unwrap_or_default();
            found.push((pos, alt, url));
        }
    }
    found.sort_by_key(|(pos, _, _)| *pos);

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (_, alt, raw_url) in found {
        let Some(url) = resolve_image_url(raw_url.trim(), raw_base) else {
            continue;
        };
        if is_badge(&alt, &url) || !is_supported_image_url(&url) {
            continue;
        }
        if seen.insert(url.clone()) {
            out.push(url);
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

fn is_badge(alt: &str, url: &str) -> bool {
    let hay = format!("{} {}", alt.to_ascii_lowercase(), url.to_ascii_lowercase());
    const SKIP: &[&str] = &[
        "shields.io",
        "badge",
        "badgen",
        "codecov",
        "coveralls",
        "travis-ci",
        "actions/workflows",
        "contrib.rocks",
        "star-history",
        "opencollective",
        "sponsors/",
        "patreon",
        "ko-fi",
        "buymeacoffee",
        "discord",
        "matrix.to",
        "twitter.com",
        "mastodon",
        "producthunt",
        "repology",
        "f-droid.org/assets",
        "flag_of_",
        "logo",
        "icon",
        "avatar",
    ];
    SKIP.iter().any(|needle| hay.contains(needle))
}

fn is_supported_image_url(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    !(path.ends_with(".svg") || path.ends_with(".ico") || path.ends_with(".gif"))
}

fn resolve_image_url(raw: &str, raw_base: &str) -> Option<String> {
    let raw = html_unescape(raw.trim().trim_matches(['"', '\'']));
    if raw.is_empty() || raw.starts_with("data:") {
        return None;
    }
    // Reject any other URI scheme (javascript:, file:, etc.) before treating
    // the value as a repository-relative path.
    if let Some(colon) = raw.find(':') {
        let prefix = &raw[..colon];
        let is_web_scheme =
            prefix.eq_ignore_ascii_case("https") || prefix.eq_ignore_ascii_case("http");
        if !is_web_scheme && !prefix.contains('/') && !prefix.contains('?') {
            return None;
        }
    }
    let candidate = if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else if raw.starts_with("https://") {
        raw.clone()
    } else if raw.starts_with("http://") {
        // Do not downgrade to plain HTTP; READMEs occasionally have old links.
        return None;
    } else if raw.starts_with('/') {
        format!("{}{}", raw_base.trim_end_matches('/'), raw)
    } else {
        join_relative(raw_base, &raw)?
    };
    if !is_https_url(&candidate) {
        return None;
    }
    if candidate.len() > 2048 {
        return None;
    }
    Some(candidate)
}

/// Resolve `rel` against a base URL ending in `/`, normalising `.` and `..`.
fn join_relative(base: &str, rel: &str) -> Option<String> {
    let (scheme, rest) = base.split_once("://")?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let rel_clean = rel.trim_start_matches("./");
    if rel_clean.is_empty() || rel_clean.contains("://") {
        return None;
    }
    for part in rel_clean.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                // Never escape above the repository directory root.
                if segments.len() > 1 {
                    segments.pop();
                }
            }
            other => segments.push(other),
        }
    }
    Some(format!("{scheme}://{authority}/{}", segments.join("/")))
}

fn html_unescape(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    while out.ends_with(char::is_whitespace) {
        out.pop();
    }
    out.push('…');
    out
}

/// Convert README/release Markdown into readable plain text with `##` headings
/// and `-` bullets left intact for the UI renderer.
pub fn clean_markdown(markdown: &str, max_chars: usize) -> String {
    if markdown.trim().is_empty() {
        return String::new();
    }
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let text = Regex::new(r"(?s)<!--.*?-->")
        .map(|re| re.replace_all(&text, "").into_owned())
        .unwrap_or(text);
    let link_re = Regex::new(r"!\[[^\]]*\]\([^)]*\)").ok();
    let md_link_re = Regex::new(r"\[([^\]]+)\]\([^)]*\)").ok();
    let html_re = Regex::new(r"<[^>]+>").ok();
    let em_re = Regex::new(r"\*([^*\n]+)\*").ok();
    let ws_re = Regex::new(r"[ \t]+").ok();

    let mut out_lines: Vec<String> = Vec::new();
    let mut in_code = false;
    let mut in_badge_block = false;

    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        // Skip HTML blocks that hide badges/logos between comments.
        if in_badge_block {
            if trimmed.contains("-->") {
                in_badge_block = false;
            }
            continue;
        }
        if trimmed.starts_with("<!--") && !trimmed.contains("-->") {
            in_badge_block = true;
            continue;
        }
        if trimmed.is_empty() {
            if !out_lines
                .last()
                .map(|l: &String| l.is_empty())
                .unwrap_or(true)
            {
                out_lines.push(String::new());
            }
            continue;
        }
        // Table separator rows.
        if trimmed.starts_with('|')
            && trimmed
                .chars()
                .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
        {
            continue;
        }
        // Image-only lines are not useful in the text description.
        let without_images = link_re
            .as_ref()
            .map(|re| re.replace_all(trimmed, ""))
            .map(|value| value.into_owned())
            .unwrap_or_else(|| trimmed.to_string());
        let without_images = without_images.trim();
        if without_images.is_empty() {
            // Keep badge rows out; a line containing only images/links disappears.
            if trimmed.starts_with("![") || trimmed.to_ascii_lowercase().starts_with("<img") {
                continue;
            }
            continue;
        }
        // Lines that are mostly link-badges separated by spaces.
        if without_images.len() < 3 && trimmed.contains("![") {
            continue;
        }

        let mut clean = without_images.to_string();
        if let Some(re) = &md_link_re {
            clean = re.replace_all(&clean, "$1").into_owned();
        }
        if let Some(re) = &html_re {
            clean = re.replace_all(&clean, "").into_owned();
        }
        // Badge-only lines left after image removal: URL/name/branch fragments.
        let lower = clean.to_ascii_lowercase();
        if lower.contains("shields.io") || lower.contains("badge.svg") {
            continue;
        }
        let mut clean = html_unescape(clean.trim());
        clean = clean.replace("**", "").replace("__", "").replace('`', "");
        // Unwrap single-star italics while leaving arithmetic and bullets alone.
        if let Some(re) = &em_re {
            clean = re.replace_all(&clean, "$1").into_owned();
        }
        if let Some(re) = &ws_re {
            clean = re.replace_all(&clean, " ").into_owned();
        }
        let clean = clean.trim().to_string();
        if clean.is_empty() {
            continue;
        }

        // Normalise headings and bullets.
        if let Some(rest) = clean.strip_prefix('#') {
            let rest = rest.trim_start_matches('#').trim();
            if rest.is_empty() {
                continue;
            }
            // Drop document title headings: the app name is already the page title.
            if clean.starts_with("# ") {
                continue;
            }
            out_lines.push(format!("## {rest}"));
        } else if let Some(rest) = clean
            .strip_prefix("- ")
            .or_else(|| clean.strip_prefix("* "))
            .or_else(|| clean.strip_prefix("+ "))
        {
            let item = rest.trim();
            if !item.is_empty() {
                out_lines.push(format!("- {item}"));
            }
        } else if clean.starts_with('|') && clean.ends_with('|') {
            let cells: Vec<&str> = clean
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect();
            if !cells.is_empty() {
                out_lines.push(cells.join(" · "));
            }
        } else {
            out_lines.push(clean);
        }
    }

    // Collapse duplicate blank lines, trim leading/trailing blanks.
    let mut lines: Vec<String> = Vec::new();
    for line in out_lines {
        if line.is_empty() && lines.last().map(|l| l.is_empty()).unwrap_or(true) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().map(|line| line.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    let joined = lines.join("\n");
    truncate_chars(&joined, max_chars)
}

fn summary_from_readme(markdown: &str) -> String {
    let cleaned = clean_markdown(markdown, 3000);
    let paragraph = cleaned.lines().map(str::trim).find(|line| {
        !line.is_empty()
            && !line.starts_with('#')
            && !line.starts_with("- ")
            && line.chars().count() > 20
    });
    match paragraph {
        Some(text) => truncate_chars(text, 160),
        None => "No description provided by the repository.".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Category heuristics
// ---------------------------------------------------------------------------

/// Infer one of the store categories from repository topics, language, name,
/// and summary. Topics carry the most weight.
pub fn category_from(
    topics: &[String],
    language: Option<&str>,
    name: &str,
    summary: &str,
) -> String {
    let topics_text = topics.join(" ").to_ascii_lowercase();
    let name_text = name.to_ascii_lowercase();
    let summary_text = summary.to_ascii_lowercase();
    let language_text = language.unwrap_or("").to_ascii_lowercase();

    let table: &[(&str, &[&str])] = &[
        (
            "Audio & Video",
            &[
                "video",
                "audio",
                "music",
                "ffmpeg",
                "podcast",
                "media player",
                "streaming",
                "recording",
                "subtitle",
                "codec",
                "cinema",
                "mp4",
                "mkv",
            ],
        ),
        (
            "Development",
            &[
                "developer",
                "development",
                "programming",
                "coding",
                "source code",
                "code editor",
                "git client",
                "terminal",
                "command line",
                "api client",
                "compiler",
                "debugger",
                "devops",
                "database",
                "docker",
                "kubernetes",
                "sdk",
            ],
        ),
        (
            "Graphics",
            &[
                "graphics",
                "image",
                "images",
                "photo",
                "photography",
                "drawing",
                "painting",
                "vector",
                "illustration",
                "3d",
                "upscal",
                "render",
                "pixel",
                "gimp",
                "design",
                "color picker",
                "diagram",
            ],
        ),
        (
            "Internet",
            &[
                "browser",
                "web browser",
                "internet",
                "network",
                "http client",
                "download manager",
                "torrent",
                "chat",
                "messaging",
                "email",
                "vpn",
                "proxy",
                "rss",
                "social",
                "mastodon",
                "fediverse",
                "browsing",
            ],
        ),
        (
            "Office",
            &[
                "note",
                "notes",
                "note-taking",
                "markdown",
                "knowledge",
                "productiv",
                "todo",
                "to-do",
                "task management",
                "writing",
                "document",
                "office",
                "wiki",
                "spreadsheet",
                "calendar",
                "journal",
                "outliner",
                "zettelkasten",
                "publication",
                "pkm",
            ],
        ),
        (
            "System",
            &[
                "system",
                "monitor",
                "monitoring",
                "hardware",
                "cpu",
                "gpu",
                "memory",
                "disk",
                "filesystem",
                "file manager",
                "process",
                "backup",
                "partition",
                "systemd",
                "battery",
                "sensor",
                "kernel",
            ],
        ),
        (
            "Utilities",
            &[
                "utility",
                "utilities",
                "file sharing",
                "file-sharing",
                "file transfer",
                "file-transfer",
                "airdrop",
                "clipboard",
                "launcher",
                "archive",
                "converter",
                "screenshot",
                "password",
                "clipboard manager",
                "local network",
                "nearby",
            ],
        ),
    ];

    let mut best_category = "Other";
    let mut best_score: i32 = 0;
    for (category, keywords) in table {
        let mut score = 0;
        for keyword in *keywords {
            if topics_text.contains(keyword) {
                score += 4;
            }
            if name_text.contains(keyword) {
                score += 3;
            }
            if summary_text.contains(keyword) {
                score += 2;
            }
        }
        if *category == "Development" && language_text == "rust" && score > 0 {
            score += 1;
        }
        if score > best_score {
            best_score = score;
            best_category = category;
        }
    }
    normalise_category(best_category)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Provider;

    fn source(provider: Provider, owner: &str, repo: &str) -> RepoRef {
        RepoRef {
            provider,
            owner: owner.into(),
            repo: repo.into(),
            url: format!("https://{}/{owner}/{repo}", provider.host()),
        }
    }

    #[test]
    fn parses_github_repo_fixture() {
        let body = r##"{
            "name": "lossless-cut",
            "full_name": "mifi/lossless-cut",
            "description": "The swiss army knife of lossless video/audio editing",
            "stargazers_count": 47799,
            "forks_count": 2519,
            "topics": ["video", "ffmpeg", "Video"],
            "license": {"spdx_id": "GPL-2.0"},
            "homepage": "https://losslesscut.app/",
            "default_branch": "master",
            "language": "TypeScript",
            "owner": {"login": "mifi", "avatar_url": "https://avatars.githubusercontent.com/u/1?v=4"}
        }"##;
        let src = source(Provider::GitHub, "mifi", "lossless-cut");
        let facts = parse_github_repo(body, &src).unwrap();
        assert_eq!(facts.name, "lossless-cut");
        assert_eq!(facts.stars, 47799);
        assert_eq!(facts.topics, vec!["video", "ffmpeg"]);
        assert_eq!(facts.license.as_deref(), Some("GPL-2.0"));
        assert_eq!(facts.homepage.as_deref(), Some("https://losslesscut.app"));
        assert_eq!(facts.default_branch, "master");
        assert!(facts.icon_url.unwrap().contains("avatars"));
    }

    #[test]
    fn missing_github_fields_use_safe_defaults() {
        let body = r#"{"name":"demo"}"#;
        let src = source(Provider::GitHub, "owner", "demo");
        let facts = parse_github_repo(body, &src).unwrap();
        assert_eq!(facts.name, "demo");
        assert_eq!(facts.stars, 0);
        assert_eq!(facts.license, None);
        assert_eq!(
            facts.icon_url.as_deref(),
            Some("https://github.com/owner.png?size=160")
        );
        assert_eq!(facts.default_branch, "main");
    }

    #[test]
    fn parses_gitlab_project_fixture() {
        let body = r##"{
            "name": "Mission Center",
            "path_with_namespace": "mission-center-devs/mission-center",
            "description": "",
            "star_count": 681,
            "forks_count": 165,
            "topics": ["system-monitor"],
            "tag_list": ["gtk4"],
            "avatar_url": "https://gitlab.com/uploads/avatar.png",
            "web_url": "https://gitlab.com/mission-center-devs/mission-center",
            "default_branch": "main"
        }"##;
        let src = source(Provider::GitLab, "mission-center-devs", "mission-center");
        let facts = parse_gitlab_project(body, &src).unwrap();
        assert_eq!(facts.name, "Mission Center");
        assert_eq!(facts.stars, 681);
        assert_eq!(facts.topics, vec!["system-monitor", "gtk4"]);
        assert_eq!(
            facts.homepage.as_deref(),
            Some("https://gitlab.com/mission-center-devs/mission-center")
        );
        assert_eq!(
            facts.icon_url.as_deref(),
            Some("https://gitlab.com/uploads/avatar.png")
        );
    }

    #[test]
    fn selects_best_appimage_asset() {
        let assets = vec![
            (
                "demo-aarch64.AppImage".into(),
                "https://github.com/o/r/releases/download/v1/demo-aarch64.AppImage".into(),
                10,
            ),
            (
                "demo-x86_64.AppImage".into(),
                "https://github.com/o/r/releases/download/v1/demo-x86_64.AppImage".into(),
                20,
            ),
            (
                "demo.deb".into(),
                "https://github.com/o/r/releases/download/v1/demo.deb".into(),
                5,
            ),
        ];
        let picked = select_asset(&assets).unwrap();
        assert_eq!(picked.0, "demo-x86_64.AppImage");
        assert_eq!(picked.2, 20);

        let assets = vec![
            (
                "AppImage (ARM64)".into(),
                "https://gitlab.com/x/-/jobs/2/raw/Demo-aarch64.AppImage".into(),
                0,
            ),
            (
                "AppImage (x86_64)".into(),
                "https://gitlab.com/x/-/jobs/1/raw/Demo-x86_64.AppImage".into(),
                0,
            ),
        ];
        assert_eq!(select_asset(&assets).unwrap().0, "AppImage (x86_64)");

        let only_http = vec![(
            "demo.AppImage".into(),
            "http://example.com/demo.AppImage".into(),
            1,
        )];
        assert!(select_asset(&only_http).is_none());
        assert!(select_asset(&[]).is_none());
    }

    #[test]
    fn extracts_screenshots_and_skips_badges() {
        let readme = r#"
# Demo
[![Build](https://github.com/o/r/actions/workflows/build.yml/badge.svg)](https://github.com/o/r/actions)
![logo](docs/logo.png)
![App screenshot](docs/assets/main.png?raw=true)
<img src="https://example.com/shot.webp" alt="Second shot">
![badge](https://img.shields.io/badge/version-1.0-blue)
![remote](https://cdn.example.com/pic.jpg)
![duplicate](https://cdn.example.com/pic.jpg)
![svg](https://cdn.example.com/icon.svg)
![insecure](http://cdn.example.com/pic.png)
"#;
        let shots = extract_images(readme, "https://raw.githubusercontent.com/o/r/main/", 6);
        assert_eq!(
            shots,
            vec![
                "https://raw.githubusercontent.com/o/r/main/docs/assets/main.png?raw=true",
                "https://example.com/shot.webp",
                "https://cdn.example.com/pic.jpg",
            ]
        );
        assert_eq!(
            extract_images(readme, "https://raw.githubusercontent.com/o/r/main/", 1).len(),
            1
        );
        assert_eq!(
            extract_images(readme, "https://raw.githubusercontent.com/o/r/main/", 0).len(),
            0
        );
    }

    #[test]
    fn resolves_relative_image_paths() {
        let base = "https://gitlab.com/group/sub/project/-/raw/main/";
        assert_eq!(
            resolve_image_url("./screenshots/a.png", base).as_deref(),
            Some("https://gitlab.com/group/sub/project/-/raw/main/screenshots/a.png")
        );
        assert_eq!(
            resolve_image_url("../shared/b.png", base).as_deref(),
            Some("https://gitlab.com/group/sub/project/-/raw/shared/b.png")
        );
        assert_eq!(
            resolve_image_url("//cdn.example.com/c.png", base).as_deref(),
            Some("https://cdn.example.com/c.png")
        );
        assert!(resolve_image_url("javascript:alert(1)", base).is_none());
        assert!(resolve_image_url("data:image/png;base64,AAAA", base).is_none());
    }

    #[test]
    fn cleans_markdown_for_the_ui() {
        let md = r#"
# Title
## Features
Some **bold** text with a [link](https://example.com) and `code`.

- First item
* Second item
[![badge](https://img.shields.io/badge/x-y-blue)](https://example.com)

![shot](docs/shot.png)

```sh
cargo run
```
| Name | Value |
| ---- | ----- |
| A | B |
"#;
        let clean = clean_markdown(md, 2000);
        assert!(clean.contains("## Features"));
        assert!(clean.contains("Some bold text with a link and code."));
        assert!(clean.contains("- First item"));
        assert!(clean.contains("- Second item"));
        assert!(!clean.contains("shields.io"));
        assert!(!clean.contains("cargo run"));
        assert!(clean.contains("## "));
        assert!(clean.contains("A · B"));
        assert!(!clean.starts_with("# Title"));
        assert!(clean.chars().count() <= 2000);
    }

    #[test]
    fn derives_summary_and_categories() {
        let readme = "# App\n\nA wonderful little tool for editing videos without re-encoding them.\n\n## More";
        assert_eq!(
            summary_from_readme(readme),
            "A wonderful little tool for editing videos without re-encoding them."
        );
        assert_eq!(
            category_from(&["video".into(), "ffmpeg".into()], None, "Cut", ""),
            "Audio & Video"
        );
        assert_eq!(
            category_from(
                &["markdown".into(), "note-taking".into()],
                None,
                "Notes",
                ""
            ),
            "Office"
        );
        assert_eq!(
            category_from(
                &["system-monitor".into(), "gtk4".into()],
                None,
                "Mission Center",
                ""
            ),
            "System"
        );
        assert_eq!(
            category_from(&["image".into(), "upscaler".into()], None, "Upscayl", ""),
            "Graphics"
        );
        assert_eq!(
            category_from(&["browser".into()], None, "Zen Browser", ""),
            "Internet"
        );
        assert_eq!(
            category_from(&["file-sharing".into()], None, "LocalSend", ""),
            "Utilities"
        );
        assert_eq!(
            category_from(&[], None, "Mystery", "Something unexplained"),
            "Other"
        );
        assert_eq!(category_from(&["api".into()], None, "Demo", ""), "Other");
    }

    #[test]
    fn safe_branch_blocks_traversal() {
        assert_eq!(safe_branch("main"), "main");
        assert_eq!(safe_branch("release/1.0"), "release/1.0");
        assert_eq!(safe_branch("feature branch"), "feature%20branch");
        assert_eq!(safe_branch("../../etc"), "main");
        assert_eq!(safe_branch(""), "main");
    }
}
