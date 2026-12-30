//! Human review queue (F1). Submissions are private until approved here.

use app_core::config::is_https_url;
use app_core::model::{Submission, SubmissionStatus};
use egui::{
    vec2, Align, Frame, Label, Layout, Margin, RichText, Rounding, ScrollArea, Sense, Stroke, Ui,
};

use crate::components::{
    button, callout, card_frame, category_pill, divider, empty_state, link_button, paint_icon,
    paint_media, pill, topic_chip, ButtonKind, MediaFit,
};
use crate::images::ImageCache;
use crate::state::{Action, Modal, UiState, ViewCtx};
use crate::theme::Palette;
use crate::util::{format_bytes, format_date, format_timestamp, time_ago, truncate_chars};
use crate::views::markdown::render_markdown;

pub fn show(ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
    let ViewCtx {
        snapshot,
        state,
        images,
        palette,
        actions,
        ..
    } = ctx;
    let pal = *palette;

    let pending: Vec<&Submission> = snapshot.pending_submissions();
    let mut history: Vec<&Submission> = snapshot
        .submissions
        .iter()
        .filter(|submission| submission.status != SubmissionStatus::Pending)
        .collect();
    history.sort_by(|a, b| {
        b.reviewed_at
            .cmp(&a.reviewed_at)
            .then_with(|| b.submitted_at.cmp(&a.submitted_at))
    });

    crate::views::page_header(
        ui,
        &pal,
        "Review queue",
        "Submissions stay private until a human approves them. Approving publishes the app with the metadata fetched once at submission time; rejecting keeps it out of the catalog.",
    );

    ScrollArea::vertical()
        .id_salt("review-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.scroll_to_top {
                ui.scroll_to_cursor(Some(Align::TOP));
                state.scroll_to_top = false;
            }
            ui.add_space(2.0);

            let row_w = ui.available_width();
            ui.horizontal(|ui| {
                ui.set_width(row_w);
                ui.label(
                    RichText::new("Waiting for review")
                        .size(17.0)
                        .strong()
                        .color(pal.text),
                );
                pill(
                    ui,
                    if pending.is_empty() { pal.muted } else { pal.warning },
                    if pending.is_empty() {
                        pal.surface_strong
                    } else {
                        pal.warning_soft
                    },
                    &pending.len().to_string(),
                );
            });
            ui.add_space(10.0);

            if pending.is_empty() {
                let clicked = empty_state(
                    ui,
                    &pal,
                    "✔",
                    "All caught up",
                    "No submissions are waiting for review. Use “Submit app” in the top bar to share a GitHub or GitLab repository that ships an x86_64 AppImage.",
                    Some("Submit an app"),
                );
                if clicked {
                    state.open_submit_modal();
                }
            } else {
                for submission in &pending {
                    pending_card(ui, &pal, submission, state, images, actions);
                    ui.add_space(12.0);
                }
            }

            if !history.is_empty() {
                ui.add_space(8.0);
                divider(ui, &pal);
                ui.add_space(8.0);
                let row_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.set_width(row_w);
                    ui.label(
                        RichText::new("Review history")
                            .size(17.0)
                            .strong()
                            .color(pal.text),
                    );
                    pill(ui, pal.muted, pal.surface_strong, &history.len().to_string());
                });
                ui.add_space(8.0);
                for submission in &history {
                    history_row(ui, &pal, submission, images, actions);
                    ui.add_space(8.0);
                }
            }
            ui.add_space(10.0);
        });
}

