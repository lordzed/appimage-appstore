//! Reusable hand-painted widgets: buttons, pills, media tiles, cards, and rows.

use std::collections::HashSet;

use app_core::model::{AppEntry, InstalledApp, InstalledStore};
use egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Frame, Label, Margin, Response, RichText,
    Rounding, Sense, Stroke, TextEdit, Ui, UiBuilder,
};

use crate::images::{ImageCache, ImageState, ICON_PX};
use crate::state::{app_activity, Action, Activity, Modal, UiState};
use crate::theme::{category_color, tile_color, Palette};
use crate::util::{card_summary, compact_count, format_bytes};

// ---------------------------------------------------------------------------
// Colour helpers
// ---------------------------------------------------------------------------

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

fn category_text_color(category: &str, pal: &Palette) -> Color32 {
    let base = category_color(category);
    if pal.dark {
        mix(base, Color32::WHITE, 0.12)
    } else {
        mix(base, Color32::BLACK, 0.38)
    }
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerSoft,
    SuccessSoft,
}

#[inline]
pub fn button(ui: &mut Ui, pal: &Palette, label: &str, kind: ButtonKind, enabled: bool) -> bool {
    button_ex(ui, pal, label, kind, enabled, 0.0, 34.0)
}

#[inline]
pub fn button_sized(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    min_width: f32,
) -> bool {
    button_ex(ui, pal, label, kind, enabled, min_width, 34.0)
}

/// Paint a rounded button and return whether it was activated (mouse or
/// keyboard while focused).
pub fn button_ex(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    min_width: f32,
    height: f32,
) -> bool {
    let font = FontId::proportional(if height < 32.0 { 12.0 } else { 13.0 });
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let width = (galley.size().x + 28.0).max(min_width);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let hovered = enabled && resp.contains_pointer();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let rounding = Rounding::same(if height < 32.0 { 8.0 } else { 9.0 });

    let (bg, stroke, fg) = if !enabled {
        (pal.surface_strong, Stroke::NONE, pal.faint)
    } else {
        match kind {
            ButtonKind::Primary => {
                let bg = if pressed {
                    mix(pal.accent, pal.on_accent, 0.16)
                } else if hovered {
                    pal.accent_hover
                } else {
                    pal.accent
                };
                (bg, Stroke::NONE, pal.on_accent)
            }
            ButtonKind::Secondary => {
                let bg = if hovered || pressed {
                    pal.surface_hover
                } else {
                    pal.surface_strong
                };
                (
                    bg,
                    Stroke::new(
                        1.0_f32,
                        if hovered {
                            pal.border_strong
                        } else {
                            pal.border
                        },
                    ),
                    pal.text,
                )
            }
            ButtonKind::Ghost => {
                let bg = if hovered || pressed {
                    pal.surface_hover
                } else {
                    Color32::TRANSPARENT
                };
                (bg, Stroke::NONE, if hovered { pal.text } else { pal.muted })
            }
            ButtonKind::Danger => {
                let base = pal.danger;
                let bg = if hovered {
                    mix(base, Color32::WHITE, 0.14)
                } else {
                    base
                };
                let fg = if pal.dark {
                    Color32::from_rgb(36, 10, 12)
                } else {
                    Color32::WHITE
                };
                (bg, Stroke::NONE, fg)
            }
            ButtonKind::DangerSoft => {
                let bg = if hovered {
                    mix(pal.danger_soft, pal.danger, 0.16)
                } else {
                    pal.danger_soft
                };
                (
                    bg,
                    Stroke::new(
                        1.0_f32,
                        if hovered {
                            pal.danger
                        } else {
                            pal.tint(pal.danger, if pal.dark { 90 } else { 70 })
                        },
                    ),
                    pal.danger,
                )
            }
            ButtonKind::SuccessSoft => (
                pal.success_soft,
                Stroke::new(1.0_f32, pal.tint(pal.success, 80)),
                pal.success,
            ),
        }
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, rounding, bg);
        }
        if stroke.width > 0.0 && stroke.color != Color32::TRANSPARENT {
            painter.rect_stroke(rect, rounding, stroke);
        }
        if enabled && resp.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                Rounding::same(rounding.nw + 1.5),
                Stroke::new(1.6_f32, pal.accent),
            );
        }
        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    }

    if !enabled {
        return false;
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.clicked()
}

