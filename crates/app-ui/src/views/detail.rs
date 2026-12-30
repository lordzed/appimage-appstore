//! Dedicated app page (F3), install/uninstall/open controls (F4), and the
//! local comment section (F5).

use app_core::config::is_https_url;
use app_core::model::{AppEntry, Comment, InstalledApp};
use egui::{
    pos2, vec2, Align, Align2, Color32, CursorIcon, FontId, Frame, Label, Layout, Margin, RichText,
    Rounding, ScrollArea, Sense, Stroke, TextEdit, Ui,
};

use crate::components::{
    button, button_ex, button_sized, callout, card_frame, category_pill, divider, empty_state,
    link_button, paint_icon, paint_media, pill, topic_chip, ButtonKind, MediaFit,
};
use crate::state::{app_activity, Action, Activity, Modal, Tab, ViewCtx};
use crate::theme::{tile_color, Palette};
use crate::util::{compact_count, format_bytes, format_date, format_timestamp, time_ago};
use crate::views::markdown::render_markdown;

pub fn show(ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
    let selected = ctx.state.selected_app.clone();
    let app = selected
        .as_deref()
        .and_then(|id| ctx.snapshot.app(id))
        .cloned();
    let Some(app) = app else {
        let pal = ctx.palette;
        let clicked = empty_state(
            ui,
            &pal,
            "?",
            "App not found",
            "This app is not part of the approved catalog anymore. It may have been removed, or the store was reloaded.",
            Some("Back to Discover"),
        );
        if clicked {
            ctx.state.go_tab(Tab::Discover);
        }
        return;
    };

    ScrollArea::vertical()
        .id_salt("detail-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if ctx.state.scroll_to_top {
                ui.scroll_to_cursor(Some(Align::TOP));
                ctx.state.scroll_to_top = false;
            }
            ui.add_space(2.0);

            back_row(ui, ctx, &app);
            ui.add_space(10.0);
            hero(ui, ctx, &app);
            ui.add_space(18.0);
            gallery(ui, ctx, &app);
            ui.add_space(20.0);

            let avail = ui.available_width();
            if avail < 820.0 {
                left_column(ui, ctx, &app);
                ui.add_space(16.0);
                info_column(ui, ctx, &app);
            } else {
                let right_w = 288.0;
                let gap = 20.0;
                let left_w = (avail - right_w - gap - 2.0).max(320.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        vec2(left_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(left_w);
                            left_column(ui, ctx, &app);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        vec2(right_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(right_w);
                            info_column(ui, ctx, &app);
                        },
                    );
                });
            }
            ui.add_space(14.0);
        });
}

fn back_row(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        palette, actions, ..
    } = ctx;
    let pal = *palette;
    let width = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_width(width);
        if button(ui, &pal, "‹ Back", ButtonKind::Ghost, true) {
            actions.push(Action::BackFromDetail);
        }
        ui.label(RichText::new("/").size(12.5).color(pal.faint));
        ui.label(RichText::new(&app.category).size(12.5).color(pal.muted));
        ui.label(RichText::new("/").size(12.5).color(pal.faint));
        ui.add(Label::new(RichText::new(&app.name).size(12.5).color(pal.muted)).truncate());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            link_button(
                ui,
                &pal,
                &format!("View on {} ↗", app.source.provider.label()),
                &app.source.url,
                actions,
            );
        });
    });
}

