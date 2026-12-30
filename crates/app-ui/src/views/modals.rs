//! Modal dialogs: install / uninstall / update confirmations, the submission
//! form, and human review decisions.

use app_core::model::CATEGORIES;
use app_core::service::install_file_name;
use egui::{vec2, Align, ComboBox, Context, FontId, Label, Layout, Margin, RichText, TextEdit, Ui};

use crate::components::{
    button, callout, category_pill, divider, icon_button, modal_frame, paint_icon, pill, ButtonKind,
};
use crate::images::ImageCache;
use crate::state::{Action, Modal, ViewCtx, CATEGORY_AUTO};
use crate::theme::Palette;
use crate::util::format_bytes;

pub fn show(ctx: &Context, vctx: &mut ViewCtx<'_>) {
    let ViewCtx {
        snapshot,
        state,
        images,
        palette,
        actions,
        ..
    } = vctx;
    let pal = *palette;
    let Some(modal) = state.modal.clone() else {
        return;
    };
    let width = match &modal {
        Modal::Submit => 530.0,
        Modal::Approve { .. } | Modal::Reject { .. } => 490.0,
        _ => 480.0,
    };

    let response = egui::Modal::new(egui::Id::new("appstore-modal"))
        .backdrop_color(pal.overlay)
        .frame(modal_frame(&pal))
        .show(ctx, |ui| {
            ui.set_width(width);
            match modal {
                Modal::ConfirmInstall { app_id } => {
                    confirm_install(ui, &pal, snapshot, images, state, actions, &app_id);
                }
                Modal::ConfirmUninstall { app_id } => {
                    confirm_uninstall(ui, &pal, snapshot, images, state, actions, &app_id);
                }
                Modal::ConfirmUpdate { app_id } => {
                    confirm_update(ui, &pal, snapshot, images, state, actions, &app_id);
                }
                Modal::Submit => {
                    submit_modal(ui, &pal, state, actions);
                }
                Modal::Approve { submission_id } => {
                    approve_modal(ui, &pal, snapshot, images, state, actions, &submission_id);
                }
                Modal::Reject { submission_id } => {
                    reject_modal(ui, &pal, snapshot, images, state, actions, &submission_id);
                }
            }
        });

    let should_close = response.should_close();
    if should_close && state.modal.is_some() {
        if matches!(state.modal, Some(Modal::Submit)) {
            if !state.submit_busy {
                state.modal = None;
            }
        } else {
            state.modal = None;
        }
    }
}

/// Dialog heading with a close button. Returns true when the close button was
/// clicked.
fn header(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    subtitle: Option<&str>,
    allow_close: bool,
) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(19.0).strong().color(pal.text));
        if allow_close {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, pal, "×", "Close (Esc)", false) {
                    closed = true;
                }
            });
        }
    });
    if let Some(subtitle) = subtitle {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(subtitle).size(12.5).color(pal.muted)).wrap());
    }
    ui.add_space(8.0);
    divider(ui, pal);
    ui.add_space(6.0);
    closed
}

#[allow(clippy::too_many_arguments)]
fn app_head(
    ui: &mut Ui,
    pal: &Palette,
    images: &mut ImageCache,
    name: &str,
    icon_url: Option<&str>,
    subtitle: &str,
    extra: Option<&str>,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        paint_icon(ui, images, pal, icon_url, name, 48.0, 12.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(Label::new(RichText::new(name).size(15.5).strong().color(pal.text)).truncate());
            ui.add(Label::new(RichText::new(subtitle).size(12.0).color(pal.muted)).truncate());
            if let Some(extra) = extra {
                ui.label(RichText::new(extra).size(11.5).color(pal.faint));
            }
        });
    });
}

fn field_label(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.0).strong().color(pal.muted));
    ui.add_space(4.0);
}

fn buttons_row(ui: &mut Ui, _pal: &Palette, content: impl FnOnce(&mut Ui)) {
    ui.add_space(14.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        content(ui);
    });
}

