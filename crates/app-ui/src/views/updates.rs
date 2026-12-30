//! Updates centre (F2): installed AppImages, the daily check status, pending
//! updates, and per-app update / uninstall / open actions.

use std::collections::HashSet;

use app_core::model::{AppEntry, InstalledApp, InstalledStore, UpdateReport};
use egui::{
    vec2, Align, Color32, Frame, Label, Layout, Margin, RichText, Rounding, ScrollArea, Stroke, Ui,
};

use crate::components::{
    button, button_sized, callout, card_frame, empty_state, paint_icon, pill, ButtonKind,
};
use crate::images::ImageCache;
use crate::state::{app_activity, Action, Activity, Modal, UiState, ViewCtx, KEY_UPDATE_CHECK};
use crate::theme::Palette;
use crate::util::{format_bytes, format_timestamp, time_ago};

pub fn show(ui: &mut Ui, ctx: &mut ViewCtx<'_>) {
    let ViewCtx {
        snapshot,
        state,
        images,
        in_flight,
        palette,
        actions,
    } = ctx;
    let pal = *palette;
    let checking = in_flight.contains(KEY_UPDATE_CHECK);

    crate::views::page_header_with(
        ui,
        &pal,
        "Updates",
        "Installed AppImages are checked once a day when the store starts. You can also check at any time.",
        |ui| {
            if checking {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(15.0).color(pal.accent));
                    ui.label(RichText::new("Checking…").size(12.5).color(pal.muted));
                });
            } else if button(ui, &pal, "Check now", ButtonKind::Primary, true) {
                actions.push(Action::CheckUpdates);
            }
        },
    );

    ScrollArea::vertical()
        .id_salt("updates-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.scroll_to_top {
                ui.scroll_to_cursor(Some(Align::TOP));
                state.scroll_to_top = false;
            }
            ui.add_space(2.0);
            let installed = &snapshot.installed;

            if installed.apps.is_empty() {
                let clicked = empty_state(
                    ui,
                    &pal,
                    "⟳",
                    "Nothing installed yet",
                    "Install an AppImage from Discover and it will appear here. Once a day the store checks GitHub and GitLab for newer releases and tells you when one is ready.",
                    Some("Browse apps"),
                );
                if clicked {
                    actions.push(Action::GoTab(crate::state::Tab::Discover));
                }
                if let Some(last) = &installed.last_update_check {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!("Last update check: {}", format_timestamp(last)))
                                .size(11.5)
                                .color(pal.faint),
                        );
                    });
                }
                return;
            }

            summary_cards(ui, &pal, installed, state.last_update_report.as_ref());
            ui.add_space(14.0);

            let updates = snapshot.updates_available();
            if updates > 0 {
                let noun = if updates == 1 { "update" } else { "updates" };
                callout(
                    ui,
                    &pal,
                    pal.warning,
                    &format!("{updates} {noun} available"),
                    "Review the versions below and update when convenient. Each update downloads the new AppImage, validates it, and replaces the old file in place — your existing installation keeps working if a download fails.",
                );
                ui.add_space(14.0);
            } else if let Some(report) = &state.last_update_report {
                if report.errors.is_empty() {
                    callout(
                        ui,
                        &pal,
                        pal.success,
                        "Everything is up to date",
                        &format!(
                            "Checked {} installed app{} at {}.",
                            report.checked,
                            if report.checked == 1 { "" } else { "s" },
                            format_timestamp(&report.checked_at)
                        ),
                    );
                    ui.add_space(14.0);
                }
            }

            if let Some(report) = &state.last_update_report {
                if !report.errors.is_empty() {
                    issues_card(ui, &pal, report, snapshot);
                    ui.add_space(14.0);
                }
            }

            // Section header with folder shortcut.
            let row_w = ui.available_width();
            ui.horizontal(|ui| {
                ui.set_width(row_w);
                ui.label(
                    RichText::new("Installed apps")
                        .size(17.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(format!("{} on disk", installed.apps.len()))
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, &pal, "Open install folder", ButtonKind::Ghost, true) {
                        actions.push(Action::OpenFolder);
                    }
                });
            });
            ui.add_space(8.0);

            for record in &installed.apps {
                let app = snapshot.app(&record.app_id);
                installed_row(
                    ui,
                    &pal,
                    record,
                    app,
                    state,
                    images,
                    in_flight,
                    actions,
                );
                ui.add_space(10.0);
            }
            ui.add_space(8.0);
        });
}