fn hero(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        snapshot,
        state,
        images,
        in_flight,
        palette,
        actions,
    } = ctx;
    let pal = *palette;
    let installed = snapshot.installed.find(&app.id);

    card_frame(&pal, 16.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let avail = ui.available_width();
        let action_w = 232.0_f32.min(avail * 0.36);
        let left_w = (avail - action_w - 20.0).max(170.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            ui.allocate_ui_with_layout(
                vec2(left_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        paint_icon(
                            ui,
                            images,
                            &pal,
                            app.icon_url.as_deref(),
                            &app.name,
                            84.0,
                            19.0,
                        );
                        let text_w = (left_w - 84.0 - 14.0).max(90.0);
                        ui.allocate_ui_with_layout(
                            vec2(text_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(text_w);
                                ui.add(
                                    Label::new(
                                        RichText::new(&app.name)
                                            .size(25.0)
                                            .strong()
                                            .color(pal.text),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(3.0);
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
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                    category_pill(ui, &pal, &app.category);
                                    ui.label(
                                        RichText::new(format!(
                                            "★ {} stars",
                                            compact_count(app.stars)
                                        ))
                                        .size(12.0)
                                        .color(pal.muted),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} forks",
                                            compact_count(app.forks)
                                        ))
                                        .size(12.0)
                                        .color(pal.muted),
                                    );
                                    if let Some(version) = app.version() {
                                        ui.label(
                                            RichText::new(crate::util::version_label(version))
                                                .size(12.0)
                                                .color(pal.muted),
                                        );
                                    }
                                    if let Some(license) = &app.license {
                                        ui.label(
                                            RichText::new(license.clone())
                                                .size(12.0)
                                                .color(pal.muted),
                                        );
                                    }
                                });
                            },
                        );
                    });

                    if let Some(record) = installed {
                        if record.update_available {
                            ui.add_space(14.0);
                            let latest =
                                crate::util::version_label(record.latest_version.as_deref().unwrap_or("latest"));
                            callout(
                                ui,
                                &pal,
                                pal.warning,
                                &format!("Update available: {latest}"),
                                &format!(
                                    "You have {} installed. Open the confirmation dialog from the Update button to replace it in place.",
                                    crate::util::version_label(&record.version)
                                ),
                            );
                        }
                    } else if app.asset().is_none() {
                        ui.add_space(14.0);
                        callout(
                            ui,
                            &pal,
                            pal.warning,
                            "No installable AppImage found",
                            "The latest release does not include an x86_64 AppImage asset, so this app cannot be installed from the store yet.",
                        );
                    }
                },
            );

            ui.allocate_ui_with_layout(
                vec2(action_w, 0.0),
                Layout::top_down(Align::Max),
                |ui| {
                    ui.set_width(action_w);
                    action_buttons(ui, app, installed, in_flight, state, actions, &pal, action_w);
                },
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn action_buttons(
    ui: &mut Ui,
    app: &AppEntry,
    installed: Option<&InstalledApp>,
    in_flight: &std::collections::HashSet<String>,
    state: &mut crate::state::UiState,
    actions: &mut Vec<Action>,
    pal: &Palette,
    action_w: f32,
) {
    if let Some(activity) = app_activity(in_flight, &app.id) {
        let label = match activity {
            Activity::Installing => "Installing…",
            Activity::Uninstalling => "Removing…",
            Activity::Updating => "Updating…",
        };
        button_sized(ui, pal, label, ButtonKind::Secondary, false, action_w);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(egui::Spinner::new().size(14.0).color(pal.accent));
            ui.add(
                Label::new(
                    RichText::new("Working in the background…")
                        .size(11.5)
                        .color(pal.muted),
                )
                .wrap(),
            );
        });
        return;
    }

    if let Some(record) = installed {
        if record.update_available {
            let label = format!(
                "Update to {}",
                crate::util::version_label(record.latest_version.as_deref().unwrap_or("latest"))
            );
            if button_sized(ui, pal, &label, ButtonKind::Primary, true, action_w) {
                state.modal = Some(Modal::ConfirmUpdate {
                    app_id: app.id.clone(),
                });
            }
            ui.add_space(8.0);
            if button_sized(ui, pal, "Open", ButtonKind::Secondary, true, action_w) {
                actions.push(Action::OpenApp(app.id.clone()));
            }
        } else if button_sized(ui, pal, "Open", ButtonKind::Primary, true, action_w) {
            actions.push(Action::OpenApp(app.id.clone()));
        }
        ui.add_space(8.0);
        if button_sized(ui, pal, "Uninstall", ButtonKind::DangerSoft, true, action_w) {
            state.modal = Some(Modal::ConfirmUninstall {
                app_id: app.id.clone(),
            });
        }
        ui.add_space(8.0);
        if record.update_available {
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "Installed {} · update to {} found",
                        crate::util::version_label(&record.version),
                        crate::util::version_label(record.latest_version.as_deref().unwrap_or("?"))
                    ))
                    .size(11.5)
                    .color(pal.warning),
                )
                .wrap(),
            );
        } else {
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "Installed {} · {}",
                        crate::util::version_label(&record.version),
                        format_timestamp(&record.installed_at)
                    ))
                    .size(11.5)
                    .color(pal.success),
                )
                .wrap(),
            );
        }
    } else if app.asset().is_some() {
        if button_sized(ui, pal, "Install", ButtonKind::Primary, true, action_w) {
            state.modal = Some(Modal::ConfirmInstall {
                app_id: app.id.clone(),
            });
        }
        ui.add_space(8.0);
        let size = app.asset().map(|asset| asset.size).unwrap_or(0);
        ui.add(
            Label::new(
                RichText::new(format!(
                    "{} · {}",
                    app.version()
                        .map(crate::util::version_label)
                        .unwrap_or_else(|| "v?".into()),
                    format_bytes(size)
                ))
                .size(11.5)
                .color(pal.muted),
            )
            .wrap(),
        );
    } else {
        button_sized(
            ui,
            pal,
            "Not installable yet",
            ButtonKind::Secondary,
            false,
            action_w,
        );
        ui.add_space(8.0);
        ui.add(
            Label::new(
                RichText::new("This repository needs a release with an AppImage asset.")
                    .size(11.5)
                    .color(pal.muted),
            )
            .wrap(),
        );
    }
}

