//! Floating UI layers that sit above the page: the full-window screenshot
//! lightbox and transient toast notifications.

use egui::{
    pos2, vec2, Align, Align2, Area, Color32, Context, CursorIcon, FontId, Frame, Id, Key, Label,
    Layout, Margin, Order, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui,
};

use crate::components::{icon_button, mix};
use crate::state::{Action, ToastKind, ViewCtx};
use crate::theme::Palette;

pub fn show(ctx: &Context, vctx: &mut ViewCtx<'_>) {
    show_lightbox(ctx, vctx);
    show_toasts(ctx, vctx);
}

fn circle_button(
    ui: &mut Ui,
    pal: &Palette,
    center: Pos2,
    radius: f32,
    glyph: &str,
    salt: &'static str,
) -> bool {
    let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    let resp = ui.interact(rect, ui.id().with(salt), Sense::click());
    let hovered = resp.contains_pointer();
    let bg = if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 42)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 20)
    };
    ui.painter().circle_filled(center, radius, bg);
    ui.painter().circle_stroke(
        center,
        radius,
        Stroke::new(1.0_f32, pal.tint(Color32::WHITE, 56)),
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(radius * 1.05),
        Color32::from_rgb(242, 245, 250),
    );
    resp.clicked()
}

fn show_lightbox(ctx: &Context, vctx: &mut ViewCtx<'_>) {
    let Some(lightbox) = vctx.state.lightbox.clone() else {
        return;
    };
    let pal = vctx.palette;
    let app = vctx.snapshot.app(&lightbox.app_id).cloned();
    let screenshots: Vec<String> = app
        .as_ref()
        .map(|app| app.screenshots.clone())
        .unwrap_or_default();
    if screenshots.is_empty() {
        vctx.actions.push(Action::CloseLightbox);
        return;
    }
    let count = screenshots.len();
    let index = lightbox.index.min(count - 1);
    let name = app.as_ref().map(|app| app.name.clone()).unwrap_or_default();
    let screen = ctx.screen_rect();

    let (esc, left, right) = ctx.input(|i| {
        (
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
        )
    });
    if esc {
        vctx.actions.push(Action::CloseLightbox);
    } else if left && count > 1 {
        vctx.actions.push(Action::LightboxStep(-1));
    } else if right && count > 1 {
        vctx.actions.push(Action::LightboxStep(1));
    }

    let images = &mut *vctx.images;
    let mut close_clicked = false;
    let mut prev_clicked = false;
    let mut next_clicked = false;

    Area::new(Id::new("appstore-lightbox"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (full, bg) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(6, 8, 12, 244));

            let image_rect = Rect::from_min_max(
                pos2(full.left() + 76.0, full.top() + 78.0),
                pos2(full.right() - 76.0, full.bottom() - 66.0),
            );

            // Image.
            crate::components::paint_media(
                ui,
                images,
                &pal,
                Some(&screenshots[index]),
                &name,
                image_rect,
                Rounding::same(12.0),
                crate::components::MediaFit::Contain,
            );

            // Top-left: app name.
            ui.painter().text(
                pos2(full.left() + 28.0, full.top() + 32.0),
                Align2::LEFT_CENTER,
                &name,
                FontId::proportional(15.5),
                Color32::from_rgb(240, 243, 248),
            );
            // Top-centre: counter.
            ui.painter().text(
                pos2(full.center().x, full.top() + 32.0),
                Align2::CENTER_CENTER,
                format!("Screenshot {} of {}", index + 1, count),
                FontId::proportional(12.5),
                Color32::from_rgb(176, 185, 200),
            );

            if circle_button(
                ui,
                &pal,
                pos2(full.right() - 46.0, full.top() + 34.0),
                19.0,
                "×",
                "lb-close",
            ) {
                close_clicked = true;
            }

            if count > 1 {
                let cy = image_rect.center().y;
                if circle_button(ui, &pal, pos2(full.left() + 38.0, cy), 22.0, "‹", "lb-prev") {
                    prev_clicked = true;
                }
                if circle_button(
                    ui,
                    &pal,
                    pos2(full.right() - 38.0, cy),
                    22.0,
                    "›",
                    "lb-next",
                ) {
                    next_clicked = true;
                }
            }

            // Bottom hint.
            let hint = if count > 1 {
                format!(
                    "◀ ▶ to browse   ·   Esc to close   ·   {} · {}",
                    name, screenshots[index]
                )
            } else {
                format!("Esc to close   ·   {}", name)
            };
            let hint_short = if hint.chars().count() > 110 {
                let cut: String = hint.chars().take(108).collect();
                format!("{cut}…")
            } else {
                hint
            };
            ui.painter().text(
                pos2(full.center().x, full.bottom() - 30.0),
                Align2::CENTER_CENTER,
                hint_short,
                FontId::proportional(11.5),
                Color32::from_rgb(130, 141, 158),
            );

            // Clicking the dimmed backdrop (outside the image and controls)
            // closes the viewer.
            if bg.clicked() && !close_clicked && !prev_clicked && !next_clicked {
                let on_image = bg
                    .interact_pointer_pos()
                    .map(|pos| image_rect.contains(pos))
                    .unwrap_or(false);
                if !on_image {
                    close_clicked = true;
                }
            }
        });

    if close_clicked {
        vctx.actions.push(Action::CloseLightbox);
    } else if prev_clicked {
        vctx.actions.push(Action::LightboxStep(-1));
    } else if next_clicked {
        vctx.actions.push(Action::LightboxStep(1));
    }
}

fn show_toasts(ctx: &Context, vctx: &mut ViewCtx<'_>) {
    if vctx.state.toasts.is_empty() {
        return;
    }
    let pal = vctx.palette;
    let toasts = vctx.state.toasts.clone();
    let actions = &mut *vctx.actions;

    Area::new(Id::new("appstore-toasts"))
        .order(Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, -22.0))
        .interactable(true)
        .show(ctx, |ui| {
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for toast in &toasts {
                    let (color, bg, glyph) = match toast.kind {
                        ToastKind::Success => (pal.success, pal.success_soft, "✔"),
                        ToastKind::Error => (pal.danger, pal.danger_soft, "!"),
                        ToastKind::Info => (pal.info, pal.info_soft, "i"),
                    };
                    Frame::none()
                        .fill(mix(pal.surface, bg, 0.3))
                        .stroke(Stroke::new(1.0_f32, mix(pal.border, color, 0.45)))
                        .rounding(Rounding::same(12.0))
                        .shadow(pal.card_shadow())
                        .inner_margin(Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_width(336.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                ui.painter().circle_filled(icon_rect.center(), 10.0, bg);
                                ui.painter().text(
                                    icon_rect.center(),
                                    Align2::CENTER_CENTER,
                                    glyph,
                                    FontId::proportional(11.5),
                                    color,
                                );
                                let text_w = 336.0 - 20.0 - 10.0 - 10.0 - 10.0 - 30.0;
                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 0.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(text_w);
                                        ui.add_space(1.0);
                                        ui.add(
                                            Label::new(
                                                RichText::new(&toast.message)
                                                    .size(12.5)
                                                    .color(pal.text),
                                            )
                                            .wrap(),
                                        );
                                    },
                                );
                                if icon_button(ui, &pal, "×", "Dismiss", false) {
                                    actions.push(Action::DismissToast(toast.id));
                                }
                            });
                        });
                }
            });
        });
}
