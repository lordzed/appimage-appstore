//! Colour palette and egui style setup.
//!
//! The store ships a custom warm-slate dark theme and a matching light theme,
//! while still honouring the desktop's colour preference when set to `system`.

use egui::epaint::Shadow;
use egui::{
    vec2, Color32, Context, FontFamily, FontId, Margin, Rounding, Stroke, Style, TextStyle, Theme,
    ThemePreference, Visuals,
};

/// Semantic colours used by every hand-painted widget.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// Application background behind panels.
    pub bg: Color32,
    /// Slightly recessed background used for inputs and image mats.
    pub bg_alt: Color32,
    /// Top bar and sidebar background.
    pub panel: Color32,
    /// Cards and modal background.
    pub surface: Color32,
    /// Hovered card or row background.
    pub surface_hover: Color32,
    /// Strong fill for secondary buttons, badges, and chips.
    pub surface_strong: Color32,
    /// Subtle border.
    pub border: Color32,
    /// Stronger border for hovered/focused surfaces.
    pub border_strong: Color32,
    /// Primary text.
    pub text: Color32,
    /// Secondary / body text.
    pub muted: Color32,
    /// Faint labels and disabled text.
    pub faint: Color32,
    /// Brand accent.
    pub accent: Color32,
    /// Brand accent on hover.
    pub accent_hover: Color32,
    /// Translucent accent wash behind active navigation items.
    pub accent_soft: Color32,
    /// Text drawn on top of the accent colour.
    pub on_accent: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub info: Color32,
    pub info_soft: Color32,
    /// Modal backdrop.
    pub overlay: Color32,
    /// Background behind screenshots while they load.
    pub media_bg: Color32,
    /// Shadow colour for elevated surfaces.
    pub shadow: Color32,
    /// True when this is the dark palette (for any contrast tweaks).
    pub dark: bool,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(12, 14, 18),
            bg_alt: Color32::from_rgb(10, 12, 15),
            panel: Color32::from_rgb(16, 19, 25),
            surface: Color32::from_rgb(22, 26, 34),
            surface_hover: Color32::from_rgb(29, 34, 44),
            surface_strong: Color32::from_rgb(38, 45, 58),
            border: Color32::from_rgb(38, 44, 56),
            border_strong: Color32::from_rgb(58, 67, 84),
            text: Color32::from_rgb(236, 240, 246),
            muted: Color32::from_rgb(158, 168, 184),
            faint: Color32::from_rgb(112, 123, 140),
            accent: Color32::from_rgb(255, 126, 72),
            accent_hover: Color32::from_rgb(255, 146, 98),
            accent_soft: Color32::from_rgb(58, 33, 23),
            on_accent: Color32::from_rgb(30, 14, 6),
            success: Color32::from_rgb(74, 214, 150),
            success_soft: Color32::from_rgb(21, 48, 38),
            warning: Color32::from_rgb(246, 190, 92),
            warning_soft: Color32::from_rgb(55, 43, 20),
            danger: Color32::from_rgb(250, 121, 121),
            danger_soft: Color32::from_rgb(58, 27, 31),
            info: Color32::from_rgb(122, 176, 255),
            info_soft: Color32::from_rgb(24, 40, 62),
            overlay: Color32::from_rgba_unmultiplied(4, 6, 9, 180),
            media_bg: Color32::from_rgb(14, 17, 22),
            shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
            dark: true,
        }
    }

    pub fn light() -> Self {
        Self {
            bg: Color32::from_rgb(244, 245, 248),
            bg_alt: Color32::from_rgb(236, 238, 243),
            panel: Color32::from_rgb(252, 252, 253),
            surface: Color32::from_rgb(255, 255, 255),
            surface_hover: Color32::from_rgb(244, 246, 250),
            surface_strong: Color32::from_rgb(232, 236, 242),
            border: Color32::from_rgb(222, 227, 235),
            border_strong: Color32::from_rgb(196, 204, 216),
            text: Color32::from_rgb(22, 27, 36),
            muted: Color32::from_rgb(82, 93, 110),
            faint: Color32::from_rgb(128, 139, 156),
            accent: Color32::from_rgb(232, 90, 40),
            accent_hover: Color32::from_rgb(206, 74, 28),
            accent_soft: Color32::from_rgb(253, 234, 226),
            on_accent: Color32::from_rgb(255, 255, 255),
            success: Color32::from_rgb(22, 137, 88),
            success_soft: Color32::from_rgb(226, 246, 237),
            warning: Color32::from_rgb(166, 108, 12),
            warning_soft: Color32::from_rgb(252, 241, 218),
            danger: Color32::from_rgb(202, 48, 48),
            danger_soft: Color32::from_rgb(252, 231, 231),
            info: Color32::from_rgb(42, 98, 196),
            info_soft: Color32::from_rgb(228, 238, 253),
            overlay: Color32::from_rgba_unmultiplied(20, 24, 32, 130),
            media_bg: Color32::from_rgb(240, 242, 246),
            shadow: Color32::from_rgba_unmultiplied(40, 50, 70, 46),
            dark: false,
        }
    }

    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self::dark(),
            Theme::Light => Self::light(),
        }
    }

    /// Soft translucent version of a colour, used for tinted tiles and chips.
    pub fn tint(&self, color: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
    }

    /// Subtle elevated shadow that works in both themes.
    pub fn card_shadow(&self) -> Shadow {
        Shadow {
            offset: vec2(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: if self.dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 70)
            } else {
                Color32::from_rgba_unmultiplied(40, 50, 70, 22)
            },
        }
    }

    pub fn modal_shadow(&self) -> Shadow {
        Shadow {
            offset: vec2(0.0, 18.0),
            blur: 56.0,
            spread: 0.0,
            color: self.shadow,
        }
    }
}