/// Square icon button (text glyph) with tooltip.
pub fn icon_button(ui: &mut Ui, pal: &Palette, glyph: &str, tooltip: &str, active: bool) -> bool {
    let size = 34.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.contains_pointer();
    let rounding = Rounding::same(9.0);
    let bg = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, bg);
    }
    let stroke = if active || hovered {
        Stroke::new(
            1.0_f32,
            if active {
                pal.tint(pal.accent, 150)
            } else {
                pal.border
            },
        )
    } else {
        Stroke::NONE
    };
    if stroke.width > 0.0 {
        ui.painter().rect_stroke(rect, rounding, stroke);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(rounding.nw + 1.5),
            Stroke::new(1.6_f32, pal.accent),
        );
    }
    let fg = if active {
        pal.accent
    } else if hovered {
        pal.text
    } else {
        pal.muted
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(15.5),
        fg,
    );
    if tooltip.is_empty() {
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
            .clicked()
    }
}

// ---------------------------------------------------------------------------
// Pills / labels / frames
// ---------------------------------------------------------------------------

/// Small rounded label.
pub fn pill(ui: &mut Ui, fg: Color32, bg: Color32, text: &str) -> Response {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(999.0))
        .inner_margin(Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.add(Label::new(RichText::new(text).size(11.0).strong().color(fg)).extend());
        })
        .response
}

/// Rounded label with a coloured dot, for status messages.
pub fn status_badge(ui: &mut Ui, pal: &Palette, color: Color32, text: &str) -> Response {
    Frame::none()
        .fill(pal.tint(color, if pal.dark { 34 } else { 28 }))
        .rounding(Rounding::same(999.0))
        .inner_margin(Margin::symmetric(9.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot_rect, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.5, color);
                ui.add(Label::new(RichText::new(text).size(11.0).strong().color(color)).extend());
            });
        })
        .response
}

pub fn category_pill(ui: &mut Ui, pal: &Palette, category: &str) -> Response {
    let fg = category_text_color(category, pal);
    let bg = pal.tint(category_color(category), if pal.dark { 34 } else { 30 });
    pill(ui, fg, bg, category)
}

/// Thin horizontal rule.
pub fn divider(ui: &mut Ui, pal: &Palette) {
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal.border);
    ui.add_space(2.0);
}

/// Elevated panel frame.
pub fn card_frame(pal: &Palette, rounding: f32) -> Frame {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(rounding))
        .inner_margin(Margin::same(18.0))
}

/// Modal dialog frame.
pub fn modal_frame(pal: &Palette) -> Frame {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border_strong))
        .rounding(Rounding::same(16.0))
        .inner_margin(Margin::same(24.0))
        .shadow(pal.modal_shadow())
}

/// Section title with optional muted subtitle, laid out in a vertical stack.
pub fn section_header(ui: &mut Ui, pal: &Palette, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).size(17.0).strong().color(pal.text));
    if let Some(subtitle) = subtitle {
        ui.add_space(2.0);
        ui.add(Label::new(RichText::new(subtitle).size(12.5).color(pal.muted)).wrap());
    }
}

/// Inline info / warning / error callout.
pub fn callout(ui: &mut Ui, pal: &Palette, color: Color32, title: &str, body: &str) {
    Frame::none()
        .fill(pal.tint(color, if pal.dark { 28 } else { 22 }))
        .stroke(Stroke::new(
            1.0_f32,
            pal.tint(color, if pal.dark { 90 } else { 75 }),
        ))
        .rounding(Rounding::same(11.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(13.0).strong().color(color));
            if !body.is_empty() {
                ui.add_space(3.0);
                ui.add(Label::new(RichText::new(body).size(12.5).color(pal.text)).wrap());
            }
        });
}

/// Rounded neutral chip used for topics and metadata.
pub fn topic_chip(ui: &mut Ui, pal: &Palette, text: &str) {
    Frame::none()
        .fill(pal.bg_alt)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::symmetric(7.0, 3.0))
        .show(ui, |ui| {
            ui.add(Label::new(RichText::new(text).size(11.0).color(pal.muted)).extend());
        });
}

