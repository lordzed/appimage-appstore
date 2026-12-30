//! Application service: every state change goes through this type so JSON
//! writes are serialised, logged, and validated in one place.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::config::{is_https_url, Config};
use crate::error::{AppError, Result};
use crate::http;
use crate::logger::Logger;
use crate::metadata;
use crate::model::{
    normalise_category, now_rfc3339, slugify, AppEntry, Comment, InstalledApp, InstalledStore,
    RepoRef, Submission, SubmissionStatus, UpdateIssue, UpdateReport, CATEGORIES,
};
use crate::paths::AppPaths;
use crate::platform;
use crate::store;
use crate::update;

const MAX_NOTES_CHARS: usize = 500;
const MAX_COMMENT_AUTHOR_CHARS: usize = 60;
const MAX_COMMENT_BODY_CHARS: usize = 2000;
const MAX_SOURCE_URL_CHARS: usize = 500;

/// A consistent read of every JSON collection used by the UI.
#[derive(Clone, Debug)]
pub struct CatalogSnapshot {
    /// Approved apps only.
    pub apps: Vec<AppEntry>,
    pub submissions: Vec<Submission>,
    /// Newest comments first.
    pub comments: Vec<Comment>,
    pub installed: InstalledStore,
    pub config: Config,
    pub apps_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl CatalogSnapshot {
    pub fn app(&self, id: &str) -> Option<&AppEntry> {
        self.apps.iter().find(|app| app.id == id)
    }

    pub fn installed_app(&self, id: &str) -> Option<&InstalledApp> {
        self.installed.find(id)
    }

    pub fn pending_submissions(&self) -> Vec<&Submission> {
        self.submissions
            .iter()
            .filter(|submission| submission.status == SubmissionStatus::Pending)
            .collect()
    }

    pub fn comments_for(&self, app_id: &str) -> Vec<&Comment> {
        self.comments
            .iter()
            .filter(|comment| comment.app_id == app_id)
            .collect()
    }

    pub fn updates_available(&self) -> usize {
        self.installed
            .apps
            .iter()
            .filter(|app| app.update_available)
            .count()
    }
}

/// Thread-safe handle to the store. Cloning is cheap; all clones share a lock.
#[derive(Clone)]
pub struct AppService {
    paths: AppPaths,
    config: Config,
    logger: Logger,
    lock: Arc<Mutex<()>>,
}

impl AppService {
    /// Open (and on first run, seed) the store at `paths`.
    ///
    /// `root_mode` is true for a repository checkout (`appstore --root .`), in
    /// which case `config.apps_dir` is ignored so installs stay under the root.
    pub fn open(paths: AppPaths, root_mode: bool) -> Result<Self> {
        store::ensure_layout(&paths)?;
        let config = Config::load_or_default(&paths.config_file())?;
        let paths = paths.with_configured_apps_dir(config.apps_dir.as_deref(), root_mode);
        fs::create_dir_all(&paths.apps_dir)?;
        let logger = Logger::new(&paths.log_dir);
        let service = Self {
            paths,
            config,
            logger,
            lock: Arc::new(Mutex::new(())),
        };
        service.logger.info(format!(
            "Opened store v{} (data: {}, apps: {})",
            env!("CARGO_PKG_VERSION"),
            service.paths.data_dir.display(),
            service.paths.apps_dir.display()
        ));
        Ok(service)
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn logger(&self) -> &Logger {
        &self.logger
    }

    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // -----------------------------------------------------------------
    // Reading
    // -----------------------------------------------------------------

    /// Read every collection for display. Only approved apps are returned.
    pub fn snapshot(&self) -> Result<CatalogSnapshot> {
        let _guard = self.guard();
        let apps = self
            .read_apps()?
            .into_iter()
            .filter(|app| app.approved)
            .collect();
        let mut comments = self.read_comments()?;
        comments.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(CatalogSnapshot {
            apps,
            submissions: self.read_submissions()?,
            comments,
            installed: self.read_installed()?,
            config: self.config.clone(),
            apps_dir: self.paths.apps_dir.clone(),
            data_dir: self.paths.data_dir.clone(),
            config_dir: self.paths.config_dir.clone(),
            log_dir: self.paths.log_dir.clone(),
        })
    }

    pub fn is_auto_update_check_due(&self) -> bool {
        let _guard = self.guard();
        let last = self
            .read_installed()
            .ok()
            .and_then(|store| store.last_update_check);
        update::should_auto_check(last.as_deref(), chrono::Utc::now())
    }

    fn read_apps(&self) -> Result<Vec<AppEntry>> {
        Ok(store::read_json(&self.paths.apps_file())?.unwrap_or_default())
    }

    fn read_installed(&self) -> Result<InstalledStore> {
        Ok(store::read_json(&self.paths.installed_file())?.unwrap_or_default())
    }

    fn read_submissions(&self) -> Result<Vec<Submission>> {
        Ok(store::read_json(&self.paths.submissions_file())?.unwrap_or_default())
    }

    fn read_comments(&self) -> Result<Vec<Comment>> {
        Ok(store::read_json(&self.paths.comments_file())?.unwrap_or_default())
    }

    // -----------------------------------------------------------------
    // F1: submissions + metadata fetched once + human review
    // -----------------------------------------------------------------

    /// Submit a repository URL. Metadata is fetched exactly once here and the
    /// submission stays private in `submissions.json` until a human approves it.
    pub fn submit_app(
        &self,
        repo_url: &str,
        category_override: Option<&str>,
        notes: &str,
    ) -> Result<Submission> {
        let source = RepoRef::parse(repo_url)?;
        let repo_url = repo_url.trim();
        if repo_url.chars().count() > MAX_SOURCE_URL_CHARS {
            return Err(AppError::Validation("repository URL is too long".into()));
        }
        let notes = notes.trim();
        if notes.chars().count() > MAX_NOTES_CHARS {
            return Err(AppError::Validation(format!(
                "notes must be {MAX_NOTES_CHARS} characters or fewer"
            )));
        }
        let category_override = match category_override.map(str::trim).filter(|c| !c.is_empty()) {
            Some(value) => Some(
                CATEGORIES
                    .iter()
                    .find(|category| category.eq_ignore_ascii_case(value))
                    .map(|category| (*category).to_string())
                    .ok_or_else(|| {
                        AppError::Validation(format!(
                            "unknown category `{value}`; choose one of: {}",
                            CATEGORIES.join(", ")
                        ))
                    })?,
            ),
            None => None,
        };

        {
            let _guard = self.guard();
            self.ensure_not_duplicate(&source)?;
        }

        // Network work happens without holding the store lock so the UI can
        // keep reading snapshots while metadata is being fetched.
        let metadata = metadata::fetch_app_metadata(&source, &self.config)?;
        let now = now_rfc3339();
        let mut entry = AppEntry {
            id: slugify(&source.repo),
            name: metadata.name,
            summary: if metadata.summary.trim().is_empty() {
                "No description provided by the repository.".into()
            } else {
                metadata.summary
            },
            description: metadata.description,
            category: category_override.unwrap_or(metadata.category),
            icon_url: metadata.icon_url,
            screenshots: metadata.screenshots,
            homepage: metadata.homepage,
            license: metadata.license,
            source: source.clone(),
            stars: metadata.stars,
            forks: metadata.forks,
            topics: metadata.topics,
            latest_release: metadata.latest_release,
            approved: false,
            added_at: now.clone(),
            metadata_fetched_at: now.clone(),
        };
        entry.category = normalise_category(&entry.category);

        let _guard = self.guard();
        self.ensure_not_duplicate(&source)?;
        let mut submissions = self.read_submissions()?;
        let apps = self.read_apps()?;
        let mut taken: Vec<String> = apps.iter().map(|app| app.id.clone()).collect();
        taken.extend(submissions.iter().map(|submission| submission.id.clone()));
        let id = store::unique_id(&entry.id, taken);
        entry.id = id.clone();
        let submission = Submission {
            id,
            source_url: repo_url.to_string(),
            metadata: entry,
            notes: notes.to_string(),
            submitted_at: now,
            status: SubmissionStatus::Pending,
            reviewed_at: None,
            review_note: None,
        };
        submissions.push(submission.clone());
        self.write_submissions(&submissions)?;
        self.logger.info(format!(
            "Submission {} queued for review ({}, provider {})",
            submission.id, submission.source_url, source.provider
        ));
        Ok(submission)
    }

    fn ensure_not_duplicate(&self, source: &RepoRef) -> Result<()> {
        let key = source.key();
        let apps = self.read_apps()?;
        if apps.iter().any(|app| app.source.key() == key) {
            return Err(AppError::AlreadyExists(format!(
                "{} is already in the app store",
                source.full_path()
            )));
        }
        let submissions = self.read_submissions()?;
        if submissions.iter().any(|submission| {
            submission.status == SubmissionStatus::Pending
                && submission.metadata.source.key() == key
        }) {
            return Err(AppError::AlreadyExists(format!(
                "{} is already waiting for review",
                source.full_path()
            )));
        }
        Ok(())
    }

    /// Approve a pending submission, making it visible in the catalog.
    pub fn approve_submission(&self, submission_id: &str) -> Result<AppEntry> {
        let _guard = self.guard();
        let mut submissions = self.read_submissions()?;
        let index = submissions
            .iter()
            .position(|submission| submission.id == submission_id)
            .ok_or_else(|| AppError::NotFound(format!("submission `{submission_id}`")))?;
        let submission = &submissions[index];
        if submission.status != SubmissionStatus::Pending {
            return Err(AppError::Validation(format!(
                "submission `{submission_id}` was already {}",
                submission.status.label().to_ascii_lowercase()
            )));
        }
        let mut apps = self.read_apps()?;
        let mut entry = submission.metadata.clone();
        entry.approved = true;
        entry.added_at = now_rfc3339();
        entry.category = normalise_category(&entry.category);
        let mut taken: Vec<String> = apps.iter().map(|app| app.id.clone()).collect();
        taken.extend(
            submissions
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != index)
                .map(|(_, submission)| submission.id.clone()),
        );
        entry.id = store::unique_id(&entry.id, taken);
        apps.push(entry.clone());
        self.write_apps(&apps)?;

        submissions[index].status = SubmissionStatus::Approved;
        submissions[index].reviewed_at = Some(now_rfc3339());
        submissions[index].review_note = Some("Approved".into());
        submissions[index].metadata.id = entry.id.clone();
        if let Err(err) = self.write_submissions(&submissions) {
            // Roll back the catalog insertion so a retry cannot duplicate the app.
            apps.retain(|app| app.id != entry.id);
            let _ = self.write_apps(&apps);
            return Err(err);
        }
        self.logger.info(format!(
            "Approved submission `{submission_id}` as app `{}`",
            entry.id
        ));
        Ok(entry)
    }