fn pending_card(
    ui: &mut Ui,
    pal: &Palette,
    submission: &Submission,
    state: &mut UiState,
    images: &mut ImageCache,
    actions: &mut Vec<Action>,
) {
    let app = &submission.metadata;
    card_frame(pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());

        // Header: icon, name, source, and status.
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            paint_icon(ui, images, pal, app.icon_url.as_deref(), &app.name, 52.0, 13.0);
            let text_w = (width - 52.0 - 12.0 - 160.0 - 12.0).max(140.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(
                        Label::new(
                            RichText::new(&app.name)
                                .size(18.0)
                                .strong()
                                .color(pal.text),
                        )
                        .truncate(),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{}  ·  {}",
                                app.source.provider.label(),
                                app.source.full_path()
                            ))
                            .size(12.5)
                            .color(pal.muted),
                        )
                        .truncate(),
                    );
                    let ago = time_ago(&submission.submitted_at);
                    let when = if ago.is_empty() {
                        format_timestamp(&submission.submitted_at)
                    } else {
                        format!("Submitted {ago} · {}", format_timestamp(&submission.submitted_at))
                    };
                    ui.add(Label::new(RichText::new(when).size(11.5).color(pal.faint)).truncate());
                },
            );
            ui.allocate_ui_with_layout(
                vec2(160.0, 0.0),
                Layout::top_down(Align::Max),
                |ui| {
                    ui.set_width(160.0);
                    pill(ui, pal.warning, pal.warning_soft, "Pending review");
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("ID: {}", truncate_chars(&submission.id, 22)))
                            .size(10.5)
                            .color(pal.faint),
                    );
                },
            );
        });

        ui.add_space(12.0);

        if !submission.notes.trim().is_empty() {
            callout(
                ui,
                pal,
                pal.info,
                "Submitter notes",
                submission.notes.trim(),
            );
            ui.add_space(10.0);
        }

        // Summary + metadata chips.
        ui.add(
            Label::new(
                RichText::new(&app.summary)
                    .size(13.5)
                    .color(pal.text),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            category_pill(ui, pal, &app.category);
            ui.label(
                RichText::new(format!("★ {} stars", crate::util::compact_count(app.stars)))
                    .size(12.0)
                    .color(pal.muted),
            );
            ui.label(
                RichText::new(format!("{} forks", crate::util::compact_count(app.forks)))
                    .size(12.0)
                    .color(pal.muted),
            );
            if let Some(license) = &app.license {
                ui.label(RichText::new(license.clone()).size(12.0).color(pal.muted));
            }
            match &app.latest_release {
                Some(release) => {
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            crate::util::version_label(&release.version),
                            format_date(&release.published_at)
                        ))
                        .size(12.0)
                        .color(pal.muted),
                    );
                }
                None => {
                    ui.label(
                        RichText::new("No published release")
                            .size(12.0)
                            .color(pal.warning),
                    );
                }
            }
        });
        ui.add_space(8.0);

        // Asset availability is the most important review signal.
        match app.asset() {
            Some(asset) => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    pill(ui, pal.success, pal.success_soft, "AppImage asset found");
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{} · {}",
                                asset.name,
                                format_bytes(asset.size)
                            ))
                            .size(12.0)
                            .color(pal.muted),
                        )
                        .truncate(),
                    );
                });
            }
            None => {
                callout(
                    ui,
                    pal,
                    pal.warning,
                    "No AppImage asset found",
                    "The latest release has no x86_64 AppImage attachment. Approving would publish an app that cannot be installed until it ships one.",
                );
            }
        }
        ui.add_space(10.0);

        // Description preview in a bounded scroll area.
        let description = app.description.trim();
        if !description.is_empty() {
            Frame::none()
                .fill(pal.bg_alt)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(14.0, 12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Description (fetched from README)")
                            .size(11.0)
                            .strong()
                            .color(pal.faint),
                    );
                    ui.add_space(4.0);
                    ScrollArea::vertical()
                        .id_salt(("review-description", submission.id.as_str()))
                        .max_height(190.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            render_markdown(ui, pal, description, actions);
                        });
                });
            ui.add_space(10.0);
        }

        // Screenshot previews.
        if !app.screenshots.is_empty() {
            ui.label(
                RichText::new(format!("Screenshots ({})", app.screenshots.len()))
                    .size(11.0)
                    .strong()
                    .color(pal.faint),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for url in app.screenshots.iter().take(4) {
                    let (rect, _) = ui.allocate_exact_size(vec2(148.0, 84.0), Sense::hover());
                    paint_media(
                        ui,
                        images,
                        pal,
                        Some(url),
                        &app.name,
                        rect,
                        Rounding::same(8.0),
                        MediaFit::Cover,
                    );
                }
                if app.screenshots.len() > 4 {
                    ui.label(
                        RichText::new(format!("+{} more", app.screenshots.len() - 4))
                            .size(12.0)
                            .color(pal.muted),
                    );
                }
            });
            ui.add_space(10.0);
        }

        if !app.topics.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for topic in app.topics.iter().take(12) {
                    topic_chip(ui, pal, topic);
                }
            });
            ui.add_space(10.0);
        }

        divider(ui, pal);
        ui.add_space(6.0);

        // Actions: repository link on the left, review decisions on the right.
        let row_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.set_width(row_w);
            if is_https_url(&app.source.url) {
                link_button(
                    ui,
                    pal,
                    &format!("Open on {} ↗", app.source.provider.label()),
                    &app.source.url,
                    actions,
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button(ui, pal, "Approve", ButtonKind::Primary, true) {
                    state.approve_error = None;
                    state.modal = Some(Modal::Approve {
                        submission_id: submission.id.clone(),
                    });
                }
                if button(ui, pal, "Reject", ButtonKind::DangerSoft, true) {
                    state.reject_error = None;
                    state.reject_note.clear();
                    state.modal = Some(Modal::Reject {
                        submission_id: submission.id.clone(),
                    });
                }
            });
        });
    });
}