fn missing_app_modal(ui: &mut Ui, pal: &Palette, state: &mut crate::state::UiState, title: &str) {
    if header(ui, pal, title, None, true) {
        state.modal = None;
    }
    ui.add(
        Label::new(
            RichText::new("This item is no longer available. The store may have been reloaded while the dialog was open.")
                .size(13.0)
                .color(pal.muted),
        )
        .wrap(),
    );
    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Close", ButtonKind::Secondary, true) {
            state.modal = None;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn confirm_install(
    ui: &mut Ui,
    pal: &Palette,
    snapshot: &app_core::service::CatalogSnapshot,
    images: &mut ImageCache,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    app_id: &str,
) {
    let Some(app) = snapshot.app(app_id) else {
        missing_app_modal(ui, pal, state, "Install app?");
        return;
    };
    if header(ui, pal, "Install app?", None, true) {
        state.modal = None;
        return;
    }
    app_head(
        ui,
        pal,
        images,
        &app.name,
        app.icon_url.as_deref(),
        &format!(
            "{}  ·  {}",
            app.source.provider.label(),
            app.source.full_path()
        ),
        Some(&format!(
            "Category: {}  ·  ★ {} stars",
            app.category,
            crate::util::compact_count(app.stars)
        )),
    );
    ui.add_space(12.0);

    let version = app
        .version()
        .map(crate::util::bare_version)
        .unwrap_or("latest")
        .to_string();
    let size = app.asset().map(|asset| asset.size).unwrap_or(0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        category_pill(ui, pal, &app.category);
        pill(ui, pal.info, pal.info_soft, &format!("Version v{version}"));
        pill(
            ui,
            pal.muted,
            pal.surface_strong,
            &format!("Size: {}", format_bytes(size)),
        );
    });
    ui.add_space(12.0);

    let file_name = install_file_name(&app.id, &version);
    let target = snapshot.apps_dir.join(file_name);
    callout(
        ui,
        pal,
        pal.info,
        "What will happen",
        &format!(
            "The AppImage is downloaded over HTTPS and saved to:\n{}\n\nIt is validated as a Linux executable (ELF) and marked runnable. Nothing else on your system is modified.",
            target.display()
        ),
    );

    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Install app", ButtonKind::Primary, true) {
            state.modal = None;
            actions.push(Action::ConfirmInstall(app.id.clone()));
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.modal = None;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn confirm_uninstall(
    ui: &mut Ui,
    pal: &Palette,
    snapshot: &app_core::service::CatalogSnapshot,
    images: &mut ImageCache,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    app_id: &str,
) {
    let Some(record) = snapshot.installed.find(app_id) else {
        missing_app_modal(ui, pal, state, "Uninstall app?");
        return;
    };
    if header(ui, pal, "Uninstall app?", None, true) {
        state.modal = None;
        return;
    }
    let app = snapshot.app(app_id);
    let subtitle = app
        .map(|app| {
            format!(
                "{}  ·  {}",
                app.source.provider.label(),
                app.source.full_path()
            )
        })
        .unwrap_or_else(|| "No longer listed in the catalog".into());
    app_head(
        ui,
        pal,
        images,
        &record.name,
        app.and_then(|app| app.icon_url.as_deref()),
        &subtitle,
        Some(&format!(
            "Installed {} · {}",
            crate::util::version_label(&record.version),
            format_bytes(record.size_bytes)
        )),
    );
    ui.add_space(12.0);
    callout(
        ui,
        pal,
        pal.danger,
        "This deletes the AppImage",
        &format!(
            "{} will be removed from:\n{}\n\nOnly this managed AppImage file is deleted. Your personal files and settings are not touched.",
            record.name, record.path
        ),
    );
    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Uninstall", ButtonKind::Danger, true) {
            state.modal = None;
            actions.push(Action::ConfirmUninstall(record.app_id.clone()));
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.modal = None;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn confirm_update(
    ui: &mut Ui,
    pal: &Palette,
    snapshot: &app_core::service::CatalogSnapshot,
    images: &mut ImageCache,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    app_id: &str,
) {
    let Some(record) = snapshot.installed.find(app_id) else {
        missing_app_modal(ui, pal, state, "Update app?");
        return;
    };
    if header(ui, pal, "Update app?", None, true) {
        state.modal = None;
        return;
    }
    let app = snapshot.app(app_id);
    let subtitle = app
        .map(|app| {
            format!(
                "{}  ·  {}",
                app.source.provider.label(),
                app.source.full_path()
            )
        })
        .unwrap_or_else(|| "No longer listed in the catalog".into());
    app_head(
        ui,
        pal,
        images,
        &record.name,
        app.and_then(|app| app.icon_url.as_deref()),
        &subtitle,
        None,
    );
    ui.add_space(12.0);
    let latest = record.latest_version.as_deref().unwrap_or("latest");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        pill(
            ui,
            pal.muted,
            pal.surface_strong,
            &format!("Installed {}", crate::util::version_label(&record.version)),
        );
        pill(
            ui,
            pal.warning,
            pal.warning_soft,
            &format!("New {}", crate::util::version_label(latest)),
        );
    });
    ui.add_space(12.0);
    callout(
        ui,
        pal,
        pal.info,
        "In-place update",
        &format!(
            "The new AppImage is downloaded over HTTPS, validated, and used to replace:\n{}\n\nIf the download fails or the file is invalid, your current version stays untouched.",
            record.path
        ),
    );
    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Update app", ButtonKind::Primary, true) {
            state.modal = None;
            actions.push(Action::ConfirmUpdate(record.app_id.clone()));
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.modal = None;
        }
    });
}

