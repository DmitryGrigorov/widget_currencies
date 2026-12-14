//! Полное окно в духе «Акций» macOS: своя панель заголовка, список слева (поиск с
//! автодополнением, мини-графики, плашки изменения, перетаскивание, контекстное меню),
//! справа — шапка тикера, периоды, интерактивный график и сетка показателей.
use crate::app::App;
use crate::chart::{self, ChartInput};
use crate::config::{Instrument, Source};
use crate::data::{self, Market, Quote, SearchHit, SearchKind, Timeframe};
use crate::fonts;
use crate::format::{self as fmt, display_name};
use crate::i18n::{t, tv};
use crate::theme::{alpha, M3};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect, ResizeDirection,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, ViewportCommand,
};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const TITLEBAR_H: f32 = 44.0;

#[derive(Default)]
struct SearchRes {
    id: u64,
    loading: usize,
    hits: Vec<(SearchKind, Vec<SearchHit>)>,
}

#[derive(Default)]
pub struct ExpandedUi {
    query: String,
    edited: Option<Instant>,
    sent: Option<String>,
    search: Arc<Mutex<SearchRes>>,
    seq: u64,
    /// Перетаскиваемая строка списка.
    drag_from: Option<usize>,
    msg: Option<(String, Instant)>,
}

impl ExpandedUi {
    pub fn notify(&mut self, m: impl Into<String>) {
        self.msg = Some((m.into(), Instant::now()));
    }
}

/// Значки Segoe Fluent Icons / MDL2 Assets.
mod ic {
    pub const CHART: char = '\u{E9D2}';
    pub const MIN: char = '\u{E921}';
    pub const MAX: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const PIN: char = '\u{E718}';
    pub const PINNED: char = '\u{E840}';
    pub const COMPACT: char = '\u{E73F}';
    pub const SETTINGS: char = '\u{E713}';
    pub const BACK: char = '\u{E72B}';
    pub const SEARCH: char = '\u{E721}';
    pub const ADD: char = '\u{E710}';
    pub const REFRESH: char = '\u{E72C}';
}

fn icon_text(c: char, size: f32) -> RichText {
    RichText::new(c.to_string()).font(FontId::new(size, fonts::icons()))
}

fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into()).size(size).family(fonts::ui_bold())
}

/* ───────────────────────────── рамка окна ───────────────────────────── */

/// Изменение размера окна без рамки: курсор на краях и BeginResize по нажатию.
pub fn resize_edges(ui: &Ui, rect: Rect, maximized: bool) {
    if maximized {
        return;
    }
    let ctx = ui.ctx();
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 6.0;
    let (l, r, t, b) = (p.x - rect.left() < m, rect.right() - p.x < m, p.y - rect.top() < m, rect.bottom() - p.y < m);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((d, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

/// Кнопка панели заголовка; возвращает true при клике.
fn title_button(ui: &mut Ui, rect: Rect, glyph: char, tip: &str, m: &M3, danger: bool, active: bool) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(("tbtn", glyph as u32)), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), if danger { Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { alpha(m.on_surface, 0.08) });
    } else if active {
        p.rect_filled(rect, CornerRadius::same(8), alpha(m.primary, 0.16));
    }
    let col = if danger && resp.hovered() { Color32::WHITE } else if active { m.primary } else { m.on_surface_variant };
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::new(13.0, fonts::icons()), col);
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(t(tip)) };
    resp.clicked()
}

pub enum TitleAction {
    None,
    Compact,
    Settings,
    Back,
    Close,
}

/// Панель заголовка полного окна.
pub fn titlebar(ui: &mut Ui, app: &mut App, rect: Rect, in_settings: bool) -> TitleAction {
    let m = app.m3().clone();
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let p = ui.painter();
    p.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, ic::CHART, FontId::new(16.0, fonts::icons()), m.primary);
    p.text(pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, "Widget Currencies", FontId::new(13.5, fonts::ui_bold()), m.on_surface);

    let bw = 40.0;
    let bh = 32.0;
    let y = rect.center().y - bh / 2.0;
    let mut x = rect.right() - 8.0 - bw;
    let mut action = TitleAction::None;
    // кнопки справа налево
    let slot = |ui: &mut Ui, x: &mut f32, g: char, tip: &str, danger: bool, active: bool| -> bool {
        let r = Rect::from_min_size(pos2(*x, y), vec2(bw, bh));
        *x -= bw + 2.0;
        title_button(ui, r, g, tip, &m, danger, active)
    };
    if slot(ui, &mut x, ic::CLOSE, "Закрыть", true, false) {
        action = TitleAction::Close;
    }
    if slot(ui, &mut x, if maximized { ic::RESTORE } else { ic::MAX }, if maximized { "Восстановить" } else { "Развернуть" }, false, false) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if slot(ui, &mut x, ic::MIN, "Свернуть", false, false) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    x -= 10.0;
    if in_settings {
        if slot(ui, &mut x, ic::BACK, "Назад к котировкам", false, true) {
            action = TitleAction::Back;
        }
    } else if slot(ui, &mut x, ic::SETTINGS, "Настройки", false, false) {
        action = TitleAction::Settings;
    }
    let on_top = app.cfg.window.expanded_on_top;
    if slot(ui, &mut x, if on_top { ic::PINNED } else { ic::PIN }, "Поверх всех окон", false, on_top) {
        app.cfg.window.expanded_on_top = !on_top;
    }
    if slot(ui, &mut x, ic::COMPACT, "Компактный виджет", false, false) {
        action = TitleAction::Compact;
    }
    if slot(ui, &mut x, ic::REFRESH, "Обновить", false, false) {
        app.refresh_now();
    }
    // пустая часть панели — перетаскивание окна, двойной клик — развернуть
    let drag_rect = Rect::from_min_max(rect.min, pos2(x + bw, rect.max.y));
    let resp = ui.interact(drag_rect, ui.scope_id().with("titlebar-drag"), Sense::click());
    if resp.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if resp.hovered() && ctx.input(|i| i.pointer.primary_pressed()) && !ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    action
}