/// Centred empty/error state card. Returns true when the optional action
/// button was clicked.
pub fn empty_state(
    ui: &mut Ui,
    pal: &Palette,
    glyph: &str,
    title: &str,
    body: &str,
    action_label: Option<&str>,
) -> bool {
    let mut clicked = false;
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(16.0))
        .inner_margin(Margin::symmetric(28.0, 36.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                let (circle, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                ui.painter()
                    .circle_filled(circle.center(), 26.0, pal.accent_soft);
                ui.painter().text(
                    circle.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(20.0),
                    pal.accent,
                );
                ui.add_space(12.0);
                ui.label(RichText::new(title).size(17.0).strong().color(pal.text));
                ui.add_space(4.0);
                ui.add_sized(
                    [420.0_f32.min((ui.available_width() - 8.0).max(200.0)), 0.0],
                    Label::new(RichText::new(body).size(13.0).color(pal.muted)).wrap(),
                );
                if let Some(label) = action_label {
                    ui.add_space(16.0);
                    clicked = button(ui, pal, label, ButtonKind::Primary, true);
                }
            });
        });
    clicked
}

/// Link-styled button that opens an HTTPS URL through the `OpenUrl` action.
pub fn link_button(ui: &mut Ui, pal: &Palette, label: &str, url: &str, actions: &mut Vec<Action>) {
    let response = ui
        .add(egui::Button::new(RichText::new(label).size(12.5).color(pal.accent)).frame(false))
        .on_hover_text(url)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        actions.push(Action::OpenUrl(url.to_string()));
    }
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

/// UV rectangle that crops `texture_size` to cover `target` (no distortion).
pub fn cover_uv(texture_size: egui::Vec2, target: egui::Vec2) -> egui::Rect {
    if texture_size.x <= 0.0 || texture_size.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let texture_aspect = texture_size.x / texture_size.y;
    let target_aspect = target.x / target.y;
    if texture_aspect > target_aspect {
        // Too wide: crop left and right.
        let frac = target_aspect / texture_aspect;
        let start = (1.0 - frac) * 0.5;
        egui::Rect::from_min_max(pos2(start, 0.0), pos2(start + frac, 1.0))
    } else {
        // Too tall: crop top and bottom.
        let frac = texture_aspect / target_aspect;
        let start = (1.0 - frac) * 0.5;
        egui::Rect::from_min_max(pos2(0.0, start), pos2(1.0, start + frac))
    }
}

/// Largest rectangle with `texture`'s aspect ratio that fits inside `bounds`.
pub fn fit_rect(texture_size: egui::Vec2, bounds: egui::Rect) -> egui::Rect {
    if texture_size.x <= 0.0 || texture_size.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / texture_size.x).min(bounds.height() / texture_size.y);
    let size = texture_size * scale;
    egui::Rect::from_center_size(bounds.center(), size)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaFit {
    /// Crop to fill the target rectangle (cards, hero images, thumbnails).
    Cover,
    /// Show the whole image letterboxed inside the rectangle (detail page, lightbox).
    Contain,
}

/// App icon with a coloured initial tile as placeholder / fallback.
pub fn paint_icon(
    ui: &mut Ui,
    images: &mut ImageCache,
    pal: &Palette,
    url: Option<&str>,
    name: &str,
    size: f32,
    rounding: f32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter().clone();
    let ctx = ui.ctx().clone();
    let label = if name.trim().is_empty() { "App" } else { name };
    let base = tile_color(label);
    let bg = pal.tint(base, if pal.dark { 38 } else { 32 });
    painter.rect_filled(rect, Rounding::same(rounding), bg);

    let mut drew_image = false;
    if let Some(url) = url.filter(|value| !value.trim().is_empty()) {
        if let ImageState::Ready(texture) = images.state(&ctx, url, ICON_PX) {
            let uv = cover_uv(texture.size_vec2(), rect.size());
            egui::Image::new((texture.id(), texture.size_vec2()))
                .uv(uv)
                .fit_to_exact_size(rect.size())
                .maintain_aspect_ratio(false)
                .rounding(Rounding::same(rounding))
                .paint_at(ui, rect);
            drew_image = true;
        }
    }
    if !drew_image {
        let initial = label
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .map(|ch| ch.to_ascii_uppercase())
            .unwrap_or('A');
        let fg = if pal.dark {
            mix(base, Color32::WHITE, 0.2)
        } else {
            mix(base, Color32::BLACK, 0.35)
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial.to_string(),
            FontId::proportional((size * 0.44).max(11.0)),
            fg,
        );
    }
    // A faint inner outline keeps light logos readable on any tile colour.
    painter.rect_stroke(
        rect,
        Rounding::same(rounding),
        Stroke::new(1.0_f32, pal.tint(base, if pal.dark { 70 } else { 60 })),
    );
    resp
}

