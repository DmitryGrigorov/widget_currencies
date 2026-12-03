//! Окно настроек: 4 вкладки в стиле Material You и Live Preview — та же сцена, что рисует
//! виджет, уменьшенная до ширины панели.
use crate::app::App;
use crate::config::{config_path, AppConfig, Instrument};
use crate::fonts::{self, weight_family, WEIGHTS};
use crate::i18n::{t, tv};
use crate::platform;
use crate::data::{self, SearchHit, SearchKind};
use crate::theme::{alpha, parse_hex, to_hex, M3, SEED_PRESETS};
use crate::view::{self, Input};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    pos2, vec2, Align, Align2, Button, Color32, ComboBox, CornerRadius, FontId, Frame, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Slider, Stroke, TextEdit, Ui,
};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Default)]
struct SearchState {
    id: u64,
    loading: bool,
    hits: Vec<SearchHit>,
    error: Option<String>,
}

pub struct SettingsUi {
    tab: usize,
    wall: usize,
    kind: SearchKind,
    query: String,
    edited: Option<Instant>,
    sent: Option<(SearchKind, String)>,
    search: Arc<Mutex<SearchState>>,
    search_seq: u64,
    msg: Option<(String, Instant)>,
    confirm_reset: bool,
    font_query: Option<String>,
    hotkey_draft: Option<String>,
}

impl Default for SettingsUi {
    fn default() -> Self {
        Self {
            tab: 0,
            wall: 0,
            kind: SearchKind::Moex,
            query: String::new(),
            edited: Some(Instant::now()),
            sent: None,
            search: Default::default(),
            search_seq: 0,
            msg: None,
            confirm_reset: false,
            font_query: None,
            hotkey_draft: None,
        }
    }
}

impl SettingsUi {
    pub fn with_tab(tab: usize) -> Self {
        Self { tab: tab.min(3), ..Default::default() }
    }

    fn notify(&mut self, m: impl Into<String>) {
        self.msg = Some((m.into(), Instant::now()));
    }
}

/* ───────────────────────────── общие элементы ───────────────────────────── */

/// Значки Segoe Fluent Icons / MDL2 Assets.
mod ic {
    pub const CHART: char = '\u{E9D2}';
    pub const MONEY: char = '\u{E8C7}';
    pub const PALETTE: char = '\u{E790}';
    pub const FONT: char = '\u{E8D2}';
    pub const SETTINGS: char = '\u{E713}';
    pub const ADD: char = '\u{E710}';
    pub const LIST: char = '\u{E8FD}';
    pub const TUNE: char = '\u{E9E9}';
    pub const CONTRAST: char = '\u{E793}';
    pub const TREND: char = '\u{E9D9}';
    pub const OPACITY: char = '\u{E81E}';
    pub const LAYOUT: char = '\u{E80A}';
    pub const UPDATE: char = '\u{E895}';
    pub const POWER: char = '\u{E7E8}';
    pub const WINDOW: char = '\u{E737}';
    pub const SAVE: char = '\u{E74E}';
    pub const UP: char = '\u{E74A}';
    pub const DOWN: char = '\u{E74B}';
    pub const DELETE: char = '\u{E74D}';
    pub const SEARCH: char = '\u{E721}';
    pub const CHECK: char = '\u{E73E}';
}

fn icon(ui: &mut Ui, c: char, size: f32, color: Color32) -> egui::Response {
    ui.label(RichText::new(c.to_string()).font(FontId::new(size, fonts::icons())).color(color))
}

fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into()).size(size).family(fonts::ui_bold())
}

/// Карточка-секция M3: surface-container-low, скругление 16, заголовок со значком.
fn section(ui: &mut Ui, m: &M3, glyph: char, title: &str, subtitle: Option<&str>, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(m.surface_container_low)
        .stroke(Stroke::new(1.0, m.outline_variant))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icon(ui, glyph, 20.0, m.primary);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(bold(t(title), 16.0));
                    if let Some(s) = subtitle {
                        ui.label(RichText::new(t(s)).color(m.on_surface_variant));
                    }
                });
            });
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            add(ui);
        });
    ui.add_space(14.0);
}

/// Строка настройки: подпись и пояснение слева, контрол справа.
fn row(ui: &mut Ui, m: &M3, label: &str, hint: Option<&str>, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(vec2(w * 0.55, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(t(label)).size(14.5));
            if let Some(h) = hint {
                ui.label(RichText::new(t(h)).size(12.0).color(m.on_surface_variant));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}

/// M3-переключатель.
fn switch(ui: &mut Ui, m: &M3, on: &mut bool) -> egui::Response {
    let size = vec2(48.0, 28.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let k = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let track = if *on { m.primary } else { m.surface_container_highest };
    p.rect(rect, CornerRadius::same(14), track, Stroke::new(2.0, if *on { m.primary } else { m.outline }), egui::StrokeKind::Inside);
    let r = 6.0 + 6.0 * k + if resp.hovered() { 1.0 } else { 0.0 };
    let cx = rect.left() + 14.0 + (rect.width() - 28.0) * k;
    p.circle_filled(pos2(cx, rect.center().y), r, if *on { m.on_primary } else { m.outline });
    resp
}

/// Сегментированные кнопки M3 (как ToggleButtonGroup).
fn seg<T: PartialEq + Clone>(ui: &mut Ui, m: &M3, value: &mut T, items: &[(T, String)]) -> bool {
    let mut changed = false;
    // внутри выравнивания вправо элементы идут справа налево — добавляем их с конца
    let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let n = items.len();
        let order: Vec<usize> = if rtl { (0..n).rev().collect() } else { (0..n).collect() };
        for i in order {
            let (v, label) = &items[i];
            let sel = *value == *v;
            let cr = CornerRadius {
                nw: if i == 0 { 18 } else { 0 },
                sw: if i == 0 { 18 } else { 0 },
                ne: if i == n - 1 { 18 } else { 0 },
                se: if i == n - 1 { 18 } else { 0 },
            };
            let text = if sel { RichText::new(format!("✓ {label}")).color(m.on_secondary_container) } else { RichText::new(label) };
            let b = Button::new(text)
                .fill(if sel { m.secondary_container } else { Color32::TRANSPARENT })
                .stroke(Stroke::new(1.0, m.outline))
                .corner_radius(cr)
                .min_size(vec2(0.0, 34.0));
            if ui.add(b).clicked() && !sel {
                *value = v.clone();
                changed = true;
            }
        }
    });
    changed
}

fn str_items(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(v, l)| (v.to_string(), t(l))).collect()
}