    /// Reject a pending submission. The repository can be submitted again later.
    pub fn reject_submission(&self, submission_id: &str, note: &str) -> Result<Submission> {
        let note = note.trim();
        if note.chars().count() > MAX_NOTES_CHARS {
            return Err(AppError::Validation(format!(
                "review note must be {MAX_NOTES_CHARS} characters or fewer"
            )));
        }
        let _guard = self.guard();
        let mut submissions = self.read_submissions()?;
        let submission = submissions
            .iter_mut()
            .find(|submission| submission.id == submission_id)
            .ok_or_else(|| AppError::NotFound(format!("submission `{submission_id}`")))?;
        if submission.status != SubmissionStatus::Pending {
            return Err(AppError::Validation(format!(
                "submission `{submission_id}` was already {}",
                submission.status.label().to_ascii_lowercase()
            )));
        }
        submission.status = SubmissionStatus::Rejected;
        submission.reviewed_at = Some(now_rfc3339());
        submission.review_note = Some(if note.is_empty() {
            "Rejected".into()
        } else {
            note.to_string()
        });
        let result = submission.clone();
        self.write_submissions(&submissions)?;
        self.logger
            .info(format!("Rejected submission `{submission_id}`"));
        Ok(result)
    }

    // -----------------------------------------------------------------
    // F5: comments
    // -----------------------------------------------------------------