/// Palette for the currently resolved egui theme.
pub fn palette(ctx: &Context) -> Palette {
    Palette::for_theme(ctx.theme())
}

/// Register palettes, typography, and spacing, and apply the requested theme
/// preference (`system`, `dark`, or `light`).
pub fn apply(ctx: &Context, mode: &str) {
    let preference = match mode {
        "dark" => ThemePreference::Dark,
        "light" => ThemePreference::Light,
        _ => ThemePreference::System,
    };
    ctx.set_theme(preference);
    ctx.set_visuals_of(Theme::Dark, visuals_for(&Palette::dark(), true));
    ctx.set_visuals_of(Theme::Light, visuals_for(&Palette::light(), false));
    ctx.all_styles_mut(style_text_and_spacing);
}

fn visuals_for(pal: &Palette, dark: bool) -> Visuals {
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.dark_mode = dark;
    visuals.override_text_color = None;
    visuals.panel_fill = pal.bg;
    visuals.window_fill = pal.surface;
    visuals.window_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.window_rounding = Rounding::same(16.0);
    visuals.menu_rounding = Rounding::same(12.0);
    visuals.window_shadow = pal.modal_shadow();
    visuals.popup_shadow = pal.card_shadow();
    visuals.faint_bg_color = pal.surface;
    visuals.extreme_bg_color = pal.bg_alt;
    visuals.code_bg_color = pal.bg_alt;
    visuals.hyperlink_color = pal.accent;
    visuals.warn_fg_color = pal.warning;
    visuals.error_fg_color = pal.danger;
    visuals.window_highlight_topmost = true;
    visuals.striped = false;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.image_loading_spinners = false;
    visuals.selection = egui::style::Selection {
        bg_fill: pal.accent_soft,
        stroke: Stroke::new(1.0_f32, pal.accent),
    };
    visuals.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: pal.surface,
        weak_bg_fill: pal.surface,
        bg_stroke: Stroke::new(1.0_f32, pal.border),
        rounding: Rounding::same(10.0),
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    visuals.widgets.inactive = egui::style::WidgetVisuals {
        bg_fill: pal.surface_strong,
        weak_bg_fill: pal.surface_strong,
        bg_stroke: Stroke::new(1.0_f32, pal.border),
        rounding: Rounding::same(9.0),
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    visuals.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: pal.surface_hover,
        weak_bg_fill: pal.surface_hover,
        bg_stroke: Stroke::new(1.0_f32, pal.border_strong),
        rounding: Rounding::same(9.0),
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    visuals.widgets.active = egui::style::WidgetVisuals {
        bg_fill: pal.surface_strong,
        weak_bg_fill: pal.surface_strong,
        bg_stroke: Stroke::new(1.0_f32, pal.accent),
        rounding: Rounding::same(9.0),
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    visuals.widgets.open = egui::style::WidgetVisuals {
        bg_fill: pal.surface_strong,
        weak_bg_fill: pal.surface_strong,
        bg_stroke: Stroke::new(1.0_f32, pal.border_strong),
        rounding: Rounding::same(9.0),
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    visuals
}

fn style_text_and_spacing(style: &mut Style) {
    use FontFamily::{Monospace, Proportional};
    style.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, Proportional)),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(13.5, Proportional)),
        (TextStyle::Small, FontId::new(11.5, Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, Monospace)),
    ]
    .into();
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(16.0);
    style.spacing.menu_margin = Margin::same(6.0);
    style.spacing.combo_width = 150.0;
    style.spacing.text_edit_width = 200.0;
    style.spacing.interact_size = vec2(36.0, 32.0);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = false;
    // Use the widget background colour (surface_strong) for the handle instead
    // of the bright foreground text colour.
    style.spacing.scroll.foreground_color = false;
    style.spacing.tooltip_width = 320.0;
    // Labels should never swallow clicks meant for the card or row around them.
    style.interaction.selectable_labels = false;
}

/// Accent colour for a category pill. Used consistently across cards, the
/// sidebar, and the detail page.
pub fn category_color(category: &str) -> Color32 {
    match category {
        "Audio & Video" => Color32::from_rgb(236, 112, 160),
        "Development" => Color32::from_rgb(104, 160, 255),
        "Graphics" => Color32::from_rgb(170, 132, 255),
        "Internet" => Color32::from_rgb(82, 200, 220),
        "Office" => Color32::from_rgb(244, 186, 86),
        "System" => Color32::from_rgb(92, 214, 150),
        "Utilities" => Color32::from_rgb(255, 138, 92),
        _ => Color32::from_rgb(154, 166, 184),
    }
}

/// Deterministic tile colour for an app icon placeholder or avatar.
pub fn tile_color(name: &str) -> Color32 {
    const COLORS: [Color32; 8] = [
        Color32::from_rgb(255, 132, 82),
        Color32::from_rgb(112, 162, 255),
        Color32::from_rgb(168, 132, 255),
        Color32::from_rgb(78, 204, 176),
        Color32::from_rgb(242, 184, 88),
        Color32::from_rgb(236, 116, 160),
        Color32::from_rgb(86, 196, 224),
        Color32::from_rgb(150, 206, 110),
    ];
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    COLORS[(hash as usize) % COLORS.len()]
}
