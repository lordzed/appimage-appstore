//! V2 — Spotlight: a hero feature for the newest approved app followed by the
//! rest of the recently added apps.

use std::collections::HashSet;

use app_core::model::{AppEntry, InstalledStore};
use egui::{
    pos2, vec2, Align, Color32, CursorIcon, FontId, Label, Layout, RichText, Rounding, ScrollArea,
    Sense, Stroke, Ui, UiBuilder,
};

use crate::components::{
    button, category_pill, empty_state, paint_media, pill, quick_actions, ButtonKind, MediaFit,
};
use crate::images::ImageCache;
use crate::state::{Action, Tab, UiState, ViewCtx};
use crate::util::{compact_count, format_bytes, newest_apps, time_ago};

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

    crate::views::page_header(
        ui,
        &pal,
        "Spotlight",
        "The latest apps to join the store, freshest first. Every entry was approved by a human reviewer.",
    );

    if snapshot.apps.is_empty() {
        let clicked = empty_state(
            ui,
            &pal,
            "★",
            "Nothing in the spotlight yet",
            "Once the first apps are approved they will be featured here in the order they joined the catalog.",
            Some("Submit an app"),
        );
        if clicked {
            state.open_submit_modal();
        }
        return;
    }

    ScrollArea::vertical()
        .id_salt("spotlight-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.scroll_to_top {
                ui.scroll_to_cursor(Some(Align::TOP));
                state.scroll_to_top = false;
            }
            ui.add_space(2.0);

            let newest = newest_apps(&snapshot.apps);
            let Some((&hero, rest)) = newest.split_first() else {
                return;
            };

            hero_card(
                ui,
                hero,
                state,
                images,
                &snapshot.installed,
                in_flight,
                pal,
                actions,
            );

            ui.add_space(24.0);

            if !rest.is_empty() {
                let row_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.set_width(row_w);
                    ui.label(
                        RichText::new("Recently added")
                            .size(18.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("{} more apps", rest.len()))
                            .size(12.5)
                            .color(pal.muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(
                            ui,
                            &pal,
                            "Browse all apps ›",
                            ButtonKind::Ghost,
                            true,
                        ) {
                            actions.push(Action::GoTab(Tab::Discover));
                        }
                    });
                });
                ui.add_space(12.0);
                crate::views::card_grid(
                    ui,
                    rest,
                    state,
                    images,
                    &snapshot.installed,
                    in_flight,
                    pal,
                    actions,
                    250.0,
                );
            } else {
                let clicked = empty_state(
                    ui,
                    &pal,
                    "✔",
                    "That's every app so far",
                    "New approvals will show up here as soon as they are published. Check Discover for the full catalog.",
                    Some("Browse all apps"),
                );
                if clicked {
                    actions.push(Action::GoTab(Tab::Discover));
                }
            }
            ui.add_space(8.0);
        });
}