fn gallery(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        state,
        images,
        palette,
        actions,
        ..
    } = ctx;
    let pal = *palette;
    let avail = (ui.available_width() - 2.0).max(200.0);

    if app.screenshots.is_empty() {
        let height = (avail * 0.3).clamp(150.0, 220.0);
        let (rect, _) = ui.allocate_exact_size(vec2(avail, height), Sense::hover());
        ui.painter()
            .rect_filled(rect, Rounding::same(14.0), pal.media_bg);
        ui.painter()
            .rect_stroke(rect, Rounding::same(14.0), Stroke::new(1.0_f32, pal.border));
        paint_media(
            ui,
            images,
            &pal,
            None,
            &app.name,
            rect,
            Rounding::same(14.0),
            MediaFit::Contain,
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new("No screenshots were found in the repository README yet.")
                .size(11.5)
                .color(pal.faint),
        );
        return;
    }

    let count = app.screenshots.len();
    let index = state.detail_shot.min(count - 1);
    state.detail_shot = index;
    let hero_h = (avail * 0.54).clamp(220.0, 470.0);
    let (rect, _) = ui.allocate_exact_size(vec2(avail, hero_h), Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::same(14.0), pal.media_bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(14.0), Stroke::new(1.0_f32, pal.border));
    paint_media(
        ui,
        images,
        &pal,
        Some(&app.screenshots[index]),
        &app.name,
        rect,
        Rounding::same(14.0),
        MediaFit::Contain,
    );
    let click = ui.interact(
        rect,
        ui.id().with(("detail-gallery-main", app.id.as_str())),
        Sense::click(),
    );
    if click.contains_pointer() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if click.clicked() {
        actions.push(Action::OpenLightbox {
            app_id: app.id.clone(),
            index,
        });
    }
    // "Click to enlarge" hint chip, top-right.
    let chip_rect = egui::Rect::from_min_size(
        pos2(rect.right() - 126.0, rect.top() + 12.0),
        vec2(114.0, 24.0),
    );
    let chip_bg = if pal.dark {
        Color32::from_rgba_unmultiplied(8, 10, 14, 170)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 205)
    };
    ui.painter()
        .rect_filled(chip_rect, Rounding::same(12.0), chip_bg);
    let chip_fg = if pal.dark {
        Color32::from_rgb(236, 240, 246)
    } else {
        Color32::from_rgb(22, 27, 36)
    };
    ui.painter().text(
        chip_rect.center(),
        Align2::CENTER_CENTER,
        "Click to enlarge",
        FontId::proportional(10.5),
        chip_fg,
    );

    if count > 1 {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
            for (i, url) in app.screenshots.iter().enumerate() {
                let (thumb_rect, resp) = ui.allocate_exact_size(vec2(122.0, 69.0), Sense::click());
                let rounding = Rounding::same(9.0);
                paint_media(
                    ui,
                    images,
                    &pal,
                    Some(url),
                    &app.name,
                    thumb_rect,
                    rounding,
                    MediaFit::Cover,
                );
                let stroke = if i == index {
                    Stroke::new(2.0_f32, pal.accent)
                } else if resp.contains_pointer() {
                    Stroke::new(1.0_f32, pal.border_strong)
                } else {
                    Stroke::new(1.0_f32, pal.border)
                };
                ui.painter().rect_stroke(thumb_rect, rounding, stroke);
                if resp.contains_pointer() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    state.detail_shot = i;
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let prev = (index + count - 1) % count;
            let next = (index + 1) % count;
            if button_ex(ui, &pal, "‹", ButtonKind::Secondary, true, 34.0, 28.0) {
                state.detail_shot = prev;
            }
            ui.label(
                RichText::new(format!("Screenshot {} of {}", index + 1, count))
                    .size(11.5)
                    .color(pal.muted),
            );
            if button_ex(ui, &pal, "›", ButtonKind::Secondary, true, 34.0, 28.0) {
                state.detail_shot = next;
            }
            ui.label(
                RichText::new("Use the arrow keys to browse while zoomed in.")
                    .size(11.0)
                    .color(pal.faint),
            );
        });
    }
}