fn slider_row(ui: &mut Ui, m: &M3, label: &str, hint: Option<&str>, v: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64, unit: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t(label)).size(14.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(bold(format!("{}{}", *v as i64, t(unit)), 13.5).color(m.primary));
            });
        });
        if let Some(h) = hint {
            ui.label(RichText::new(t(h)).size(12.0).color(m.on_surface_variant));
        }
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(Slider::new(v, range).step_by(step).show_value(false));
    });
}

fn slider_u32(ui: &mut Ui, m: &M3, label: &str, hint: Option<&str>, v: &mut u32, range: std::ops::RangeInclusive<f32>, unit: &str) {
    let mut f = *v as f32;
    slider_row(ui, m, label, hint, &mut f, range, 1.0, unit);
    *v = f.round() as u32;
}

fn caption(ui: &mut Ui, m: &M3, text: &str) {
    ui.label(RichText::new(t(text)).size(12.0).color(m.on_surface_variant));
}

fn chip(ui: &mut Ui, m: &M3, text: &str) {
    Frame::new()
        .fill(m.secondary_container)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(m.on_secondary_container));
        });
}

/* ───────────────────────────── окно ───────────────────────────── */

const TABS: [(char, &str); 4] = [
    (ic::MONEY, "Валюты и тикеры"),
    (ic::PALETTE, "Тема и прозрачность"),
    (ic::FONT, "Шрифты и компоновка"),
    (ic::SETTINGS, "Обновление и система"),
];

/// Настройки экраном внутри полного окна.
pub fn embedded(ui: &mut Ui, app: &mut App, st: &mut SettingsUi) {
    window(ui, app, st);
}

fn window(ui: &mut Ui, app: &mut App, st: &mut SettingsUi) {
    let m = app.m3().clone();
    Frame::new().fill(m.surface).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        // шапка
        egui::Panel::top("hdr").frame(Frame::new().fill(m.surface).inner_margin(Margin { left: 24, right: 24, top: 18, bottom: 6 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(14), m.primary_container);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::CHART, FontId::new(22.0, fonts::icons()), m.on_primary_container);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(bold(t("Виджет котировок"), 20.0));
                    ui.label(RichText::new(t("Изменения применяются сразу и автоматически сохраняются в config.json")).color(m.on_surface_variant));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut lang = app.cfg.display.language.clone();
                    if seg(ui, &m, &mut lang, &[("ru".into(), "RU".into()), ("en".into(), "EN".into())]) {
                        app.cfg.display.number_locale = lang.clone();
                        app.cfg.display.language = lang;
                        crate::i18n::set_lang(&app.cfg.display.language);
                    }
                });
            });
            ui.add_space(8.0);
            // вкладки
            ui.horizontal(|ui| {
                for (i, (g, label)) in TABS.iter().enumerate() {
                    let sel = st.tab == i;
                    let col = if sel { m.primary } else { m.on_surface_variant };
                    let text = format!("{}  {}", g, t(label));
                    let galley = ui.painter().layout_no_wrap(text, FontId::new(15.0, fonts::ui_bold()), col);
                    let (r, resp) = ui.allocate_exact_size(galley.size() + vec2(28.0, 26.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(10), alpha(m.on_surface, 0.05));
                    }
                    // значок рисуем шрифтом значков, текст — обычным
                    let ig = ui.painter().layout_no_wrap(g.to_string(), FontId::new(16.0, fonts::icons()), col);
                    let tg = ui.painter().layout_no_wrap(t(label), FontId::new(15.0, fonts::ui_bold()), col);
                    let x0 = r.center().x - (ig.size().x + 8.0 + tg.size().x) / 2.0;
                    ui.painter().galley(pos2(x0, r.center().y - ig.size().y / 2.0), ig.clone(), col);
                    ui.painter().galley(pos2(x0 + ig.size().x + 8.0, r.center().y - tg.size().y / 2.0), tg, col);
                    if sel {
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - 3.0), pos2(r.right() - 10.0, r.bottom())),
                            CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 },
                            m.primary,
                        );
                    }
                    if resp.clicked() {
                        st.tab = i;
                    }
                }
            });
        });
        let sep = ui.max_rect();
        ui.painter().hline(sep.x_range(), ui.cursor().top(), Stroke::new(1.0, m.outline_variant));

        // Live Preview справа, если окно достаточно широкое
        if ui.available_width() >= 1000.0 {
            egui::Panel::right("preview")
                .exact_size(400.0)
                .resizable(false)
                .frame(Frame::new().fill(m.surface_container_low).stroke(Stroke::new(1.0, m.outline_variant)))
                .show(ui, |ui| preview(ui, app, st, &m));
        }
        egui::CentralPanel::default().frame(Frame::new().fill(m.surface)).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(20.0);
                let w = ui.available_width().min(840.0);
                let pad = ((ui.available_width() - w) / 2.0).max(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w - 16.0);
                        match st.tab {
                            0 => instruments_tab(ui, app, st, &m),
                            1 => theme_tab(ui, app, &m),
                            2 => layout_tab(ui, app, st, &m),
                            _ => system_tab(ui, app, st, &m),
                        }
                    });
                });
            });
        });
    });
    snackbar(ui, st, &m);
}

fn snackbar(ui: &mut Ui, st: &mut SettingsUi, m: &M3) {
    let Some((text, at)) = st.msg.clone() else { return };
    if at.elapsed().as_secs_f32() > 2.6 {
        st.msg = None;
        return;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    egui::Area::new(ui.scope_id().with("snackbar")).anchor(Align2::LEFT_BOTTOM, vec2(20.0, -20.0)).show(ui.ctx(), |ui| {
        Frame::new().fill(m.inverse_surface).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.label(RichText::new(text).color(m.inverse_on_surface));
        });
    });
}

/* ───────────────────────────── Live Preview ───────────────────────────── */

fn hex(s: &str) -> Color32 {
    parse_hex(s).unwrap_or(Color32::GRAY)
}

