//! UI state, navigation types, and the action channel from views back to the
//! application controller.
//!
//! Views never touch the filesystem, network, or background jobs directly.
//! They read an immutable [`CatalogSnapshot`], mutate ephemeral [`UiState`],
//! and push [`Action`] values to be executed after the frame is drawn.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use app_core::model::{InstalledApp, UpdateIssue, UpdateReport};
use app_core::service::CatalogSnapshot;

use crate::images::ImageCache;
use crate::theme::Palette;

pub const CATEGORY_AUTO: &str = "Auto-detect";

pub const KEY_UPDATE_CHECK: &str = "update-check";
pub const KEY_SUBMIT: &str = "submit";

/// Top-level destinations in the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Discover,
    Spotlight,
    Updates,
    Review,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Discover, Tab::Spotlight, Tab::Updates, Tab::Review];

    pub fn key(self) -> &'static str {
        match self {
            Tab::Discover => "discover",
            Tab::Spotlight => "spotlight",
            Tab::Updates => "updates",
            Tab::Review => "review",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "discover" | "browse" | "catalog" | "apps" => Some(Tab::Discover),
            "spotlight" | "new" | "newest" => Some(Tab::Spotlight),
            "updates" | "update" => Some(Tab::Updates),
            "review" | "submissions" | "queue" => Some(Tab::Review),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Discover => "Discover",
            Tab::Spotlight => "Spotlight",
            Tab::Updates => "Updates",
            Tab::Review => "Review",
        }
    }
}

/// Sort order for the catalog grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Stars,
    RecentlyAdded,
    RecentlyUpdated,
    Name,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [
        SortBy::Stars,
        SortBy::RecentlyAdded,
        SortBy::RecentlyUpdated,
        SortBy::Name,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Stars => "Most popular",
            SortBy::RecentlyAdded => "Recently added",
            SortBy::RecentlyUpdated => "Recently updated",
            SortBy::Name => "Name (A–Z)",
        }
    }
}

/// Catalog presentation mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    Grid,
    List,
}

impl LayoutMode {
    pub fn from_config(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "list" => LayoutMode::List,
            _ => LayoutMode::Grid,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

impl ToastKind {
    pub fn duration(self) -> Duration {
        match self {
            ToastKind::Success | ToastKind::Info => Duration::from_secs(6),
            ToastKind::Error => Duration::from_secs(9),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub created: Instant,
    pub duration: Duration,
}

impl Toast {
    pub fn expired(&self) -> bool {
        self.created.elapsed() >= self.duration
    }
}

/// Open modal dialog. Only one can be active at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modal {
    ConfirmInstall { app_id: String },
    ConfirmUninstall { app_id: String },
    ConfirmUpdate { app_id: String },
    Submit,
    Approve { submission_id: String },
    Reject { submission_id: String },
}

/// Full-window screenshot viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lightbox {
    pub app_id: String,
    pub index: usize,
}

/// What a background job is doing for an app, for button labels and spinners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Installing,
    Uninstalling,
    Updating,
}

pub fn key_install(app_id: &str) -> String {
    format!("install:{app_id}")
}

pub fn key_uninstall(app_id: &str) -> String {
    format!("uninstall:{app_id}")
}

pub fn key_update(app_id: &str) -> String {
    format!("update:{app_id}")
}

pub fn app_activity(in_flight: &HashSet<String>, app_id: &str) -> Option<Activity> {
    if in_flight.contains(&key_install(app_id)) {
        Some(Activity::Installing)
    } else if in_flight.contains(&key_uninstall(app_id)) {
        Some(Activity::Uninstalling)
    } else if in_flight.contains(&key_update(app_id)) {
        Some(Activity::Updating)
    } else {
        None
    }
}

/// Actions emitted by views and executed by the application controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    GoTab(Tab),
    OpenDetail(String),
    BackFromDetail,
    CycleTheme,
    ClearSearch,
    ConfirmInstall(String),
    ConfirmUninstall(String),
    ConfirmUpdate(String),
    OpenApp(String),
    CheckUpdates,
    Submit {
        url: String,
        category: Option<String>,
        notes: String,
    },
    ConfirmApprove(String),
    ConfirmReject {
        id: String,
        note: String,
    },
    AddComment {
        app_id: String,
        author: String,
        body: String,
    },
    OpenUrl(String),
    OpenFolder,
    OpenLightbox {
        app_id: String,
        index: usize,
    },
    CloseLightbox,
    LightboxStep(i32),
    DismissToast(u64),
    CloseModal,
}