fn history_row(
    ui: &mut Ui,
    pal: &Palette,
    submission: &Submission,
    images: &mut ImageCache,
    actions: &mut Vec<Action>,
) {
    let app = &submission.metadata;
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::symmetric(16.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                paint_icon(
                    ui,
                    images,
                    pal,
                    app.icon_url.as_deref(),
                    &app.name,
                    38.0,
                    10.0,
                );
                let text_w = (width - 38.0 - 12.0 - 122.0 - 12.0).max(140.0);
                ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        Label::new(RichText::new(&app.name).size(14.0).strong().color(pal.text))
                            .truncate(),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{}  ·  {}",
                                app.source.provider.label(),
                                app.source.full_path()
                            ))
                            .size(11.5)
                            .color(pal.muted),
                        )
                        .truncate(),
                    );
                    if let Some(note) = submission
                        .review_note
                        .as_deref()
                        .filter(|note| !note.trim().is_empty() && *note != "Approved")
                    {
                        ui.add(
                            Label::new(
                                RichText::new(format!("Review note: {note}"))
                                    .size(11.5)
                                    .color(pal.muted),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(reviewed) = &submission.reviewed_at {
                        ui.label(
                            RichText::new(format!("Reviewed {}", format_timestamp(reviewed)))
                                .size(10.5)
                                .color(pal.faint),
                        );
                    }
                });
                ui.allocate_ui_with_layout(vec2(122.0, 0.0), Layout::top_down(Align::Max), |ui| {
                    ui.set_width(122.0);
                    match submission.status {
                        SubmissionStatus::Approved => {
                            pill(ui, pal.success, pal.success_soft, "Approved");
                        }
                        SubmissionStatus::Rejected => {
                            pill(ui, pal.danger, pal.danger_soft, "Rejected");
                        }
                        SubmissionStatus::Pending => {
                            pill(ui, pal.warning, pal.warning_soft, "Pending");
                        }
                    }
                    if is_https_url(&app.source.url) {
                        ui.add_space(4.0);
                        link_button(ui, pal, "Repository ↗", &app.source.url, actions);
                    }
                });
            });
        });
}