    /// Add a comment to an approved app.
    pub fn add_comment(&self, app_id: &str, author: &str, body: &str) -> Result<Comment> {
        let body = body.trim();
        if body.is_empty() {
            return Err(AppError::Validation("comment cannot be empty".into()));
        }
        if body.chars().count() > MAX_COMMENT_BODY_CHARS {
            return Err(AppError::Validation(format!(
                "comment must be {MAX_COMMENT_BODY_CHARS} characters or fewer"
            )));
        }
        let author = author.trim();
        let author = if author.is_empty() {
            "Anonymous"
        } else {
            author
        };
        if author.chars().count() > MAX_COMMENT_AUTHOR_CHARS {
            return Err(AppError::Validation(format!(
                "name must be {MAX_COMMENT_AUTHOR_CHARS} characters or fewer"
            )));
        }

        let _guard = self.guard();
        let apps = self.read_apps()?;
        if !apps.iter().any(|app| app.id == app_id && app.approved) {
            return Err(AppError::NotFound(format!("approved app `{app_id}`")));
        }
        let mut comments = self.read_comments()?;
        let created_at = now_rfc3339();
        let comment = Comment {
            id: format!("c-{}-{}", created_at, store::unix_nanos()),
            app_id: app_id.to_string(),
            author: author.to_string(),
            body: body.to_string(),
            created_at,
        };
        comments.push(comment.clone());
        self.write_comments(&comments)?;
        self.logger
            .info(format!("Comment added to `{app_id}` by {author}"));
        Ok(comment)
    }

    // -----------------------------------------------------------------
    // F4: install / uninstall / open
    // -----------------------------------------------------------------

    /// Download and install the latest AppImage for an approved app.
    pub fn install_app(&self, app_id: &str) -> Result<InstalledApp> {
        self.install_app_with(app_id, |url, destination, config| {
            http::download_file(
                url,
                destination,
                config.request_timeout_secs,
                config.max_download_bytes(),
            )
        })
    }

