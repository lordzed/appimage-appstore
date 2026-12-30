//! Application controller: owns the service handle, the loaded snapshot, UI
//! state, background job scheduling, and the eframe `App` implementation.

use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use app_core::model::{AppEntry, InstalledApp, Submission, UpdateReport};
use app_core::{platform, AppPaths, AppService};
use eframe::egui::{self, Context, Key};
use egui::{Align, Frame, Layout, Margin, RichText};

use crate::components::{self, ButtonKind};
use crate::images::ImageCache;
use crate::state::{
    key_install, key_uninstall, key_update, Action, Modal, Tab, ToastKind, UiState, ViewCtx,
    KEY_SUBMIT, KEY_UPDATE_CHECK,
};
use crate::theme::{self, Palette};
use crate::views;

/// Options for launching the desktop UI.
pub struct LaunchOptions {
    pub paths: AppPaths,
    /// Use the repository layout (`database/`, `app-config/`, `apps/`, `logs/`)
    /// and ignore `config.apps_dir`.
    pub root_mode: bool,
    pub initial_tab: Option<Tab>,
}

fn key_approve(submission_id: &str) -> String {
    format!("approve:{submission_id}")
}

fn key_reject(submission_id: &str) -> String {
    format!("reject:{submission_id}")
}

/// Messages sent from background worker threads back to the UI thread.
enum JobMsg {
    Installed {
        app_id: String,
        result: Result<InstalledApp, String>,
    },
    Uninstalled {
        app_id: String,
        result: Result<(), String>,
    },
    Updated {
        app_id: String,
        result: Result<InstalledApp, String>,
    },
    UpdateChecked {
        auto: bool,
        result: Result<UpdateReport, String>,
    },
    Submitted {
        result: Result<Submission, String>,
    },
    Approved {
        submission_id: String,
        result: Result<AppEntry, String>,
    },
    Rejected {
        submission_id: String,
        result: Result<Submission, String>,
    },
    Opened {
        app_id: String,
        result: Result<(), String>,
    },
}

pub struct AppStoreApp {
    service: AppService,
    snapshot: app_core::CatalogSnapshot,
    state: UiState,
    images: ImageCache,
    in_flight: HashSet<String>,
    tx: Sender<JobMsg>,
    rx: Receiver<JobMsg>,
    ctx: Context,
}