#[allow(clippy::too_many_arguments)]
fn hero_card(
    ui: &mut Ui,
    app: &AppEntry,
    state: &mut UiState,
    images: &mut ImageCache,
    installed_store: &InstalledStore,
    in_flight: &HashSet<String>,
    pal: crate::theme::Palette,
    actions: &mut Vec<Action>,
) {
    let full_w = (ui.available_width() - 2.0).max(300.0);
    let wide = full_w >= 700.0;
    let height = if wide { 322.0 } else { 468.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(full_w, height), Sense::click());
    let hovered = resp.contains_pointer();
    let installed = installed_store.find(&app.id);
    let stroke = if resp.has_focus() {
        Stroke::new(1.6_f32, pal.accent)
    } else if hovered {
        Stroke::new(1.0_f32, pal.border_strong)
    } else {
        Stroke::new(1.0_f32, pal.border)
    };
    ui.painter()
        .rect(rect, Rounding::same(18.0), pal.surface, stroke);

    let pad = 14.0;
    let media_rect = if wide {
        let media_w = (full_w * 0.55).clamp(320.0, 760.0);
        egui::Rect::from_min_size(
            pos2(rect.left() + pad, rect.top() + pad),
            vec2(media_w, height - pad * 2.0),
        )
    } else {
        egui::Rect::from_min_size(
            pos2(rect.left() + pad, rect.top() + pad),
            vec2(full_w - pad * 2.0, 214.0),
        )
    };
    paint_media(
        ui,
        images,
        &pal,
        app.screenshots.first().map(String::as_str),
        &app.name,
        media_rect,
        Rounding::same(13.0),
        MediaFit::Cover,
    );
    let media_resp = ui.interact(
        media_rect,
        ui.id().with(("spotlight-hero-media", &app.id)),
        Sense::click(),
    );
    if media_resp.contains_pointer() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if media_resp.clicked() {
        actions.push(Action::OpenDetail(app.id.clone()));
    }

    // Screenshot count chip in the corner of the media.
    if app.screenshots.len() > 1 {
        let chip_rect = egui::Rect::from_min_size(
            pos2(media_rect.right() - 74.0, media_rect.bottom() - 32.0),
            vec2(62.0, 22.0),
        );
        let chip_bg = Color32::from_rgba_unmultiplied(8, 10, 14, 170);
        ui.painter()
            .rect_filled(chip_rect, Rounding::same(11.0), chip_bg);
        ui.painter().text(
            chip_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{} shots", app.screenshots.len()),
            FontId::proportional(10.5),
            Color32::from_rgb(236, 240, 246),
        );
    }

    let info_rect = if wide {
        egui::Rect::from_min_max(
            pos2(media_rect.right() + 26.0, rect.top() + 24.0),
            pos2(rect.right() - 24.0, rect.bottom() - 20.0),
        )
    } else {
        egui::Rect::from_min_max(
            pos2(rect.left() + 22.0, media_rect.bottom() + 16.0),
            pos2(rect.right() - 22.0, rect.bottom() - 16.0),
        )
    };

    let mut info = ui.new_child(
        UiBuilder::new()
            .max_rect(info_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    info.set_clip_rect(info_rect.intersect(ui.clip_rect()));
    info.set_width(info_rect.width());
    info.spacing_mut().item_spacing = vec2(8.0, 0.0);

    info.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        pill(ui, pal.accent, pal.accent_soft, "JUST ADDED");
        category_pill(ui, &pal, &app.category);
    });
    info.add_space(12.0);
    info.add(Label::new(RichText::new(&app.name).size(29.0).strong().color(pal.text)).truncate());
    info.add_space(8.0);
    info.add(Label::new(RichText::new(&app.summary).size(13.5).color(pal.muted)).wrap());
    info.add_space(10.0);

    let mut meta = format!("★ {} stars", compact_count(app.stars));
    if let Some(version) = app.version() {
        meta.push_str(&format!("  ·  {}", crate::util::version_label(version)));
    }
    if let Some(asset) = app.asset() {
        if asset.size > 0 {
            meta.push_str(&format!("  ·  {}", format_bytes(asset.size)));
        }
    }
    meta.push_str(&format!("  ·  {}", app.source.provider.label()));
    info.add(Label::new(RichText::new(meta).size(12.0).color(pal.muted)).truncate());
    info.add_space(14.0);

    info.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button(ui, &pal, "View details", ButtonKind::Secondary, true) {
            actions.push(Action::OpenDetail(app.id.clone()));
        }
        quick_actions(ui, &pal, app, installed, in_flight, state, actions, 34.0);
    });
    info.add_space(12.0);
    let ago = time_ago(&app.added_at);
    let added = if ago.is_empty() {
        "Added recently".to_string()
    } else {
        format!("Added {ago}")
    };
    info.add(
        Label::new(
            RichText::new(format!(
                "{added}  ·  {}  ·  {}",
                app.source.provider.host(),
                app.source.full_path()
            ))
            .size(11.5)
            .color(pal.faint),
        )
        .truncate(),
    );

    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() && !media_resp.clicked() {
        actions.push(Action::OpenDetail(app.id.clone()));
    }
}
