//! NumSpace design tokens. Every color, type, space, radius, and motion value
//! used by the interface is defined here. Widgets must read from this module.

use eframe::egui;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    TextStyle, Vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Color: warm graphite ramp, one mineral-teal accent, semantic status colors.
// ---------------------------------------------------------------------------

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub well: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_press: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub info: Color32,
    pub info_soft: Color32,
    pub selection: Color32,
    pub image_tint: Color32,
    pub syntax_keyword: Color32,
    pub syntax_function: Color32,
    pub syntax_literal: Color32,
    pub syntax_number: Color32,
}

const LIGHT_PALETTE: Palette = Palette {
    canvas: rgb(0xF3F1EC),
    surface: rgb(0xFBFAF7),
    raised: rgb(0xFFFFFF),
    well: rgb(0xECE9E1),
    hover: rgb(0xE6E2D8),
    active: rgb(0xDED9CC),
    border: rgb(0xD3CEC2),
    border_strong: rgb(0xB4AEA1),
    text: rgb(0x1B1A17),
    text_soft: rgb(0x423F38),
    text_muted: rgb(0x68635A),
    text_disabled: rgb(0x9A9488),
    accent: rgb(0x0E6862),
    accent_hover: rgb(0x0B5954),
    accent_press: rgb(0x084844),
    accent_soft: rgb(0xDCEBE7),
    accent_border: rgb(0x8FC2BC),
    accent_text: rgb(0x0B5752),
    on_accent: rgb(0xFBFAF7),
    success: rgb(0x256B3E),
    success_soft: rgb(0xE3F2E7),
    warning: rgb(0x8A5200),
    warning_soft: rgb(0xF8ECD6),
    danger: rgb(0xA92C20),
    danger_soft: rgb(0xF9E4E0),
    info: rgb(0x1E5D8F),
    info_soft: rgb(0xE2EEF7),
    selection: rgb(0xCFE5E1),
    image_tint: rgb(0xFFFFFF),
    syntax_keyword: rgb(0x1E5D8F),
    syntax_function: rgb(0x1B1A17),
    syntax_literal: rgb(0x1E5D8F),
    syntax_number: rgb(0x8A5200),
};

const DARK_PALETTE: Palette = Palette {
    canvas: rgb(0x11110F),
    surface: rgb(0x181815),
    raised: rgb(0x22211D),
    well: rgb(0x1C1B18),
    hover: rgb(0x282720),
    active: rgb(0x302F27),
    border: rgb(0x34322B),
    border_strong: rgb(0x4A473E),
    text: rgb(0xEAE6DC),
    text_soft: rgb(0xC9C4B8),
    text_muted: rgb(0xA29C8F),
    text_disabled: rgb(0x736E63),
    accent: rgb(0x5CC8BD),
    accent_hover: rgb(0x72D5CB),
    accent_press: rgb(0x49B3A8),
    accent_soft: rgb(0x153330),
    accent_border: rgb(0x2F6C66),
    accent_text: rgb(0x8ADDD4),
    on_accent: rgb(0x0B1C1A),
    success: rgb(0x78D09A),
    success_soft: rgb(0x193123),
    warning: rgb(0xE6B568),
    warning_soft: rgb(0x3A2D18),
    danger: rgb(0xF28B7C),
    danger_soft: rgb(0x3B211D),
    info: rgb(0x7DBBE6),
    info_soft: rgb(0x1A2E3D),
    selection: rgb(0x21423F),
    image_tint: rgb(0xFFFFFF),
    syntax_keyword: rgb(0x7DBBE6),
    syntax_function: rgb(0xEAE6DC),
    syntax_literal: rgb(0x7DBBE6),
    syntax_number: rgb(0xE6B568),
};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

pub fn palette() -> Palette {
    if is_light() {
        LIGHT_PALETTE
    } else {
        DARK_PALETTE
    }
}

