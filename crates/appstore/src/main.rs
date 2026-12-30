//! Single entry point for AppImage Appstore.
//!
//! Running `appstore` with no subcommand opens the desktop GUI. The
//! subcommands mirror the GUI features so the store can be scripted and
//! tested headlessly; they operate on exactly the same JSON database.

use std::path::PathBuf;

use app_core::model::normalise_category;
use app_core::{AppPaths, AppService, CatalogSnapshot};
use app_ui::state::SortBy;
use app_ui::util::{
    bare_version, compact_count, format_bytes, format_date, format_timestamp, version_label,
    visible_apps,
};
use app_ui::{LaunchOptions, Tab};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;

#[derive(Parser, Debug)]
#[command(
    name = "appstore",
    version,
    about = "AppImage Appstore — browse, submit, install and update Linux AppImages",
    long_about = "AppImage Appstore is a native desktop catalog for human-reviewed Linux AppImages. \
Run without a subcommand to open the store window, or use a subcommand for headless administration."
)]
struct Cli {
    /// Use a repository-style root directory: database/, app-config/, logs/, apps/.
    #[arg(long, global = true, value_name = "DIR")]
    root: Option<PathBuf>,

    /// Print machine-readable JSON where supported.
    #[arg(long, global = true)]
    json: bool,

    /// Open the desktop window on this tab.
    #[arg(long, value_enum, value_name = "TAB")]
    tab: Option<TabArg>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum TabArg {
    Discover,
    Spotlight,
    Updates,
    Review,
}

impl From<TabArg> for Tab {
    fn from(value: TabArg) -> Self {
        match value {
            TabArg::Discover => Tab::Discover,
            TabArg::Spotlight => Tab::Spotlight,
            TabArg::Updates => Tab::Updates,
            TabArg::Review => Tab::Review,
        }
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    /// List approved apps in the catalog.
    List {
        /// Search names, summaries, topics, repositories, licenses and providers.
        #[arg(long)]
        search: Option<String>,
        /// Restrict to one category (for example "Office" or "Audio & Video").
        #[arg(long)]
        category: Option<String>,
        /// Only show apps that are currently installed.
        #[arg(long)]
        installed: bool,
    },
    /// Show full details for one approved app.
    Show {
        /// App id, as printed by `appstore list`.
        app: String,
    },
    /// Submit a GitHub or GitLab repository for human review.
    Submit {
        /// Repository URL: https://github.com/owner/repo or https://gitlab.com/group/project.
        url: String,
        /// Override the auto-detected category.
        #[arg(long)]
        category: Option<String>,
        /// Notes for the reviewer.
        #[arg(long)]
        notes: Option<String>,
    },
    /// Approve a pending submission and publish it to the catalog.
    Approve {
        /// Submission id, as printed by `appstore status`.
        id: String,
    },
    /// Reject a pending submission; it stays out of the catalog.
    Reject {
        /// Submission id.
        id: String,
        /// Reason recorded in the review history.
        #[arg(long)]
        note: Option<String>,
    },
    /// Download, validate and install the latest AppImage for an app.
    Install {
        /// App id.
        app: String,
    },
    /// Remove an installed AppImage and its tracking record.
    Uninstall {
        /// App id.
        app: String,
    },
    /// Launch an installed AppImage.
    Open {
        /// App id.
        app: String,
    },
    /// List local comments for an app.
    Comments {
        /// App id.
        app: String,
    },
    /// Add a local comment to an app.
    AddComment {
        /// App id.
        app: String,
        /// Comment text.
        #[arg(long)]
        body: String,
        /// Display name (defaults to Anonymous).
        #[arg(long)]
        author: Option<String>,
    },
    /// Check installed apps for newer releases once, now.
    CheckUpdates,
    /// Download and apply a pending update in place.
    Update {
        /// App id of an installed app with an available update.
        app: String,
    },
    /// Summarise catalog, review queue, installed apps and paths.
    Status,
}

fn main() {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let Some(command) = cli.command else {
        let root_mode = cli.root.is_some();
        let paths = cli
            .root
            .map(AppPaths::rooted)
            .unwrap_or_else(AppPaths::discover);
        let options = LaunchOptions {
            paths,
            root_mode,
            initial_tab: cli.tab.map(Into::into),
        };
        return app_ui::run(options);
    };

    let service = open_service(cli.root.as_deref())?;
    let json = cli.json;

    match command {
        Command::List {
            search,
            category,
            installed,
        } => cmd_list(
            &service,
            search.as_deref(),
            category.as_deref(),
            installed,
            json,
        ),
        Command::Show { app } => cmd_show(&service, &app, json),
        Command::Submit {
            url,
            category,
            notes,
        } => cmd_submit(&service, &url, category.as_deref(), notes.as_deref(), json),
        Command::Approve { id } => cmd_approve(&service, &id, json),
        Command::Reject { id, note } => cmd_reject(&service, &id, note.as_deref(), json),
        Command::Install { app } => cmd_install(&service, &app, json),
        Command::Uninstall { app } => cmd_uninstall(&service, &app, json),
        Command::Open { app } => cmd_open(&service, &app, json),
        Command::Comments { app } => cmd_comments(&service, &app, json),
        Command::AddComment { app, body, author } => {
            cmd_add_comment(&service, &app, author.as_deref(), &body, json)
        }
        Command::CheckUpdates => cmd_check_updates(&service, json),
        Command::Update { app } => cmd_update(&service, &app, json),
        Command::Status => cmd_status(&service, json),
    }
}

fn open_service(root: Option<&std::path::Path>) -> Result<AppService, String> {
    match root {
        Some(root) => AppService::open(AppPaths::rooted(root), true),
        None => AppService::open(AppPaths::discover(), false),
    }
    .map_err(|err| err.to_string())
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
    println!("{text}");
    Ok(())
}

/// Left-align `text` in `width` characters, adding an ellipsis when it does
/// not fit.
fn fit(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count > width {
        let mut cut: String = text.chars().take(width.saturating_sub(1)).collect();
        cut.push('…');
        cut
    } else {
        format!("{text:<width$}")
    }
}

fn find_app<'a>(
    snapshot: &'a CatalogSnapshot,
    needle: &str,
) -> Option<&'a app_core::model::AppEntry> {
    let needle = needle.trim();
    snapshot.app(needle).or_else(|| {
        let lower = needle.to_ascii_lowercase();
        snapshot
            .apps
            .iter()
            .find(|app| app.name.to_ascii_lowercase() == lower)
    })
}