/// Градиент по направлению `angle_deg` (как CSS linear-gradient) с несколькими опорными цветами.
fn gradient(p: &egui::Painter, rect: Rect, angle_deg: f32, stops: &[(f32, Color32)]) {
    let n = 24;
    let a = (angle_deg - 90.0).to_radians();
    let dir = vec2(a.cos(), a.sin());
    let half = (rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0;
    let at = |pt: egui::Pos2| -> Color32 {
        let t_ = (((pt - rect.center()).dot(dir) / half.max(1.0)) + 1.0) / 2.0;
        let t_ = t_.clamp(0.0, 1.0);
        let mut i = 0;
        while i + 1 < stops.len() - 1 && t_ > stops[i + 1].0 {
            i += 1;
        }
        let (t0, c0) = stops[i];
        let (t1, c1) = stops[(i + 1).min(stops.len() - 1)];
        let k = if t1 > t0 { ((t_ - t0) / (t1 - t0)).clamp(0.0, 1.0) } else { 0.0 };
        Color32::from_rgb(
            (c0.r() as f32 + (c1.r() as f32 - c0.r() as f32) * k) as u8,
            (c0.g() as f32 + (c1.g() as f32 - c0.g() as f32) * k) as u8,
            (c0.b() as f32 + (c1.b() as f32 - c0.b() as f32) * k) as u8,
        )
    };
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let pt = pos2(rect.left() + rect.width() * i as f32 / n as f32, rect.top() + rect.height() * j as f32 / n as f32);
            mesh.vertices.push(Vertex { pos: pt, uv: WHITE_UV, color: at(pt) });
        }
    }
    let w = (n + 1) as u32;
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let k = j * w + i;
            mesh.add_triangle(k, k + 1, k + w);
            mesh.add_triangle(k + 1, k + w + 1, k + w);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Мягкое световое пятно (как radial-gradient).
fn blob(p: &egui::Painter, center: egui::Pos2, r: f32, c: Color32) {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: center, uv: WHITE_UV, color: c });
    let n = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.vertices.push(Vertex { pos: center + vec2(a.cos(), a.sin()) * r, uv: WHITE_UV, color: Color32::TRANSPARENT });
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

fn wallpaper(p: &egui::Painter, rect: Rect, kind: usize) {
    match kind {
        1 => gradient(p, rect, 135.0, &[(0.0, hex("#0f2027")), (0.45, hex("#203a43")), (1.0, hex("#6a3093"))]),
        2 => gradient(p, rect, 135.0, &[(0.0, hex("#fdfbfb")), (0.5, hex("#dfe9f3")), (1.0, hex("#c3cfe2"))]),
        3 => {
            p.rect_filled(rect, 0, hex("#b5b5b5"));
            let s = 9.0;
            let mut y = rect.top();
            let mut row = 0;
            while y < rect.bottom() {
                let mut x = rect.left() + if row % 2 == 0 { 0.0 } else { s };
                while x < rect.right() {
                    p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(s, s)).intersect(rect), 0, hex("#8a8a8a"));
                    x += s * 2.0;
                }
                y += s;
                row += 1;
            }
        }
        _ => {
            gradient(p, rect, 160.0, &[(0.0, hex("#4e4376")), (1.0, hex("#ff4e50"))]);
            let big = rect.width().max(rect.height());
            blob(p, rect.min + vec2(rect.width() * 0.2, rect.height() * 0.3), big * 0.4, Color32::from_rgba_unmultiplied(249, 212, 35, 210));
            blob(p, rect.min + vec2(rect.width() * 0.8, rect.height() * 0.7), big * 0.5, Color32::from_rgba_unmultiplied(43, 88, 118, 230));
        }
    }
}

fn preview(ui: &mut Ui, app: &mut App, st: &mut SettingsUi, m: &M3) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.label(bold("Live Preview", 14.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(16.0);
            ui.spacing_mut().button_padding = vec2(8.0, 2.0);
            seg(ui, m, &mut st.wall, &[(0, t("Обои")), (1, t("Тёмные")), (2, t("Светлые")), (3, "▦".into())]);
        });
    });
    ui.add_space(8.0);
    let glass = app.cfg.appearance.glass != "none";
    let avail = ui.available_rect_before_wrap();
    let frame_rect = Rect::from_min_max(avail.min + vec2(16.0, 0.0), avail.max - vec2(16.0, if glass { 40.0 } else { 16.0 }));
    let (quotes, errors, mut status) = app.snapshot();
    // в превью время статуса — время последней котировки
    status.last_run = quotes.values().map(|q| q.fetched_at).max().or(status.last_run);
    let scene = view::build(
        ui.ctx(),
        &Input { cfg: &app.cfg, m3: m, quotes: &quotes, errors: &errors, status: &status, tab: app.tab(), glass: false, time: 0.0 },
    );
    let inner = frame_rect.shrink(18.0);
    let scale = (inner.width() / scene.size.x).min(1.0);
    let size = scene.size * scale;
    let painter = ui.painter_at(frame_rect);
    // скругляем «обои» маской: рисуем, потом по углам закрываем цветом панели
    wallpaper(&painter, frame_rect, st.wall);
    let r = 16.0;
    let bg = m.surface_container_low;
    for (corner, sx, sy) in [
        (frame_rect.left_top(), 1.0, 1.0),
        (frame_rect.right_top(), -1.0, 1.0),
        (frame_rect.left_bottom(), 1.0, -1.0),
        (frame_rect.right_bottom(), -1.0, -1.0),
    ] {
        let mut pts = vec![corner];
        for i in 0..=8 {
            let a = i as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
            pts.push(corner + vec2(sx * (r - r * a.cos()), sy * (r - r * a.sin())));
        }
        painter.add(egui::Shape::convex_polygon(pts, bg, Stroke::NONE));
    }
    let offset = vec2(inner.center().x - size.x / 2.0, inner.top());
    let (shapes, clipped, clip) = scene.place(offset, scale);
    let clip_p = painter.with_clip_rect(frame_rect.shrink(2.0));
    clip_p.extend(shapes);
    if let Some(c) = clip {
        clip_p.with_clip_rect(c.intersect(frame_rect)).extend(clipped);
    }
    if glass {
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(avail.left() + 16.0, frame_rect.bottom() + 6.0), avail.max)), |ui| {
            caption(ui, m, "Стекло Windows видно только на самом рабочем столе.");
        });
    }
}

