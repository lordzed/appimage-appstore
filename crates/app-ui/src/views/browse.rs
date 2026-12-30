//! V1 — Discover: the approved catalog with search, category filter, sorting,
//! and grid/list layouts.

use egui::{vec2, Align, ComboBox, Layout, RichText, ScrollArea, Ui};

use crate::components::{app_list_row, button, empty_state, icon_button, ButtonKind};
use crate::state::{Action, LayoutMode, SortBy, ViewCtx};
use crate::util::{filter_apps, visible_apps};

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
        "Discover",
        &format!(
            "{} approved AppImages for Linux, reviewed by a human before they appear here.",
            snapshot.apps.len()
        ),
    );

    // Filtered + sorted list for the grid.
    let mut apps = visible_apps(
        &snapshot.apps,
        &state.search,
        state.category.as_deref(),
        state.sort,
    );
    if state.installed_only {
        apps.retain(|app| snapshot.installed.find(&app.id).is_some());
    }

    // Toolbar: result summary on the left, sort + layout on the right.
    let toolbar_w = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_width(toolbar_w);
        let result_text = if apps.len() == snapshot.apps.len()
            && state.search.trim().is_empty()
            && state.category.is_none()
            && !state.installed_only
        {
            format!("All {} apps", apps.len())
        } else {
            format!("{} of {} apps", apps.len(), snapshot.apps.len())
        };
        ui.label(RichText::new(result_text).size(12.5).color(pal.muted));

        let has_filters =
            !state.search.trim().is_empty() || state.category.is_some() || state.installed_only;
        if has_filters && button(ui, &pal, "Clear filters", ButtonKind::Ghost, true) {
            actions.push(Action::ClearSearch);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if icon_button(ui, &pal, "☰", "List view", state.layout == LayoutMode::List) {
                state.layout = LayoutMode::List;
            }
            if icon_button(ui, &pal, "⊞", "Grid view", state.layout == LayoutMode::Grid) {
                state.layout = LayoutMode::Grid;
            }
            ui.add_space(4.0);
            ComboBox::from_id_salt("discover-sort")
                .width(166.0)
                .selected_text(
                    RichText::new(format!("Sort: {}", state.sort.label()))
                        .size(12.5)
                        .color(pal.text),
                )
                .show_ui(ui, |ui| {
                    for sort in SortBy::ALL {
                        ui.selectable_value(&mut state.sort, sort, sort.label());
                    }
                });
        });
    });
    ui.add_space(12.0);

    // One-line summary of the active filters, when any.
    if state.installed_only || state.category.is_some() || !state.search.trim().is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(RichText::new("Filtering by").size(12.0).color(pal.faint));
            if !state.search.trim().is_empty() {
                crate::components::pill(
                    ui,
                    pal.accent,
                    pal.accent_soft,
                    &format!(
                        "Search: “{}”",
                        crate::util::truncate_chars(state.search.trim(), 28)
                    ),
                );
            }
            if let Some(category) = &state.category {
                crate::components::category_pill(ui, &pal, category);
            }
            if state.installed_only {
                crate::components::pill(ui, pal.success, pal.success_soft, "Installed only");
            }
        });
        ui.add_space(8.0);
    }

    ScrollArea::vertical()
        .id_salt("discover-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.scroll_to_top {
                ui.scroll_to_cursor(Some(Align::TOP));
                state.scroll_to_top = false;
            }
            ui.add_space(2.0);

            if snapshot.apps.is_empty() {
                let clicked = empty_state(
                    ui,
                    &pal,
                    "✚",
                    "The catalog is empty",
                    "No apps have been approved yet. Submit a GitHub or GitLab repository that ships an x86_64 AppImage and a reviewer can publish it.",
                    Some("Submit an app"),
                );
                if clicked {
                    state.open_submit_modal();
                }
                return;
            }

            if apps.is_empty() {
                let clicked = empty_state(
                    ui,
                    &pal,
                    "🔍",
                    "No apps match your filters",
                    "Try a different search term, or clear the filters to see the whole catalog again.",
                    Some("Clear filters"),
                );
                if clicked {
                    actions.push(Action::ClearSearch);
                }
                return;
            }

            match state.layout {
                LayoutMode::Grid => {
                    crate::views::card_grid(
                        ui,
                        &apps,
                        state,
                        images,
                        &snapshot.installed,
                        in_flight,
                        pal,
                        actions,
                        270.0,
                    );
                }
                LayoutMode::List => {
                    let width = (ui.available_width() - 2.0).max(200.0);
                    for app in apps {
                        app_list_row(
                            ui,
                            app,
                            width,
                            state,
                            images,
                            &snapshot.installed,
                            in_flight,
                            pal,
                            actions,
                        );
                        ui.add_space(10.0);
                    }
                }
            }
            ui.add_space(8.0);
        });
}

/// Count of approved apps per category for the sidebar. Exposed for testing.
pub fn category_counts(apps: &[app_core::model::AppEntry]) -> Vec<(&'static str, usize)> {
    app_core::model::CATEGORIES
        .iter()
        .map(|category| (*category, filter_apps(apps, "", Some(category)).len()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_counts_add_up_to_the_catalog() {
        let apps = app_core::store::seed_apps().expect("seed catalog");
        let counts = category_counts(&apps);
        assert_eq!(counts.len(), app_core::model::CATEGORIES.len());
        assert_eq!(
            counts.iter().map(|(_, count)| *count).sum::<usize>(),
            apps.len()
        );
    }
}