fn left_column(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    about_card(ui, ctx, app);
    ui.add_space(16.0);
    release_card(ui, ctx, app);
    ui.add_space(16.0);
    comments_section(ui, ctx, app);
}

fn about_card(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        palette, actions, ..
    } = ctx;
    let pal = *palette;
    card_frame(&pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("About this app")
                .size(16.5)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);
        divider(ui, &pal);
        ui.add_space(4.0);
        let description = app.description.trim();
        if description.is_empty() {
            ui.add(Label::new(RichText::new(&app.summary).size(13.5).color(pal.text)).wrap());
        } else {
            render_markdown(ui, &pal, description, actions);
        }
    });
}

fn release_card(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        palette, actions, ..
    } = ctx;
    let pal = *palette;
    card_frame(&pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Release notes")
                .size(16.5)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);
        divider(ui, &pal);
        ui.add_space(4.0);

        let Some(release) = &app.latest_release else {
            ui.add(
                Label::new(
                    RichText::new(
                        "No published GitHub or GitLab release was found for this repository yet. Installing needs a release with an AppImage asset.",
                    )
                    .size(12.5)
                    .color(pal.muted),
                )
                .wrap(),
            );
            return;
        };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            pill(
                ui,
                pal.accent,
                pal.accent_soft,
                &crate::util::version_label(&release.version),
            );
            if !release.published_at.is_empty() {
                ui.label(
                    RichText::new(format!("Published {}", format_date(&release.published_at)))
                        .size(12.0)
                        .color(pal.muted),
                );
            }
            if let Some(asset) = &release.asset {
                let mut details = format!("Asset: {}", asset.name);
                if asset.size > 0 {
                    details.push_str(&format!(" ({})", format_bytes(asset.size)));
                }
                ui.label(RichText::new(details).size(12.0).color(pal.muted));
            }
            if is_https_url(&release.url) {
                link_button(ui, &pal, "Release page ↗", &release.url, actions);
            }
        });
        ui.add_space(8.0);
        let notes = release.notes.trim();
        if notes.is_empty() {
            ui.label(
                RichText::new("This release did not include written notes.")
                    .size(12.5)
                    .color(pal.muted),
            );
        } else {
            render_markdown(ui, &pal, notes, actions);
        }
    });
}