/* ───────────────────────────── вкладка «Валюты и тикеры» ───────────────────────────── */

fn quick(kind: SearchKind) -> Vec<Instrument> {
    match kind {
        SearchKind::Fx => vec![
            Instrument::fx("USD/RUB", "Доллар США"),
            Instrument::fx("EUR/RUB", "Евро"),
            Instrument::fx("CNY/RUB", "Китайский юань"),
            Instrument::fx("USD/KZT", "Доллар → тенге"),
            Instrument::fx("EUR/USD", "Евро → доллар"),
            Instrument::fx("TRY/RUB", "Турецкая лира"),
            Instrument::fx("AED/RUB", "Дирхам ОАЭ"),
        ],
        SearchKind::Moex => vec![
            Instrument::moex("SBER", "Сбербанк", false),
            Instrument::moex("GAZP", "Газпром", false),
            Instrument::moex("LKOH", "Лукойл", false),
            Instrument::moex("YDEX", "Яндекс", false),
            Instrument::moex("T", "Т-Технологии", false),
            Instrument::moex("ROSN", "Роснефть", false),
            Instrument::moex("GMKN", "Норникель", false),
            Instrument::moex("IMOEX", "Индекс МосБиржи", true),
        ],
        SearchKind::Us => vec![
            Instrument::us("AAPL", "Apple Inc."),
            Instrument::us("NVDA", "NVIDIA"),
            Instrument::us("TSLA", "Tesla"),
            Instrument::us("MSFT", "Microsoft"),
            Instrument::us("SPY", "S&P 500 ETF"),
            Instrument::us("QQQ", "Nasdaq 100 ETF"),
            Instrument::us("^GSPC", "S&P 500"),
        ],
        SearchKind::Crypto => vec![
            Instrument::crypto("bitcoin", "BTC", "Bitcoin"),
            Instrument::crypto("ethereum", "ETH", "Ethereum"),
            Instrument::crypto("the-open-network", "TON", "Toncoin"),
            Instrument::crypto("solana", "SOL", "Solana"),
            Instrument::crypto("tether", "USDT", "Tether"),
        ],
    }
}

fn add_instrument(app: &mut App, st: &mut SettingsUi, mut inst: Instrument) {
    if app.cfg.instruments.iter().any(|x| x.key() == inst.key()) {
        st.notify(tv("{x} уже в списке", &[("x", &inst.ticker)]));
        return;
    }
    inst.id = crate::config::uid();
    st.notify(tv("Добавлено: {x}", &[("x", &inst.ticker)]));
    app.cfg.instruments.push(inst);
}

/// Поиск с задержкой 350 мс в фоновом потоке, чтобы не дёргать API на каждую букву.
fn run_search(ui: &Ui, st: &mut SettingsUi) {
    let q = st.query.trim().to_string();
    let want = (st.kind, q.clone());
    let ready = st.edited.is_some_and(|t| t.elapsed().as_millis() >= 350);
    if !ready {
        if st.edited.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        return;
    }
    st.edited = None;
    if st.sent.as_ref() == Some(&want) {
        return;
    }
    st.sent = Some(want);
    st.search_seq += 1;
    let id = st.search_seq;
    {
        let mut s = st.search.lock().unwrap();
        s.id = id;
        s.loading = true;
        s.error = None;
    }
    let state = st.search.clone();
    let kind = st.kind;
    let ctx = ui.ctx().clone();
    data::rt().spawn(async move {
        let r = data::search(kind, &q).await;
        let mut s = state.lock().unwrap();
        if s.id == id {
            s.loading = false;
            match r {
                Ok(h) => s.hits = h,
                Err(e) => {
                    s.hits.clear();
                    s.error = Some(e);
                }
            }
        }
        ctx.request_repaint();
    });
}