/* ───────────────────────────── список ───────────────────────────── */

/// Поиск по всем источникам сразу, с задержкой 350 мс.
fn run_search(ui: &Ui, st: &mut ExpandedUi) {
    let q = st.query.trim().to_string();
    if !st.edited.is_some_and(|t| t.elapsed().as_millis() >= 350) {
        if st.edited.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        return;
    }
    st.edited = None;
    if st.sent.as_deref() == Some(q.as_str()) || q.is_empty() {
        return;
    }
    st.sent = Some(q.clone());
    st.seq += 1;
    let id = st.seq;
    {
        let mut s = st.search.lock().unwrap();
        *s = SearchRes { id, loading: 4, hits: vec![] };
    }
    for kind in [SearchKind::Fx, SearchKind::Moex, SearchKind::Us, SearchKind::Crypto] {
        let (state, ctx, q) = (st.search.clone(), ui.ctx().clone(), q.clone());
        data::rt().spawn(async move {
            let r = data::search(kind, &q).await.unwrap_or_default();
            let mut s = state.lock().unwrap();
            if s.id == id {
                s.loading = s.loading.saturating_sub(1);
                if !r.is_empty() {
                    s.hits.push((kind, r));
                    s.hits.sort_by_key(|(k, _)| *k as u8);
                }
            }
            ctx.request_repaint();
        });
    }
}

fn kind_label(k: SearchKind) -> String {
    t(match k {
        SearchKind::Fx => "Валюты (ЦБ РФ)",
        SearchKind::Moex => "Мосбиржа ₽",
        SearchKind::Us => "США и мир $",
        SearchKind::Crypto => "Крипто",
    })
}

/// Текст плашки по режиму: проценты, пункты или открытие/дневной диапазон.
fn badge_text(mode: &str, q: &Quote, d: u32, loc: &str) -> String {
    match mode {
        "abs" => fmt::change(q.change, d, loc),
        "range" => match (q.day_low, q.day_high) {
            (Some(lo), Some(hi)) => format!("{}–{}", fmt::number(lo, d, loc), fmt::number(hi, d, loc)),
            _ => q.open.map(|o| format!("O {}", fmt::number(o, d, loc))).unwrap_or_else(|| fmt::pct(q.change_pct, loc)),
        },
        _ => fmt::pct(q.change_pct, loc),
    }
}

fn mini_spark(p: &egui::Painter, rect: Rect, values: &[f64], color: Color32) {
    if values.len() < 2 {
        return;
    }
    let (lo, hi) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let span = if hi - lo > 0.0 { hi - lo } else { 1.0 };
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + i as f32 / (values.len() - 1) as f32 * rect.width(),
                rect.bottom() - ((v - lo) / span) as f32 * rect.height(),
            )
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.5, color)));
}

pub fn sidebar(ui: &mut Ui, app: &mut App, st: &mut ExpandedUi, rect: Rect) {
    let m = app.m3().clone();
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 8.0))), |ui| {
        // поиск
        Frame::new().fill(alpha(m.surface_container_highest, 0.9)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(10, 2)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icon_text(ic::SEARCH, 14.0).color(m.on_surface_variant));
                let r = ui.add(TextEdit::singleline(&mut st.query).hint_text(t("Поиск и добавление тикеров")).frame(egui::Frame::NONE).desired_width(f32::INFINITY).margin(vec2(4.0, 8.0)));
                if r.changed() {
                    st.edited = Some(Instant::now());
                    if st.query.trim().is_empty() {
                        st.sent = None;
                    }
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    st.query.clear();
                    st.sent = None;
                }
            });
        });
        ui.add_space(8.0);
        run_search(ui, st);
        if !st.query.trim().is_empty() {
            search_results(ui, app, st, &m);
        } else {
            watchlist(ui, app, st, &m);
        }
    });
}