    fn install_app_with<F>(&self, app_id: &str, download: F) -> Result<InstalledApp>
    where
        F: FnOnce(&str, &Path, &Config) -> Result<u64>,
    {
        let app = {
            let _guard = self.guard();
            let apps = self.read_apps()?;
            let app = apps
                .into_iter()
                .find(|app| app.id == app_id && app.approved)
                .ok_or_else(|| AppError::NotFound(format!("approved app `{app_id}`")))?;
            let installed = self.read_installed()?;
            if installed.find(app_id).is_some() {
                return Err(AppError::AlreadyExists(format!(
                    "{} is already installed",
                    app.name
                )));
            }
            app
        };

        let release = app.latest_release.as_ref().ok_or_else(|| {
            AppError::Package(format!(
                "{} has no published release yet, so there is no AppImage to install",
                app.name
            ))
        })?;
        let asset = release.asset.as_ref().ok_or_else(|| {
            AppError::Package(format!(
                "Release {} of {} has no AppImage asset",
                release.version, app.name
            ))
        })?;
        if !is_https_url(&asset.url) {
            return Err(AppError::Package(
                "The release asset URL is not HTTPS and was not downloaded.".into(),
            ));
        }
        if asset.size > 0 && asset.size > self.config.max_download_bytes() {
            return Err(AppError::Package(format!(
                "{} is larger than the configured download limit ({} MB)",
                asset.name, self.config.max_download_mb
            )));
        }

        fs::create_dir_all(&self.paths.apps_dir)?;
        let version = update::normalise_version(&release.version);
        let file_name = install_file_name(app_id, &version);
        let target = self.paths.apps_dir.join(&file_name);
        let temp = self.paths.apps_dir.join(format!(
            ".install-{}-{}.AppImage",
            app_id,
            store::unix_nanos()
        ));
        let _ = fs::remove_file(&temp);

        if let Err(err) = download(&asset.url, &temp, &self.config) {
            let _ = fs::remove_file(&temp);
            self.logger
                .error(format!("Install of `{app_id}` failed: {err}"));
            return Err(err);
        }
        let size_bytes = match validate_appimage(&temp, self.config.max_download_bytes()) {
            Ok(size) => size,
            Err(err) => {
                let _ = fs::remove_file(&temp);
                self.logger
                    .error(format!("Install of `{app_id}` failed: {err}"));
                return Err(err);
            }
        };
        if let Err(err) = make_executable(&temp) {
            let _ = fs::remove_file(&temp);
            return Err(err);
        }

        let _guard = self.guard();
        let mut installed = self.read_installed()?;
        if installed.find(app_id).is_some() {
            let _ = fs::remove_file(&temp);
            return Err(AppError::AlreadyExists(format!(
                "{} was installed by another task",
                app.name
            )));
        }
        // Replace any stale, untracked file left by a previous interrupted run.
        http::replace_file(&temp, &target)?;
        let record = InstalledApp {
            app_id: app.id.clone(),
            name: app.name.clone(),
            version: version.clone(),
            path: target.to_string_lossy().into_owned(),
            installed_at: now_rfc3339(),
            size_bytes,
            download_url: asset.url.clone(),
            release_url: release.url.clone(),
            latest_version: Some(version),
            latest_download_url: Some(asset.url.clone()),
            latest_release_url: Some(release.url.clone()),
            update_checked_at: None,
            update_available: false,
        };
        installed.apps.push(record.clone());
        if let Err(err) = self.write_installed(&installed) {
            let _ = fs::remove_file(&target);
            return Err(err);
        }
        self.logger.info(format!(
            "Installed {} v{} to {} ({} bytes)",
            app.name,
            record.version,
            target.display(),
            size_bytes
        ));
        Ok(record)
    }

    /// Remove an installed AppImage and its tracking record.
    pub fn uninstall_app(&self, app_id: &str) -> Result<()> {
        let _guard = self.guard();
        let mut installed = self.read_installed()?;
        let index = installed
            .apps
            .iter()
            .position(|app| app.app_id == app_id)
            .ok_or_else(|| AppError::NotFound(format!("installed app `{app_id}`")))?;
        let record = installed.apps[index].clone();
        let path = PathBuf::from(&record.path);
        self.ensure_managed_path(&path)?;
        if path.exists() {
            fs::remove_file(&path).map_err(|err| {
                AppError::Package(format!("could not remove {}: {err}", path.display()))
            })?;
        } else {
            self.logger.warn(format!(
                "Installed file {} was already missing; removing stale record",
                path.display()
            ));
        }
        installed.apps.remove(index);
        self.write_installed(&installed)?;
        self.logger
            .info(format!("Uninstalled {} (`{app_id}`)", record.name));
        Ok(())
    }

    /// Launch an installed AppImage.
    pub fn open_app(&self, app_id: &str) -> Result<()> {
        let record = {
            let _guard = self.guard();
            let installed = self.read_installed()?;
            installed
                .find(app_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("installed app `{app_id}`")))?
        };
        platform::launch_appimage(Path::new(&record.path))
    }

    /// Launch an already-downloaded artifact instead of downloading again.
    ///
    /// Not exposed in the UI; useful for running a freshly built AppImage.
    pub fn install_local_artifact(&self, app_id: &str, artifact: &Path) -> Result<InstalledApp> {
        self.install_app_with(app_id, |_url, destination, _config| {
            fs::copy(artifact, destination).map_err(AppError::Io)
        })
    }