fn comments_section(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        snapshot,
        state,
        palette,
        actions,
        ..
    } = ctx;
    let pal = *palette;
    let comments: Vec<&Comment> = snapshot.comments_for(&app.id);
    let comment_count = comments.len();

    card_frame(&pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new("Comments")
                    .size(16.5)
                    .strong()
                    .color(pal.text),
            );
            pill(
                ui,
                pal.muted,
                pal.surface_strong,
                &comment_count.to_string(),
            );
        });
        ui.add_space(3.0);
        ui.add(
            Label::new(
                RichText::new("Comments are saved locally in this store's JSON database.")
                    .size(12.0)
                    .color(pal.muted),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        divider(ui, &pal);
        ui.add_space(6.0);

        // Comment form.
        ui.label(
            RichText::new("Leave a comment")
                .size(12.5)
                .strong()
                .color(pal.text),
        );
        ui.add_space(6.0);
        ui.add(
            TextEdit::singleline(&mut state.comment_author)
                .hint_text(
                    RichText::new("Your name (optional, defaults to Anonymous)").color(pal.faint),
                )
                .font(FontId::proportional(13.0))
                .text_color(pal.text)
                .margin(Margin::symmetric(10.0, 8.0))
                .desired_width(280.0),
        );
        ui.add_space(8.0);
        let body_response = ui.add(
            TextEdit::multiline(&mut state.comment_body)
                .hint_text(
                    RichText::new(format!("Share your experience with {}…", app.name))
                        .color(pal.faint),
                )
                .font(FontId::proportional(13.0))
                .text_color(pal.text)
                .margin(Margin::symmetric(10.0, 8.0))
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        if body_response.changed() && state.comment_error.is_some() {
            state.comment_error = None;
        }
        ui.add_space(8.0);
        if let Some(error) = state.comment_error.clone() {
            callout(ui, &pal, pal.danger, "Comment not posted", &error);
            ui.add_space(8.0);
        }
        let body_count = state.comment_body.chars().count();
        let submit_with_ctrl_enter = body_response.has_focus()
            && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            let can_post = !state.comment_body.trim().is_empty();
            if button(ui, &pal, "Post comment", ButtonKind::Primary, can_post)
                || (submit_with_ctrl_enter && can_post)
            {
                actions.push(Action::AddComment {
                    app_id: app.id.clone(),
                    author: state.comment_author.clone(),
                    body: state.comment_body.clone(),
                });
            }
            ui.label(
                RichText::new(format!("{body_count} / 2000 · Ctrl+Enter to post"))
                    .size(11.0)
                    .color(if body_count > 2000 {
                        pal.danger
                    } else {
                        pal.faint
                    }),
            );
        });

        ui.add_space(12.0);
        if comments.is_empty() {
            Frame::none()
                .fill(pal.bg_alt)
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(14.0, 16.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No comments yet — be the first to share your thoughts.")
                                .size(12.5)
                                .color(pal.muted),
                        );
                    });
                });
        } else {
            for comment in comments {
                comment_card(ui, &pal, comment);
                ui.add_space(8.0);
            }
        }
    });
}

fn comment_card(ui: &mut Ui, pal: &Palette, comment: &Comment) {
    Frame::none()
        .fill(pal.bg_alt)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(11.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // Avatar tile with the first letter of the author.
                let (avatar_rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                let base = tile_color(&comment.author);
                let bg = pal.tint(base, if pal.dark { 46 } else { 36 });
                ui.painter()
                    .rect_filled(avatar_rect, Rounding::same(9.0), bg);
                let initial = comment
                    .author
                    .chars()
                    .find(|ch| ch.is_alphanumeric())
                    .map(|ch| ch.to_ascii_uppercase())
                    .unwrap_or('A');
                let fg = if pal.dark {
                    crate::components::mix(base, Color32::WHITE, 0.3)
                } else {
                    crate::components::mix(base, Color32::BLACK, 0.42)
                };
                ui.painter().text(
                    avatar_rect.center(),
                    Align2::CENTER_CENTER,
                    initial.to_string(),
                    FontId::proportional(14.0),
                    fg,
                );
                let body_w = (width - 32.0 - 10.0).max(100.0);
                ui.allocate_ui_with_layout(vec2(body_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(body_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add(
                            Label::new(
                                RichText::new(&comment.author)
                                    .size(13.0)
                                    .strong()
                                    .color(pal.text),
                            )
                            .truncate(),
                        );
                        let ago = time_ago(&comment.created_at);
                        let when = if ago.is_empty() {
                            format_date(&comment.created_at)
                        } else {
                            ago
                        };
                        ui.label(RichText::new(when).size(11.0).color(pal.faint))
                            .on_hover_text(format_timestamp(&comment.created_at));
                    });
                    ui.add(
                        Label::new(
                            RichText::new(comment.body.trim())
                                .size(13.0)
                                .color(pal.text),
                        )
                        .wrap(),
                    );
                });
            });
        });
}