fn search_results(ui: &mut Ui, app: &mut App, st: &mut ExpandedUi, m: &M3) {
    let (loading, hits) = {
        let s = st.search.lock().unwrap();
        (s.loading, s.hits.clone())
    };
    ScrollArea::vertical().id_salt("search").auto_shrink([false, false]).show(ui, |ui| {
        if loading > 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t("Поиск…")).color(m.on_surface_variant));
            });
        } else if hits.is_empty() && st.sent.is_some() {
            ui.label(RichText::new(t("Ничего не найдено")).color(m.on_surface_variant));
        }
        for (kind, list) in hits {
            ui.add_space(6.0);
            ui.label(bold(kind_label(kind).to_uppercase(), 11.0).color(m.primary));
            for h in list.into_iter().take(8) {
                let exists = app.cfg.instruments.iter().position(|x| x.key() == h.instrument.key());
                let resp = ui
                    .horizontal(|ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(36.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(bold(&h.label, 14.0)).truncate());
                            ui.add(egui::Label::new(RichText::new(&h.sub).size(12.0).color(m.on_surface_variant)).truncate());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if exists.is_some() {
                                ui.label(RichText::new("✓").color(m.primary));
                            } else {
                                ui.label(icon_text(ic::ADD, 13.0).color(m.primary));
                            }
                        });
                    })
                    .response
                    .interact(Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(resp.rect.expand(2.0), CornerRadius::same(8), alpha(m.on_surface, 0.06));
                }
                if resp.clicked() {
                    match exists {
                        Some(i) => app.cfg.detail.selected = app.cfg.instruments[i].id.clone(),
                        None => {
                            let mut inst = h.instrument.clone();
                            inst.id = crate::config::uid();
                            st.notify(tv("Добавлено: {x}", &[("x", &inst.ticker)]));
                            app.cfg.detail.selected = inst.id.clone();
                            app.cfg.instruments.push(inst);
                        }
                    }
                    st.query.clear();
                    st.sent = None;
                }
            }
        }
    });
}