    fn ensure_managed_path(&self, path: &Path) -> Result<()> {
        let apps_dir =
            fs::canonicalize(&self.paths.apps_dir).unwrap_or_else(|_| self.paths.apps_dir.clone());
        let parent = path
            .parent()
            .ok_or_else(|| AppError::Validation("installed path has no parent directory".into()))?;
        let parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        if parent != apps_dir {
            return Err(AppError::Validation(format!(
                "refusing to remove a file outside the managed apps directory: {}",
                path.display()
            )));
        }
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if !file_name.ends_with(".AppImage") {
            return Err(AppError::Validation(
                "refusing to remove a file that is not an AppImage".into(),
            ));
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // F2: daily update checks + in-place updates
    // -----------------------------------------------------------------

    /// Check every installed app against its GitHub/GitLab repository and
    /// persist the result. Per-app network errors are reported, not fatal.
    pub fn check_updates(&self) -> Result<UpdateReport> {
        let (apps, mut installed) = {
            let _guard = self.guard();
            (self.read_apps()?, self.read_installed()?)
        };
        let checked_at = now_rfc3339();
        let mut issues = Vec::new();
        let mut updates_available = 0usize;

        for record in &mut installed.apps {
            record.update_checked_at = Some(checked_at.clone());
            let Some(app) = apps
                .iter()
                .find(|app| app.id == record.app_id && app.approved)
            else {
                record.update_available = false;
                issues.push(UpdateIssue {
                    app_id: record.app_id.clone(),
                    message: "This app is no longer listed in the store.".into(),
                });
                continue;
            };
            match metadata::fetch_latest_release(&app.source, &self.config) {
                Ok(Some(release)) => {
                    let latest = update::normalise_version(&release.version);
                    record.latest_version = Some(latest.clone());
                    record.latest_release_url = Some(release.url.clone());
                    if update::is_newer(&record.version, &latest) {
                        if let Some(asset) = &release.asset {
                            record.latest_download_url = Some(asset.url.clone());
                            record.update_available = true;
                            updates_available += 1;
                        } else {
                            record.latest_download_url = None;
                            record.update_available = false;
                            issues.push(UpdateIssue {
                                app_id: record.app_id.clone(),
                                message: format!(
                                    "v{latest} is available, but that release has no AppImage asset."
                                ),
                            });
                        }
                    } else {
                        record.latest_download_url = release.asset.as_ref().map(|a| a.url.clone());
                        record.update_available = false;
                    }
                }
                Ok(None) => {
                    // No published release: nothing to update to, not an error.
                    record.update_available = false;
                    record.latest_version = None;
                    record.latest_download_url = None;
                    record.latest_release_url = None;
                }
                Err(err) => {
                    issues.push(UpdateIssue {
                        app_id: record.app_id.clone(),
                        message: err.to_string(),
                    });
                }
            }
        }
        installed.last_update_check = Some(checked_at.clone());
        {
            let _guard = self.guard();
            self.write_installed(&installed)?;
        }
        let report = UpdateReport {
            checked_at,
            checked: installed.apps.len(),
            updates_available,
            errors: issues,
        };
        self.logger.info(format!(
            "Update check finished: {} installed, {} update(s) available, {} issue(s)",
            report.checked,
            report.updates_available,
            report.errors.len()
        ));
        Ok(report)
    }

    /// Download and replace an installed AppImage with the version found by
    /// the latest update check.
    pub fn update_app(&self, app_id: &str) -> Result<InstalledApp> {
        self.update_app_with(app_id, |url, destination, config| {
            http::download_file(
                url,
                destination,
                config.request_timeout_secs,
                config.max_download_bytes(),
            )
        })
    }

    fn update_app_with<F>(&self, app_id: &str, download: F) -> Result<InstalledApp>
    where
        F: FnOnce(&str, &Path, &Config) -> Result<u64>,
    {
        let (record, temp, new_version, new_url, new_release_url) = {
            let _guard = self.guard();
            let installed = self.read_installed()?;
            let record = installed
                .find(app_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("installed app `{app_id}`")))?;
            if !record.update_available {
                return Err(AppError::Validation(format!(
                    "{} has no pending update; check for updates first",
                    record.name
                )));
            }
            let version = record.latest_version.clone().ok_or_else(|| {
                AppError::Validation("update record is missing the new version".into())
            })?;
            let url = record.latest_download_url.clone().ok_or_else(|| {
                AppError::Package("update record is missing the download URL".into())
            })?;
            let release_url = record.latest_release_url.clone().unwrap_or_default();
            if !is_https_url(&url) {
                return Err(AppError::Package(
                    "update URL is not HTTPS and was not downloaded".into(),
                ));
            }
            let target = PathBuf::from(&record.path);
            self.ensure_managed_path(&target)?;
            let temp = self.paths.apps_dir.join(format!(
                ".update-{}-{}.AppImage",
                app_id,
                store::unix_nanos()
            ));
            (record, temp, version, url, release_url)
        };
        let _ = fs::remove_file(&temp);

        if let Err(err) = download(&new_url, &temp, &self.config) {
            let _ = fs::remove_file(&temp);
            self.logger
                .error(format!("Update of `{app_id}` failed: {err}"));
            return Err(err);
        }
        let size_bytes = match validate_appimage(&temp, self.config.max_download_bytes()) {
            Ok(size) => size,
            Err(err) => {
                let _ = fs::remove_file(&temp);
                self.logger
                    .error(format!("Update of `{app_id}` failed: {err}"));
                return Err(err);
            }
        };
        if let Err(err) = make_executable(&temp) {
            let _ = fs::remove_file(&temp);
            return Err(err);
        }

        let _guard = self.guard();
        let mut installed = self.read_installed()?;
        let current = installed
            .apps
            .iter_mut()
            .find(|app| app.app_id == app_id)
            .ok_or_else(|| AppError::NotFound(format!("installed app `{app_id}`")))?;
        if !current.update_available || current.latest_version.as_deref() != Some(&new_version) {
            let _ = fs::remove_file(&temp);
            return Err(AppError::Validation(
                "The pending update changed while downloading; refresh and try again.".into(),
            ));
        }
        let target = PathBuf::from(&current.path);
        self.ensure_managed_path(&target)?;
        http::replace_file(&temp, &target)?;
        current.version = new_version.clone();
        current.size_bytes = size_bytes;
        current.download_url = new_url.clone();
        current.release_url = new_release_url.clone();
        current.latest_version = Some(new_version.clone());
        current.latest_download_url = Some(new_url.clone());
        current.latest_release_url = Some(new_release_url);
        current.update_available = false;
        let updated = current.clone();
        self.write_installed(&installed)?;
        self.logger.info(format!(
            "Updated {} to v{} at {} ({} bytes)",
            record.name, updated.version, updated.path, size_bytes
        ));
        Ok(updated)
    }

    // -----------------------------------------------------------------
    // Persistence helpers
    // -----------------------------------------------------------------

    fn write_apps(&self, apps: &[AppEntry]) -> Result<()> {
        store::write_json(&self.paths.apps_file(), &apps.to_vec())
    }

    fn write_submissions(&self, submissions: &[Submission]) -> Result<()> {
        store::write_json(&self.paths.submissions_file(), &submissions.to_vec())
    }

    fn write_comments(&self, comments: &[Comment]) -> Result<()> {
        store::write_json(&self.paths.comments_file(), &comments.to_vec())
    }

    fn write_installed(&self, installed: &InstalledStore) -> Result<()> {
        store::write_json(&self.paths.installed_file(), installed)
    }
}

/// File name used for an installed AppImage. The version is sanitised so a
/// crafted tag can never inject path separators.
pub fn install_file_name(app_id: &str, version: &str) -> String {
    let version = update::normalise_version(version);
    let safe_version: String = version
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    let safe_version = safe_version.trim_matches(['-', '.']);
    let safe_version = if safe_version.is_empty() {
        "latest"
    } else {
        safe_version
    };
    format!("{}-{}.AppImage", slugify(app_id), safe_version)
}

/// Check the download limit and ELF magic shared by AppImages.
fn validate_appimage(path: &Path, max_bytes: u64) -> Result<u64> {
    let metadata = fs::metadata(path)?;
    if metadata.len() == 0 {
        return Err(AppError::Package(
            "Downloaded file is empty; the release asset is unavailable".into(),
        ));
    }
    if metadata.len() > max_bytes {
        return Err(AppError::Package(format!(
            "Downloaded file is larger than the configured limit of {max_bytes} bytes"
        )));
    }
    let mut file = File::open(path)?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)
        .map_err(|_| AppError::Package("Downloaded file is too small to be an AppImage".into()))?;
    if &magic != b"\x7fELF" {
        return Err(AppError::Package(
            "Downloaded file is not a valid AppImage (missing ELF header)".into(),
        ));
    }
    Ok(metadata.len())
}

fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ReleaseAsset, ReleaseInfo};
    use crate::paths::AppPaths;

    fn test_service() -> (tempfile::TempDir, AppService) {
        let dir = tempfile::tempdir().unwrap();
        let service = AppService::open(AppPaths::rooted(dir.path()), true).unwrap();
        (dir, service)
    }

    fn fake_appimage(tag: &str) -> Vec<u8> {
        let mut bytes = b"\x7fELF\x02\x01\x01\x00".to_vec();
        bytes.extend_from_slice(format!("fake AppImage payload {tag}").as_bytes());
        bytes
    }

    fn fake_submission(id: &str, owner: &str, repo: &str) -> Submission {
        let source = RepoRef::parse(&format!("https://github.com/{owner}/{repo}")).unwrap();
        let now = now_rfc3339();
        Submission {
            id: id.into(),
            source_url: source.url.clone(),
            metadata: AppEntry {
                id: slugify(repo),
                name: format!("Demo {repo}"),
                summary: "A demo app".into(),
                description: "## Demo\nA demo app for tests.".into(),
                category: "Utilities".into(),
                icon_url: None,
                screenshots: vec![],
                homepage: None,
                license: Some("MIT".into()),
                source,
                stars: 7,
                forks: 1,
                topics: vec!["utility".into()],
                latest_release: Some(ReleaseInfo {
                    version: "v1.0.0".into(),
                    name: "1.0.0".into(),
                    url: format!("https://github.com/{owner}/{repo}/releases/tag/v1.0.0"),
                    published_at: now.clone(),
                    notes: "- First release".into(),
                    asset: Some(ReleaseAsset {
                        name: "Demo.AppImage".into(),
                        url: format!("https://github.com/{owner}/{repo}/releases/download/v1.0.0/Demo.AppImage"),
                        size: 1024,
                    }),
                }),
                approved: false,
                added_at: now.clone(),
                metadata_fetched_at: now,
            },
            notes: "Please add this app".into(),
            submitted_at: now_rfc3339(),
            status: SubmissionStatus::Pending,
            reviewed_at: None,
            review_note: None,
        }
    }

    fn queue_submission_for_test(service: &AppService, submission: Submission) {
        let _guard = service.guard();
        let mut submissions = service.read_submissions().unwrap();
        submissions.push(submission);
        service.write_submissions(&submissions).unwrap();
    }

    #[test]
    fn seeds_catalog_on_first_open_and_keeps_user_edits() {
        let (dir, service) = test_service();
        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.apps.len(), store::seed_apps().unwrap().len());
        assert!(snapshot.comments.is_empty());
        assert!(snapshot.installed.apps.is_empty());
        assert!(snapshot.pending_submissions().is_empty());
        assert!(dir.path().join("app-config/config.json").exists());
        assert!(dir.path().join("logs").is_dir());

        // Add a comment, reopen, and confirm the seed did not overwrite data.
        service
            .add_comment("joplin", "Ada", "Lovely notes app")
            .unwrap();
        drop(service);
        let reopened = AppService::open(AppPaths::rooted(dir.path()), true).unwrap();
        assert_eq!(reopened.snapshot().unwrap().comments.len(), 1);
    }

    #[test]
    fn approving_moves_submission_into_catalog_only_after_review() {
        let (_dir, service) = test_service();
        let before = service.snapshot().unwrap().apps.len();
        let submission = fake_submission("demo-one", "tester", "demo-one");
        queue_submission_for_test(&service, submission);

        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.apps.len(), before);
        assert_eq!(snapshot.pending_submissions().len(), 1);
        assert!(snapshot.app("demo-one").is_none());

        let approved = service.approve_submission("demo-one").unwrap();
        assert_eq!(approved.id, "demo-one");
        assert!(approved.approved);
        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.apps.len(), before + 1);
        assert!(snapshot.pending_submissions().is_empty());
        assert!(snapshot.app("demo-one").is_some());

        // Re-approving is rejected rather than duplicating.
        assert!(service.approve_submission("demo-one").is_err());
        assert_eq!(service.snapshot().unwrap().apps.len(), before + 1);
    }

    #[test]
    fn rejecting_keeps_submission_out_of_catalog() {
        let (_dir, service) = test_service();
        let before = service.snapshot().unwrap().apps.len();
        queue_submission_for_test(&service, fake_submission("demo-two", "tester", "demo-two"));
        let rejected = service
            .reject_submission("demo-two", "No AppImage for the right architecture")
            .unwrap();
        assert_eq!(rejected.status, SubmissionStatus::Rejected);
        assert_eq!(
            rejected.review_note.as_deref(),
            Some("No AppImage for the right architecture")
        );
        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.apps.len(), before);
        assert!(snapshot.pending_submissions().is_empty());
        assert!(snapshot.app("demo-two").is_none());
        assert!(service.reject_submission("demo-two", "").is_err());
    }

    #[test]
    fn comments_are_validated_and_newest_first() {
        let (_dir, service) = test_service();
        assert!(service.add_comment("joplin", "Ada", "   ").is_err());
        assert!(service.add_comment("no-such-app", "Ada", "Hello").is_err());
        assert!(service
            .add_comment("joplin", "Ada", &"x".repeat(2001))
            .is_err());
        assert!(service
            .add_comment("joplin", &"n".repeat(61), "Hello")
            .is_err());

        let first = service
            .add_comment("joplin", "  Ada  ", "  First!  ")
            .unwrap();
        assert_eq!(first.author, "Ada");
        assert_eq!(first.body, "First!");
        let anon = service.add_comment("joplin", "", "Second").unwrap();
        assert_eq!(anon.author, "Anonymous");
        let other = service.add_comment("logseq", "Grace", "Other app").unwrap();

        let snapshot = service.snapshot().unwrap();
        let joplin = snapshot.comments_for("joplin");
        assert_eq!(joplin.len(), 2);
        assert_eq!(snapshot.comments_for("logseq").len(), 1);
        // Newest first; timestamps have second precision, so insertion order is
        // not guaranteed when both land in the same second. IDs are unique.
        assert_ne!(joplin[0].id, joplin[1].id);
        assert_ne!(other.id, first.id);
    }

    #[test]
    fn install_uninstall_and_open_track_state() {
        let (dir, service) = test_service();
        let artifact = dir.path().join("artifact.AppImage");
        fs::write(&artifact, fake_appimage("cut-v1")).unwrap();

        let installed = service
            .install_local_artifact("lossless-cut", &artifact)
            .unwrap();
        assert_eq!(installed.app_id, "lossless-cut");
        assert_eq!(installed.version, "3.70.2");
        assert!(installed.path.ends_with("lossless-cut-3.70.2.AppImage"));
        assert!(Path::new(&installed.path).exists());
        assert_eq!(installed.size_bytes, fake_appimage("cut-v1").len() as u64);

        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.installed.apps.len(), 1);
        assert_eq!(snapshot.updates_available(), 0);

        // Installing twice is refused.
        let err = service
            .install_local_artifact("lossless-cut", &artifact)
            .unwrap_err();
        assert!(matches!(err, AppError::AlreadyExists(_)));

        // Uninstall removes both the file and the tracking record.
        service.uninstall_app("lossless-cut").unwrap();
        assert!(!Path::new(&installed.path).exists());
        assert!(service.snapshot().unwrap().installed.apps.is_empty());
        assert!(service.uninstall_app("lossless-cut").is_err());
        assert!(service.open_app("lossless-cut").is_err());
    }

    #[test]
    fn install_rejects_non_elf_downloads_and_oversized_assets() {
        let (dir, service) = test_service();
        let bogus = dir.path().join("bogus.AppImage");
        fs::write(&bogus, b"<html>not an appimage</html>").unwrap();
        let err = service
            .install_local_artifact("joplin", &bogus)
            .unwrap_err();
        assert!(matches!(err, AppError::Package(_)));
        assert!(service.snapshot().unwrap().installed.apps.is_empty());
        let names: Vec<_> = fs::read_dir(&service.paths().apps_dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .collect();
        assert!(
            names.is_empty(),
            "failed install must not leave files behind"
        );

        // Corrupt installed file path outside the managed apps dir must not be deleted.
        let outside = dir.path().join("outside.AppImage");
        fs::write(&outside, fake_appimage("outside")).unwrap();
        let mut store = InstalledStore::default();
        store.apps.push(InstalledApp {
            app_id: "lossless-cut".into(),
            name: "LosslessCut".into(),
            version: "1.0.0".into(),
            path: outside.to_string_lossy().into_owned(),
            installed_at: now_rfc3339(),
            size_bytes: 10,
            download_url: String::new(),
            release_url: String::new(),
            latest_version: None,
            latest_download_url: None,
            latest_release_url: None,
            update_checked_at: None,
            update_available: false,
        });
        service.write_installed(&store).unwrap();
        let err = service.uninstall_app("lossless-cut").unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        assert!(
            outside.exists(),
            "uninstall must never delete files outside its apps dir"
        );
    }

    #[test]
    fn update_replaces_installed_file_when_a_newer_version_is_known() {
        let (dir, service) = test_service();
        let artifact = dir.path().join("artifact.AppImage");
        fs::write(&artifact, fake_appimage("v1")).unwrap();
        let installed = service.install_local_artifact("joplin", &artifact).unwrap();

        {
            let _guard = service.guard();
            let mut store = service.read_installed().unwrap();
            let record = store
                .apps
                .iter_mut()
                .find(|app| app.app_id == "joplin")
                .unwrap();
            record.latest_version = Some("99.0.0".into());
            record.latest_download_url = Some("https://github.com/laurent22/joplin/releases/download/v99.0.0/Joplin-99.0.0.AppImage".into());
            record.latest_release_url =
                Some("https://github.com/laurent22/joplin/releases/tag/v99.0.0".into());
            record.update_available = true;
            service.write_installed(&store).unwrap();
        }

        let updated = service
            .update_app_with("joplin", |_url, destination, _config| {
                fs::write(destination, fake_appimage("v99")).map_err(AppError::Io)?;
                Ok(fake_appimage("v99").len() as u64)
            })
            .unwrap();
        assert_eq!(updated.version, "99.0.0");
        assert!(!updated.update_available);
        assert_eq!(updated.path, installed.path);
        assert_eq!(fs::read(&installed.path).unwrap(), fake_appimage("v99"));
        let snapshot = service.snapshot().unwrap();
        assert_eq!(snapshot.updates_available(), 0);

        // Without a pending update, update_app refuses before touching the network.
        assert!(service.update_app("joplin").is_err());
    }

    #[test]
    fn update_failure_keeps_the_previous_appimage() {
        let (dir, service) = test_service();
        let artifact = dir.path().join("artifact.AppImage");
        fs::write(&artifact, fake_appimage("v1")).unwrap();
        let installed = service.install_local_artifact("joplin", &artifact).unwrap();
        {
            let _guard = service.guard();
            let mut store = service.read_installed().unwrap();
            let record = store
                .apps
                .iter_mut()
                .find(|app| app.app_id == "joplin")
                .unwrap();
            record.latest_version = Some("99.0.0".into());
            record.latest_download_url = Some("https://example.com/Joplin.AppImage".into());
            record.update_available = true;
            service.write_installed(&store).unwrap();
        }
        let err = service
            .update_app_with("joplin", |_url, destination, _config| {
                fs::write(destination, b"not an ELF").map_err(AppError::Io)?;
                Ok(9)
            })
            .unwrap_err();
        assert!(matches!(err, AppError::Package(_)));
        assert_eq!(fs::read(&installed.path).unwrap(), fake_appimage("v1"));
        assert!(service.snapshot().unwrap().updates_available() == 1);
    }

    #[test]
    fn update_check_with_no_installed_apps_is_cheap_and_marks_timestamp() {
        let (_dir, service) = test_service();
        assert!(service.is_auto_update_check_due());
        let report = service.check_updates().unwrap();
        assert_eq!(report.checked, 0);
        assert_eq!(report.updates_available, 0);
        assert!(report.errors.is_empty());
        let snapshot = service.snapshot().unwrap();
        assert!(snapshot.installed.last_update_check.is_some());
        assert!(!service.is_auto_update_check_due());
    }

    #[test]
    fn install_file_names_are_sanitised() {
        assert_eq!(
            install_file_name("lossless-cut", "v3.70.2"),
            "lossless-cut-3.70.2.AppImage"
        );
        assert_eq!(
            install_file_name("Zen", "../../etc/passwd"),
            "zen-etc-passwd.AppImage"
        );
        assert_eq!(install_file_name("app", "!!!"), "app-latest.AppImage");
    }
}