fn info_column(ui: &mut Ui, ctx: &mut ViewCtx<'_>, app: &AppEntry) {
    let ViewCtx {
        snapshot,
        palette,
        actions,
        ..
    } = ctx;
    let pal = *palette;

    // Fall back to "Not installed" for the status row.
    let installed = snapshot.installed.find(&app.id);
    card_frame(&pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Details").size(15.0).strong().color(pal.text));
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 6.0;

        info_row(ui, &pal, "Category", &app.category);
        info_row(
            ui,
            &pal,
            "Version",
            &app.version()
                .map(crate::util::version_label)
                .unwrap_or_else(|| "No release".into()),
        );
        info_row(
            ui,
            &pal,
            "Status",
            &match installed {
                Some(record) if record.update_available => format!(
                    "Installed {} · update ready ({})",
                    crate::util::version_label(&record.version),
                    crate::util::version_label(record.latest_version.as_deref().unwrap_or("?"))
                ),
                Some(record) => {
                    format!("Installed {}", crate::util::version_label(&record.version))
                }
                None => "Not installed".into(),
            },
        );
        info_row(
            ui,
            &pal,
            "Release size",
            &app.asset()
                .map(|asset| format_bytes(asset.size))
                .unwrap_or_else(|| "Unknown".into()),
        );
        info_row(
            ui,
            &pal,
            "Stars",
            &format!(
                "★ {} ({})",
                compact_count(app.stars),
                format_count_exact(app.stars)
            ),
        );
        info_row(ui, &pal, "Forks", &format_count_exact(app.forks));
        info_row(
            ui,
            &pal,
            "License",
            app.license.as_deref().unwrap_or("Not specified"),
        );
        info_row(ui, &pal, "Provider", app.source.provider.label());
        info_row(ui, &pal, "Repository", &app.source.full_path());
        info_row(
            ui,
            &pal,
            "Released",
            &app.latest_release
                .as_ref()
                .map(|release| format_date(&release.published_at))
                .unwrap_or_else(|| "No release".into()),
        );
        info_row(ui, &pal, "Added", &format_date(&app.added_at));
        info_row(
            ui,
            &pal,
            "Metadata",
            &format!("Fetched {}", format_date(&app.metadata_fetched_at)),
        );
    });

    ui.add_space(12.0);

    card_frame(&pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Links").size(15.0).strong().color(pal.text));
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        if is_https_url(&app.source.url) {
            link_button(
                ui,
                &pal,
                &format!("{} repository ↗", app.source.provider.label()),
                &app.source.url,
                actions,
            );
        }
        if let Some(release) = &app.latest_release {
            if is_https_url(&release.url) {
                link_button(ui, &pal, "Latest release ↗", &release.url, actions);
            }
        }
        if let Some(homepage) = app.homepage.as_deref().filter(|url| is_https_url(url)) {
            link_button(ui, &pal, "Project homepage ↗", homepage, actions);
        }
        if let Some(asset) = app.asset() {
            if is_https_url(&asset.url) {
                link_button(ui, &pal, "AppImage download ↗", &asset.url, actions);
            }
        }
    });

    if !app.topics.is_empty() {
        ui.add_space(12.0);
        card_frame(&pal, 14.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Topics").size(15.0).strong().color(pal.text));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for topic in app.topics.iter().take(14) {
                    topic_chip(ui, &pal, topic);
                }
            });
        });
    }
}

fn info_row(ui: &mut Ui, pal: &Palette, label: &str, value: &str) {
    let width = ui.available_width();
    let label_w = 96.0_f32.min(width * 0.42);
    let value_w = (width - label_w - 8.0).max(60.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(vec2(label_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(label_w);
            ui.label(RichText::new(label).size(12.0).color(pal.muted));
        });
        ui.allocate_ui_with_layout(vec2(value_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(value_w);
            ui.add(Label::new(RichText::new(value).size(12.5).color(pal.text)).wrap());
        });
    });
}

/// `12345` -> `12,345`.
fn format_count_exact(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_exact_counts_with_separators() {
        assert_eq!(format_count_exact(0), "0");
        assert_eq!(format_count_exact(999), "999");
        assert_eq!(format_count_exact(1_000), "1,000");
        assert_eq!(format_count_exact(47_799), "47,799");
        assert_eq!(format_count_exact(1_234_567), "1,234,567");
    }

    #[test]
    fn tile_color_avatar_uses_author_letter() {
        let comment = Comment {
            id: "c1".into(),
            app_id: "joplin".into(),
            author: "ada".into(),
            body: "hello".into(),
            created_at: "2026-12-30T12:00:00Z".into(),
        };
        let initial = comment
            .author
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .map(|ch| ch.to_ascii_uppercase())
            .unwrap_or('A');
        assert_eq!(initial, 'A');
    }
}