impl AppStoreApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        service: AppService,
        snapshot: app_core::CatalogSnapshot,
        initial_tab: Option<Tab>,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        let mut state = UiState::new(&snapshot);
        if let Some(tab) = initial_tab {
            state.tab = tab;
        }
        theme::apply(&ctx, &state.theme_pref);
        state.applied_theme = Some(state.theme_pref.clone());
        let images = ImageCache::new(
            snapshot.config.request_timeout_secs,
            snapshot.config.max_image_bytes(),
        );
        let (tx, rx) = channel();
        let mut app = Self {
            service,
            snapshot,
            state,
            images,
            in_flight: HashSet::new(),
            tx,
            rx,
            ctx,
        };

        // F2: once-a-day update check on the first launch of each UTC day.
        let should_auto_check = app.snapshot.config.check_updates_on_startup
            && !app.snapshot.installed.apps.is_empty()
            && app.service.is_auto_update_check_due();
        if should_auto_check {
            app.start_check_updates(true);
        }
        app
    }

    // -----------------------------------------------------------------
    // Background jobs
    // -----------------------------------------------------------------

    /// Spawn a worker thread that runs `job` and delivers its [`JobMsg`].
    /// `key` is inserted into `in_flight` to prevent duplicate work. Returns
    /// false when the key was already busy or the thread could not start.
    fn spawn_job<F>(&mut self, key: Option<&str>, thread_name: &'static str, job: F) -> bool
    where
        F: FnOnce() -> JobMsg + Send + 'static,
    {
        if let Some(key) = key {
            if !self.in_flight.insert(key.to_string()) {
                return false;
            }
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name(thread_name.to_string())
            .spawn(move || {
                let message = job();
                let _ = tx.send(message);
                ctx.request_repaint();
            });
        if let Err(err) = spawned {
            if let Some(key) = key {
                self.in_flight.remove(key);
            }
            self.state.push_toast(
                ToastKind::Error,
                format!("Could not start a background task: {err}"),
            );
            return false;
        }
        true
    }

    fn start_install(&mut self, app_id: &str) {
        let id = app_id.to_string();
        let key = key_install(&id);
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(Some(&key), "appstore-install", move || {
            let result = service.install_app(&job_id).map_err(|err| err.to_string());
            JobMsg::Installed {
                app_id: job_id,
                result,
            }
        });
    }

    fn start_uninstall(&mut self, app_id: &str) {
        let id = app_id.to_string();
        let key = key_uninstall(&id);
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(Some(&key), "appstore-uninstall", move || {
            let result = service
                .uninstall_app(&job_id)
                .map_err(|err| err.to_string());
            JobMsg::Uninstalled {
                app_id: job_id,
                result,
            }
        });
    }

    fn start_update(&mut self, app_id: &str) {
        let id = app_id.to_string();
        let key = key_update(&id);
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(Some(&key), "appstore-update", move || {
            let result = service.update_app(&job_id).map_err(|err| err.to_string());
            JobMsg::Updated {
                app_id: job_id,
                result,
            }
        });
    }

    fn start_open(&mut self, app_id: &str) {
        let id = app_id.to_string();
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(None, "appstore-open", move || {
            let result = service.open_app(&job_id).map_err(|err| err.to_string());
            JobMsg::Opened {
                app_id: job_id,
                result,
            }
        });
    }

    fn start_check_updates(&mut self, auto: bool) {
        let service = self.service.clone();
        self.spawn_job(Some(KEY_UPDATE_CHECK), "appstore-update-check", move || {
            let result = service.check_updates().map_err(|err| err.to_string());
            JobMsg::UpdateChecked { auto, result }
        });
    }

    fn start_submit(&mut self, url: String, category: Option<String>, notes: String) -> bool {
        let service = self.service.clone();
        self.spawn_job(Some(KEY_SUBMIT), "appstore-submit", move || {
            let result = service
                .submit_app(&url, category.as_deref(), &notes)
                .map_err(|err| err.to_string());
            JobMsg::Submitted { result }
        })
    }

    fn start_approve(&mut self, submission_id: &str) {
        let id = submission_id.to_string();
        let key = key_approve(&id);
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(Some(&key), "appstore-approve", move || {
            let result = service
                .approve_submission(&job_id)
                .map_err(|err| err.to_string());
            JobMsg::Approved {
                submission_id: job_id,
                result,
            }
        });
    }

    fn start_reject(&mut self, submission_id: &str, note: String) {
        let id = submission_id.to_string();
        let key = key_reject(&id);
        let service = self.service.clone();
        let job_id = id.clone();
        self.spawn_job(Some(&key), "appstore-reject", move || {
            let result = service
                .reject_submission(&job_id, &note)
                .map_err(|err| err.to_string());
            JobMsg::Rejected {
                submission_id: job_id,
                result,
            }
        });
    }

    fn display_name(&self, app_id: &str) -> String {
        self.snapshot
            .app(app_id)
            .map(|app| app.name.clone())
            .or_else(|| {
                self.snapshot
                    .installed
                    .find(app_id)
                    .map(|record| record.name.clone())
            })
            .unwrap_or_else(|| app_id.to_string())
    }

    fn reload_snapshot(&mut self) {
        match self.service.snapshot() {
            Ok(snapshot) => self.snapshot = snapshot,
            Err(err) => self.state.push_toast(
                ToastKind::Error,
                format!("Could not reload the store: {err}"),
            ),
        }
    }

    fn refresh_all(&mut self) {
        self.reload_snapshot();
        if !self.snapshot.installed.apps.is_empty() && !self.in_flight.contains(KEY_UPDATE_CHECK) {
            self.start_check_updates(false);
        }
    }

    // -----------------------------------------------------------------
    // Job results
    // -----------------------------------------------------------------

    fn handle_job(&mut self, msg: JobMsg) {
        match msg {
            JobMsg::Installed { app_id, result } => {
                self.in_flight.remove(&key_install(&app_id));
                let name = self.display_name(&app_id);
                match result {
                    Ok(record) => {
                        self.state.push_toast(
                            ToastKind::Success,
                            format!(
                                "{} {} installed. Manage it from the Updates page.",
                                record.name,
                                crate::util::version_label(&record.version)
                            ),
                        );
                        self.reload_snapshot();
                    }
                    Err(err) => self
                        .state
                        .push_toast(ToastKind::Error, format!("Could not install {name}: {err}")),
                }
            }
            JobMsg::Uninstalled { app_id, result } => {
                self.in_flight.remove(&key_uninstall(&app_id));
                let name = self.display_name(&app_id);
                match result {
                    Ok(()) => {
                        self.state
                            .push_toast(ToastKind::Success, format!("{name} was uninstalled."));
                        self.reload_snapshot();
                    }
                    Err(err) => self.state.push_toast(
                        ToastKind::Error,
                        format!("Could not uninstall {name}: {err}"),
                    ),
                }
            }
            JobMsg::Updated { app_id, result } => {
                self.in_flight.remove(&key_update(&app_id));
                let name = self.display_name(&app_id);
                match result {
                    Ok(record) => {
                        self.state.push_toast(
                            ToastKind::Success,
                            format!(
                                "{} updated to {}.",
                                record.name,
                                crate::util::version_label(&record.version)
                            ),
                        );
                        self.reload_snapshot();
                    }
                    Err(err) => self
                        .state
                        .push_toast(ToastKind::Error, format!("Could not update {name}: {err}")),
                }
            }
            JobMsg::UpdateChecked { auto, result } => {
                self.in_flight.remove(KEY_UPDATE_CHECK);
                match result {
                    Ok(report) => {
                        let updates = report.updates_available;
                        let issues = report.errors.len();
                        let checked = report.checked;
                        self.state.update_issues = report.errors.clone();
                        self.state.last_update_report = Some(report);
                        self.reload_snapshot();
                        if !auto {
                            if updates > 0 {
                                let noun = if updates == 1 { "update" } else { "updates" };
                                self.state.push_toast(
                                    ToastKind::Info,
                                    format!(
                                        "Checked {checked} installed app{}: {updates} {noun} available.",
                                        if checked == 1 { "" } else { "s" }
                                    ),
                                );
                            } else if issues > 0 {
                                self.state.push_toast(
                                    ToastKind::Error,
                                    format!(
                                        "Checked {checked} installed app{}: {issues} could not be checked.",
                                        if checked == 1 { "" } else { "s" }
                                    ),
                                );
                            } else {
                                self.state.push_toast(
                                    ToastKind::Success,
                                    "All installed apps are up to date.",
                                );
                            }
                        } else if updates > 0 {
                            let noun = if updates == 1 { "update" } else { "updates" };
                            self.state.push_toast(
                                ToastKind::Info,
                                format!("{updates} {noun} available for your installed apps."),
                            );
                        } else if issues > 0 {
                            self.state.push_toast(
                                ToastKind::Error,
                                format!("Update check: {issues} app(s) could not be checked."),
                            );
                        }
                    }
                    Err(err) => self
                        .state
                        .push_toast(ToastKind::Error, format!("Update check failed: {err}")),
                }
            }
            JobMsg::Submitted { result } => {
                self.in_flight.remove(KEY_SUBMIT);
                self.state.submit_busy = false;
                match result {
                    Ok(submission) => {
                        if matches!(self.state.modal, Some(Modal::Submit)) {
                            self.state.modal = None;
                        }
                        self.state.submit_url.clear();
                        self.state.submit_notes.clear();
                        self.state.submit_category = crate::state::CATEGORY_AUTO.to_string();
                        self.state.submit_error = None;
                        self.state.push_toast(
                            ToastKind::Success,
                            format!(
                                "Submitted {} for review. A human reviewer will approve or reject it.",
                                submission.metadata.name
                            ),
                        );
                        self.state.go_tab(Tab::Review);
                        self.reload_snapshot();
                    }
                    Err(err) => {
                        self.state.submit_error = Some(err);
                    }
                }
            }
            JobMsg::Approved {
                submission_id,
                result,
            } => {
                self.in_flight.remove(&key_approve(&submission_id));
                match result {
                    Ok(entry) => {
                        if matches!(self.state.modal, Some(Modal::Approve { .. })) {
                            self.state.modal = None;
                        }
                        self.state.approve_error = None;
                        self.state.push_toast(
                            ToastKind::Success,
                            format!("{} is now live in Discover.", entry.name),
                        );
                        self.reload_snapshot();
                    }
                    Err(err) => {
                        let modal_open = matches!(&self.state.modal, Some(Modal::Approve { submission_id: id }) if id == &submission_id);
                        if modal_open {
                            self.state.approve_error = Some(err);
                        } else {
                            self.state.push_toast(
                                ToastKind::Error,
                                format!("Could not approve submission: {err}"),
                            );
                        }
                    }
                }
            }
            JobMsg::Rejected {
                submission_id,
                result,
            } => {
                self.in_flight.remove(&key_reject(&submission_id));
                match result {
                    Ok(submission) => {
                        if matches!(self.state.modal, Some(Modal::Reject { .. })) {
                            self.state.modal = None;
                        }
                        self.state.reject_error = None;
                        self.state.reject_note.clear();
                        self.state.push_toast(
                            ToastKind::Info,
                            format!(
                                "Rejected {}. It stays out of the catalog.",
                                submission.metadata.name
                            ),
                        );
                        self.reload_snapshot();
                    }
                    Err(err) => {
                        let modal_open = matches!(&self.state.modal, Some(Modal::Reject { submission_id: id }) if id == &submission_id);
                        if modal_open {
                            self.state.reject_error = Some(err);
                        } else {
                            self.state.push_toast(
                                ToastKind::Error,
                                format!("Could not reject submission: {err}"),
                            );
                        }
                    }
                }
            }
            JobMsg::Opened { app_id, result } => {
                if let Err(err) = result {
                    let name = self.display_name(&app_id);
                    self.state
                        .push_toast(ToastKind::Error, format!("Could not open {name}: {err}"));
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Action handling
    // -----------------------------------------------------------------

    fn handle_action(&mut self, action: Action, _ctx: &Context) {
        match action {
            Action::Refresh => self.refresh_all(),
            Action::GoTab(tab) => self.state.go_tab(tab),
            Action::OpenDetail(app_id) => self.state.open_detail(&app_id),
            Action::BackFromDetail => self.state.back(),
            Action::CycleTheme => {
                let next = match self.state.theme_pref.as_str() {
                    "system" => "dark",
                    "dark" => "light",
                    _ => "system",
                };
                self.state.theme_pref = next.to_string();
                self.state.applied_theme = None;
                let label = match next {
                    "dark" => "Dark",
                    "light" => "Light",
                    _ => "System",
                };
                self.state
                    .push_toast(ToastKind::Info, format!("Theme set to {label}."));
            }
            Action::ClearSearch => {
                self.state.search.clear();
                self.state.category = None;
                self.state.installed_only = false;
                self.state.scroll_to_top = true;
            }
            Action::ConfirmInstall(app_id) => self.start_install(&app_id),
            Action::ConfirmUninstall(app_id) => self.start_uninstall(&app_id),
            Action::ConfirmUpdate(app_id) => self.start_update(&app_id),
            Action::OpenApp(app_id) => self.start_open(&app_id),
            Action::CheckUpdates => {
                if !self.in_flight.contains(KEY_UPDATE_CHECK) {
                    self.start_check_updates(false);
                }
            }
            Action::Submit {
                url,
                category,
                notes,
            } => {
                if self.in_flight.contains(KEY_SUBMIT) || self.state.submit_busy {
                    return;
                }
                self.state.submit_error = None;
                self.state.submit_busy = true;
                if !self.start_submit(url, category, notes) {
                    self.state.submit_busy = false;
                }
            }
            Action::ConfirmApprove(submission_id) => {
                if !self.in_flight.contains(&key_approve(&submission_id)) {
                    self.state.approve_error = None;
                    self.start_approve(&submission_id);
                }
            }
            Action::ConfirmReject { id, note } => {
                if self.state.reject_note.chars().count() > 500 {
                    self.state.reject_error =
                        Some("Reason must be 500 characters or fewer.".into());
                    return;
                }
                if !self.in_flight.contains(&key_reject(&id)) {
                    self.state.reject_error = None;
                    self.start_reject(&id, note);
                }
            }
            Action::AddComment {
                app_id,
                author,
                body,
            } => match self.service.add_comment(&app_id, &author, &body) {
                Ok(comment) => {
                    self.state.comment_body.clear();
                    self.state.comment_error = None;
                    self.state.push_toast(
                        ToastKind::Success,
                        format!("Comment posted as {}.", comment.author),
                    );
                    self.reload_snapshot();
                }
                Err(err) => {
                    self.state.comment_error = Some(err.to_string());
                }
            },
            Action::OpenUrl(url) => {
                if let Err(err) = platform::open_url(&url) {
                    self.state
                        .push_toast(ToastKind::Error, format!("Could not open link: {err}"));
                }
            }
            Action::OpenFolder => {
                if let Err(err) = platform::open_folder(&self.snapshot.apps_dir) {
                    self.state.push_toast(
                        ToastKind::Error,
                        format!("Could not open the install folder: {err}"),
                    );
                }
            }
            Action::OpenLightbox { app_id, index } => {
                self.state.lightbox = Some(crate::state::Lightbox { app_id, index });
            }
            Action::CloseLightbox => self.state.lightbox = None,
            Action::LightboxStep(delta) => {
                if let Some(lightbox) = self.state.lightbox.as_mut() {
                    let count = self
                        .snapshot
                        .app(&lightbox.app_id)
                        .map(|app| app.screenshots.len())
                        .unwrap_or(0);
                    if count == 0 {
                        self.state.lightbox = None;
                    } else {
                        let current = lightbox.index as i32;
                        lightbox.index = (current + delta).rem_euclid(count as i32) as usize;
                    }
                }
            }
            Action::DismissToast(id) => self.state.dismiss_toast(id),
            Action::CloseModal => {
                if matches!(self.state.modal, Some(Modal::Submit)) && self.state.submit_busy {
                    return;
                }
                self.state.modal = None;
            }
        }
    }

    // -----------------------------------------------------------------
    // Keyboard shortcuts
    // -----------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let modal_open = self.state.modal.is_some();
        let lightbox_open = self.state.lightbox.is_some();
        let text_focused = ctx.memory(|memory| memory.focused().is_some());

        let (f5, ctrl_r, ctrl_f, esc, digit) = ctx.input(|input| {
            let mut digit = None;
            if input.modifiers.command {
                for (index, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
                    .into_iter()
                    .enumerate()
                {
                    if input.key_pressed(key) {
                        digit = Some(index);
                    }
                }
            }
            (
                input.key_pressed(Key::F5),
                input.modifiers.command && input.key_pressed(Key::R),
                input.modifiers.command && input.key_pressed(Key::F),
                input.key_pressed(Key::Escape),
                digit,
            )
        });

        if f5 || ctrl_r {
            if !modal_open {
                self.refresh_all();
            }
            return;
        }
        if modal_open {
            // Esc and backdrop clicks are handled by the modal itself.
            return;
        }
        if ctrl_f && !lightbox_open {
            if self.state.tab != Tab::Discover || self.state.selected_app.is_some() {
                self.state.go_tab(Tab::Discover);
            }
            self.state.focus_search = true;
        }
        if lightbox_open {
            // The lightbox handles Esc and arrow keys in its own overlay.
            return;
        }
        if let Some(index) = digit {
            self.state.go_tab(Tab::ALL[index]);
        }
        if esc && !text_focused && self.state.selected_app.is_some() {
            self.state.back();
        }
    }

    // -----------------------------------------------------------------
    // Drawing
    // -----------------------------------------------------------------

    fn draw(&mut self, ctx: &Context, pal: Palette) {
        let mut actions: Vec<Action> = Vec::new();
        self.top_bar(ctx, &pal, &mut actions);
        self.sidebar(ctx, &pal, &mut actions);

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(26.0, 20.0)),
            )
            .show(ctx, |ui| {
                let mut view_ctx = ViewCtx {
                    snapshot: &self.snapshot,
                    state: &mut self.state,
                    images: &mut self.images,
                    in_flight: &self.in_flight,
                    palette: pal,
                    actions: &mut actions,
                };
                if view_ctx.state.selected_app.is_some() {
                    views::detail::show(ui, &mut view_ctx);
                } else {
                    match view_ctx.state.tab {
                        Tab::Discover => views::browse::show(ui, &mut view_ctx),
                        Tab::Spotlight => views::spotlight::show(ui, &mut view_ctx),
                        Tab::Updates => views::updates::show(ui, &mut view_ctx),
                        Tab::Review => views::review::show(ui, &mut view_ctx),
                    }
                }
            });

        {
            let mut view_ctx = ViewCtx {
                snapshot: &self.snapshot,
                state: &mut self.state,
                images: &mut self.images,
                in_flight: &self.in_flight,
                palette: pal,
                actions: &mut actions,
            };
            views::modals::show(ctx, &mut view_ctx);
        }
        {
            let mut view_ctx = ViewCtx {
                snapshot: &self.snapshot,
                state: &mut self.state,
                images: &mut self.images,
                in_flight: &self.in_flight,
                palette: pal,
                actions: &mut actions,
            };
            views::overlays::show(ctx, &mut view_ctx);
        }

        for action in actions {
            self.handle_action(action, ctx);
        }
    }

    fn top_bar(&mut self, ctx: &Context, pal: &Palette, actions: &mut Vec<Action>) {
        egui::TopBottomPanel::top("appstore-topbar")
            .frame(Frame::none().fill(pal.panel).inner_margin(Margin {
                left: 18.0,
                right: 18.0,
                top: 11.0,
                bottom: 11.0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if components::brand_button(ui, pal) {
                        actions.push(Action::GoTab(Tab::Discover));
                    }
                    ui.add_space(16.0);
                    let updates = self.snapshot.updates_available();
                    let pending = self.snapshot.pending_submissions().len();
                    for tab in Tab::ALL {
                        let badge = match tab {
                            Tab::Updates => updates,
                            Tab::Review => pending,
                            _ => 0,
                        };
                        let active = self.state.tab == tab;
                        if components::tab_button(ui, pal, tab.label(), badge, active) {
                            actions.push(Action::GoTab(tab));
                        }
                        ui.add_space(2.0);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if components::icon_button(ui, pal, "⟳", "Refresh catalog (F5)", false) {
                            actions.push(Action::Refresh);
                        }
                        let (glyph, tip) = match self.state.theme_pref.as_str() {
                            "dark" => ("🌙", "Theme: Dark — switch to Light"),
                            "light" => ("☀", "Theme: Light — switch to System"),
                            _ => ("◑", "Theme: System — switch to Dark"),
                        };
                        if components::icon_button(ui, pal, glyph, tip, false) {
                            actions.push(Action::CycleTheme);
                        }
                        ui.add_space(4.0);
                        if components::button(ui, pal, "+  Submit app", ButtonKind::Primary, true) {
                            self.state.open_submit_modal();
                        }
                    });
                });
            });
        egui::TopBottomPanel::top("appstore-topbar-line")
            .frame(Frame::none().fill(pal.border))
            .exact_height(1.0)
            .show(ctx, |_| {});
    }

    fn sidebar(&mut self, ctx: &Context, pal: &Palette, actions: &mut Vec<Action>) {
        egui::SidePanel::left("appstore-sidebar")
            .resizable(false)
            .exact_width(232.0)
            .frame(Frame::none().fill(pal.panel).inner_margin(Margin {
                left: 14.0,
                right: 14.0,
                top: 14.0,
                bottom: 12.0,
            }))
            .show(ctx, |ui| {
                if components::search_box(
                    ui,
                    pal,
                    &mut self.state.search,
                    &mut self.state.focus_search,
                ) {
                    if self.state.tab != Tab::Discover || self.state.selected_app.is_some() {
                        self.state.go_tab(Tab::Discover);
                    }
                    self.state.scroll_to_top = true;
                }
                ui.add_space(10.0);

                let total = self.snapshot.apps.len();
                let installed_count = self.snapshot.installed.apps.len();
                ui.spacing_mut().item_spacing.y = 3.0;

                // Navigation scrolls independently of the footer so a long
                // category list can never overlap the status block.
                const FOOTER_H: f32 = 80.0;
                let nav_h = (ui.available_height() - FOOTER_H).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("sidebar-scroll")
                    .auto_shrink([false, false])
                    .max_height(nav_h)
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 5.0).max(80.0));
                        components::sidebar_heading(ui, pal, "LIBRARY");
                        let all_active = self.state.tab == Tab::Discover
                            && self.state.selected_app.is_none()
                            && self.state.category.is_none()
                            && !self.state.installed_only;
                        if components::nav_row(ui, pal, "All apps", Some(total), all_active) {
                            self.state.go_tab(Tab::Discover);
                            self.state.category = None;
                            self.state.installed_only = false;
                        }
                        if components::nav_row(
                            ui,
                            pal,
                            "Installed",
                            Some(installed_count),
                            self.state.installed_only && self.state.selected_app.is_none(),
                        ) {
                            self.state.go_tab(Tab::Discover);
                            self.state.category = None;
                            self.state.installed_only = true;
                        }
                        if components::nav_row(
                            ui,
                            pal,
                            "Updates",
                            Some(self.snapshot.updates_available()),
                            self.state.tab == Tab::Updates && self.state.selected_app.is_none(),
                        ) {
                            actions.push(Action::GoTab(Tab::Updates));
                        }
                        if components::nav_row(
                            ui,
                            pal,
                            "Review queue",
                            Some(self.snapshot.pending_submissions().len()),
                            self.state.tab == Tab::Review && self.state.selected_app.is_none(),
                        ) {
                            actions.push(Action::GoTab(Tab::Review));
                        }
                        ui.add_space(6.0);

                        if components::nav_row(
                            ui,
                            pal,
                            "★  Spotlight",
                            None,
                            self.state.tab == Tab::Spotlight && self.state.selected_app.is_none(),
                        ) {
                            actions.push(Action::GoTab(Tab::Spotlight));
                        }
                        ui.add_space(6.0);

                        components::sidebar_heading(ui, pal, "CATEGORIES");
                        if components::nav_row_dot(
                            ui,
                            pal,
                            "All categories",
                            Some(total),
                            self.state.category.is_none()
                                && self.state.tab == Tab::Discover
                                && self.state.selected_app.is_none(),
                            pal.faint,
                        ) {
                            self.state.go_tab(Tab::Discover);
                            self.state.category = None;
                            self.state.installed_only = false;
                        }
                        for category in app_core::model::CATEGORIES {
                            let count = self
                                .snapshot
                                .apps
                                .iter()
                                .filter(|app| app.category == *category)
                                .count();
                            let active = self.state.tab == Tab::Discover
                                && self.state.selected_app.is_none()
                                && self.state.category.as_deref() == Some(*category);
                            if components::nav_row_dot(
                                ui,
                                pal,
                                category,
                                Some(count),
                                active,
                                theme::category_color(category),
                            ) {
                                self.state.go_tab(Tab::Discover);
                                self.state.category = Some((*category).to_string());
                                self.state.installed_only = false;
                            }
                        }
                    });

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("AppImage Appstore v{}", env!("CARGO_PKG_VERSION")))
                            .size(10.5)
                            .color(pal.faint),
                    );
                    ui.label(
                        RichText::new(format!("{total} apps · {installed_count} installed"))
                            .size(10.5)
                            .color(pal.faint),
                    );
                    ui.add_space(4.0);
                    components::divider(ui, pal);
                    ui.add_space(2.0);
                    let checking = self.in_flight.contains(KEY_UPDATE_CHECK);
                    let status = if checking {
                        "Checking for updates…".to_string()
                    } else if let Some(last) = &self.snapshot.installed.last_update_check {
                        format!("Updates checked {}", crate::util::time_ago(last))
                    } else {
                        "Updates checked automatically once a day".to_string()
                    };
                    ui.add(
                        egui::Label::new(RichText::new(status).size(10.5).color(pal.faint)).wrap(),
                    );
                });
            });
        egui::SidePanel::left("appstore-sidebar-line")
            .resizable(false)
            .exact_width(1.0)
            .frame(Frame::none().fill(pal.border))
            .show(ctx, |_| {});
    }
}