fn instruments_tab(ui: &mut Ui, app: &mut App, st: &mut SettingsUi, m: &M3) {
    let kinds: Vec<(SearchKind, String)> = vec![
        (SearchKind::Fx, t("Валюты (ЦБ РФ)")),
        (SearchKind::Moex, t("Мосбиржа ₽")),
        (SearchKind::Us, t("США и мир $")),
        (SearchKind::Crypto, t("Крипто")),
    ];
    let placeholder = match st.kind {
        SearchKind::Fx => t("USD, юань, или кросс-пара USD/KZT"),
        SearchKind::Moex => t("Сбер, GAZP, IMOEX…"),
        SearchKind::Us => "Apple, NVDA, SPY, ^GSPC…".to_string(),
        SearchKind::Crypto => "bitcoin, TON, solana…".to_string(),
    };
    section(ui, m, ic::ADD, "Добавить инструмент", Some("Валютные пары ЦБ РФ, акции Мосбиржи в ₽, рынок США в $ и криптовалюты"), |ui| {
        if seg(ui, m, &mut st.kind, &kinds) {
            st.query.clear();
            st.edited = Some(Instant::now());
            st.search.lock().unwrap().hits.clear();
        }
        ui.horizontal(|ui| {
            icon(ui, ic::SEARCH, 16.0, m.on_surface_variant);
            let r = ui.add(TextEdit::singleline(&mut st.query).hint_text(placeholder).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
            if r.changed() {
                st.edited = Some(Instant::now());
            }
        });
        run_search(ui, st);
        let (loading, hits, error) = {
            let s = st.search.lock().unwrap();
            (s.loading, s.hits.clone(), s.error.clone())
        };
        let q_len = st.query.trim().chars().count();
        if st.kind != SearchKind::Fx && q_len > 0 && q_len < 2 {
            caption(ui, m, "Введите минимум 2 символа");
        } else if loading {
            ui.horizontal(|ui| {
                ui.spinner();
                caption(ui, m, "Поиск…");
            });
        } else if let Some(e) = error {
            ui.label(RichText::new(tv("Поиск недоступен: {e}", &[("e", &e)])).color(m.error));
        } else if (q_len > 0 || st.kind == SearchKind::Fx) && hits.is_empty() && st.sent.is_some() {
            caption(ui, m, "Ничего не найдено");
        }
        if !hits.is_empty() && (q_len > 0 || st.kind == SearchKind::Fx) {
            Frame::new().fill(m.surface_container).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(6)).show(ui, |ui| {
                ScrollArea::vertical().max_height(240.0).id_salt("hits").show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for h in hits {
                        let exists = app.cfg.instruments.iter().any(|x| x.key() == h.instrument.key());
                        let resp = ui
                            .horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                ui.add_sized([110.0, 26.0], egui::Label::new(bold(&h.label, 14.0)).truncate());
                                ui.add(egui::Label::new(RichText::new(&h.sub).color(m.on_surface_variant)).truncate());
                                if exists {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| chip(ui, m, &t("в списке")));
                                }
                            })
                            .response
                            .interact(Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(resp.rect, CornerRadius::same(8), alpha(m.on_surface, 0.06));
                        }
                        if resp.clicked() {
                            add_instrument(app, st, h.instrument.clone());
                            st.query.clear();
                            st.edited = Some(Instant::now());
                        }
                    }
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            for i in quick(st.kind) {
                let exists = app.cfg.instruments.iter().any(|x| x.key() == i.key());
                let label = if exists { format!("{} {}", ic::CHECK, i.ticker) } else { format!("+ {}", i.ticker) };
                let b = Button::new(RichText::new(label).family(if exists { fonts::icons() } else { egui::FontFamily::Proportional }))
                    .corner_radius(CornerRadius::same(8))
                    .fill(if exists { m.secondary_container } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0, m.outline_variant));
                let b = if exists { Button::new(RichText::new(format!("✓ {}", i.ticker)).color(m.on_secondary_container)).corner_radius(CornerRadius::same(8)).fill(m.secondary_container) } else { b };
                if ui.add_enabled(!exists, b).on_hover_text(t(&i.title)).clicked() {
                    add_instrument(app, st, i);
                }
            }
        });
    });

    let n = app.cfg.instruments.len();
    let title = tv("Мои инструменты · {n}", &[("n", &n.to_string())]);
    section(ui, m, ic::LIST, &title, Some("Перетаскивайте за ручку или стрелками; своё имя показывается в виджете вместо названия"), |ui| {
        if n == 0 {
            caption(ui, m, "Список пуст — добавьте тикеры выше.");
        }
        let mut action: Option<(usize, i32)> = None;
        ui.spacing_mut().item_spacing.y = 6.0;
        for idx in 0..n {
            let inst = &mut app.cfg.instruments[idx];
            Frame::new().fill(m.surface_container).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(egui::Label::new(bold(&inst.ticker, 14.0)).truncate());
                        ui.add(egui::Label::new(RichText::new(format!("{} · {}", t(&inst.title), t(inst.source.label()))).size(12.0).color(m.on_surface_variant)).truncate());
                    });
                    chip(ui, m, &t(inst.group.label()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let del = Button::new(RichText::new(ic::DELETE.to_string()).family(fonts::icons()).color(m.error)).frame(false);
                        if ui.add(del).on_hover_text(t("Удалить")).clicked() {
                            action = Some((idx, 0));
                        }
                        let down = Button::new(RichText::new(ic::DOWN.to_string()).family(fonts::icons())).frame(false);
                        if ui.add_enabled(idx + 1 < n, down).on_hover_text(t("Вниз")).clicked() {
                            action = Some((idx, 1));
                        }
                        let up = Button::new(RichText::new(ic::UP.to_string()).family(fonts::icons())).frame(false);
                        if ui.add_enabled(idx > 0, up).on_hover_text(t("Вверх")).clicked() {
                            action = Some((idx, -1));
                        }
                        let label = match inst.decimals {
                            None => t("Авто"),
                            Some(d) => tv("{d} зн.", &[("d", &d.to_string())]),
                        };
                        ComboBox::from_id_salt(("dec", &inst.id)).width(84.0).selected_text(label).show_ui(ui, |ui| {
                            ui.selectable_value(&mut inst.decimals, None, t("Авто"));
                            for d in 0..=6u32 {
                                ui.selectable_value(&mut inst.decimals, Some(d), tv("{d} зн.", &[("d", &d.to_string())]));
                            }
                        })
                        .response
                        .on_hover_text(t("Знаков после запятой"));
                        let mut name = inst.display_name.clone().unwrap_or_default();
                        let hint = t(&inst.title);
                        if ui.add(TextEdit::singleline(&mut name).hint_text(hint).desired_width(ui.available_width()).margin(vec2(8.0, 6.0))).on_hover_text(t("Своё имя")).changed() {
                            inst.display_name = if name.is_empty() { None } else { Some(name) };
                        }
                    });
                });
            });
        }
        if let Some((i, dir)) = action {
            match dir {
                0 => {
                    app.cfg.instruments.remove(i);
                }
                d => {
                    let j = (i as i32 + d) as usize;
                    app.cfg.instruments.swap(i, j);
                }
            }
        }
    });

    let d = &mut app.cfg.display;
    section(ui, m, ic::TUNE, "Отображение котировок", None, |ui| {
        let dec = |ui: &mut Ui, v: &mut u32, id: &str| {
            ComboBox::from_id_salt(id).width(80.0).selected_text(v.to_string()).show_ui(ui, |ui| {
                for n in 0..=6u32 {
                    ui.selectable_value(v, n, n.to_string());
                }
            });
        };
        row(ui, m, "Знаков после запятой: акции", Some("Для инструментов с точностью «Авто»"), |ui| dec(ui, &mut d.decimals_stock, "ds"));
        row(ui, m, "Знаков после запятой: валюты", None, |ui| dec(ui, &mut d.decimals_fx, "dfx"));
        row(ui, m, "Знаков после запятой: криптовалюты", Some("Цены меньше 1 автоматически получают 4 знака"), |ui| dec(ui, &mut d.decimals_crypto, "dc"));
        row(ui, m, "Мини-график (Sparkline)", Some("Тонкая линия тренда рядом с ценой; пунктир — закрытие прошлого дня"), |ui| {
            switch(ui, m, &mut d.show_sparkline);
        });
        row(ui, m, "Период графика", Some("Для курсов ЦБ всегда ~12 последних официальных курсов"), |ui| {
            ui.add_enabled_ui(d.show_sparkline, |ui| {
                seg(ui, m, &mut d.spark_period, &str_items(&[("day", "День"), ("week", "Неделя")]));
            });
        });
        row(ui, m, "Изменение в процентах", None, |ui| {
            switch(ui, m, &mut d.show_change_pct);
        });
        row(ui, m, "Изменение в пунктах", None, |ui| {
            switch(ui, m, &mut d.show_change_abs);
        });
        row(ui, m, "Стиль изменения", None, |ui| {
            seg(ui, m, &mut d.change_style, &str_items(&[("chip", "Бейдж"), ("text", "Цветной текст")]));
        });
        row(ui, m, "Тикер под названием", None, |ui| {
            switch(ui, m, &mut d.show_ticker);
        });
        row(ui, m, "Символ валюты (₽, $)", None, |ui| {
            switch(ui, m, &mut d.show_currency);
        });
        row(ui, m, "Строка статуса", Some("Время обновления и статус бирж (торги идут / закрыта)"), |ui| {
            switch(ui, m, &mut d.show_footer);
        });
        row(ui, m, "Формат чисел", None, |ui| {
            seg(ui, m, &mut d.number_locale, &[("ru".to_string(), "1 234,56".to_string()), ("en".to_string(), "1,234.56".to_string())]);
        });
    });
}

