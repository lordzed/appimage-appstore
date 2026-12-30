//! Screen-level views. Each view receives a [`ViewCtx`] and emits [`Action`]s
//! for the application controller to execute after the frame is drawn.

pub mod browse;
pub mod detail;
pub mod markdown;
pub mod modals;
pub mod overlays;
pub mod review;
pub mod spotlight;
pub mod updates;

use std::collections::HashSet;

use app_core::model::{AppEntry, InstalledStore};
use egui::{vec2, Align, Layout, RichText, Ui};

use crate::components::app_card;
use crate::images::ImageCache;
use crate::state::{Action, UiState};
use crate::theme::Palette;

/// Page title block. `right` is rendered to the right of the title, vertically
/// aligned with the top of the heading.
pub fn page_header_with(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    subtitle: &str,
    right: impl FnOnce(&mut Ui),
) {
    let avail = ui.available_width();
    let left_w = (avail - 250.0).max(260.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).size(26.0).strong().color(pal.text));
            ui.add(egui::Label::new(RichText::new(subtitle).size(13.0).color(pal.muted)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.add_space(4.0);
            right(ui);
        });
    });
    ui.add_space(14.0);
}

pub fn page_header(ui: &mut Ui, pal: &Palette, title: &str, subtitle: &str) {
    page_header_with(ui, pal, title, subtitle, |_| {});
}

/// Responsive card grid used by Discover and Spotlight.
#[allow(clippy::too_many_arguments)]
pub fn card_grid(
    ui: &mut Ui,
    apps: &[&AppEntry],
    state: &mut UiState,
    images: &mut ImageCache,
    installed: &InstalledStore,
    in_flight: &HashSet<String>,
    pal: Palette,
    actions: &mut Vec<Action>,
    min_card_w: f32,
) {
    if apps.is_empty() {
        return;
    }
    let gap = 16.0_f32;
    let avail = (ui.available_width() - 4.0).max(200.0);
    let cols = (((avail + gap) / (min_card_w + gap)).floor() as usize).max(1);
    let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32)
        .floor()
        .max(200.0);
    let preview_h = (card_w * 0.5625).clamp(128.0, 190.0);

    for chunk in apps.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.spacing_mut().item_spacing.y = 0.0;
            for app in chunk {
                app_card(
                    ui, app, card_w, preview_h, state, images, installed, in_flight, pal, actions,
                );
            }
        });
        ui.add_space(gap);
    }
}