fn summary_cards(
    ui: &mut Ui,
    pal: &Palette,
    installed: &InstalledStore,
    report: Option<&UpdateReport>,
) {
    let updates = installed
        .apps
        .iter()
        .filter(|app| app.update_available)
        .count();
    let last = installed.last_update_check.as_deref();
    let last_value = match last {
        Some(stamp) => {
            let ago = time_ago(stamp);
            if ago.is_empty() {
                "Checked".into()
            } else {
                ago
            }
        }
        None => "Never".into(),
    };
    let last_sub = last
        .map(format_timestamp)
        .unwrap_or_else(|| "No check recorded yet".into());
    let checked_sub = report
        .map(|report| format!("{} checked this session", report.checked))
        .unwrap_or_else(|| "Runs daily on startup".into());

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
        stat_card(
            ui,
            pal,
            "INSTALLED",
            &installed.apps.len().to_string(),
            pal.text,
            "Managed AppImages",
        );
        stat_card(
            ui,
            pal,
            "UPDATES AVAILABLE",
            &updates.to_string(),
            if updates > 0 {
                pal.warning
            } else {
                pal.success
            },
            &checked_sub,
        );
        stat_card(ui, pal, "LAST CHECKED", &last_value, pal.text, &last_sub);
    });
}

fn stat_card(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    value: &str,
    value_color: Color32,
    sub: &str,
) {
    // Painted by hand so every summary tile has identical dimensions
    // regardless of how long its caption is.
    let size = vec2(238.0, 92.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect(
        rect,
        Rounding::same(13.0),
        pal.surface,
        Stroke::new(1.0_f32, pal.border),
    );
    let left = rect.left() + 16.0;
    painter.text(
        egui::pos2(left, rect.top() + 13.0),
        egui::Align2::LEFT_TOP,
        label,
        egui::FontId::proportional(10.0),
        pal.faint,
    );
    painter.text(
        egui::pos2(left, rect.top() + 29.0),
        egui::Align2::LEFT_TOP,
        value,
        egui::FontId::proportional(21.0),
        value_color,
    );
    painter.text(
        egui::pos2(left, rect.top() + 62.0),
        egui::Align2::LEFT_TOP,
        sub,
        egui::FontId::proportional(11.0),
        pal.muted,
    );
}

fn issues_card(
    ui: &mut Ui,
    pal: &Palette,
    report: &UpdateReport,
    snapshot: &app_core::service::CatalogSnapshot,
) {
    let count = report.errors.len();
    Frame::none()
        .fill(pal.tint(pal.danger, if pal.dark { 26 } else { 20 }))
        .stroke(Stroke::new(1.0_f32, pal.tint(pal.danger, if pal.dark { 88 } else { 72 })))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!(
                    "{} check issue{}",
                    count,
                    if count == 1 { "" } else { "s" }
                ))
                .size(13.0)
                .strong()
                .color(pal.danger),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Some apps could not be checked. They are still installed and working; try checking again later.",
                )
                .size(12.0)
                .color(pal.muted),
            );
            ui.add_space(6.0);
            for issue in &report.errors {
                let name = snapshot
                    .installed
                    .find(&issue.app_id)
                    .map(|record| record.name.clone())
                    .or_else(|| snapshot.app(&issue.app_id).map(|app| app.name.clone()))
                    .unwrap_or_else(|| issue.app_id.clone());
                ui.add(
                    Label::new(
                        RichText::new(format!("• {name}: {}", issue.message))
                            .size(12.0)
                            .color(pal.text),
                    )
                    .wrap(),
                );
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn installed_row(
    ui: &mut Ui,
    pal: &Palette,
    record: &InstalledApp,
    app: Option<&AppEntry>,
    state: &mut UiState,
    images: &mut ImageCache,
    in_flight: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    card_frame(pal, 14.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let width = ui.available_width();
        let action_w = 236.0_f32.min(width * 0.4);
        let text_w = (width - 46.0 - 12.0 - action_w - 12.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            paint_icon(
                ui,
                images,
                pal,
                app.and_then(|app| app.icon_url.as_deref()),
                &record.name,
                46.0,
                12.0,
            );

            ui.allocate_ui_with_layout(vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(
                        Label::new(
                            RichText::new(&record.name)
                                .size(15.5)
                                .strong()
                                .color(pal.text),
                        )
                        .truncate(),
                    );
                    if record.update_available {
                        pill(ui, pal.warning, pal.warning_soft, "Update ready");
                    } else {
                        pill(ui, pal.success, pal.success_soft, "Up to date");
                    }
                    if app.is_none() {
                        pill(ui, pal.danger, pal.danger_soft, "Delisted");
                    }
                });

                if record.update_available {
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{} installed  ·  {} available",
                                crate::util::version_label(&record.version),
                                crate::util::version_label(
                                    record.latest_version.as_deref().unwrap_or("?")
                                )
                            ))
                            .size(12.5)
                            .strong()
                            .color(pal.warning),
                        )
                        .truncate(),
                    );
                } else {
                    ui.add(
                        Label::new(
                            RichText::new(format!(
                                "{} installed",
                                crate::util::version_label(&record.version)
                            ))
                            .size(12.5)
                            .color(pal.muted),
                        )
                        .truncate(),
                    );
                }

                let mut meta = String::new();
                if record.size_bytes > 0 {
                    meta.push_str(&format_bytes(record.size_bytes));
                    meta.push_str("  ·  ");
                }
                meta.push_str(&format!(
                    "Installed {}",
                    format_timestamp(&record.installed_at)
                ));
                if let Some(checked) = &record.update_checked_at {
                    let ago = time_ago(checked);
                    if !ago.is_empty() {
                        meta.push_str(&format!("  ·  Checked {ago}"));
                    }
                }
                ui.add(Label::new(RichText::new(meta).size(11.0).color(pal.faint)).truncate());
                ui.add(
                    Label::new(
                        RichText::new(short_path(&record.path, 64))
                            .monospace()
                            .size(10.5)
                            .color(pal.faint),
                    )
                    .truncate(),
                )
                .on_hover_text(&record.path);
            });

            ui.allocate_ui_with_layout(vec2(action_w, 0.0), Layout::top_down(Align::Max), |ui| {
                ui.set_width(action_w);
                if let Some(activity) = app_activity(in_flight, &record.app_id) {
                    let label = match activity {
                        Activity::Installing => "Installing…",
                        Activity::Uninstalling => "Removing…",
                        Activity::Updating => "Updating…",
                    };
                    button_sized(ui, pal, label, ButtonKind::Secondary, false, action_w);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add(egui::Spinner::new().size(13.0).color(pal.accent));
                        ui.label(
                            RichText::new("Working in the background…")
                                .size(11.0)
                                .color(pal.muted),
                        );
                    });
                    return;
                }

                if record.update_available {
                    let label = format!(
                        "Update to {}",
                        crate::util::version_label(
                            record.latest_version.as_deref().unwrap_or("latest")
                        )
                    );
                    if button_sized(ui, pal, &label, ButtonKind::Primary, true, action_w) {
                        state.modal = Some(Modal::ConfirmUpdate {
                            app_id: record.app_id.clone(),
                        });
                    }
                    ui.add_space(6.0);
                    let half = ((action_w - 6.0) / 2.0).max(70.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if button_sized(ui, pal, "Open", ButtonKind::Secondary, true, half) {
                            actions.push(Action::OpenApp(record.app_id.clone()));
                        }
                        if button_sized(ui, pal, "Uninstall", ButtonKind::DangerSoft, true, half) {
                            state.modal = Some(Modal::ConfirmUninstall {
                                app_id: record.app_id.clone(),
                            });
                        }
                    });
                } else {
                    let half = ((action_w - 6.0) / 2.0).max(70.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if button_sized(ui, pal, "Open", ButtonKind::Primary, true, half) {
                            actions.push(Action::OpenApp(record.app_id.clone()));
                        }
                        if button_sized(ui, pal, "Uninstall", ButtonKind::DangerSoft, true, half) {
                            state.modal = Some(Modal::ConfirmUninstall {
                                app_id: record.app_id.clone(),
                            });
                        }
                    });
                }
            });
        });
    });
}

fn short_path(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars {
        return path.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let skip = count - keep;
    let tail: String = path.chars().skip(skip).collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_paths_from_the_front() {
        assert_eq!(
            short_path("/home/u/.local/bin/a.AppImage", 64),
            "/home/u/.local/bin/a.AppImage"
        );
        let shortened = short_path(
            "/home/user/very/deep/directory/apps/lossless-cut-3.70.2.AppImage",
            24,
        );
        assert!(shortened.starts_with('…'));
        assert_eq!(shortened.chars().count(), 24);
        assert!(shortened.ends_with("3.70.2.AppImage"));
    }
}