/* ───────────────────────────── вкладка «Тема» ───────────────────────────── */

fn color_input(ui: &mut Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        let mut c = parse_hex(value).unwrap_or(Color32::GRAY);
        let mut rgb = [c.r(), c.g(), c.b()];
        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
            c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            *value = to_hex(c);
        }
        let mut text = value.clone();
        let r = ui.add(TextEdit::singleline(&mut text).desired_width(90.0).hint_text(t(label)));
        if r.changed() && parse_hex(&text).is_some() {
            *value = text.to_uppercase();
        }
        ui.label(t(label));
    });
}

fn theme_tab(ui: &mut Ui, app: &mut App, m: &M3) {
    let a = &mut app.cfg.appearance;
    section(ui, m, ic::CONTRAST, "Режим темы", None, |ui| {
        seg(ui, m, &mut a.mode, &str_items(&[("light", "Светлая"), ("dark", "Тёмная"), ("system", "Системная")]));
        caption(ui, m, "«Системная» следует за темой приложений Windows (Параметры → Персонализация → Цвета).");
    });
    section(ui, m, ic::PALETTE, "Dynamic Color", Some("Из одного исходного цвета строится вся тональная палитра Material You"), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (name, color) in SEED_PRESETS {
                let c = parse_hex(color).unwrap();
                let active = a.seed.eq_ignore_ascii_case(color);
                let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                let radius = if active { 12 } else { 22 };
                if active {
                    ui.painter().rect_stroke(r.expand(3.0), CornerRadius::same(15), Stroke::new(3.0, m.primary), egui::StrokeKind::Outside);
                }
                ui.painter().rect_filled(r, CornerRadius::same(radius), c);
                if active {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::CHECK, FontId::new(18.0, fonts::icons()), Color32::WHITE);
                }
                if resp.on_hover_text(*name).clicked() {
                    a.seed = color.to_string();
                }
            }
            ui.add_space(8.0);
            color_input(ui, "Свой цвет", &mut a.seed);
        });
        caption(ui, m, "Тональная палитра primary (0 → 100)");
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let w = r.width() / m.tones.len() as f32;
        for (i, c) in m.tones.iter().enumerate() {
            let cr = CornerRadius {
                nw: if i == 0 { 8 } else { 0 },
                sw: if i == 0 { 8 } else { 0 },
                ne: if i == m.tones.len() - 1 { 8 } else { 0 },
                se: if i == m.tones.len() - 1 { 8 } else { 0 },
            };
            ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w + 0.5, r.height())), cr, *c);
        }
        ui.horizontal_wrapped(|ui| {
            for (n, bg, fg) in [
                ("Primary", m.primary, m.on_primary),
                ("Primary container", m.primary_container, m.on_primary_container),
                ("Secondary container", m.secondary_container, m.on_secondary_container),
                ("Surface container", m.surface_container, m.on_surface),
                ("Surface highest", m.surface_container_highest, m.on_surface),
            ] {
                Frame::new().fill(bg).stroke(Stroke::new(1.0, m.outline_variant)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.label(RichText::new(n).size(12.0).color(fg));
                });
            }
        });
    });
    section(ui, m, ic::TREND, "Цвета роста и падения", None, |ui| {
        seg(ui, m, &mut a.trend, &str_items(&[("classic", "Классика"), ("pastel", "Пастель Material You"), ("mono", "Монохром"), ("custom", "Свои цвета")]));
        if a.trend == "custom" {
            ui.horizontal(|ui| {
                color_input(ui, "Рост", &mut a.up_color);
                ui.add_space(16.0);
                color_input(ui, "Падение", &mut a.down_color);
            });
        }
        ui.horizontal(|ui| {
            for (text, c) in [("▲ +1,45%", m.up), ("▼ −0,82%", m.down)] {
                Frame::new().fill(alpha(c, 0.16)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.label(bold(text, 13.0).color(c));
                });
            }
        });
    });
    section(ui, m, ic::OPACITY, "Прозрачность и стекло", Some("0% фона — видны только «парящие» цифры с тенью"), |ui| {
        slider_u32(ui, m, "Непрозрачность фона карточки", None, &mut a.bg_opacity, 0.0..=100.0, "%");
        slider_u32(ui, m, "Непрозрачность текста", None, &mut a.text_opacity, 20.0..=100.0, "%");
        slider_u32(ui, m, "Тень под текстом", Some("Читаемость на любых обоях при прозрачном фоне"), &mut a.text_shadow, 0.0..=100.0, "%");
        row(ui, m, "Стекло Windows (матовая подложка)", Some("Нативный эффект DWM: размывает рабочий стол под виджетом. Mica — только Windows 11"), |ui| {
            let items = [("none", t("Нет")), ("acrylic", "Acrylic".into()), ("blur", "Blur (Win 10)".into()), ("mica", "Mica (Win 11)".into())];
            let cur = items.iter().find(|(v, _)| *v == a.glass).map(|(_, l)| l.clone()).unwrap_or_default();
            ComboBox::from_id_salt("glass").width(170.0).selected_text(cur).show_ui(ui, |ui| {
                for (v, l) in &items {
                    ui.selectable_value(&mut a.glass, v.to_string(), l);
                }
            });
        });
        row(ui, m, "Тень карточки (elevation)", None, |ui| {
            switch(ui, m, &mut a.card_shadow);
        });
        caption(ui, m, "Без стекла Windows карточка рисуется с полупрозрачным фоном; размытие подложки даёт только «Стекло Windows».");
    });
}