/// Ephemeral interface state that is not persisted.
pub struct UiState {
    pub tab: Tab,
    pub selected_app: Option<String>,
    pub search: String,
    pub category: Option<String>,
    pub installed_only: bool,
    pub sort: SortBy,
    pub layout: LayoutMode,
    pub theme_pref: String,
    pub applied_theme: Option<String>,
    pub modal: Option<Modal>,
    pub submit_url: String,
    pub submit_notes: String,
    pub submit_category: String,
    pub submit_error: Option<String>,
    pub submit_busy: bool,
    pub submit_focus: bool,
    pub approve_error: Option<String>,
    pub reject_note: String,
    pub reject_error: Option<String>,
    pub comment_author: String,
    pub comment_body: String,
    pub comment_error: Option<String>,
    pub detail_shot: usize,
    pub lightbox: Option<Lightbox>,
    pub toasts: Vec<Toast>,
    next_toast_id: u64,
    pub focus_search: bool,
    pub scroll_to_top: bool,
    pub last_update_report: Option<UpdateReport>,
    pub update_issues: Vec<UpdateIssue>,
}

impl UiState {
    pub fn new(snapshot: &CatalogSnapshot) -> Self {
        Self {
            tab: Tab::Discover,
            selected_app: None,
            search: String::new(),
            category: None,
            installed_only: false,
            sort: SortBy::Stars,
            layout: LayoutMode::from_config(&snapshot.config.layout),
            theme_pref: snapshot.config.theme.clone(),
            applied_theme: None,
            modal: None,
            submit_url: String::new(),
            submit_notes: String::new(),
            submit_category: CATEGORY_AUTO.to_string(),
            submit_error: None,
            submit_busy: false,
            submit_focus: false,
            approve_error: None,
            reject_note: String::new(),
            reject_error: None,
            comment_author: String::new(),
            comment_body: String::new(),
            comment_error: None,
            detail_shot: 0,
            lightbox: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            focus_search: false,
            scroll_to_top: false,
            last_update_report: None,
            update_issues: Vec::new(),
        }
    }

    pub fn go_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.selected_app = None;
        self.lightbox = None;
        self.scroll_to_top = true;
    }

    pub fn open_detail(&mut self, app_id: &str) {
        self.selected_app = Some(app_id.to_string());
        self.detail_shot = 0;
        self.comment_body.clear();
        self.comment_error = None;
        self.lightbox = None;
        self.scroll_to_top = true;
    }

    pub fn back(&mut self) {
        self.selected_app = None;
        self.lightbox = None;
        self.scroll_to_top = true;
    }

    pub fn push_toast(&mut self, kind: ToastKind, message: impl Into<String>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        if self.toasts.len() >= 4 {
            self.toasts.remove(0);
        }
        let toast = Toast {
            id,
            kind,
            message: message.into(),
            created: Instant::now(),
            duration: kind.duration(),
        };
        self.toasts.push(toast);
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|toast| toast.id != id);
    }

    /// Remove expired toasts; returns true while any remain (for repaint
    /// scheduling).
    pub fn expire_toasts(&mut self) -> bool {
        self.toasts.retain(|toast| !toast.expired());
        !self.toasts.is_empty()
    }

    pub fn open_submit_modal(&mut self) {
        self.submit_error = None;
        self.submit_focus = true;
        self.modal = Some(Modal::Submit);
    }

    /// Update-check currently running (either automatic or manual).
    pub fn checking_updates(&self, in_flight: &HashSet<String>) -> bool {
        in_flight.contains(KEY_UPDATE_CHECK)
    }
}

/// Borrowed view of everything a view function needs. Destructure this at the
/// top of a view so individual fields can be borrowed independently.
pub struct ViewCtx<'a> {
    pub snapshot: &'a CatalogSnapshot,
    pub state: &'a mut UiState,
    pub images: &'a mut ImageCache,
    pub in_flight: &'a HashSet<String>,
    pub palette: Palette,
    pub actions: &'a mut Vec<Action>,
}

impl ViewCtx<'_> {
    pub fn installed(&self, app_id: &str) -> Option<&InstalledApp> {
        self.snapshot.installed.find(app_id)
    }
}