fn submit_modal(
    ui: &mut Ui,
    pal: &Palette,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
) {
    let busy = state.submit_busy;
    if header(
        ui,
        pal,
        "Submit an app",
        Some(
            "Share a GitHub or GitLab repository that ships an x86_64 AppImage. Metadata is fetched once now; the app only appears in the store after a human approves it.",
        ),
        !busy,
    ) {
        state.modal = None;
    }
    ui.add_space(2.0);

    field_label(ui, pal, "Repository URL");
    let url_response = ui.add(
        TextEdit::singleline(&mut state.submit_url)
            .hint_text(
                RichText::new(
                    "https://github.com/owner/repo  or  https://gitlab.com/group/project",
                )
                .color(pal.faint),
            )
            .font(FontId::proportional(13.0))
            .text_color(pal.text)
            .margin(Margin::symmetric(10.0, 8.0))
            .desired_width(f32::INFINITY),
    );
    if state.submit_focus && !busy {
        url_response.request_focus();
        state.submit_focus = false;
    }
    if url_response.changed() && state.submit_error.is_some() {
        state.submit_error = None;
    }
    ui.add_space(4.0);
    ui.add(
        Label::new(
            RichText::new("Only github.com and gitlab.com repositories are accepted. Shorthand like owner/repo is treated as GitHub.")
                .size(11.0)
                .color(pal.faint),
        )
        .wrap(),
    );
    ui.add_space(12.0);

    field_label(ui, pal, "Category");
    ComboBox::from_id_salt("submit-category")
        .width(280.0)
        .selected_text(
            RichText::new(&state.submit_category)
                .size(12.5)
                .color(pal.text),
        )
        .show_ui(ui, |ui| {
            ui.selectable_value(
                &mut state.submit_category,
                CATEGORY_AUTO.to_string(),
                "Auto-detect from repository",
            );
            for category in CATEGORIES {
                ui.selectable_value(
                    &mut state.submit_category,
                    (*category).to_string(),
                    *category,
                );
            }
        });
    ui.add_space(4.0);
    ui.add(
        Label::new(
            RichText::new("Auto-detect uses the repository topics, language, and description. You can override it here before submitting.")
                .size(11.0)
                .color(pal.faint),
        )
        .wrap(),
    );
    ui.add_space(12.0);

    field_label(ui, pal, "Notes for the reviewer (optional)");
    let notes_response = ui.add(
        TextEdit::multiline(&mut state.submit_notes)
            .hint_text(
                RichText::new(
                    "Why should this app be included? Mention anything the reviewer should check…",
                )
                .color(pal.faint),
            )
            .font(FontId::proportional(13.0))
            .text_color(pal.text)
            .margin(Margin::symmetric(10.0, 8.0))
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    if notes_response.changed() && state.submit_error.is_some() {
        state.submit_error = None;
    }
    ui.add_space(3.0);
    let notes_count = state.submit_notes.chars().count();
    ui.label(
        RichText::new(format!("{notes_count} / 500 characters"))
            .size(11.0)
            .color(if notes_count > 500 {
                pal.danger
            } else {
                pal.faint
            }),
    );

    if let Some(error) = state.submit_error.clone() {
        ui.add_space(10.0);
        callout(ui, pal, pal.danger, "Submission failed", &error);
    }

    if busy {
        ui.add_space(14.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(egui::Spinner::new().size(16.0).color(pal.accent));
            ui.add_space(4.0);
            ui.label(
                RichText::new("Fetching repository metadata from GitHub/GitLab…")
                    .size(12.5)
                    .color(pal.muted),
            );
        });
        return;
    }

    buttons_row(ui, pal, |ui| {
        let url = state.submit_url.trim().to_string();
        if button(
            ui,
            pal,
            "Submit for review",
            ButtonKind::Primary,
            !url.is_empty(),
        ) {
            if url.is_empty() {
                state.submit_error = Some("Enter a repository URL.".into());
            } else if state.submit_notes.chars().count() > 500 {
                state.submit_error = Some("Notes must be 500 characters or fewer.".into());
            } else {
                let category = if state.submit_category == CATEGORY_AUTO {
                    None
                } else {
                    Some(state.submit_category.clone())
                };
                state.submit_error = None;
                actions.push(Action::Submit {
                    url,
                    category,
                    notes: state.submit_notes.clone(),
                });
            }
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.modal = None;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn approve_modal(
    ui: &mut Ui,
    pal: &Palette,
    snapshot: &app_core::service::CatalogSnapshot,
    images: &mut ImageCache,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    submission_id: &str,
) {
    let Some(submission) = snapshot
        .submissions
        .iter()
        .find(|submission| submission.id == submission_id)
    else {
        missing_app_modal(ui, pal, state, "Approve submission?");
        return;
    };
    if header(ui, pal, "Approve submission?", None, true) {
        state.modal = None;
        return;
    }
    let app = &submission.metadata;
    app_head(
        ui,
        pal,
        images,
        &app.name,
        app.icon_url.as_deref(),
        &format!(
            "{}  ·  {}",
            app.source.provider.label(),
            app.source.full_path()
        ),
        Some(&format!("Submitted ID: {}", submission.id)),
    );
    ui.add_space(12.0);
    callout(
        ui,
        pal,
        pal.info,
        "Publish to the catalog",
        &format!(
            "“{}” will become visible in Discover and Spotlight with the metadata fetched at submission time. No new network request is made during approval.",
            app.name
        ),
    );
    if app.asset().is_none() {
        ui.add_space(10.0);
        callout(
            ui,
            pal,
            pal.warning,
            "No AppImage asset found",
            "This submission has no x86_64 AppImage in its latest release. It will be listed, but users cannot install it until a release adds one.",
        );
    }
    if !submission.notes.trim().is_empty() {
        ui.add_space(10.0);
        callout(
            ui,
            pal,
            pal.info,
            "Submitter notes",
            submission.notes.trim(),
        );
    }
    if let Some(error) = state.approve_error.clone() {
        ui.add_space(10.0);
        callout(ui, pal, pal.danger, "Could not approve", &error);
    }
    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Approve & publish", ButtonKind::Primary, true) {
            state.approve_error = None;
            actions.push(Action::ConfirmApprove(submission.id.clone()));
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.approve_error = None;
            state.modal = None;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn reject_modal(
    ui: &mut Ui,
    pal: &Palette,
    snapshot: &app_core::service::CatalogSnapshot,
    images: &mut ImageCache,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    submission_id: &str,
) {
    let Some(submission) = snapshot
        .submissions
        .iter()
        .find(|submission| submission.id == submission_id)
    else {
        missing_app_modal(ui, pal, state, "Reject submission?");
        return;
    };
    if header(ui, pal, "Reject submission?", None, true) {
        state.modal = None;
        return;
    }
    let app = &submission.metadata;
    app_head(
        ui,
        pal,
        images,
        &app.name,
        app.icon_url.as_deref(),
        &format!(
            "{}  ·  {}",
            app.source.provider.label(),
            app.source.full_path()
        ),
        Some(&format!("Submitted ID: {}", submission.id)),
    );
    ui.add_space(12.0);
    callout(
        ui,
        pal,
        pal.danger,
        "Keep out of the catalog",
        "The submission stays private in the review history. The same repository can be submitted again later.",
    );
    ui.add_space(12.0);
    field_label(ui, pal, "Reason (optional)");
    let note_response = ui.add(
        TextEdit::multiline(&mut state.reject_note)
            .hint_text(
                RichText::new("Explain why, so the decision is recorded in the review history…")
                    .color(pal.faint),
            )
            .font(FontId::proportional(13.0))
            .text_color(pal.text)
            .margin(Margin::symmetric(10.0, 8.0))
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
    if note_response.changed() && state.reject_error.is_some() {
        state.reject_error = None;
    }
    ui.add_space(3.0);
    let count = state.reject_note.chars().count();
    ui.label(
        RichText::new(format!("{count} / 500 characters"))
            .size(11.0)
            .color(if count > 500 { pal.danger } else { pal.faint }),
    );
    if let Some(error) = state.reject_error.clone() {
        ui.add_space(10.0);
        callout(ui, pal, pal.danger, "Could not reject", &error);
    }
    buttons_row(ui, pal, |ui| {
        if button(ui, pal, "Reject submission", ButtonKind::Danger, true) {
            state.reject_error = None;
            actions.push(Action::ConfirmReject {
                id: submission.id.clone(),
                note: state.reject_note.clone(),
            });
        }
        if button(ui, pal, "Cancel", ButtonKind::Secondary, true) {
            state.reject_error = None;
            state.modal = None;
        }
    });
}
