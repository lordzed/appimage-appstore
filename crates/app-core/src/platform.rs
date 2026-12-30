//! Thin OS integration seam: launching AppImages, opening links and folders.

#[cfg(target_os = "linux")]
use std::io;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

use crate::config::is_https_url;
use crate::error::{AppError, Result};

/// Launch an installed AppImage as a detached child process.
///
/// On Linux the AppImage is executed directly (so FUSE or its own fallback
/// applies); if the kernel refuses to execute it we fall back to the desktop
/// opener. On other platforms we delegate to the desktop opener so the app can
/// still be developed there.
pub fn launch_appimage(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "{} is missing; reinstall the app",
            path.display()
        )));
    }

    #[cfg(target_os = "linux")]
    {
        match Command::new(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return Ok(()),
            Err(direct_error) => {
                open::that_detached(path).map_err(|source| AppError::Launch {
                    path: path.to_path_buf(),
                    source: io::Error::new(
                        source.kind(),
                        format!("{direct_error}; desktop opener: {source}"),
                    ),
                })?;
                return Ok(());
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        open::that_detached(path).map_err(|source| AppError::Launch {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}

/// Open an HTTPS link in the user's default browser.
pub fn open_url(url: &str) -> Result<()> {
    if !is_https_url(url) {
        return Err(AppError::Validation(
            "only HTTPS links can be opened from the store".into(),
        ));
    }
    open::that_detached(url).map_err(|source| AppError::Launch {
        path: url.into(),
        source,
    })
}

/// Open a local directory in the desktop file manager.
pub fn open_folder(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    open::that_detached(path).map_err(|source| AppError::Launch {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_links_are_opened() {
        let err = open_url("file:///etc/passwd").unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = open_url("http://example.com").unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = open_url("javascript:alert(1)").unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }

    #[test]
    fn missing_appimage_is_reported() {
        let err = launch_appimage(Path::new("/definitely/not/here.AppImage")).unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));
    }
}