fn display_installed(snapshot: &CatalogSnapshot, app_id: &str) -> String {
    match snapshot.installed.find(app_id) {
        Some(record) if record.update_available => format!(
            "installed {} (update available: {})",
            version_label(&record.version),
            version_label(record.latest_version.as_deref().unwrap_or("?"))
        ),
        Some(record) => format!("installed {}", version_label(&record.version)),
        None => "not installed".into(),
    }
}

fn cmd_list(
    service: &AppService,
    search: Option<&str>,
    category: Option<&str>,
    installed: bool,
    json: bool,
) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let category = category.map(normalise_category);
    let mut apps = visible_apps(
        &snapshot.apps,
        search.unwrap_or(""),
        category.as_deref(),
        SortBy::Stars,
    );
    if installed {
        apps.retain(|app| snapshot.installed.find(&app.id).is_some());
    }
    if json {
        let rows: Vec<serde_json::Value> = apps
            .iter()
            .map(|app| {
                let record = snapshot.installed.find(&app.id);
                json!({
                    "id": app.id,
                    "name": app.name,
                    "category": app.category,
                    "summary": app.summary,
                    "version": app.version().map(bare_version),
                    "stars": app.stars,
                    "forks": app.forks,
                    "license": app.license,
                    "source": app.source.url,
                    "asset_size": app.asset().map(|asset| asset.size),
                    "installed": record.map(|record| json!({
                        "version": record.version,
                        "path": record.path,
                        "update_available": record.update_available,
                        "latest_version": record.latest_version,
                    })),
                })
            })
            .collect();
        return print_json(&rows);
    }

    if apps.is_empty() {
        println!("No approved apps match.");
        return Ok(());
    }
    println!(
        "{} {}  {}  {}  {}  STATE",
        fit("ID", 22),
        fit("NAME", 26),
        fit("CATEGORY", 15),
        fit("VERSION", 13),
        fit("STARS", 7)
    );
    for app in apps {
        let version = app
            .version()
            .map(version_label)
            .unwrap_or_else(|| "—".into());
        let state = display_installed(&snapshot, &app.id);
        println!(
            "{}  {}  {}  {}  {}  {}",
            fit(&app.id, 22),
            fit(&app.name, 26),
            fit(&app.category, 15),
            fit(&version, 13),
            fit(&compact_count(app.stars), 7),
            state
        );
    }
    Ok(())
}