fn watchlist(ui: &mut Ui, app: &mut App, st: &mut ExpandedUi, m: &M3) {
    let (quotes, _errors, status) = app.snapshot();
    let loc = app.cfg.display.number_locale.clone();
    let badge_mode = app.cfg.detail.badge.clone();
    let selected = app.selected_index();
    let n = app.cfg.instruments.len();
    let row_h = 58.0;
    let mut clicked: Option<usize> = None;
    let mut cycle_badge = false;
    let mut remove: Option<usize> = None;
    let mut tray_pin: Option<usize> = None;
    let mut drop_to: Option<(usize, usize)> = None;
    let list_rect = ui.available_rect_before_wrap();
    let footer_h = 26.0;
    ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(list_rect.min, list_rect.max - vec2(0.0, footer_h))), |ui| {
        ScrollArea::vertical().id_salt("watch").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut rows: Vec<Rect> = Vec::with_capacity(n);
            for idx in 0..n {
                let inst = app.cfg.instruments[idx].clone();
                let q = quotes.get(&inst.key());
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click_and_drag());
                rows.push(rect);
                let p = ui.painter();
                let sel = Some(idx) == selected;
                if sel {
                    p.rect_filled(rect, CornerRadius::same(12), alpha(m.secondary_container, 0.9));
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(12), alpha(m.on_surface, 0.05));
                }
                if st.drag_from == Some(idx) {
                    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.5, m.primary), egui::StrokeKind::Inside);
                }
                let fg = if sel { m.on_secondary_container } else { m.on_surface };
                let x0 = rect.left() + 10.0;
                p.text(pos2(x0, rect.top() + 10.0), Align2::LEFT_TOP, &inst.ticker, FontId::new(15.0, fonts::ui_bold()), fg);
                let name = display_name(&inst);
                let name_g = p.layout(name, FontId::proportional(12.0), alpha(fg, 0.7), rect.width() * 0.42);
                let name_g = if name_g.rows.len() > 1 {
                    p.layout_no_wrap(fmt_ellipsis(&display_name(&inst), 22), FontId::proportional(12.0), alpha(fg, 0.7))
                } else {
                    name_g
                };
                p.galley(pos2(x0, rect.top() + 32.0), name_g, fg);
                // справа: цена и плашка
                let right = rect.right() - 10.0;
                let badge_w = 78.0;
                let mut badge_rect = None;
                if let Some(q) = q {
                    let d = fmt::decimals_for(&inst, &app.cfg, Some(q.price));
                    let price = fmt::price(q.price, &q.currency, d, &loc, app.cfg.display.show_currency);
                    let pc = if q.stale { alpha(fg, 0.55) } else { fg };
                    p.text(pos2(right, rect.top() + 9.0), Align2::RIGHT_TOP, price, FontId::new(15.0, fonts::weight_family(600)), pc);
                    let color = m.trend(q.change);
                    let text = badge_text(&badge_mode, q, d, &loc);
                    let g = p.layout_no_wrap(text, FontId::new(12.5, fonts::weight_family(600)), Color32::WHITE);
                    let w = (g.size().x + 16.0).max(badge_w);
                    let br = Rect::from_min_size(pos2(right - w, rect.top() + 31.0), vec2(w, 20.0));
                    let fill = if badge_mode == "range" { alpha(m.on_surface_variant, 0.22) } else { color };
                    p.rect_filled(br, CornerRadius::same(6), fill);
                    let tc = if badge_mode == "range" { fg } else if m.dark { Color32::BLACK } else { Color32::WHITE };
                    p.galley_with_override_text_color(pos2(br.right() - 8.0 - g.size().x, br.center().y - g.size().y / 2.0), g, tc);
                    badge_rect = Some(br);
                    // мини-график 1D
                    if let Some(sp) = q.spark.as_ref() {
                        let sr = Rect::from_min_max(pos2(rect.left() + rect.width() * 0.47, rect.top() + 14.0), pos2(right - badge_w - 14.0, rect.bottom() - 14.0));
                        if sr.width() > 24.0 {
                            mini_spark(p, sr, sp, color);
                        }
                    }
                } else {
                    p.text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, "…", FontId::proportional(15.0), alpha(fg, 0.6));
                }
                // плашка поверх строки: клик меняет режим для всего списка
                if let Some(br) = badge_rect {
                    let b = ui.interact(br, ui.scope_id().with(("badge", idx)), Sense::click());
                    if b.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if b.on_hover_text(t("Клик — проценты / пункты / дневной диапазон")).clicked() {
                        cycle_badge = true;
                    }
                }
                if resp.clicked() {
                    clicked = Some(idx);
                }
                if resp.drag_started() {
                    st.drag_from = Some(idx);
                }
                resp.context_menu(|ui| {
                    if ui.button(t("Показывать в подсказке трея")).clicked() {
                        tray_pin = Some(idx);
                        ui.close();
                    }
                    if ui.button(t("Удалить")).clicked() {
                        remove = Some(idx);
                        ui.close();
                    }
                });
            }
            // перетаскивание: линия вставки и перенос по отпусканию
            if let Some(from) = st.drag_from {
                if let Some(py) = ui.ctx().input(|i| i.pointer.hover_pos()).map(|p| p.y) {
                    let target = rows.iter().position(|r| py < r.center().y).unwrap_or(rows.len());
                    let y = if target < rows.len() { rows[target].top() - 1.0 } else { rows.last().map(|r| r.bottom() + 1.0).unwrap_or(0.0) };
                    if let Some(r0) = rows.first() {
                        ui.painter().hline(r0.left()..=r0.right(), y, Stroke::new(2.0, m.primary));
                    }
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if ui.ctx().input(|i| i.pointer.any_released()) {
                        drop_to = Some((from, target));
                    }
                }
                if !ui.ctx().input(|i| i.pointer.any_down()) && drop_to.is_none() {
                    st.drag_from = None;
                }
            }
            if n == 0 {
                ui.label(RichText::new(t("Список пуст — найдите тикер выше.")).color(m.on_surface_variant));
            }
        });
    });
    // строка статуса
    let fr = Rect::from_min_max(pos2(list_rect.left(), list_rect.bottom() - footer_h + 4.0), list_rect.max);
    let dot = if status.offline { Some(m.error) } else if status.failed > 0 { Some(Color32::from_rgb(0xF5, 0x9E, 0x0B)) } else { None };
    let text = if status.offline {
        t("нет сети")
    } else if status.loading {
        t("загрузка…")
    } else if let Some(l) = status.last_run {
        tv("обновлено {t}", &[("t", &fmt::clock(l))])
    } else {
        t("загрузка…")
    };
    let p = ui.painter();
    // точка только при отклонениях: часть данных устарела или нет сети
    let tx = match dot {
        Some(c) => {
            p.circle_filled(pos2(fr.left() + 6.0, fr.center().y), 3.5, c);
            fr.left() + 16.0
        }
        None => fr.left() + 4.0,
    };
    p.text(pos2(tx, fr.center().y), Align2::LEFT_CENTER, text, FontId::proportional(11.5), m.on_surface_variant);

    if cycle_badge {
        app.cfg.detail.badge = match app.cfg.detail.badge.as_str() {
            "pct" => "abs",
            "abs" => "range",
            _ => "pct",
        }
        .into();
    }
    if let Some(i) = clicked {
        app.cfg.detail.selected = app.cfg.instruments[i].id.clone();
    }
    if let Some(i) = tray_pin {
        app.cfg.detail.tray_ticker = app.cfg.instruments[i].id.clone();
    }
    if let Some(i) = remove {
        let inst = app.cfg.instruments.remove(i);
        app.charts.forget(&inst.key());
        st.notify(tv("Удалено: {x}", &[("x", &inst.ticker)]));
    }
    if let Some((from, to)) = drop_to {
        st.drag_from = None;
        if from < n && to != from && to != from + 1 {
            let item = app.cfg.instruments.remove(from);
            let to = if to > from { to - 1 } else { to };
            app.cfg.instruments.insert(to.min(app.cfg.instruments.len()), item);
        }
    }
}

