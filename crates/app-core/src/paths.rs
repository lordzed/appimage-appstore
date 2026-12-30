//! Filesystem locations for the JSON database, configuration, logs, and
//! installed AppImages.

use std::path::{Path, PathBuf};

/// Resolved directories used by one running instance of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    /// JSON database directory (`apps.json`, `submissions.json`, ...).
    pub data_dir: PathBuf,
    /// Configuration directory (`config.json`).
    pub config_dir: PathBuf,
    /// Text log directory.
    pub log_dir: PathBuf,
    /// Directory where AppImages are installed.
    pub apps_dir: PathBuf,
}

impl AppPaths {
    /// Discover per-user XDG locations, with environment overrides.
    ///
    /// Overrides (useful for development and tests):
    /// `APPSTORE_DATA_DIR`, `APPSTORE_CONFIG_DIR`, `APPSTORE_LOG_DIR`,
    /// `APPSTORE_APPS_DIR`.
    pub fn discover() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_root = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
        let config_root = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let state_root = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| home.join(".local/state"));

        let data_dir = std::env::var_os("APPSTORE_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_root.join("appimage-appstore"));
        let config_dir = std::env::var_os("APPSTORE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| config_root.join("appimage-appstore"));
        let log_dir = std::env::var_os("APPSTORE_LOG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| state_root.join("appimage-appstore/logs"));
        let apps_dir = std::env::var_os("APPSTORE_APPS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(default_apps_dir);

        Self {
            data_dir,
            config_dir,
            log_dir,
            apps_dir,
        }
    }

    /// Layout matching the repository: `<root>/database`, `<root>/app-config`,
    /// `<root>/logs`, and `<root>/apps` for installed AppImages.
    pub fn rooted(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        Self {
            data_dir: root.join("database"),
            config_dir: root.join("app-config"),
            log_dir: root.join("logs"),
            apps_dir: root.join("apps"),
        }
    }

    /// Apply the optional `apps_dir` from configuration while keeping an
    /// explicit environment override and a root-based layout intact.
    pub fn with_configured_apps_dir(mut self, configured: Option<&str>, root_mode: bool) -> Self {
        if root_mode || std::env::var_os("APPSTORE_APPS_DIR").is_some() {
            return self;
        }
        if let Some(dir) = configured.map(str::trim).filter(|dir| !dir.is_empty()) {
            let path = PathBuf::from(dir);
            self.apps_dir = if path.is_absolute() {
                path
            } else {
                self.config_dir.join(path)
            };
        }
        self
    }

    pub fn apps_file(&self) -> PathBuf {
        self.data_dir.join("apps.json")
    }

    pub fn submissions_file(&self) -> PathBuf {
        self.data_dir.join("submissions.json")
    }

    pub fn comments_file(&self) -> PathBuf {
        self.data_dir.join("comments.json")
    }

    pub fn installed_file(&self) -> PathBuf {
        self.data_dir.join("installed.json")
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }
}

/// Default install location: `~/.local/bin` on Linux, a per-user app folder
/// on other systems (so the app can still be developed and tested there).
pub fn default_apps_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "linux") {
        home.join(".local/bin")
    } else {
        dirs::data_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join("appimage-appstore/apps")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooted_layout_is_stable() {
        let paths = AppPaths::rooted("/tmp/appstore");
        assert_eq!(
            paths.apps_file(),
            Path::new("/tmp/appstore/database/apps.json")
        );
        assert_eq!(
            paths.config_file(),
            Path::new("/tmp/appstore/app-config/config.json")
        );
        assert_eq!(
            paths.installed_file(),
            Path::new("/tmp/appstore/database/installed.json")
        );
        assert_eq!(paths.log_dir, Path::new("/tmp/appstore/logs"));
        assert_eq!(paths.apps_dir, Path::new("/tmp/appstore/apps"));
    }
}
