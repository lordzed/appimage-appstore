//! Small blocking HTTP layer built on `ureq`.
//!
//! Metadata, images, and AppImages all pass through these helpers so size
//! limits, timeouts, and the honest User-Agent are applied consistently.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::config::is_https_url;
use crate::error::{AppError, Result};

/// Sent on every request so GitHub/GitLab can identify the client.
pub const USER_AGENT: &str = concat!("AppImage-AppStore/", env!("CARGO_PKG_VERSION"));

const ACCEPT_JSON: &str = "application/json";
const ACCEPT_BINARY: &str = "*/*";

/// A fully buffered HTTP response.
#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn send(url: &str, accept: &str, timeout_secs: u64) -> Result<ureq::http::Response<ureq::Body>> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::Network(format!(
            "refusing to fetch a non-HTTP URL: {url}"
        )));
    }
    let timeout = Duration::from_secs(timeout_secs.clamp(5, 300));
    ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", accept)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .call()
        .map_err(|err| AppError::Network(format!("request to {url} failed: {err}")))
}

fn read_limited(
    response: &mut ureq::http::Response<ureq::Body>,
    max_bytes: u64,
) -> Result<Vec<u8>> {
    response
        .body_mut()
        .with_config()
        .limit(max_bytes)
        .read_to_vec()
        .map_err(|err| AppError::Network(format!("response body could not be read: {err}")))
}

/// GET a JSON resource. Non-2xx responses are returned to the caller rather
/// than treated as transport errors, because metadata lookups treat 404 as a
/// normal "missing" answer.
pub fn get_json(url: &str, timeout_secs: u64, max_bytes: u64) -> Result<HttpResponse> {
    let mut response = send(url, ACCEPT_JSON, timeout_secs)?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = read_limited(&mut response, max_bytes)?;
    Ok(HttpResponse {
        status,
        content_type,
        body,
    })
}

/// GET a text resource (for example a raw README).
pub fn get_text(url: &str, timeout_secs: u64, max_bytes: u64) -> Result<HttpResponse> {
    let mut response = send(url, ACCEPT_BINARY, timeout_secs)?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = read_limited(&mut response, max_bytes)?;
    Ok(HttpResponse {
        status,
        content_type,
        body,
    })
}

/// Fetch image bytes. Only HTTPS URLs are accepted; README links can point
/// anywhere, so plain HTTP is rejected rather than silently upgraded.
pub fn get_image(url: &str, timeout_secs: u64, max_bytes: u64) -> Result<Vec<u8>> {
    if !is_https_url(url) {
        return Err(AppError::Network(
            "only HTTPS image links are downloaded".into(),
        ));
    }
    let mut response = send(url, ACCEPT_BINARY, timeout_secs)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(AppError::Network(format!(
            "image request returned HTTP {status}"
        )));
    }
    read_limited(&mut response, max_bytes)
}

/// Download an AppImage to `destination` atomically from the caller's point of
/// view: bytes go to a sibling `.part` file first and are renamed on success.
///
/// Returns the number of bytes written. The destination must not be left
/// partially written if the request fails or exceeds `max_bytes`.
pub fn download_file(
    url: &str,
    destination: &Path,
    timeout_secs: u64,
    max_bytes: u64,
) -> Result<u64> {
    if !is_https_url(url) {
        return Err(AppError::Package(
            "refusing to download an AppImage over a non-HTTPS URL".into(),
        ));
    }
    let mut response = send(url, ACCEPT_BINARY, timeout_secs)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(AppError::Package(format!(
            "download server returned HTTP {status}"
        )));
    }
    if let Some(length) = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
    {
        if length > max_bytes {
            return Err(AppError::Package(format!(
                "download is {length} bytes, above the configured limit of {max_bytes} bytes"
            )));
        }
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = destination.with_extension(format!(
        "{}.part",
        destination
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("download")
    ));
    // Remove any stale partial file from an earlier interrupted attempt.
    let _ = fs::remove_file(&partial);

    let result = (|| -> Result<u64> {
        let mut reader = response.body_mut().with_config().limit(max_bytes).reader();
        let mut file = File::create(&partial)?;
        let written = io::copy(&mut reader, &mut file)
            .map_err(|err| AppError::Package(format!("download failed: {err}")))?;
        file.sync_all()?;
        if written == 0 {
            return Err(AppError::Package(
                "download was empty; the release asset is unavailable".into(),
            ));
        }
        Ok(written)
    })();

    match result {
        Ok(written) => {
            replace_file(&partial, destination)?;
            Ok(written)
        }
        Err(err) => {
            let _ = fs::remove_file(&partial);
            Err(err)
        }
    }
}

/// Rename with a small compatibility shim for Windows, where `rename` does not
/// replace an existing destination.
pub fn replace_file(source: &Path, destination: &Path) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_downloads_without_touching_network() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        let err = download_file("http://example.com/app.AppImage", &target, 5, 1024).unwrap_err();
        assert!(matches!(err, AppError::Package(_)));
        assert!(!target.exists());

        let err = get_image("file:///etc/passwd", 5, 1024).unwrap_err();
        assert!(matches!(err, AppError::Network(_)));
    }
}