/* ───────────────────────────── вкладка «Шрифты и компоновка» ───────────────────────────── */

fn weight_label(w: u32) -> &'static str {
    match w {
        300 => "300 · Light",
        400 => "400 · Regular",
        500 => "500 · Medium",
        600 => "600 · SemiBold",
        700 => "700 · Bold",
        _ => "800 · ExtraBold",
    }
}

fn typo_block(ui: &mut Ui, m: &M3, title: &str, sample: &str, size: &mut f32, weight: &mut u32, id: &str) {
    ui.horizontal(|ui| {
        ui.label(bold(t(title), 14.5));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(sample).font(FontId::new(*size, weight_family(*weight))).color(m.on_surface));
        });
    });
    ui.horizontal(|ui| {
        ComboBox::from_id_salt(id).width(170.0).selected_text(weight_label(*weight)).show_ui(ui, |ui| {
            for w in WEIGHTS {
                ui.selectable_value(weight, w, RichText::new(weight_label(w)).family(weight_family(w)));
            }
        });
        ui.add_space(12.0);
        ui.vertical(|ui| slider_row(ui, m, "Размер", None, size, 9.0..=32.0, 1.0, " px"));
    });
}

fn layout_tab(ui: &mut Ui, app: &mut App, st: &mut SettingsUi, m: &M3) {
    let ty = &mut app.cfg.typography;
    section(ui, m, ic::FONT, "Шрифт", Some("Можно ввести имя любого установленного шрифта Windows"), |ui| {
        let families = fonts::system_families();
        let q = st.font_query.get_or_insert_with(|| ty.family.clone());
        ui.horizontal(|ui| {
            let r = ui.add(TextEdit::singleline(q).hint_text(t("Семейство шрифта")).desired_width(260.0).margin(vec2(10.0, 8.0)));
            if r.changed() && fonts::has_family(q) {
                ty.family = q.clone();
            }
            ComboBox::from_id_salt("family").width(240.0).selected_text(&ty.family).height(360.0).show_ui(ui, |ui| {
                let filter = q.to_lowercase();
                let mut shown = 0;
                let current = ty.family.clone();
                let list: Vec<&String> =
                    families.iter().filter(|f| filter.is_empty() || f.to_lowercase().contains(&filter) || **f == current).collect();
                for f in list {
                    if ui.selectable_label(*f == ty.family, f).clicked() {
                        ty.family = f.clone();
                        *q = f.clone();
                    }
                    shown += 1;
                }
                if shown == 0 {
                    ui.label(t("Нет совпадений"));
                }
            });
        });
        typo_block(ui, m, "Тикеры и названия", &t("Сбербанк"), &mut ty.ticker_size, &mut ty.ticker_weight, "tw");
        typo_block(ui, m, "Цены", "285,73 ₽", &mut ty.price_size, &mut ty.price_weight, "pw");
        typo_block(ui, m, "Изменение", "+1,45%", &mut ty.change_size, &mut ty.change_weight, "cw");
    });
    let l = &mut app.cfg.layout;
    section(ui, m, ic::LAYOUT, "Компоновка", None, |ui| {
        row(ui, m, "Раскладка", None, |ui| {
            seg(ui, m, &mut l.mode, &str_items(&[("list", "Список"), ("table", "Таблица"), ("ticker", "Лента"), ("grid", "Сетка")]));
        });
        row(ui, m, "Группировка", Some("«Валюты», «Акции РФ (₽)», «Акции США ($)», «Крипто»"), |ui| {
            seg(ui, m, &mut l.grouping, &str_items(&[("none", "Без групп"), ("blocks", "Блоки"), ("tabs", "Вкладки")]));
        });
        slider_row(ui, m, "Внутренние отступы (padding)", None, &mut l.padding, 0.0..=32.0, 1.0, " px");
        slider_row(ui, m, "Расстояние между элементами (gap)", None, &mut l.gap, 0.0..=24.0, 1.0, " px");
        slider_row(ui, m, "Скругление углов (border-radius)", None, &mut l.radius, 0.0..=40.0, 1.0, " px");
        if l.mode == "grid" {
            slider_u32(ui, m, "Колонок в сетке", None, &mut l.columns, 1.0..=6.0, "");
        }
        if l.mode == "ticker" {
            row(ui, m, "Бегущая строка", Some("Выключено — статичная горизонтальная лента"), |ui| {
                switch(ui, m, &mut l.ticker_animate);
            });
            slider_row(ui, m, "Ширина ленты", None, &mut l.ticker_width, 240.0..=1920.0, 10.0, " px");
            if l.ticker_animate {
                slider_row(ui, m, "Скорость прокрутки", None, &mut l.ticker_speed, 10.0..=150.0, 1.0, " px/с");
            }
        }
    });
}

/* ───────────────────────────── вкладка «Обновление и система» ───────────────────────────── */