// Short token getters used by the existing pane code.
pub fn canvas() -> Color32 { palette().canvas }
pub fn surface() -> Color32 { palette().surface }
pub fn raised() -> Color32 { palette().raised }
pub fn warm() -> Color32 { palette().well }
pub fn well() -> Color32 { palette().well }
pub fn hover_bg() -> Color32 { palette().hover }
pub fn active_bg() -> Color32 { palette().active }
pub fn border() -> Color32 { palette().border }
pub fn border_strong() -> Color32 { palette().border_strong }
pub fn ink() -> Color32 { palette().text }
pub fn ink_soft() -> Color32 { palette().text_soft }
pub fn muted() -> Color32 { palette().text_muted }
pub fn disabled() -> Color32 { palette().text_disabled }
pub fn accent() -> Color32 { palette().accent }
pub fn accent_hover() -> Color32 { palette().accent_hover }
pub fn accent_press() -> Color32 { palette().accent_press }
pub fn accent_soft() -> Color32 { palette().accent_soft }
pub fn accent_border() -> Color32 { palette().accent_border }
pub fn accent_text() -> Color32 { palette().accent_text }
pub fn on_accent() -> Color32 { palette().on_accent }
pub fn green_bg() -> Color32 { palette().success_soft }
pub fn green_fg() -> Color32 { palette().success }
pub fn yellow_bg() -> Color32 { palette().warning_soft }
pub fn yellow_fg() -> Color32 { palette().warning }
pub fn red_bg() -> Color32 { palette().danger_soft }
pub fn red_fg() -> Color32 { palette().danger }
pub fn blue_bg() -> Color32 { palette().info_soft }
pub fn blue_fg() -> Color32 { palette().info }

// ---------------------------------------------------------------------------
// Space: 4px scale. No arbitrary spacing in widgets.
// ---------------------------------------------------------------------------
pub const SP4: f32 = 4.0;
pub const SP8: f32 = 8.0;
pub const SP12: f32 = 12.0;
pub const SP16: f32 = 16.0;
pub const SP24: f32 = 24.0;
pub const SP32: f32 = 32.0;
pub const SP48: f32 = 48.0;
pub const SP64: f32 = 64.0;

// ---------------------------------------------------------------------------
// Radius roles.
// ---------------------------------------------------------------------------
pub const R_XS: u8 = 3;
pub const R_CHIP: u8 = 5;
pub const R_CONTROL: u8 = 6;
pub const R_CARD: u8 = 8;
pub const R_PANEL: u8 = 10;
pub const R_MODAL: u8 = 12;
pub const R_PILL: u8 = 255;

// ---------------------------------------------------------------------------
// Type: exactly two families. Azeret Mono for display, code and data;
// Public Sans for readable interface text. Weights 400, 500 and 600 only.
// ---------------------------------------------------------------------------
pub const TS_2XS: f32 = 10.0;
pub const TS_XS: f32 = 11.0;
pub const TS_SM: f32 = 12.0;
pub const TS_BASE: f32 = 14.0;
pub const TS_MD: f32 = 16.0;
pub const TS_LG: f32 = 20.0;

const FAM_DISPLAY: &str = "ns-display";
const FAM_TEXT_MEDIUM: &str = "ns-text-medium";
const FAM_TEXT_STRONG: &str = "ns-text-strong";
const FAM_MONO_MEDIUM: &str = "ns-mono-medium";
const FAM_MONO_STRONG: &str = "ns-mono-strong";

fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

