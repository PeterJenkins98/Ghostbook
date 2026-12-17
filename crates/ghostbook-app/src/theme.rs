//! Compact Native design tokens (UI audit Option A) with emerald accent.
//! Every color, size and rhythm used by the UI lives here so a re-skin is a
//! constants change. See docs/UI_AUDIT.md.

use eframe::egui;

// ---------------------------------------------------------------------------
// Palette roles
// ---------------------------------------------------------------------------

/// Single accent: headers, links, selection, primary buttons, active tab.
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x34, 0xd3, 0x99);
/// Dark text drawn on top of accent fills (contrast ~9:1).
pub const ACCENT_TEXT: egui::Color32 = egui::Color32::from_rgb(0x0a, 0x1f, 0x16);
pub const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(0xe8, 0xe8, 0xee);
/// Replaces egui's `.weak()` for meta text (contrast ~5.6:1 on card fill).
pub const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(0x9a, 0xa0, 0xad);
pub const ERROR: egui::Color32 = egui::Color32::from_rgb(0xff, 0x6b, 0x6b);
pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(0x51, 0xcf, 0x66);

/// Window / panel background (egui dark default, made explicit).
pub const PANEL: egui::Color32 = egui::Color32::from_gray(27);
/// Card fill: ~4 % lighter than the panel so cards have presence.
pub const CARD: egui::Color32 = egui::Color32::from_gray(37);
pub const CARD_STROKE: egui::Color32 = egui::Color32::from_gray(50);
/// Hovered card: stroke brightens (Option A's only hover treatment).
pub const CARD_STROKE_HOVER: egui::Color32 = egui::Color32::from_gray(85);
/// Text-field background (`extreme_bg_color`).
pub const FIELD_BG: egui::Color32 = egui::Color32::from_gray(33);
pub const BTN_BG: egui::Color32 = egui::Color32::from_gray(44);
pub const BTN_BG_HOVER: egui::Color32 = egui::Color32::from_gray(56);
pub const BTN_BG_ACTIVE: egui::Color32 = egui::Color32::from_gray(66);
pub const STROKE: egui::Color32 = egui::Color32::from_gray(55);
/// Selection stays dark so primary text remains readable on it.
pub const SELECTION_BG: egui::Color32 = egui::Color32::from_rgb(31, 77, 58);

// ---------------------------------------------------------------------------
// Monochrome glyph set
// Every glyph below is verified to exist in egui 0.28's bundled proportional
// font chain (Ubuntu-Light → NotoEmoji → emoji-icon-font), so nothing renders
// as tofu. Note: the old UI's "✕" (U+2715) is in NONE of those fonts.
// ---------------------------------------------------------------------------

pub const G_REFRESH: &str = "↻";
pub const G_SEARCH: &str = "🔍";
pub const G_IMPORT: &str = "📥";
pub const G_ATTACH: &str = "📎";
pub const G_CLEAR: &str = "×";
pub const G_ADD: &str = "+";
pub const G_EXTERNAL: &str = "↗";

// ---------------------------------------------------------------------------
// Type scale + spacing (Option A row of the audit's spec table)
// ---------------------------------------------------------------------------

/// Install the Compact Native token layer into an egui style.
pub fn apply(style: &mut egui::Style) {
    use egui::{FontFamily, FontId, Rounding, Stroke, TextStyle, Vec2};

    // Type scale: Heading 16 · day/section 13 strong · Body 13 · Button 12.5 · Caption 11
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(16.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );

    // Spacing rhythm (4-px base, compact): gaps 6/8, buttons snug,
    // interact_size raised from 18 → 26 px tall for comfortable clicking.
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(9.0, 4.0);
    style.spacing.interact_size = Vec2::new(40.0, 26.0);
    style.spacing.indent = 16.0;

    // Deliberate dark visuals (P2-5): configure everything, don't rely on defaults.
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD_BG;
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = SELECTION_BG;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.window_rounding = Rounding::same(6.0);
    v.window_stroke = Stroke::new(1.0, STROKE);

    v.widgets.noninteractive.bg_fill = FIELD_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, STROKE);
    v.widgets.noninteractive.rounding = Rounding::same(6.0);
    v.widgets.inactive.bg_fill = BTN_BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, STROKE);
    v.widgets.inactive.rounding = Rounding::same(6.0);
    v.widgets.hovered.bg_fill = BTN_BG_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, CARD_STROKE_HOVER);
    v.widgets.hovered.rounding = Rounding::same(6.0);
    v.widgets.active.bg_fill = BTN_BG_ACTIVE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.rounding = Rounding::same(6.0);

    style.visuals = v;
}

// ---------------------------------------------------------------------------
// Component helpers
// ---------------------------------------------------------------------------

/// Post card: flat fill, hairline stroke, radius 6, padding 10.
/// Pass `hovered` to brighten the stroke (one-frame hover lag, imperceptible).
pub fn card_frame(hovered: bool) -> egui::Frame {
    egui::Frame::none()
        .fill(CARD)
        .rounding(egui::Rounding::same(6.0))
        .inner_margin(egui::Margin::same(10.0))
        .stroke(egui::Stroke::new(
            1.0,
            if hovered {
                CARD_STROKE_HOVER
            } else {
                CARD_STROKE
            },
        ))
}

/// Custom text field: filled + hairline, glyph pinned inside, inner text frameless.
/// The trailing widget (e.g. clear button) is always allocated so the row
/// never reflows when text appears (P0/search fix).
pub fn field(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) -> egui::InnerResponse<()> {
    egui::Frame::none()
        .fill(FIELD_BG)
        .rounding(egui::Rounding::same(6.0))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .stroke(egui::Stroke::new(1.0, STROKE))
        .show(ui, add)
}

/// Primary action: accent fill with dark text (P0-5).
pub fn primary_button(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add(egui::Button::new(egui::RichText::new(text).strong().color(ACCENT_TEXT)).fill(ACCENT))
}

/// Destructive action: red text, no fill (P0-5).
pub fn destructive_button(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(ERROR)).fill(egui::Color32::TRANSPARENT),
    )
}

/// Caption-sized secondary text.
pub fn caption(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(11.0).color(TEXT_SECONDARY)
}