fn fmt_ellipsis(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max - 1).collect::<String>()) }
}

/* ───────────────────────────── детали ───────────────────────────── */

fn market_label(q: &Quote, inst: &Instrument) -> (String, Color32, bool) {
    // (текст, цвет точки по умолчанию — заполняется в вызывающем коде, «открыт ли рынок»)
    match (inst.source, q.market) {
        (Source::Cbr, _) => (t("Официальный курс ЦБ"), Color32::TRANSPARENT, false),
        (_, Market::Open) => (t("Торги идут"), Color32::TRANSPARENT, true),
        (_, Market::Pre) => (t("Премаркет"), Color32::TRANSPARENT, false),
        (_, Market::Post) => (t("Постмаркет"), Color32::TRANSPARENT, false),
        (_, Market::Closed) => (t("Рынок закрыт"), Color32::TRANSPARENT, false),
        (_, Market::Na) => (String::new(), Color32::TRANSPARENT, false),
    }
}

fn period_word(tf: Timeframe) -> String {
    match tf {
        Timeframe::D1 => t("сегодня"),
        Timeframe::Ytd => t("с начала года"),
        other => tv("за {p}", &[("p", other.label())]),
    }
}

pub fn detail(ui: &mut Ui, app: &mut App, rect: Rect) {
    let m = app.m3().clone();
    let Some(idx) = app.selected_index() else {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, t("Добавьте тикер через поиск слева"), FontId::proportional(15.0), m.on_surface_variant);
        return;
    };
    let inst = app.cfg.instruments[idx].clone();
    let (quotes, errors, _status) = app.snapshot();
    let q = quotes.get(&inst.key()).cloned();
    let tf = match app.cfg.detail.timeframe.as_str() {
        "1W" => Timeframe::W1,
        "1M" => Timeframe::M1,
        "3M" => Timeframe::M3,
        "6M" => Timeframe::M6,
        "YTD" => Timeframe::Ytd,
        "1Y" => Timeframe::Y1,
        "5Y" => Timeframe::Y5,
        _ => Timeframe::D1,
    };
    let ctx = ui.ctx().clone();
    let entry = app.charts.get(&inst, tf, &ctx);
    // для 52W и дневного диапазона, если источник их не отдаёт
    let year = app.charts.get(&inst, Timeframe::Y1, &ctx);
    let day = if tf == Timeframe::D1 { entry.clone() } else { app.charts.get(&inst, Timeframe::D1, &ctx) };
    let loc = app.cfg.display.number_locale.clone();
    let mixed = inst.source == Source::Cbr && entry.series.as_ref().is_some_and(|s| s.source.contains("MOEX") || s.source.starts_with("Мосбиржа"));
    let cur = q.as_ref().map(|q| q.currency.clone()).or(entry.series.as_ref().map(|s| s.currency.clone())).unwrap_or_default();
    let price_ref = q.as_ref().map(|q| q.price).or(entry.series.as_ref().and_then(|s| s.last()));
    let d = fmt::decimals_for(&inst, &app.cfg, price_ref);
    let show_cur = app.cfg.display.show_currency;
    let fprice = |v: f64| fmt::price(v, &cur, d, &loc, show_cur);

    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(24.0, 12.0))), |ui| {
        let area = ui.max_rect();
        // ── шапка
        let p = ui.painter().clone();
        let mut y = area.top();
        p.text(pos2(area.left(), y), Align2::LEFT_TOP, &inst.ticker, FontId::new(28.0, fonts::ui_bold()), m.on_surface);
        let tg = p.layout_no_wrap(inst.ticker.clone(), FontId::new(28.0, fonts::ui_bold()), m.on_surface);
        let name = display_name(&inst);
        p.text(pos2(area.left() + tg.size().x + 12.0, y + 8.0), Align2::LEFT_TOP, &name, FontId::proportional(15.0), m.on_surface_variant);
        y += tg.size().y + 2.0;
        let src_name = entry.series.as_ref().map(|s| t(&s.source)).filter(|s| !s.is_empty()).unwrap_or_else(|| t(inst.source.label()));
        let exch = q.as_ref().and_then(|q| q.exchange.clone()).unwrap_or_else(|| t(inst.source.label()));
        p.text(pos2(area.left(), y), Align2::LEFT_TOP, format!("{exch} · {cur}"), FontId::proportional(12.0), m.on_surface_variant);
        y += 24.0;

        // цена: текущая или под курсором (подставляется после отрисовки графика — см. ниже)
        let header_price_y = y;
        y += 70.0;

        // ── периоды
        let tfw = 52.0;
        let mut tx = area.left();
        for t_ in Timeframe::ALL {
            let r = Rect::from_min_size(pos2(tx, y), vec2(tfw, 28.0));
            let resp = ui.interact(r, ui.scope_id().with(("tf", t_.label())), Sense::click());
            let on = t_ == tf;
            if on {
                p.rect_filled(r, CornerRadius::same(8), m.secondary_container);
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(8), alpha(m.on_surface, 0.06));
            }
            p.text(r.center(), Align2::CENTER_CENTER, t_.label(), FontId::new(12.5, if on { fonts::ui_bold() } else { egui::FontFamily::Proportional }), if on { m.on_secondary_container } else { m.on_surface_variant });
            if resp.clicked() {
                app.cfg.detail.timeframe = t_.label().into();
            }
            tx += tfw + 4.0;
        }
        let gesture_hint = t("Выделите отрезок мышью или отметьте две точки — Esc сбрасывает");
        p.text(pos2(area.right(), y + 14.0), Align2::RIGHT_CENTER, gesture_hint, FontId::proportional(11.5), alpha(m.on_surface_variant, 0.8));
        if entry.loading {
            let sr = Rect::from_min_size(pos2(tx + 8.0, y + 6.0), vec2(16.0, 16.0));
            ui.put(sr, egui::Spinner::new().size(14.0).color(m.on_surface_variant));
        }
        y += 40.0;

        // ── график
        let metrics_h = 176.0;
        let chart_rect = Rect::from_min_max(pos2(area.left(), y), pos2(area.right(), (area.bottom() - metrics_h - 12.0).max(y + 140.0)));
        let mut scrub = None;
        let mut range = None;
        let mut anchor = None;
        let series_adj: Option<data::Series> = entry.series.clone().map(|mut s| {
            if tf == Timeframe::D1 && !mixed {
                if let Some(pc) = q.as_ref().and_then(|q| q.prev_close) {
                    s.prev_close = Some(pc);
                }
            }
            s
        });
        match &series_adj {
            Some(s) if s.points.len() >= 2 => {
                let anim_key = format!("{}|{}", inst.key(), tf.label());
                // к биржевой линии не дорисовываем официальный курс ЦБ — получится ложный скачок
                let last_price = if mixed { None } else { q.as_ref().map(|q| q.price) };
                let inp = ChartInput { series: s, tf, last_price, format: &fprice, anim_key };
                let out = chart::chart(ui, chart_rect, &m, &inp);
                scrub = out.hover;
                range = out.range;
                anchor = out.anchor;
            }
            _ => {
                let msg = if entry.loading || entry.series.is_none() && entry.error.is_none() {
                    t("загрузка графика…")
                } else {
                    entry.error.clone().unwrap_or_else(|| t("нет данных за период"))
                };
                p.text(chart_rect.center(), Align2::CENTER_CENTER, msg, FontId::proportional(13.0), m.on_surface_variant);
            }
        }

        if mixed {
            p.text(
                pos2(chart_rect.right() - 64.0, chart_rect.top() - 6.0),
                Align2::RIGHT_BOTTOM,
                t("График — биржевой курс Мосбиржи"),
                FontId::proportional(11.5),
                m.on_surface_variant,
            );
        }
        // ── шапка с ценой: обычная или точка под курсором
        let series = series_adj.clone().unwrap_or_default();
        let base = series.baseline(tf).or(q.as_ref().and_then(|q| q.prev_close));
        let last = if mixed { series.last() } else { q.as_ref().map(|q| q.price).or(series.last()) };
        let head_price = if mixed { q.as_ref().map(|q| q.price).or(last) } else { last };
        let (show_price, sub) = match (range, scrub, head_price) {
            (Some((a, b)), _, _) => (Some(b.1), Some(format!("{} → {}", chart::label_scrub(a.0, tf), chart::label_scrub(b.0, tf)))),
            (None, Some((ts, v)), _) => (Some(v), Some(chart::label_scrub(ts, tf))),
            (None, None, l) => (l, anchor.map(|a: chart::Scrub| tv("от {t} — отметьте вторую точку", &[("t", &chart::label_scrub(a.0, tf))]))),
        };
        if let Some(pv) = show_price {
            p.text(pos2(area.left(), header_price_y), Align2::LEFT_TOP, fprice(pv), FontId::new(34.0, fonts::weight_family(600)), m.on_surface);
            // изменение за период (для 1D — относительно закрытия прошлого дня)
            let (ch, pct) = match (tf, base, &q) {
                _ if range.is_some() => {
                    let (a, b) = range.unwrap();
                    (b.1 - a.1, data::pct_of(b.1 - a.1, a.1))
                }
                (Timeframe::D1, _, Some(qq)) if scrub.is_none() && !mixed => (qq.change, qq.change_pct),
                (_, _, Some(qq)) if scrub.is_none() && mixed => (qq.change, qq.change_pct),
                (_, Some(b), _) => (pv - b, data::pct_of(pv - b, b)),
                _ => (0.0, 0.0),
            };
            let color = m.trend(ch);
            let line = format!("{} ({})", fmt::change(ch, d, &loc), fmt::pct(pct, &loc));
            let g = p.layout_no_wrap(line, FontId::new(15.0, fonts::weight_family(600)), color);
            let gy = header_price_y + 46.0;
            let gw = g.size().x;
            p.galley(pos2(area.left(), gy), g, color);
            let extra = sub.unwrap_or_else(|| period_word(tf));
            p.text(pos2(area.left() + gw + 10.0, gy + 1.0), Align2::LEFT_TOP, extra, FontId::proportional(13.0), m.on_surface_variant);
        }
        // статус рынка справа
        if let Some(qq) = &q {
            let (label, _, open) = market_label(qq, &inst);
            let col = if open { m.up } else { m.outline };
            let updated = tv("обновлено {t}", &[("t", &fmt::clock(qq.updated_at))]);
            let rx = area.right();
            p.text(pos2(rx, header_price_y + 8.0), Align2::RIGHT_TOP, &label, FontId::new(13.0, fonts::ui_bold()), m.on_surface);
            let lg = p.layout_no_wrap(label.clone(), FontId::new(13.0, fonts::ui_bold()), m.on_surface);
            if !label.is_empty() {
                p.circle_filled(pos2(rx - lg.size().x - 10.0, header_price_y + 8.0 + lg.size().y / 2.0), 4.0, col);
            }
            p.text(pos2(rx, header_price_y + 30.0), Align2::RIGHT_TOP, updated, FontId::proportional(12.0), m.on_surface_variant);
            if qq.stale {
                p.text(pos2(rx, header_price_y + 48.0), Align2::RIGHT_TOP, tv("данные на {t}", &[("t", &fmt::clock(qq.fetched_at))]), FontId::proportional(12.0), Color32::from_rgb(0xF5, 0x9E, 0x0B));
            }
        } else if let Some(e) = errors.get(&inst.key()) {
            p.text(pos2(area.right(), header_price_y + 8.0), Align2::RIGHT_TOP, e, FontId::proportional(12.0), m.error);
        }

        // ── показатели 3×2
        let grid = Rect::from_min_max(pos2(area.left(), chart_rect.bottom() + 12.0), area.max);
        let day_s = day.series.clone().unwrap_or_default();
        let open = q.as_ref().and_then(|q| q.open).or(day_s.points.first().map(|p| p.1));
        let prev = if mixed { day_s.prev_close.or(q.as_ref().and_then(|q| q.prev_close)) } else { q.as_ref().and_then(|q| q.prev_close).or(day_s.prev_close) };
        let (dlo, dhi) = match q.as_ref().and_then(|q| q.day_low.zip(q.day_high)) {
            Some(r) => (Some(r.0), Some(r.1)),
            None => day_s.min_max().map(|(a, b)| (Some(a), Some(b))).unwrap_or((None, None)),
        };
        let w52 = q.as_ref().and_then(|q| q.w52_low.zip(q.w52_high)).or_else(|| {
            year.series.as_ref().and_then(|s| s.min_max()).map(|(a, b)| {
                let px = last.unwrap_or(a);
                (a.min(px), b.max(px))
            })
        });
        // диапазон за выбранный период; на 1D рядом уже есть дневной — там показываем год
        let (span_title, span) = if tf == Timeframe::D1 {
            (t("Диапазон за год"), w52)
        } else {
            let title = t(match tf {
                Timeframe::W1 => "Диапазон за неделю",
                Timeframe::M1 => "Диапазон за месяц",
                Timeframe::M3 => "Диапазон за 3 месяца",
                Timeframe::M6 => "Диапазон за 6 месяцев",
                Timeframe::Ytd => "Диапазон с начала года",
                Timeframe::Y1 => "Диапазон за год",
                _ => "Диапазон за 5 лет",
            });
            let mm = series.min_max().map(|(a, b)| {
                let px = last.unwrap_or(a);
                (a.min(px), b.max(px))
            });
            (title, mm)
        };
        let dash = "—".to_string();
        let fopt = |v: Option<f64>| v.map(|x| fmt::price(x, &cur, d, &loc, false)).unwrap_or_else(|| dash.clone());
        let period_change = match range {
            Some((a, b)) => format!("{} · {}", fmt::pct(data::pct_of(b.1 - a.1, a.1), &loc), fmt::change(b.1 - a.1, d, &loc)),
            None => match (base, last) {
            (Some(b), Some(l)) => format!("{} · {}", fmt::pct(data::pct_of(l - b, b), &loc), fmt::change(l - b, d, &loc)),
            _ => dash.clone(),
            },
        };
        let pc_color = match range {
            Some((a, b)) => m.trend(b.1 - a.1),
            None => match (base, last) {
            (Some(b), Some(l)) => m.trend(l - b),
            _ => m.on_surface,
            },
        };
        let cells: [(String, String, Color32); 6] = [
            (t("Открытие"), fopt(open), m.on_surface),
            (t("Пред. закрытие"), fopt(prev), m.on_surface),
            (t("Дневной диапазон"), match (dlo, dhi) {
                (Some(a), Some(b)) => format!("{} – {}", fmt::number(a, d, &loc), fmt::number(b, d, &loc)),
                _ => dash.clone(),
            }, m.on_surface),
            // значение рисуется шкалой с подписями (ниже)
            (span_title, if span.is_some() { String::new() } else { dash.clone() }, m.on_surface),
            (if range.is_some() { t("Изменение за отрезок") } else { tv("Изменение {p}", &[("p", tf.label())]) }, period_change, pc_color),
            (t("Валюта · источник"), format!("{cur} · {src_name}"), m.on_surface),
        ];
        let cw = (grid.width() - 2.0 * 10.0) / 3.0;
        let ch = (grid.height() - 10.0) / 2.0;
        for (i, (label, value, col)) in cells.iter().enumerate() {
            let (cx, cy) = ((i % 3) as f32, (i / 3) as f32);
            let r = Rect::from_min_size(pos2(grid.left() + cx * (cw + 10.0), grid.top() + cy * (ch + 10.0)), vec2(cw, ch));
            p.hline(r.x_range(), r.top(), Stroke::new(1.0, alpha(m.outline_variant, 0.55)));
            p.text(r.min + vec2(0.0, 12.0), Align2::LEFT_TOP, label, FontId::proportional(12.0), m.on_surface_variant);
            let vg = p.layout_no_wrap(value.clone(), FontId::new(15.5, fonts::weight_family(600)), *col);
            let vg = if vg.size().x > r.width() - 8.0 {
                p.layout_no_wrap(value.clone(), FontId::new(13.0, fonts::weight_family(600)), *col)
            } else {
                vg
            };
            p.galley(r.min + vec2(0.0, 32.0), vg, *col);
            // шкала диапазона: минимум слева, максимум справа, точка — текущая цена
            if i == 3 {
                if let (Some((lo, hi)), Some(px)) = (span, last) {
                    let small = FontId::proportional(11.5);
                    let bar = Rect::from_min_size(pos2(r.left(), r.top() + 52.0), vec2(r.width() - 12.0, 4.0));
                    p.rect_filled(bar, CornerRadius::same(2), alpha(m.on_surface_variant, 0.25));
                    let k = if hi > lo { ((px - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 } else { 0.5 };
                    let dot_x = bar.left() + bar.width() * k;
                    let fill = Rect::from_min_max(bar.min, pos2(dot_x, bar.bottom()));
                    p.rect_filled(fill, CornerRadius::same(2), alpha(m.primary, 0.6));
                    p.circle_filled(pos2(dot_x, bar.center().y), 5.0, m.primary);
                    // «цена …» над точкой, не выходя за края ячейки
                    let pg = p.layout_no_wrap(tv("цена {v}", &[("v", &fmt::number(px, d, &loc))]), FontId::new(12.0, fonts::weight_family(600)), m.on_surface);
                    let px_x = (dot_x - pg.size().x / 2.0).min(bar.right() - pg.size().x).max(bar.left());
                    p.galley(pos2(px_x, bar.top() - 6.0 - pg.size().y), pg, m.on_surface);
                    p.text(pos2(bar.left(), bar.bottom() + 6.0), Align2::LEFT_TOP, tv("мин {v}", &[("v", &fmt::number(lo, d, &loc))]), small.clone(), m.on_surface_variant);
                    p.text(pos2(bar.right(), bar.bottom() + 6.0), Align2::RIGHT_TOP, tv("макс {v}", &[("v", &fmt::number(hi, d, &loc))]), small, m.on_surface_variant);
                }
            }
        }
    });
}

/// Всплывающее сообщение внизу окна.
pub fn snackbar(ui: &Ui, st: &mut ExpandedUi, m: &M3) {
    let Some((text, at)) = st.msg.clone() else { return };
    if at.elapsed().as_secs_f32() > 2.6 {
        st.msg = None;
        return;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    egui::Area::new(ui.scope_id().with("exp-snackbar")).anchor(Align2::LEFT_BOTTOM, vec2(20.0, -20.0)).show(ui.ctx(), |ui| {
        Frame::new().fill(m.inverse_surface).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
            ui.label(RichText::new(text).color(m.inverse_on_surface));
        });
    });
}