/// Draw a screenshot (or a styled placeholder) into `rect`.
#[allow(clippy::too_many_arguments)]
pub fn paint_media(
    ui: &mut Ui,
    images: &mut ImageCache,
    pal: &Palette,
    url: Option<&str>,
    name: &str,
    rect: egui::Rect,
    rounding: Rounding,
    fit: MediaFit,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let label = if name.trim().is_empty() { "App" } else { name };
    let base = tile_color(label);
    let placeholder_bg = if fit == MediaFit::Contain {
        pal.media_bg
    } else {
        pal.tint(base, if pal.dark { 24 } else { 22 })
    };
    painter.rect_filled(rect, rounding, placeholder_bg);

    let mut drawn = false;
    let mut failed = false;
    if let Some(url) = url.filter(|value| !value.trim().is_empty()) {
        match images.state(&ctx, url, crate::images::SCREENSHOT_PX) {
            ImageState::Ready(texture) => {
                drawn = true;
                match fit {
                    MediaFit::Cover => {
                        let uv = cover_uv(texture.size_vec2(), rect.size());
                        egui::Image::new((texture.id(), texture.size_vec2()))
                            .uv(uv)
                            .fit_to_exact_size(rect.size())
                            .maintain_aspect_ratio(false)
                            .rounding(rounding)
                            .paint_at(ui, rect);
                    }
                    MediaFit::Contain => {
                        let fitted = fit_rect(texture.size_vec2(), rect);
                        egui::Image::new((texture.id(), texture.size_vec2()))
                            .fit_to_exact_size(fitted.size())
                            .rounding(Rounding::same(rounding.nw.min(10.0)))
                            .paint_at(ui, fitted);
                    }
                }
            }
            ImageState::Failed => {
                failed = true;
            }
            ImageState::Pending => {}
        }
    }

    if drawn {
        return;
    }

    if url.is_some() && !failed {
        // Loading: keep the placeholder visible and spin in the middle.
        let size = (rect.height() * 0.22).clamp(18.0, 30.0);
        ui.put(
            egui::Rect::from_center_size(rect.center(), vec2(size, size)),
            egui::Spinner::new().size(size).color(pal.accent),
        );
    }

    let clip = rect.intersect(ui.clip_rect());
    if clip.width() <= 0.0 || clip.height() <= 0.0 {
        return;
    }
    let painter = painter.with_clip_rect(clip);
    let fg = if pal.dark {
        mix(base, Color32::WHITE, 0.22)
    } else {
        mix(base, Color32::BLACK, 0.4)
    };
    let compact = rect.width() < 150.0 || rect.height() < 90.0;
    // Soft decorative orb in the corner.
    painter.circle_filled(
        pos2(
            rect.right() - rect.width() * 0.08,
            rect.top() + rect.height() * 0.05,
        ),
        rect.height() * 0.52,
        pal.tint(base, if pal.dark { 16 } else { 18 }),
    );
    if compact {
        let initial = label
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .map(|ch| ch.to_ascii_uppercase())
            .unwrap_or('A');
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial.to_string(),
            FontId::proportional((rect.height() * 0.42).clamp(12.0, 40.0)),
            fg,
        );
        return;
    }
    let initial = label
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_ascii_uppercase())
        .unwrap_or('A');
    painter.text(
        pos2(rect.center().x, rect.center().y - rect.height() * 0.06),
        Align2::CENTER_CENTER,
        initial.to_string(),
        FontId::proportional((rect.height() * 0.3).clamp(24.0, 64.0)),
        fg,
    );
    let caption = if failed {
        "Preview unavailable".to_string()
    } else if url.is_none() {
        "No screenshots yet".to_string()
    } else {
        format!("{label} preview")
    };
    if !(url.is_some() && !failed) {
        painter.text(
            pos2(rect.center().x, rect.center().y + rect.height() * 0.24),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(12.5),
            pal.tint(
                if pal.dark {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                },
                115,
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// Top bar / sidebar widgets
// ---------------------------------------------------------------------------

/// Brand mark + wordmark. Returns true when clicked.
pub fn brand_button(ui: &mut Ui, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(172.0, 38.0), Sense::click());
    let hovered = resp.contains_pointer();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            Rounding::same(10.0),
            Stroke::new(1.5_f32, pal.accent),
        );
    }
    let logo_rect =
        egui::Rect::from_min_size(pos2(rect.left(), rect.center().y - 15.0), vec2(30.0, 30.0));
    ui.painter()
        .rect_filled(logo_rect, Rounding::same(9.0), pal.accent);
    // Downward arrow above a small tray, drawn with shapes so no icon font is needed.
    let stroke = Stroke::new(2.2_f32, pal.on_accent);
    let cx = logo_rect.center().x;
    ui.painter().line_segment(
        [
            pos2(cx, logo_rect.top() + 7.0),
            pos2(cx, logo_rect.top() + 17.0),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            pos2(cx - 4.5, logo_rect.top() + 12.5),
            pos2(cx, logo_rect.top() + 17.0),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            pos2(cx + 4.5, logo_rect.top() + 12.5),
            pos2(cx, logo_rect.top() + 17.0),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            pos2(cx - 6.5, logo_rect.top() + 22.5),
            pos2(cx + 6.5, logo_rect.top() + 22.5),
        ],
        stroke,
    );

    let x = logo_rect.right() + 10.0;
    let brand_font = FontId::proportional(16.0);
    ui.painter().text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        "AppImage",
        brand_font.clone(),
        pal.text,
    );
    let first_w = ui
        .painter()
        .layout_no_wrap("AppImage".into(), brand_font.clone(), pal.text)
        .size()
        .x;
    ui.painter().text(
        pos2(x + first_w + 5.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Appstore",
        brand_font,
        pal.accent,
    );
    resp.clicked()
}

