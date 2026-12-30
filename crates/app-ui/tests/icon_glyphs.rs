//! Guards the symbol glyphs used by the interface against missing-glyph tofu.
//!
//! egui's default fonts do not cover every geometric symbol; anything absent
//! is rendered as the replacement character `◻`. This test lays out each icon
//! glyph and asserts its glyph info differs from that replacement glyph.

use egui::{Color32, Context, FontId, RawInput};

/// Every non-ASCII symbol used as an icon in `app-ui`.
const ICON_GLYPHS: &[char] = &[
    '★',  // star rating
    '×',  // close / clear / dismiss
    '⟳',  // refresh / check updates
    '🌙', // theme: dark
    '☀',  // theme: light
    '◑',  // theme: system
    '⊞',  // grid layout
    '☰',  // list layout
    '✚',  // empty catalog
    '🔍', // no search results
    '◀',  // lightbox: previous screenshot
    '▶',  // lightbox: next screenshot
    '✔',  // success / caught up
    '‹',  // back / previous
    '›',  // next / open
    '↗',  // external link
    // Decorative typography used inside labels and callouts.
    '·', '–', '—', '…', '•', '“', '”',
];

#[test]
fn icon_glyphs_exist_in_default_fonts() {
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |_| {});
    ctx.fonts(|fonts| {
        let font = FontId::proportional(14.0);
        let probe = |ch: char| {
            let galley = fonts.layout_no_wrap(ch.to_string(), font.clone(), Color32::WHITE);
            galley.rows[0].glyphs[0].uv_rect
        };
        let replacement = probe('◻');
        let missing: Vec<String> = ICON_GLYPHS
            .iter()
            .filter(|ch| **ch != '◻' && probe(**ch) == replacement)
            .map(|ch| format!("{ch} (U+{:04X})", *ch as u32))
            .collect();
        assert!(
            missing.is_empty(),
            "icon glyphs missing from egui default fonts: {}",
            missing.join(", ")
        );
    });
}