impl eframe::App for AppStoreApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.state.applied_theme.as_deref() != Some(self.state.theme_pref.as_str()) {
            theme::apply(ctx, &self.state.theme_pref);
            self.state.applied_theme = Some(self.state.theme_pref.clone());
        }

        self.images.poll(ctx);

        while let Ok(message) = self.rx.try_recv() {
            self.handle_job(message);
        }

        let pal = theme::palette(ctx);
        self.handle_shortcuts(ctx);
        self.draw(ctx, pal);

        let toasts_left = self.state.expire_toasts();
        if toasts_left {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.images.pending_count() > 0 || !self.in_flight.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

pub fn run(options: LaunchOptions) -> Result<(), String> {
    let service = AppService::open(options.paths, options.root_mode).map_err(|e| e.to_string())?;
    let snapshot = service.snapshot().map_err(|e| e.to_string())?;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AppImage Appstore")
        .with_app_id("appimage-appstore")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([980.0, 640.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "AppImage Appstore",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(AppStoreApp::new(
                cc,
                service,
                snapshot,
                options.initial_tab,
            )))
        }),
    )
    .map_err(|err| format!("Could not open the application window: {err}"))
}

fn load_icon() -> Option<std::sync::Arc<egui::IconData>> {
    // The icon is embedded at compile time from the packaging assets.
    const PNG: &[u8] = include_bytes!("../../../packaging/icons/128x128.png");
    eframe::icon_data::from_png_bytes(PNG)
        .ok()
        .map(std::sync::Arc::new)
}