/// Top bar navigation tab with optional counter badge.
pub fn tab_button(ui: &mut Ui, pal: &Palette, label: &str, badge: usize, active: bool) -> bool {
    let font = FontId::proportional(13.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let badge_w = if badge > 0 { 26.0 } else { 0.0 };
    let width = text_w + 28.0 + badge_w;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let hovered = resp.contains_pointer();
    let rounding = Rounding::same(10.0);
    let bg = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, bg);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(rounding.nw + 1.5),
            Stroke::new(1.6_f32, pal.accent),
        );
    }
    let fg = if active {
        pal.accent
    } else if hovered {
        pal.text
    } else {
        pal.muted
    };
    ui.painter().text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if badge > 0 {
        let badge_rect = egui::Rect::from_center_size(
            pos2(rect.right() - 19.0, rect.center().y),
            vec2(24.0, 18.0),
        );
        if active {
            ui.painter()
                .rect_filled(badge_rect, Rounding::same(9.0), pal.accent);
        } else {
            ui.painter()
                .rect_filled(badge_rect, Rounding::same(9.0), pal.surface_strong);
        }
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            if badge > 99 {
                "99+".to_string()
            } else {
                badge.to_string()
            },
            FontId::proportional(10.5),
            if active { pal.on_accent } else { pal.text },
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Full-width sidebar navigation row with optional count on the right.
pub fn nav_row(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    count: Option<usize>,
    active: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
    let hovered = resp.contains_pointer();
    let rounding = Rounding::same(8.0);
    let bg = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, bg);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(rounding.nw + 1.5),
            Stroke::new(1.6_f32, pal.accent),
        );
    }
    let fg = if active { pal.accent } else { pal.text };
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        fg,
    );
    if let Some(count) = count {
        let color = if active {
            pal.accent
        } else if count > 0 && label == "Updates" {
            pal.warning
        } else {
            pal.faint
        };
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            count.to_string(),
            FontId::proportional(11.5),
            color,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Sidebar row with a coloured dot before the label (used for categories).
pub fn nav_row_dot(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    count: Option<usize>,
    active: bool,
    dot: Color32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::click());
    let hovered = resp.contains_pointer();
    let rounding = Rounding::same(8.0);
    let bg = if active {
        pal.accent_soft
    } else if hovered {
        pal.surface_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, bg);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(rounding.nw + 1.5),
            Stroke::new(1.6_f32, pal.accent),
        );
    }
    let dot_color = if active { mix(dot, pal.text, 0.2) } else { dot };
    ui.painter().circle_filled(
        pos2(rect.left() + 14.0, rect.center().y),
        3.5,
        pal.tint(dot_color, if pal.dark { 235 } else { 220 }),
    );
    let fg = if active {
        pal.accent
    } else if hovered {
        pal.text
    } else {
        pal.muted
    };
    ui.painter().text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        fg,
    );
    if let Some(count) = count {
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            count.to_string(),
            FontId::proportional(11.5),
            if active { pal.accent } else { pal.faint },
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Small uppercase section label used in the sidebar.
pub fn sidebar_heading(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(10.5).strong().color(pal.faint));
    ui.add_space(2.0);
}