fn cmd_show(service: &AppService, needle: &str, json: bool) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let app =
        find_app(&snapshot, needle).ok_or_else(|| format!("no approved app matches `{needle}`"))?;
    let record = snapshot.installed.find(&app.id);
    if json {
        return print_json(&json!({ "app": app, "installed": record }));
    }

    println!("{}  ({})", app.name, app.id);
    println!(
        "{}",
        "=".repeat(app.name.chars().count() + app.id.chars().count() + 4)
    );
    println!("Category:   {}", app.category);
    println!("Summary:    {}", app.summary);
    println!(
        "Source:     {} ({})",
        app.source.url,
        app.source.provider.label()
    );
    println!(
        "Stars:      {} ({})   Forks: {}",
        compact_count(app.stars),
        app.stars,
        app.forks
    );
    println!(
        "License:    {}",
        app.license.as_deref().unwrap_or("Not specified")
    );
    if let Some(homepage) = &app.homepage {
        println!("Homepage:   {homepage}");
    }
    if !app.topics.is_empty() {
        println!("Topics:     {}", app.topics.join(", "));
    }
    match app.latest_release.as_ref() {
        Some(release) => {
            println!(
                "Release:    {} (published {})",
                version_label(&release.version),
                format_date(&release.published_at)
            );
            match &release.asset {
                Some(asset) => {
                    println!("AppImage:   {} ({})", asset.name, format_bytes(asset.size))
                }
                None => println!("AppImage:   no x86_64 AppImage in the latest release"),
            }
        }
        None => println!("Release:    no published release"),
    }
    println!("Screenshots: {}", app.screenshots.len());
    println!("Added:      {}", format_timestamp(&app.added_at));
    println!(
        "Metadata:   fetched {}",
        format_timestamp(&app.metadata_fetched_at)
    );
    println!("Status:     {}", display_installed(&snapshot, &app.id));
    if let Some(record) = record {
        println!(
            "Installed:  {} at {}",
            version_label(&record.version),
            record.path
        );
    }
    println!();
    println!("Description");
    println!("-----------");
    println!("{}", app.description.trim());
    if let Some(release) = &app.latest_release {
        if !release.notes.trim().is_empty() {
            println!();
            let label = version_label(&release.version);
            println!("Release notes ({label})");
            println!("{}", "-".repeat(label.chars().count() + 15));
            println!("{}", release.notes.trim());
        }
    }
    Ok(())
}

fn cmd_submit(
    service: &AppService,
    url: &str,
    category: Option<&str>,
    notes: Option<&str>,
    json: bool,
) -> Result<(), String> {
    let submission = service
        .submit_app(url, category, notes.unwrap_or(""))
        .map_err(|err| err.to_string())?;
    if json {
        return print_json(&submission);
    }
    println!(
        "Submitted {} for review as `{}`.",
        submission.metadata.name, submission.id
    );
    println!("It stays private in the review queue until a human approves it.");
    println!(
        "Run `appstore approve {}` or `appstore reject {}` to review it.",
        submission.id, submission.id
    );
    Ok(())
}

fn cmd_approve(service: &AppService, id: &str, json: bool) -> Result<(), String> {
    let entry = service
        .approve_submission(id)
        .map_err(|err| err.to_string())?;
    if json {
        return print_json(&entry);
    }
    println!(
        "Approved `{}`: {} is now published in the catalog as `{}`.",
        id, entry.name, entry.id
    );
    Ok(())
}

fn cmd_reject(
    service: &AppService,
    id: &str,
    note: Option<&str>,
    json: bool,
) -> Result<(), String> {
    let submission = service
        .reject_submission(id, note.unwrap_or(""))
        .map_err(|err| err.to_string())?;
    if json {
        return print_json(&submission);
    }
    println!(
        "Rejected `{}` ({}). It is not in the catalog.",
        submission.id, submission.metadata.name
    );
    if let Some(note) = &submission.review_note {
        if note != "Rejected" {
            println!("Review note: {note}");
        }
    }
    Ok(())
}

fn cmd_install(service: &AppService, app_id: &str, json: bool) -> Result<(), String> {
    let record = service.install_app(app_id).map_err(|err| err.to_string())?;
    if json {
        return print_json(&record);
    }
    println!(
        "Installed {} {} to {} ({}).",
        record.name,
        version_label(&record.version),
        record.path,
        format_bytes(record.size_bytes)
    );
    Ok(())
}

fn cmd_uninstall(service: &AppService, app_id: &str, json: bool) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let name = snapshot
        .installed
        .find(app_id)
        .map(|record| record.name.clone())
        .or_else(|| snapshot.app(app_id).map(|app| app.name.clone()))
        .unwrap_or_else(|| app_id.to_string());
    service
        .uninstall_app(app_id)
        .map_err(|err| err.to_string())?;
    if json {
        return print_json(&json!({ "uninstalled": app_id, "name": name }));
    }
    println!("Uninstalled {name} (`{app_id}`).");
    Ok(())
}

fn cmd_open(service: &AppService, app_id: &str, json: bool) -> Result<(), String> {
    service.open_app(app_id).map_err(|err| err.to_string())?;
    if json {
        return print_json(&json!({ "opened": app_id }));
    }
    println!("Launched `{app_id}`.");
    Ok(())
}