pub fn sans(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
pub fn sans_medium(size: f32) -> FontId { FontId::new(size, family(FAM_TEXT_MEDIUM)) }
pub fn mono(size: f32) -> FontId { FontId::new(size, FontFamily::Monospace) }
pub fn mono_medium(size: f32) -> FontId { FontId::new(size, family(FAM_MONO_MEDIUM)) }
pub fn mono_strong(size: f32) -> FontId { FontId::new(size, family(FAM_MONO_STRONG)) }
pub fn heading(size: f32) -> FontId { FontId::new(size, family(FAM_DISPLAY)) }

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |id: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(
            id.to_owned(),
            Arc::new(FontData::from_static(bytes)),
        );
    };
    add("public-regular", include_bytes!("../assets/fonts/PublicSans-Regular.ttf"));
    add("public-medium", include_bytes!("../assets/fonts/PublicSans-Medium.ttf"));
    add("public-semibold", include_bytes!("../assets/fonts/PublicSans-SemiBold.ttf"));
    add("azeret-regular", include_bytes!("../assets/fonts/AzeretMono-Regular.ttf"));
    add("azeret-medium", include_bytes!("../assets/fonts/AzeretMono-Medium.ttf"));
    add("azeret-semibold", include_bytes!("../assets/fonts/AzeretMono-SemiBold.ttf"));

    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    fonts.families.insert(
        FontFamily::Proportional,
        names(&["public-regular", "public-medium", "public-semibold", "azeret-regular"]),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        names(&["azeret-regular", "azeret-medium", "azeret-semibold", "public-regular"]),
    );
    fonts.families.insert(
        family(FAM_DISPLAY),
        names(&["azeret-medium", "azeret-semibold", "azeret-regular", "public-regular"]),
    );
    fonts.families.insert(
        family(FAM_TEXT_MEDIUM),
        names(&["public-medium", "public-regular", "public-semibold", "azeret-regular"]),
    );
    fonts.families.insert(
        family(FAM_TEXT_STRONG),
        names(&["public-semibold", "public-medium", "public-regular", "azeret-regular"]),
    );
    fonts.families.insert(
        family(FAM_MONO_MEDIUM),
        names(&["azeret-medium", "azeret-regular", "azeret-semibold", "public-regular"]),
    );
    fonts.families.insert(
        family(FAM_MONO_STRONG),
        names(&["azeret-semibold", "azeret-medium", "azeret-regular", "public-regular"]),
    );
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// Elevation uses borders only: no window or popup shadows.
// ---------------------------------------------------------------------------
pub fn setup_style(ctx: &egui::Context, light: bool) {
    set_light(light);
    let c = palette();
    ctx.set_theme(if light {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, heading(TS_LG)),
            (TextStyle::Body, sans(TS_BASE)),
            (TextStyle::Monospace, mono(TS_BASE)),
            (TextStyle::Button, sans_medium(TS_BASE)),
            (TextStyle::Small, sans(TS_SM)),
        ]
        .into();

        let mut v = if light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.panel_fill = c.canvas;
        v.window_fill = c.raised;
        v.window_stroke = Stroke::new(1.0, c.border_strong);
        v.window_corner_radius = CornerRadius::same(R_MODAL);
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow::NONE;
        v.menu_corner_radius = CornerRadius::same(R_CONTROL);
        v.extreme_bg_color = c.raised;
        v.text_edit_bg_color = Some(c.raised);
        v.faint_bg_color = c.well;
        v.override_text_color = Some(c.text);
        v.weak_text_color = Some(c.text_muted);
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(2.0, c.accent);
        v.hyperlink_color = c.accent;
        v.warn_fg_color = c.warning;
        v.error_fg_color = c.danger;

        v.widgets.noninteractive.bg_fill = c.surface;
        v.widgets.noninteractive.weak_bg_fill = c.surface;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.text);

        v.widgets.inactive.bg_fill = c.surface;
        v.widgets.inactive.weak_bg_fill = c.surface;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, c.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, c.text_soft);

        v.widgets.hovered.bg_fill = c.hover;
        v.widgets.hovered.weak_bg_fill = c.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, c.border_strong);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, c.text);

        v.widgets.active.bg_fill = c.active;
        v.widgets.active.weak_bg_fill = c.active;
        v.widgets.active.bg_stroke = Stroke::new(2.0, c.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, c.text);

        v.widgets.open.bg_fill = c.hover;
        v.widgets.open.weak_bg_fill = c.hover;
        v.widgets.open.bg_stroke = Stroke::new(1.0, c.border_strong);
        v.widgets.open.fg_stroke = Stroke::new(1.0, c.text);

        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(R_CONTROL);
            w.expansion = 0.0;
        }
        style.visuals = v;
        style.spacing.item_spacing = Vec2::new(SP8, SP4);
        style.spacing.button_padding = Vec2::new(SP12, SP8);
        style.spacing.menu_margin = Margin::same(SP4 as i8);
        style.spacing.scroll.bar_width = SP8;
        style.spacing.interact_size.y = 32.0;
    });
}

pub fn margin(l: f32, r: f32, t: f32, b: f32) -> Margin {
    Margin {
        left: l as i8,
        right: r as i8,
        top: t as i8,
        bottom: b as i8,
    }
}