/// Styled search field with an inline clear button.
pub fn search_box(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut String,
    focus_requested: &mut bool,
) -> bool {
    let mut changed = false;
    let full_w = ui.available_width();
    let show_clear = !value.is_empty();
    // Leave room for the clear button plus the 8px gap so it stays on the
    // same line as the field instead of wrapping underneath it.
    let field_w = if show_clear {
        (full_w - 40.0).max(80.0)
    } else {
        full_w
    };
    ui.horizontal(|ui| {
        let response = ui.add_sized(
            [field_w, 36.0],
            TextEdit::singleline(&mut *value)
                .hint_text(RichText::new("Search apps…").color(pal.faint))
                .font(FontId::proportional(13.0))
                .text_color(pal.text)
                .margin(Margin::symmetric(10.0, 8.0)),
        );
        changed |= response.changed();
        if *focus_requested {
            response.request_focus();
            *focus_requested = false;
        }
        if show_clear && icon_button(ui, pal, "×", "Clear search", false) {
            value.clear();
            changed = true;
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// Catalog cards and rows
// ---------------------------------------------------------------------------

/// Height of the text/actions section below a card's preview image.
pub const CARD_BODY_H: f32 = 152.0;

/// Quick install/open/update buttons. The caller must put `ui` in a
/// right-to-left layout.
#[allow(clippy::too_many_arguments)]
pub fn quick_actions(
    ui: &mut Ui,
    pal: &Palette,
    app: &AppEntry,
    installed: Option<&InstalledApp>,
    in_flight: &HashSet<String>,
    state: &mut UiState,
    actions: &mut Vec<Action>,
    height: f32,
) {
    if let Some(activity) = app_activity(in_flight, &app.id) {
        let label = match activity {
            Activity::Installing => "Installing…",
            Activity::Uninstalling => "Removing…",
            Activity::Updating => "Updating…",
        };
        button_ex(ui, pal, label, ButtonKind::Secondary, false, 0.0, height);
        return;
    }
    if let Some(record) = installed {
        // Rightmost: Open. Then Update if one is waiting.
        if button_ex(ui, pal, "Open", ButtonKind::Secondary, true, 0.0, height) {
            actions.push(Action::OpenApp(app.id.clone()));
        }
        if record.update_available
            && button_ex(ui, pal, "Update", ButtonKind::Primary, true, 0.0, height)
        {
            state.modal = Some(Modal::ConfirmUpdate {
                app_id: app.id.clone(),
            });
        }
    } else if app.asset().is_some() {
        if button_ex(ui, pal, "Install", ButtonKind::Primary, true, 0.0, height) {
            state.modal = Some(Modal::ConfirmInstall {
                app_id: app.id.clone(),
            });
        }
    } else if button_ex(ui, pal, "Details", ButtonKind::Secondary, true, 0.0, height) {
        actions.push(Action::OpenDetail(app.id.clone()));
    }
}

fn card_status(
    app: &AppEntry,
    installed: Option<&InstalledApp>,
    pal: &Palette,
) -> (String, Color32) {
    if let Some(record) = installed {
        if record.update_available {
            ("Update ready".into(), pal.warning)
        } else {
            (
                format!("{} installed", crate::util::version_label(&record.version)),
                pal.success,
            )
        }
    } else if let Some(asset) = app.asset() {
        let version = app
            .version()
            .map(crate::util::version_label)
            .unwrap_or_default();
        if asset.size > 0 {
            (
                format!("{version} · {}", format_bytes(asset.size)),
                pal.faint,
            )
        } else {
            (version, pal.faint)
        }
    } else {
        ("No AppImage asset".into(), pal.warning)
    }
}

/// Grid card with a screenshot preview, icon, summary, and quick actions.
#[allow(clippy::too_many_arguments)]
pub fn app_card(
    ui: &mut Ui,
    app: &AppEntry,
    width: f32,
    preview_h: f32,
    state: &mut UiState,
    images: &mut ImageCache,
    installed_store: &InstalledStore,
    in_flight: &HashSet<String>,
    pal: Palette,
    actions: &mut Vec<Action>,
) {
    let height = preview_h + CARD_BODY_H;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let installed = installed_store.find(&app.id);
    let hovered = resp.contains_pointer();
    let bg = if hovered {
        pal.surface_hover
    } else {
        pal.surface
    };
    let stroke = if resp.has_focus() {
        Stroke::new(1.6_f32, pal.accent)
    } else if hovered {
        Stroke::new(1.0_f32, pal.border_strong)
    } else {
        Stroke::new(1.0_f32, pal.border)
    };
    ui.painter().rect(rect, Rounding::same(14.0), bg, stroke);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.set_width(width);

    let (preview_rect, _) = child.allocate_exact_size(vec2(width, preview_h), Sense::hover());
    paint_media(
        &mut child,
        images,
        &pal,
        app.screenshots.first().map(String::as_str),
        &app.name,
        preview_rect,
        Rounding {
            nw: 14.0,
            ne: 14.0,
            sw: 0.0,
            se: 0.0,
        },
        MediaFit::Cover,
    );

    let body_rect = egui::Rect::from_min_max(
        pos2(rect.left() + 14.0, preview_rect.bottom() + 12.0),
        pos2(rect.right() - 14.0, rect.bottom() - 10.0),
    );
    let mut body = child.new_child(
        UiBuilder::new()
            .max_rect(body_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    body.set_clip_rect(body_rect.intersect(ui.clip_rect()));
    body.set_width(body_rect.width());
    body.spacing_mut().item_spacing = vec2(8.0, 0.0);

    body.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        paint_icon(
            ui,
            images,
            &pal,
            app.icon_url.as_deref(),
            &app.name,
            40.0,
            10.0,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(
                Label::new(RichText::new(&app.name).size(15.5).strong().color(pal.text)).truncate(),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                category_pill(ui, &pal, &app.category);
                ui.label(
                    RichText::new(format!("★ {}", compact_count(app.stars)))
                        .size(11.5)
                        .color(pal.muted),
                );
            });
        });
    });
    body.add_space(8.0);

    let (summary_rect, _) = body.allocate_exact_size(vec2(body_rect.width(), 36.0), Sense::hover());
    let mut summary_ui = body.new_child(
        UiBuilder::new()
            .max_rect(summary_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    summary_ui.set_width(summary_rect.width());
    summary_ui.add(
        Label::new(
            RichText::new(card_summary(&app.summary, width))
                .size(12.5)
                .color(pal.muted),
        )
        .wrap(),
    );
    body.add_space(8.0);

    let (actions_rect, _) = body.allocate_exact_size(vec2(body_rect.width(), 34.0), Sense::hover());
    let mut actions_ui = body.new_child(
        UiBuilder::new()
            .max_rect(actions_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    actions_ui.set_width(actions_rect.width());
    let (status_text, status_color) = card_status(app, installed, &pal);
    actions_ui.label(RichText::new(&status_text).size(11.5).color(status_color));
    actions_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        quick_actions(ui, &pal, app, installed, in_flight, state, actions, 32.0);
    });

    if resp.clicked() {
        actions.push(Action::OpenDetail(app.id.clone()));
    }
}

/// Compact horizontal row for the list layout.
#[allow(clippy::too_many_arguments)]
pub fn app_list_row(
    ui: &mut Ui,
    app: &AppEntry,
    width: f32,
    state: &mut UiState,
    images: &mut ImageCache,
    installed_store: &InstalledStore,
    in_flight: &HashSet<String>,
    pal: Palette,
    actions: &mut Vec<Action>,
) {
    let height = 96.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let installed = installed_store.find(&app.id);
    let hovered = resp.contains_pointer();
    let bg = if hovered {
        pal.surface_hover
    } else {
        pal.surface
    };
    let stroke = if resp.has_focus() {
        Stroke::new(1.6_f32, pal.accent)
    } else if hovered {
        Stroke::new(1.0_f32, pal.border_strong)
    } else {
        Stroke::new(1.0_f32, pal.border)
    };
    ui.painter().rect(rect, Rounding::same(12.0), bg, stroke);

    let icon_rect = egui::Rect::from_min_size(
        pos2(rect.left() + 14.0, rect.center().y - 26.0),
        vec2(52.0, 52.0),
    );
    let mut icon_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(icon_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    paint_icon(
        &mut icon_ui,
        images,
        &pal,
        app.icon_url.as_deref(),
        &app.name,
        52.0,
        13.0,
    );

    let actions_w = 176.0;
    let actions_rect = egui::Rect::from_min_max(
        pos2(rect.right() - actions_w - 14.0, rect.center().y - 17.0),
        pos2(rect.right() - 14.0, rect.center().y + 17.0),
    );
    let mut actions_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(actions_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    actions_ui.spacing_mut().item_spacing.x = 6.0;
    quick_actions(
        &mut actions_ui,
        &pal,
        app,
        installed,
        in_flight,
        state,
        actions,
        34.0,
    );

    let text_left = icon_rect.right() + 14.0;
    let text_right = actions_rect.left() - 12.0;
    if text_right > text_left + 80.0 {
        let text_rect = egui::Rect::from_min_max(
            pos2(text_left, rect.top() + 13.0),
            pos2(text_right, rect.bottom() - 12.0),
        );
        let mut text_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        text_ui.set_width(text_rect.width());
        text_ui.spacing_mut().item_spacing.y = 4.0;
        text_ui.add(
            Label::new(RichText::new(&app.name).size(15.5).strong().color(pal.text)).truncate(),
        );
        let one_line = crate::util::truncate_chars(
            &app.summary.split_whitespace().collect::<Vec<_>>().join(" "),
            ((text_rect.width() / 6.8).floor() as usize).max(16),
        );
        text_ui.add(Label::new(RichText::new(one_line).size(12.5).color(pal.muted)).truncate());
        text_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            category_pill(ui, &pal, &app.category);
            let version = app
                .version()
                .map(crate::util::version_label)
                .unwrap_or_else(|| "No release".into());
            ui.label(
                RichText::new(format!(
                    "★ {}  ·  {version}  ·  {}",
                    compact_count(app.stars),
                    app.source.provider.label()
                ))
                .size(11.5)
                .color(pal.muted),
            );
            if let Some(record) = installed {
                if record.update_available {
                    pill(ui, pal.warning, pal.warning_soft, "Update ready");
                } else {
                    pill(ui, pal.success, pal.success_soft, "Installed");
                }
            }
        });
    }

    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        actions.push(Action::OpenDetail(app.id.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_uv_crops_the_long_axis() {
        // Wide image in a square target: crop left/right.
        let uv = cover_uv(vec2(1600.0, 800.0), vec2(100.0, 100.0));
        assert!((uv.min.x - 0.25).abs() < 1e-6);
        assert!((uv.max.x - 0.75).abs() < 1e-6);
        assert!((uv.min.y - 0.0).abs() < 1e-6);
        assert!((uv.max.y - 1.0).abs() < 1e-6);

        // Tall image in a wide target: crop top/bottom. Visible height fraction
        // is texture_aspect / target_aspect = 0.5 / 2.0 = 0.25.
        let uv = cover_uv(vec2(800.0, 1600.0), vec2(200.0, 100.0));
        assert!((uv.min.x - 0.0).abs() < 1e-6);
        assert!((uv.max.x - 1.0).abs() < 1e-6);
        assert!((uv.min.y - 0.375).abs() < 1e-6);
        assert!((uv.max.y - 0.625).abs() < 1e-6);

        // Matching aspect ratios use the whole image.
        let uv = cover_uv(vec2(800.0, 400.0), vec2(400.0, 200.0));
        assert_eq!(uv.min, pos2(0.0, 0.0));
        assert_eq!(uv.max, pos2(1.0, 1.0));

        // Degenerate input falls back to the full image.
        let uv = cover_uv(vec2(0.0, 0.0), vec2(10.0, 10.0));
        assert_eq!(uv.max, pos2(1.0, 1.0));
    }

    #[test]
    fn fit_rect_letterboxes_without_distortion() {
        let bounds = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0));
        let fitted = fit_rect(vec2(800.0, 400.0), bounds);
        assert!((fitted.width() - 400.0).abs() < 1e-4);
        assert!((fitted.height() - 200.0).abs() < 1e-4);
        assert!((fitted.center().y - 150.0).abs() < 1e-4);

        let tall = fit_rect(vec2(200.0, 800.0), bounds);
        assert!((tall.height() - 300.0).abs() < 1e-4);
        assert!((tall.width() - 75.0).abs() < 1e-4);
        assert!((tall.center().x - 200.0).abs() < 1e-4);
    }

    #[test]
    fn mixes_colours_linearly() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(100, 200, 40);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(50, 100, 20));
    }
}