fn cmd_comments(service: &AppService, app_id: &str, json: bool) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let app =
        find_app(&snapshot, app_id).ok_or_else(|| format!("no approved app matches `{app_id}`"))?;
    let comments = snapshot.comments_for(&app.id);
    if json {
        return print_json(&comments);
    }
    if comments.is_empty() {
        println!("No comments for {} yet.", app.name);
        return Ok(());
    }
    println!("Comments for {} ({}):", app.name, comments.len());
    for comment in comments {
        println!(
            "[{}] {}: {}",
            format_timestamp(&comment.created_at),
            comment.author,
            comment.body
        );
    }
    Ok(())
}

fn cmd_add_comment(
    service: &AppService,
    app_id: &str,
    author: Option<&str>,
    body: &str,
    json: bool,
) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let app =
        find_app(&snapshot, app_id).ok_or_else(|| format!("no approved app matches `{app_id}`"))?;
    let comment = service
        .add_comment(&app.id, author.unwrap_or(""), body)
        .map_err(|err| err.to_string())?;
    if json {
        return print_json(&comment);
    }
    println!("Comment added to {} as {}.", app.name, comment.author);
    Ok(())
}

fn cmd_check_updates(service: &AppService, json: bool) -> Result<(), String> {
    let report = service.check_updates().map_err(|err| err.to_string())?;
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let updates: Vec<serde_json::Value> = snapshot
        .installed
        .apps
        .iter()
        .filter(|record| record.update_available)
        .map(|record| {
            json!({
                "app_id": record.app_id,
                "name": record.name,
                "installed_version": record.version,
                "latest_version": record.latest_version,
                "path": record.path,
            })
        })
        .collect();
    if json {
        return print_json(&json!({ "report": report, "updates": updates }));
    }
    println!(
        "Checked {} installed app{} at {}: {} update(s) available, {} issue(s).",
        report.checked,
        if report.checked == 1 { "" } else { "s" },
        format_timestamp(&report.checked_at),
        report.updates_available,
        report.errors.len()
    );
    for record in snapshot
        .installed
        .apps
        .iter()
        .filter(|record| record.update_available)
    {
        println!(
            "  update  {}: {} -> {}",
            record.name,
            version_label(&record.version),
            record.latest_version.as_deref().unwrap_or("?")
        );
    }
    for issue in &report.errors {
        let name = snapshot
            .installed
            .find(&issue.app_id)
            .map(|record| record.name.clone())
            .or_else(|| snapshot.app(&issue.app_id).map(|app| app.name.clone()))
            .unwrap_or_else(|| issue.app_id.clone());
        println!("  issue   {name}: {}", issue.message);
    }
    Ok(())
}

fn cmd_update(service: &AppService, app_id: &str, json: bool) -> Result<(), String> {
    let record = service.update_app(app_id).map_err(|err| err.to_string())?;
    if json {
        return print_json(&record);
    }
    println!(
        "Updated {} to {} at {} ({}).",
        record.name,
        version_label(&record.version),
        record.path,
        format_bytes(record.size_bytes)
    );
    Ok(())
}

fn cmd_status(service: &AppService, json: bool) -> Result<(), String> {
    let snapshot = service.snapshot().map_err(|err| err.to_string())?;
    let pending = snapshot.pending_submissions();
    let updates = snapshot.updates_available();
    if json {
        return print_json(&json!({
            "version": env!("CARGO_PKG_VERSION"),
            "apps": snapshot.apps.len(),
            "pending_submissions": pending.len(),
            "submissions": snapshot.submissions.len(),
            "comments": snapshot.comments.len(),
            "installed": snapshot.installed.apps.len(),
            "updates_available": updates,
            "last_update_check": snapshot.installed.last_update_check,
            "data_dir": snapshot.data_dir,
            "config_dir": snapshot.config_dir,
            "log_dir": snapshot.log_dir,
            "apps_dir": snapshot.apps_dir,
        }));
    }
    println!("AppImage Appstore v{}", env!("CARGO_PKG_VERSION"));
    println!("Approved apps:      {}", snapshot.apps.len());
    println!(
        "Pending submissions: {} ({} total)",
        pending.len(),
        snapshot.submissions.len()
    );
    println!("Comments:           {}", snapshot.comments.len());
    println!(
        "Installed apps:     {} ({} update(s) available)",
        snapshot.installed.apps.len(),
        updates
    );
    println!(
        "Last update check:  {}",
        snapshot
            .installed
            .last_update_check
            .as_deref()
            .map(format_timestamp)
            .unwrap_or_else(|| "never".into())
    );
    println!("Data directory:     {}", snapshot.data_dir.display());
    println!("Config directory:   {}", snapshot.config_dir.display());
    println!("Log directory:      {}", snapshot.log_dir.display());
    println!("Apps directory:     {}", snapshot.apps_dir.display());
    if !pending.is_empty() {
        println!();
        println!("Waiting for review:");
        for submission in pending {
            println!(
                "  {}  {}  ({})",
                submission.id, submission.metadata.name, submission.source_url
            );
        }
    }
    Ok(())
}