fn system_tab(ui: &mut Ui, app: &mut App, st: &mut SettingsUi, m: &M3) {
    section(ui, m, ic::UPDATE, "Обновление котировок", None, |ui| {
        ui.horizontal(|ui| {
            let items: Vec<(u64, String)> =
                [(15, "15 сек"), (60, "1 мин"), (300, "5 мин"), (900, "15 мин"), (3600, "1 час")].iter().map(|(v, l)| (*v, t(l))).collect();
            seg(ui, m, &mut app.cfg.update.interval_sec, &items);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Обновить сейчас")).clicked() {
                    app.refresh_now();
                    st.notify(t("Запрошено обновление"));
                }
            });
        });
        row(ui, m, "Экономия трафика в неторговое время", Some("Когда биржа закрыта, её тикеры опрашиваются не чаще раза в 30 минут"), |ui| {
            switch(ui, m, &mut app.cfg.update.save_traffic);
        });
        caption(ui, m, "Мосбиржа без подписки отдаёт данные с задержкой ~15 мин; CoinGecko кэшируется минимум на минуту из-за лимитов бесплатного API.");
        caption(ui, m, "Сертификат Мосбиржи: установите Russian Trusted Root CA в Windows, чтобы запросы шли по HTTPS; иначе используется HTTP.");
    });
    section(ui, m, ic::POWER, "Система", None, |ui| {
        row(ui, m, "Автозапуск при входе в Windows", Some("Запись в HKCU\\…\\CurrentVersion\\Run; старт тихо, без консоли, сразу в трей"), |ui| {
            let mut on = platform::autostart_enabled();
            if switch(ui, m, &mut on).changed() {
                match platform::set_autostart(on) {
                    Ok(()) => st.notify(t(if on { "Виджет будет запускаться вместе с Windows" } else { "Автозапуск выключен" })),
                    Err(e) => st.notify(tv("Не удалось изменить автозапуск: {e}", &[("e", &e)])),
                }
                app.tray_set_autostart(platform::autostart_enabled());
            }
        });
    });
    section(ui, m, ic::WINDOW, "Поведение окна", None, |ui| {
        row(ui, m, "Режим окна", Some("Полное окно — список и график; компактный — прозрачный виджет на рабочем столе"), |ui| {
            seg(ui, m, &mut app.cfg.window.mode, &str_items(&[("expanded", "Полное окно"), ("compact", "Компактный виджет")]));
        });
        row(ui, m, "Полное окно поверх всех окон", None, |ui| {
            switch(ui, m, &mut app.cfg.window.expanded_on_top);
        });
        row(ui, m, "Сворачивать в трей при закрытии", Some("Крестик прячет окно в трей; выход — из меню значка"), |ui| {
            switch(ui, m, &mut app.cfg.window.close_to_tray);
        });
        row(ui, m, "Горячая клавиша показать / скрыть", Some("Например Alt+Shift+C или Ctrl+Alt+Q; пусто — выключена"), |ui| {
            let draft = st.hotkey_draft.get_or_insert_with(|| app.cfg.window.hotkey.clone());
            let r = ui.add(TextEdit::singleline(draft).desired_width(160.0).margin(vec2(8.0, 6.0)));
            // применяем, когда ввод закончен (Enter или уход фокуса), а не на каждую букву
            if r.lost_focus() {
                app.cfg.window.hotkey = draft.trim().to_string();
                st.hotkey_draft = None;
            }
        });
        if let Some(e) = app.hotkey_error() {
            ui.label(RichText::new(tv("Горячая клавиша не задана: {e}", &[("e", e)])).size(12.0).color(m.error));
        }
        ui.label(RichText::new(t("Настройки компактного виджета")).size(12.5).family(fonts::ui_bold()).color(m.primary));
        row(ui, m, "Уровень окна", None, |ui| {
            seg(ui, m, &mut app.cfg.window.level, &str_items(&[("top", "Поверх всех окон"), ("normal", "Обычное"), ("desktop", "На рабочем столе")]));
        });
        row(ui, m, "Заблокировать позицию", Some("Клики проходят сквозь виджет. Разблокировать — здесь или в меню трея"), |ui| {
            switch(ui, m, &mut app.cfg.window.locked);
        });
        row(ui, m, "Сбросить позицию", Some("Вернуть виджет в правый верхний угол основного монитора"), |ui| {
            if ui.button(t("Сбросить")).clicked() {
                app.cfg.window.x = None;
                app.cfg.window.y = None;
                app.request_reset();
                st.notify(t("Позиция сброшена"));
            }
        });
        row(ui, m, "Режим «Призрак»", Some("В заблокированном режиме виджет становится полупрозрачным под курсором"), |ui| {
            switch(ui, m, &mut app.cfg.window.ghost);
        });
        if app.cfg.window.ghost {
            slider_u32(ui, m, "Прозрачность при наведении", None, &mut app.cfg.window.ghost_opacity, 5.0..=90.0, "%");
        }
    });
    let path = config_path();
    let sub = tv("Автосохранение: {p}", &[("p", &path.display().to_string())]);
    section(ui, m, ic::SAVE, "Настройки и список тикеров", Some(&sub), |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new(RichText::new(t("Экспорт в JSON")).color(m.on_primary)).fill(m.primary)).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("quotes-widget-config.json").save_file() {
                    match std::fs::write(&p, app.cfg.to_json()) {
                        Ok(()) => st.notify(tv("Сохранено: {p}", &[("p", &p.display().to_string())])),
                        Err(e) => st.notify(tv("Ошибка экспорта: {e}", &[("e", &e.to_string())])),
                    }
                }
            }
            if ui.button(t("Импорт из JSON")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| AppConfig::from_json(&s)) {
                        Ok(c) => {
                            app.cfg = c;
                            st.font_query = None;
                            st.notify(t("Настройки импортированы"));
                        }
                        Err(e) => st.notify(tv("Ошибка импорта: {e}", &[("e", &e)])),
                    }
                }
            }
            if ui.button(t("Открыть папку")).clicked() {
                platform::open_folder(&crate::config::data_dir());
            }
            if ui.add(Button::new(RichText::new(t("Сбросить всё")).color(m.error)).frame(false)).clicked() {
                st.confirm_reset = true;
            }
        });
        if st.confirm_reset {
            Frame::new().fill(m.surface_container_high).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.label(bold(t("Сбросить настройки?"), 16.0));
                ui.label(t("Список тикеров, тема и компоновка вернутся к значениям по умолчанию. Экспортируйте JSON, если хотите сохранить текущие."));
                ui.horizontal(|ui| {
                    if ui.add(Button::new(RichText::new(t("Сбросить")).color(m.on_primary)).fill(m.error)).clicked() {
                        let lang = app.cfg.display.language.clone();
                        app.cfg = AppConfig::default();
                        app.cfg.display.language = lang.clone();
                        app.cfg.display.number_locale = lang;
                        st.confirm_reset = false;
                        st.font_query = None;
                        st.notify(t("Настройки сброшены"));
                    }
                    if ui.button(t("Отмена")).clicked() {
                        st.confirm_reset = false;
                    }
                });
            });
        }
    });
    caption(ui, m, "Нативная версия на Rust + egui");
}
