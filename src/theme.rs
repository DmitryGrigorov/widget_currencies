//! Material You (M3) Dynamic Color: из одного seed-цвета SchemeTonalSpot строит все роли M3,
//! из них — токены для отрисовки виджета и стиль egui для окна настроек.
use crate::config::Appearance;
use egui::{Color32, CornerRadius, Stroke, Visuals};
use material_colors::color::Rgb;
use material_colors::dynamic_color::{DynamicScheme, MaterialDynamicColors as C, Variant};
use material_colors::palette::TonalPalette;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq)]
pub struct M3 {
    pub dark: bool,
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub tertiary: Color32,
    pub surface: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub surface_container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
    pub inverse_surface: Color32,
    pub inverse_on_surface: Color32,
    pub error: Color32,
    pub up: Color32,
    pub down: Color32,
    /// Тональная палитра primary 0..100 — для превью в настройках.
    pub tones: Vec<Color32>,
}

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.red, rgb.green, rgb.blue)
}

pub fn parse_hex(hex: &str) -> Option<Color32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub const SEED_PRESETS: &[(&str, &str)] = &[
    ("Petrol", "#246B8F"),
    ("Indigo", "#3F51B5"),
    ("Teal", "#009688"),
    ("Emerald", "#2E7D5B"),
    ("Deep Purple", "#673AB7"),
    ("Amber", "#FFB300"),
];

impl M3 {
    pub fn build(a: &Appearance, dark: bool) -> Self {
        let seed = Rgb::from_str(&a.seed).unwrap_or_else(|_| Rgb::new(0x3F, 0x51, 0xB5));
        let s = DynamicScheme::by_variant(seed, &Variant::TonalSpot, dark, None);
        let g = |col| c(s.get_rgb(col));
        let on_surface = g(C::on_surface());
        let on_surface_variant = g(C::on_surface_variant());
        let (up, down) = match a.trend.as_str() {
            "classic" => {
                if dark {
                    (Color32::from_rgb(0x4A, 0xDE, 0x80), Color32::from_rgb(0xF8, 0x71, 0x71))
                } else {
                    (Color32::from_rgb(0x15, 0x80, 0x3D), Color32::from_rgb(0xDC, 0x26, 0x26))
                }
            }
            "mono" => (on_surface, on_surface_variant),
            "custom" => (
                parse_hex(&a.up_color).unwrap_or(Color32::from_rgb(0x2E, 0x7D, 0x32)),
                parse_hex(&a.down_color).unwrap_or(Color32::from_rgb(0xC6, 0x28, 0x28)),
            ),
            // Пастель: приглушённые зелёный и красный M3-тона из HCT
            _ => {
                let tone = if dark { 80 } else { 40 };
                (
                    c(TonalPalette::from_hue_and_chroma(145.0, 42.0).tone(tone)),
                    c(TonalPalette::from_hue_and_chroma(25.0, 58.0).tone(tone)),
                )
            }
        };
        Self {
            dark,
            primary: g(C::primary()),
            on_primary: g(C::on_primary()),
            primary_container: g(C::primary_container()),
            on_primary_container: g(C::on_primary_container()),
            secondary_container: g(C::secondary_container()),
            on_secondary_container: g(C::on_secondary_container()),
            tertiary: g(C::tertiary()),
            surface: g(C::surface()),
            surface_container_low: g(C::surface_container_low()),
            surface_container: g(C::surface_container()),
            surface_container_high: g(C::surface_container_high()),
            surface_container_highest: g(C::surface_container_highest()),
            on_surface,
            on_surface_variant,
            outline: g(C::outline()),
            outline_variant: g(C::outline_variant()),
            inverse_surface: g(C::inverse_surface()),
            inverse_on_surface: g(C::inverse_on_surface()),
            error: g(C::error()),
            up,
            down,
            tones: [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 99, 100]
                .iter()
                .map(|t| c(s.primary_palette.tone(*t)))
                .collect(),
        }
    }

    /// Цвет роста/падения по знаку изменения.
    pub fn trend(&self, v: f64) -> Color32 {
        if v > 0.0 {
            self.up
        } else if v < 0.0 {
            self.down
        } else {
            self.on_surface_variant
        }
    }
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Стиль egui для окна настроек в духе M3: скругления, тональные поверхности, акцент primary.
pub fn apply_settings_style(ctx: &egui::Context, m: &M3) {
    let mut v = if m.dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = m.surface;
    v.window_fill = m.surface_container_high;
    v.extreme_bg_color = m.surface_container_highest;
    v.faint_bg_color = m.surface_container_low;
    v.code_bg_color = m.surface_container;
    v.override_text_color = Some(m.on_surface);
    v.hyperlink_color = m.primary;
    v.selection.bg_fill = alpha(m.primary, 0.35);
    v.selection.stroke = Stroke::new(1.0, m.primary);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(12);
    v.window_stroke = Stroke::new(1.0, m.outline_variant);
    v.slider_trailing_fill = true;

    let w = &mut v.widgets;
    let r = CornerRadius::same(10);
    w.noninteractive.bg_fill = m.surface_container_low;
    w.noninteractive.weak_bg_fill = m.surface_container_low;
    w.noninteractive.bg_stroke = Stroke::new(1.0, m.outline_variant);
    w.noninteractive.fg_stroke = Stroke::new(1.0, m.on_surface_variant);
    w.noninteractive.corner_radius = r;
    for (st, bg, stroke) in [
        (&mut w.inactive, m.surface_container_highest, m.outline_variant),
        (&mut w.hovered, alpha(m.primary, 0.14), m.outline),
        (&mut w.active, alpha(m.primary, 0.24), m.primary),
        (&mut w.open, m.secondary_container, m.outline),
    ] {
        st.bg_fill = bg;
        st.weak_bg_fill = bg;
        st.bg_stroke = Stroke::new(1.0, stroke);
        st.fg_stroke = Stroke::new(1.5, m.on_surface);
        st.corner_radius = r;
        st.expansion = 0.0;
    }
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_width = 260.0;
        s.spacing.combo_width = 180.0;
    });
}
