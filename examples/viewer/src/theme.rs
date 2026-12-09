//! Colors and text styles of the viewer: a dark, low-glare theme with one teal accent.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

/// The window background.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x0F, 0x14, 0x1A);

/// The background of panels and cards.
pub const SURFACE: Color32 = Color32::from_rgb(0x16, 0x1D, 0x26);

/// The background of raised elements on cards.
pub const RAISED: Color32 = Color32::from_rgb(0x1E, 0x27, 0x33);

/// Hairlines between elements.
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x35, 0x43);

/// Primary text.
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);

/// Secondary text: labels, units, captions.
pub const MUTED: Color32 = Color32::from_rgb(0x8B, 0x98, 0xA9);

/// The accent: live data, the plot line, the active state.
pub const ACCENT: Color32 = Color32::from_rgb(0x2D, 0xD4, 0xBF);

/// A passed check.
pub const GOOD: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);

/// A warning: timeouts, lost frames.
pub const WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);

/// A failed check or an error.
pub const BAD: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

/// The text style of the large distance readout.
pub fn readout() -> TextStyle {
    TextStyle::Name("readout".into())
}

/// The text style of section captions.
pub fn caption() -> TextStyle {
    TextStyle::Name("caption".into())
}

/// Sets the colors, spacing and text styles on `ctx`.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(visuals());
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style
            .text_styles
            .insert(readout(), FontId::new(64.0, FontFamily::Monospace));
        style
            .text_styles
            .insert(caption(), FontId::new(11.0, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );
    });
}

/// The dark visuals with the theme colors.
fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    let radius = CornerRadius::same(6);

    visuals.panel_fill = SURFACE;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.faint_bg_color = RAISED;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = ACCENT;

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
    }

    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.weak_bg_fill = RAISED;
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.hovered.weak_bg_fill = BORDER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.6));
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals
}
