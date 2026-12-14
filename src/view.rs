//! Отрисовка виджета: из конфига и котировок строит «сцену» — набор фигур epaint с
//! координатами от (0,0) и размер карточки. Сцену рисуют и окно виджета, и Live Preview
//! в настройках (там она уменьшается через TSTransform).
use crate::config::{AppConfig, Group, Instrument, Source, GROUP_ORDER};
use crate::fonts::weight_family;
use crate::format::{self as fmt, display_name};
use crate::i18n::{t, tv};
use crate::data::{Market, Quote, QuoteMap};
use crate::theme::{alpha, M3};
use egui::epaint::{Mesh, PathStroke, RectShape, Shadow, Vertex, WHITE_UV};
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub loading: bool,
    pub last_run: Option<i64>,
    /// Сколько инструментов сейчас без свежих данных.
    pub failed: usize,
    pub offline: bool,
}

pub struct Input<'a> {
    pub cfg: &'a AppConfig,
    pub m3: &'a M3,
    pub quotes: &'a QuoteMap,
    pub errors: &'a HashMap<String, String>,
    pub status: &'a Status,
    /// Выбранная вкладка в режиме группировки «Вкладки».
    pub tab: Option<Group>,
    /// Под окном нативное стекло Windows — фон карточки не рисуем.
    pub glass: bool,
    /// Время в секундах — для бегущей строки.
    pub time: f64,
}

pub struct Scene {
    pub shapes: Vec<Shape>,
    /// Содержимое бегущей строки и область, по которой его нужно обрезать.
    pub clipped: Vec<Shape>,
    pub clip: Option<Rect>,
    pub size: Vec2,
    /// Области вкладок групп — для кликов в окне виджета.
    pub tabs: Vec<(Rect, Group)>,
    /// Нужна ли анимация (бегущая строка).
    pub animating: bool,
}

impl Scene {
    /// Переносит сцену в точку `offset` с масштабом `scale`.
    pub fn place(&self, offset: Vec2, scale: f32) -> (Vec<Shape>, Vec<Shape>, Option<Rect>) {
        let tr = egui::emath::TSTransform::new(offset, scale);
        let map = |v: &Vec<Shape>| {
            v.iter()
                .cloned()
                .map(|mut s| {
                    s.transform(tr);
                    s
                })
                .collect::<Vec<_>>()
        };
        (map(&self.shapes), map(&self.clipped), self.clip.map(|r| tr * r))
    }
}

struct RowData<'a> {
    inst: &'a Instrument,
    q: Option<&'a Quote>,
    err: Option<&'a String>,
    d: u32,
}

/// Контекст отрисовки: размеры, цвета, тени.
struct Ctx<'a> {
    egui: &'a egui::Context,
    cfg: &'a AppConfig,
    m: &'a M3,
    loc: String,
    bg: f32,
    /// 0..1 — сила тени под текстом.
    shadow_k: f32,
    shadow_rgb: Color32,
    text_alpha: f32,
}

impl<'a> Ctx<'a> {
    fn galley(&self, text: impl Into<String>, size: f32, weight: u32) -> Arc<Galley> {
        let font = FontId::new(size, weight_family(weight));
        self.egui.fonts_mut(|f| f.layout_no_wrap(text.into(), font, Color32::WHITE))
    }

    fn col(&self, c: Color32) -> Color32 {
        alpha(c, c.a() as f32 / 255.0 * self.text_alpha)
    }

    /// Текст с мягкой тенью — читается на любых обоях даже без фона.
    fn text(&self, out: &mut Vec<Shape>, pos: Pos2, g: &Arc<Galley>, color: Color32) {
        if self.shadow_k > 0.0 {
            let sc = alpha(self.shadow_rgb, 0.85 * self.shadow_k * self.text_alpha);
            out.push(Shape::galley_with_override_text_color(pos + vec2(0.0, 1.0), g.clone(), sc));
            let halo = alpha(self.shadow_rgb, 0.35 * self.shadow_k * self.text_alpha);
            for d in [vec2(-0.6, 0.0), vec2(0.6, 0.0), vec2(0.0, -0.6)] {
                out.push(Shape::galley_with_override_text_color(pos + d, g.clone(), halo));
            }
        }
        out.push(Shape::galley_with_override_text_color(pos, g.clone(), self.col(color)));
    }

    fn trend(&self, v: f64) -> Color32 {
        self.m.trend(v)
    }
}

/* ───────────────────────────── ячейки ───────────────────────────── */

struct Cell {
    shapes: Vec<Shape>,
    size: Vec2,
}

impl Cell {
    fn empty() -> Self {
        Cell { shapes: vec![], size: Vec2::ZERO }
    }
    fn at(&self, p: Pos2) -> Vec<Shape> {
        self.shapes
            .iter()
            .cloned()
            .map(|mut s| {
                s.translate(p.to_vec2());
                s
            })
            .collect()
    }
}

fn name_cell(c: &Ctx, r: &RowData, compact: bool) -> Cell {
    let t = &c.cfg.typography;
    let mut shapes = vec![];
    let name = display_name(r.inst);
    let g = c.galley(ellipsize(&name, 30), t.ticker_size, t.ticker_weight);
    c.text(&mut shapes, Pos2::ZERO, &g, c.m.on_surface);
    let mut size = g.size();
    let show_ticker = c.cfg.display.show_ticker && !compact && name != r.inst.ticker;
    if show_ticker || (!compact && r.q.is_some_and(|q| q.stale)) {
        let mut sub = if show_ticker { r.inst.ticker.clone() } else { String::new() };
        if r.q.is_some_and(|q| q.stale) {
            sub.push_str(&t_stale());
        }
        let g2 = c.galley(sub, (t.ticker_size * 0.78).round(), 400);
        c.text(&mut shapes, pos2(0.0, size.y), &g2, c.m.on_surface_variant);
        size = vec2(size.x.max(g2.size().x), size.y + g2.size().y);
    }
    Cell { shapes, size }
}

fn t_stale() -> String {
    t(" · устарело")
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}

fn price_text(c: &Ctx, r: &RowData) -> String {
    match r.q {
        Some(q) => fmt::price(q.price, &q.currency, r.d, &c.loc, c.cfg.display.show_currency),
        None if r.err.is_some() => "—".into(),
        None => "…".into(),
    }
}

fn price_cell(c: &Ctx, r: &RowData, scale: f32) -> Cell {
    let t = &c.cfg.typography;
    let g = c.galley(price_text(c, r), (t.price_size * scale).round(), t.price_weight);
    let mut shapes = vec![];
    let color = if r.q.is_some_and(|q| q.stale) { alpha(c.m.on_surface, 0.6) } else { c.m.on_surface };
    c.text(&mut shapes, Pos2::ZERO, &g, color);
    Cell { shapes, size: g.size() }
}

fn change_label(c: &Ctx, r: &RowData) -> Option<(String, f64)> {
    let q = r.q?;
    let d = &c.cfg.display;
    if !d.show_change_pct && !d.show_change_abs {
        return None;
    }
    let abs = d.show_change_abs.then(|| fmt::change(q.change, r.d, &c.loc));
    let pct = d.show_change_pct.then(|| fmt::pct(q.change_pct, &c.loc));
    let label = match (abs, pct) {
        (Some(a), Some(p)) => format!("{a}  {p}"),
        (Some(a), None) => a,
        (None, Some(p)) => p,
        _ => return None,
    };
    Some((label, q.change))
}

fn change_cell(c: &Ctx, r: &RowData, force_text: bool) -> Cell {
    let Some((label, v)) = change_label(c, r) else { return Cell::empty() };
    let t = &c.cfg.typography;
    let color = c.trend(v);
    let arrow = if v > 0.0 { "▲" } else if v < 0.0 { "▼" } else { "" };
    let ga = c.galley(arrow, (t.change_size * 0.7).round().max(7.0), 400);
    let gl = c.galley(label, t.change_size, t.change_weight);
    let aw = if arrow.is_empty() { 0.0 } else { ga.size().x + 3.0 };
    let h = gl.size().y;
    let mut shapes = vec![];
    if force_text || c.cfg.display.change_style == "text" {
        if !arrow.is_empty() {
            c.text(&mut shapes, pos2(0.0, (h - ga.size().y) / 2.0), &ga, color);
        }
        c.text(&mut shapes, pos2(aw, 0.0), &gl, color);
        return Cell { shapes, size: vec2(aw + gl.size().x, h) };
    }
    // Плашка-«чип» в стиле M3: тональный фон цвета тренда
    let pad = vec2(7.0, 2.0);
    let size = vec2(aw + gl.size().x + pad.x * 2.0, h + pad.y * 2.0);
    let fill = alpha(color, (if c.m.dark { 0.18 } else { 0.14 }) * c.text_alpha);
    shapes.push(Shape::Rect(RectShape::filled(Rect::from_min_size(Pos2::ZERO, size), CornerRadius::same(255), fill)));
    if !arrow.is_empty() {
        shapes.push(Shape::galley_with_override_text_color(
            pos2(pad.x, pad.y + (h - ga.size().y) / 2.0),
            ga,
            c.col(color),
        ));
    }
    shapes.push(Shape::galley_with_override_text_color(pos2(pad.x + aw, pad.y), gl, c.col(color)));
    Cell { shapes, size }
}

/// Тонкая линия тренда: заливка-градиент, пунктир закрытия прошлого дня и точка на конце.
fn sparkline(c: &Ctx, r: &RowData, w: f32, h: f32) -> Cell {
    let mut shapes = vec![];
    let size = vec2(w, h);
    let Some(q) = r.q else { return Cell { shapes, size } };
    let Some(values) = q.spark.as_ref().filter(|v| v.len() >= 2) else { return Cell { shapes, size } };
    let color = c.col(c.trend(q.change));
    let baseline = (c.cfg.display.spark_period == "day" && r.inst.source != Source::Cbr).then(|| q.price - q.change);
    let mut min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let mut max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut base_ok = false;
    if let Some(b) = baseline {
        // пунктир показываем, только если он не сплющит саму линию
        let span0 = if max - min > 0.0 { max - min } else { (max.abs() * 0.001).max(1e-9) };
        if b > min - span0 && b < max + span0 {
            min = min.min(b);
            max = max.max(b);
            base_ok = true;
        }
    }
    let span = if max - min > 0.0 { max - min } else { 1.0 };
    let sw = 1.5;
    let x = |i: usize| i as f32 / (values.len() - 1) as f32 * w;
    let y = |v: f64| sw + (1.0 - ((v - min) / span) as f32) * (h - sw * 2.0);
    let pts: Vec<Pos2> = values.iter().enumerate().map(|(i, v)| pos2(x(i), y(*v))).collect();

    if c.bg > 0.15 {
        // заливка под линией: сверху 28 % цвета, к низу — прозрачно
        let mut mesh = Mesh::default();
        let top = alpha(color, 0.28 * color.a() as f32 / 255.0);
        let bottom = alpha(color, 0.0);
        for (i, p) in pts.iter().enumerate() {
            let t_ = 1.0 - (p.y / h).clamp(0.0, 1.0);
            let col = lerp_color(bottom, top, t_);
            mesh.vertices.push(Vertex { pos: *p, uv: WHITE_UV, color: col });
            mesh.vertices.push(Vertex { pos: pos2(p.x, h), uv: WHITE_UV, color: bottom });
            if i > 0 {
                let k = (i * 2) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        shapes.push(Shape::mesh(mesh));
    }
    if base_ok {
        let by = y(baseline.unwrap());
        shapes.extend(Shape::dashed_line(&[pos2(0.0, by), pos2(w, by)], Stroke::new(1.0, alpha(color, 0.45)), 2.0, 3.0));
    }
    if c.shadow_k > 0.0 {
        let sh: Vec<Pos2> = pts.iter().map(|p| *p + vec2(0.0, 1.0)).collect();
        shapes.insert(0, Shape::line(sh, PathStroke::new(sw, alpha(c.shadow_rgb, 0.6 * c.shadow_k))));
    }
    let last = *pts.last().unwrap();
    shapes.push(Shape::line(pts, PathStroke::new(sw, color)));
    shapes.push(Shape::circle_filled(last, sw + 0.6, color));
    Cell { shapes, size }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

fn section_title(c: &Ctx, title: &str) -> Arc<Galley> {
    c.galley(title.to_uppercase(), 10.5, 600)
}

/* ───────────────────────────── раскладки ───────────────────────────── */

struct Section<'a> {
    title: Option<String>,
    rows: Vec<RowData<'a>>,
}

fn list_layout(c: &Ctx, sections: &[Section], out: &mut Vec<Shape>, origin: Pos2) -> Vec2 {
    let d = &c.cfg.display;
    let spark = d.show_sparkline;
    let change = d.show_change_pct || d.show_change_abs;
    let gap = c.cfg.layout.gap;
    let col_gap = 12.0;
    // ячейки считаем заранее, чтобы выровнять колонки по самой широкой
    let cells: Vec<Vec<[Cell; 4]>> = sections
        .iter()
        .map(|s| {
            s.rows
                .iter()
                .map(|r| {
                    [
                        name_cell(c, r, false),
                        if spark { sparkline(c, r, 64.0, 22.0) } else { Cell::empty() },
                        price_cell(c, r, 1.0),
                        if change { change_cell(c, r, false) } else { Cell::empty() },
                    ]
                })
                .collect()
        })
        .collect();
    let mut w = [0.0f32; 4];
    for row in cells.iter().flatten() {
        for (i, cell) in row.iter().enumerate() {
            w[i] = w[i].max(cell.size.x);
        }
    }
    let cols: Vec<usize> = (0..4).filter(|i| match i {
        1 => spark,
        3 => change,
        _ => true,
    }).collect();
    let total_w: f32 = cols.iter().map(|i| w[*i]).sum::<f32>() + col_gap * (cols.len() as f32 - 1.0);
    let mut y = origin.y;
    for (si, (s, rows)) in sections.iter().zip(&cells).enumerate() {
        if let Some(title) = &s.title {
            if si > 0 {
                y += 6.0;
            }
            let g = section_title(c, title);
            c.text(out, pos2(origin.x, y), &g, c.m.primary);
            y += g.size().y + 2.0;
        }
        for row in rows {
            let h = row.iter().map(|c| c.size.y).fold(0.0, f32::max);
            let mut x = origin.x;
            for i in &cols {
                let cell = &row[*i];
                let dx = if *i >= 2 { w[*i] - cell.size.x } else { 0.0 }; // числа — по правому краю
                out.extend(cell.at(pos2(x + dx, y + (h - cell.size.y) / 2.0)));
                x += w[*i] + col_gap;
            }
            y += h + gap;
        }
    }
    vec2(total_w, (y - gap - origin.y).max(0.0))
}

fn table_layout(c: &Ctx, sections: &[Section], out: &mut Vec<Shape>, origin: Pos2) -> Vec2 {
    let d = &c.cfg.display;
    let t_ = &c.cfg.typography;
    let spark = d.show_sparkline;
    let mut heads: Vec<String> = vec![t("Инструмент")];
    if spark {
        heads.push(t("График"));
    }
    heads.push(t("Цена"));
    if d.show_change_abs {
        heads.push(t("Изм."));
    }
    if d.show_change_pct {
        heads.push("%".into());
    }
    heads.push(t("Время"));
    let ncol = heads.len();
    let col_gap = 14.0;
    let pad_y = (c.cfg.layout.gap / 2.0 + 2.0).max(2.0);

    let build_row = |r: &RowData| -> Vec<Cell> {
        let mut v = vec![name_cell(c, r, true)];
        if spark {
            v.push(sparkline(c, r, 56.0, 18.0));
        }
        v.push(price_cell(c, r, 1.0));
        let color = c.trend(r.q.map(|q| q.change).unwrap_or(0.0));
        let num = |text: String, col: Color32, weight: u32, size: f32| {
            let g = c.galley(text, size, weight);
            let mut sh = vec![];
            c.text(&mut sh, Pos2::ZERO, &g, col);
            Cell { shapes: sh, size: g.size() }
        };
        if d.show_change_abs {
            v.push(num(r.q.map(|q| fmt::change(q.change, r.d, &c.loc)).unwrap_or_default(), color, t_.change_weight, t_.change_size));
        }
        if d.show_change_pct {
            v.push(num(r.q.map(|q| fmt::pct(q.change_pct, &c.loc)).unwrap_or_default(), color, t_.change_weight, t_.change_size));
        }
        v.push(num(r.q.map(|q| fmt::clock(q.updated_at)).unwrap_or_default(), c.m.on_surface_variant, 400, 11.0));
        v
    };
    let head_cells: Vec<Arc<Galley>> = heads.iter().map(|h| c.galley(h.to_uppercase(), 10.5, 600)).collect();
    let rows: Vec<Vec<Vec<Cell>>> = sections.iter().map(|s| s.rows.iter().map(build_row).collect()).collect();
    let mut w = vec![0.0f32; ncol];
    for (i, g) in head_cells.iter().enumerate() {
        w[i] = g.size().x;
    }
    for r in rows.iter().flatten() {
        for (i, cell) in r.iter().enumerate() {
            w[i] = w[i].max(cell.size.x);
        }
    }
    let total_w = w.iter().sum::<f32>() + col_gap * (ncol as f32 - 1.0);
    let mut y = origin.y;
    let mut x = origin.x;
    let hh = head_cells.iter().map(|g| g.size().y).fold(0.0, f32::max);
    for (i, g) in head_cells.iter().enumerate() {
        let dx = if i > 0 { w[i] - g.size().x } else { 0.0 };
        c.text(out, pos2(x + dx, y), g, c.m.on_surface_variant);
        x += w[i] + col_gap;
    }
    y += hh + 4.0;
    let line = alpha(c.m.outline_variant, (c.bg * 0.7).max(0.25) * c.text_alpha);
    for (s, srows) in sections.iter().zip(&rows) {
        if let Some(title) = &s.title {
            y += 4.0;
            let g = section_title(c, title);
            c.text(out, pos2(origin.x, y), &g, c.m.primary);
            y += g.size().y + 2.0;
        }
        for r in srows {
            let h = r.iter().map(|c| c.size.y).fold(0.0, f32::max) + pad_y * 2.0;
            let mut x = origin.x;
            for (i, cell) in r.iter().enumerate() {
                let dx = if i > 0 { w[i] - cell.size.x } else { 0.0 };
                out.extend(cell.at(pos2(x + dx, y + (h - cell.size.y) / 2.0)));
                x += w[i] + col_gap;
            }
            y += h;
            out.push(Shape::hline(origin.x..=origin.x + total_w, y - 0.5, Stroke::new(1.0, line)));
        }
    }
    vec2(total_w, y - origin.y)
}

fn ticker_layout(c: &Ctx, sections: &[Section], clipped: &mut Vec<Shape>, clip: &mut Option<Rect>, origin: Pos2, time: f64) -> (Vec2, bool) {
    let l = &c.cfg.layout;
    let sep = l.gap * 2.0 + 10.0;
    let t_ = &c.cfg.typography;
    // одна «полоса» с инструментами
    let mut strip: Vec<Shape> = vec![];
    let mut x = 0.0;
    let mut h = 0.0f32;
    let mut items: Vec<(f32, Cell)> = vec![];
    for s in sections {
        if let Some(title) = &s.title {
            let g = section_title(c, title);
            let mut sh = vec![];
            c.text(&mut sh, Pos2::ZERO, &g, c.m.primary);
            items.push((x, Cell { size: g.size(), shapes: sh }));
            x += g.size().x + sep;
        }
        for r in &s.rows {
            let mut parts: Vec<Cell> = vec![];
            let g = c.galley(display_name(r.inst), t_.ticker_size, t_.ticker_weight);
            let mut sh = vec![];
            c.text(&mut sh, Pos2::ZERO, &g, c.m.on_surface);
            parts.push(Cell { size: g.size(), shapes: sh });
            if c.cfg.display.show_sparkline {
                parts.push(sparkline(c, r, 40.0, 16.0));
            }
            parts.push(price_cell(c, r, 1.0));
            parts.push(change_cell(c, r, true));
            let ih = parts.iter().map(|p| p.size.y).fold(0.0, f32::max);
            let mut px = 0.0;
            let mut shapes = vec![];
            for p in parts.iter().filter(|p| p.size.x > 0.0) {
                shapes.extend(p.at(pos2(px, (ih - p.size.y) / 2.0)));
                px += p.size.x + 8.0;
            }
            items.push((x, Cell { size: vec2(px - 8.0, ih), shapes }));
            x += px - 8.0 + sep;
        }
    }
    for (_, cell) in &items {
        h = h.max(cell.size.y);
    }
    for (ix, cell) in &items {
        strip.extend(cell.at(pos2(*ix, (h - cell.size.y) / 2.0)));
    }
    let strip_w = x;
    let width = l.ticker_width;
    let rect = Rect::from_min_size(origin, vec2(width, h));
    *clip = Some(rect);
    let mut offset = 0.0;
    let animate = l.ticker_animate && strip_w > 0.0;
    if animate {
        offset = ((time * l.ticker_speed.max(5.0) as f64) % strip_w as f64) as f32;
    }
    let copies = if animate { ((width / strip_w.max(1.0)).ceil() as usize + 1).max(2) } else { 1 };
    for k in 0..copies {
        let dx = origin.x - offset + k as f32 * strip_w;
        for s in &strip {
            let mut s = s.clone();
            s.translate(vec2(dx, origin.y));
            clipped.push(s);
        }
    }
    (vec2(width, h), animate)
}

fn grid_layout(c: &Ctx, sections: &[Section], out: &mut Vec<Shape>, origin: Pos2) -> Vec2 {
    let l = &c.cfg.layout;
    let gap = l.gap.max(4.0);
    let card_bg = if c.bg > 0.0 { alpha(c.m.surface_container_highest, (c.bg * 0.85).min(1.0)) } else { Color32::TRANSPARENT };
    let pad = 10.0;
    // ширина карточки — одна на всю сетку, по самому широкому содержимому
    let mut cards: Vec<Vec<(Cell, Cell, Cell)>> = vec![];
    let mut cw = 150.0f32;
    for s in sections {
        let mut v = vec![];
        for r in &s.rows {
            let name = name_cell(c, r, false);
            let price = price_cell(c, r, 1.2);
            let ch = change_cell(c, r, false);
            cw = cw.max(name.size.x).max(price.size.x + ch.size.x + 8.0);
            v.push((name, price, ch));
        }
        cards.push(v);
    }
    let spark_h = if c.cfg.display.show_sparkline { 30.0 } else { 0.0 };
    let mut y = origin.y;
    let mut total_w = 0.0f32;
    for (s, items) in sections.iter().zip(&cards) {
        if let Some(title) = &s.title {
            let g = section_title(c, title);
            c.text(out, pos2(origin.x, y), &g, c.m.primary);
            y += g.size().y + 4.0;
        }
        let cols = (l.columns.max(1) as usize).min(items.len().max(1));
        total_w = total_w.max(cols as f32 * (cw + pad * 2.0) + (cols as f32 - 1.0) * gap);
        let mut row_h = 0.0f32;
        for (i, ((name, price, ch), r)) in items.iter().zip(&s.rows).enumerate() {
            let col = i % cols;
            if col == 0 && i > 0 {
                y += row_h + gap;
                row_h = 0.0;
            }
            let x = origin.x + col as f32 * (cw + pad * 2.0 + gap);
            let line2 = price.size.y.max(ch.size.y);
            let h = pad * 2.0 + name.size.y + 6.0 + line2 + if spark_h > 0.0 { 6.0 + spark_h } else { 0.0 };
            row_h = row_h.max(h);
            let rect = Rect::from_min_size(pos2(x, y), vec2(cw + pad * 2.0, h));
            out.push(Shape::Rect(RectShape::filled(rect, CornerRadius::same((l.radius * 0.66).round() as u8), card_bg)));
            out.extend(name.at(pos2(x + pad, y + pad)));
            let ly = y + pad + name.size.y + 6.0;
            out.extend(price.at(pos2(x + pad, ly + (line2 - price.size.y))));
            out.extend(ch.at(pos2(x + pad + cw - ch.size.x, ly + (line2 - ch.size.y) / 2.0)));
            if spark_h > 0.0 {
                out.extend(sparkline(c, r, cw, spark_h).at(pos2(x + pad, ly + line2 + 6.0)));
            }
        }
        y += row_h + gap;
    }
    vec2(total_w, y - gap - origin.y)
}

/* ───────────────────────────── подвал ───────────────────────────── */

fn market_badges(rows: &[RowData], m: &M3) -> Vec<(String, Color32)> {
    let mut out = vec![];
    let ru: Vec<&RowData> = rows.iter().filter(|r| r.inst.source == Source::Moex && r.q.is_some()).collect();
    if !ru.is_empty() {
        let open = ru.iter().any(|r| r.q.unwrap().market == Market::Open);
        out.push((t(if open { "Мосбиржа: торги" } else { "Мосбиржа: закрыта" }), if open { m.up } else { m.outline }));
    }
    let us: Vec<&RowData> =
        rows.iter().filter(|r| r.inst.source == Source::Yahoo && r.inst.group == Group::Us && r.q.is_some()).collect();
    if !us.is_empty() {
        let has = |st: Market| us.iter().any(|r| r.q.unwrap().market == st);
        let (key, col) = if has(Market::Open) {
            ("США: торги", m.up)
        } else if has(Market::Pre) {
            ("США: премаркет", m.tertiary)
        } else if has(Market::Post) {
            ("США: постмаркет", m.tertiary)
        } else {
            ("США: закрыта", m.outline)
        };
        out.push((t(key), col));
    }
    if let Some(fx) = rows.iter().find(|r| r.inst.source == Source::Cbr && r.q.is_some()) {
        out.push((tv("ЦБ на {d}", &[("d", &fmt::short_date(fx.q.unwrap().updated_at))]), m.outline));
    }
    out
}

fn footer(c: &Ctx, rows: &[RowData], status: &Status, out: &mut Vec<Shape>, origin: Pos2, max_w: f32) -> Vec2 {
    let m = c.m;
    let dot = if status.offline { m.error } else if status.failed > 0 { Color32::from_rgb(0xF5, 0x9E, 0x0B) } else { m.up };
    let last_quote = rows.iter().filter_map(|r| r.q.map(|q| q.fetched_at)).max().unwrap_or(0);
    let text = if status.offline && last_quote > 0 {
        tv("данные на {t}", &[("t", &fmt::clock(last_quote))])
    } else if status.offline {
        t("нет сети")
    } else if let Some(l) = status.last_run {
        fmt::clock(l)
    } else {
        t("загрузка…")
    };
    // точка у времени — только при отклонениях (часть данных устарела или нет сети)
    let normal = !status.offline && status.failed == 0;
    let mut items: Vec<(String, Color32, f32)> = vec![(text, dot, if normal { 0.0 } else { 3.5 })];
    items.extend(market_badges(rows, m).into_iter().map(|(l, c)| (l, c, 2.5)));
    // поток слева направо с переносом, как flex-wrap
    let (mut x, mut y, mut line_h, mut used_w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (label, col, r) in items {
        let g = c.galley(label, 10.5, 400);
        let off = if r > 0.0 { r * 2.0 + 5.0 } else { 0.0 };
        let w = off + g.size().x;
        if x > 0.0 && x + w > max_w {
            x = 0.0;
            y += line_h + 2.0;
        }
        let h = g.size().y;
        let p = origin + vec2(x, y);
        if r > 0.0 {
            out.push(Shape::circle_filled(p + vec2(r, h / 2.0), r, c.col(col)));
        }
        c.text(out, p + vec2(off, 0.0), &g, m.on_surface_variant);
        x += w + 10.0;
        used_w = used_w.max(x - 10.0);
        line_h = line_h.max(h);
    }
    vec2(used_w, y + line_h)
}

/* ───────────────────────────── карточка ───────────────────────────── */

pub fn groups_present(cfg: &AppConfig) -> Vec<Group> {
    GROUP_ORDER.into_iter().filter(|g| cfg.instruments.iter().any(|i| i.group == *g)).collect()
}

pub fn build(egui: &egui::Context, inp: &Input) -> Scene {
    let cfg = inp.cfg;
    let a = &cfg.appearance;
    let k = a.text_shadow as f32 / 100.0;
    let c = Ctx {
        egui,
        cfg,
        m: inp.m3,
        loc: cfg.display.number_locale.clone(),
        bg: if inp.glass { 0.0 } else { a.bg_opacity as f32 / 100.0 },
        shadow_k: k,
        shadow_rgb: if inp.m3.dark { Color32::BLACK } else { Color32::WHITE },
        text_alpha: a.text_opacity as f32 / 100.0,
    };
    let l = &cfg.layout;
    let rows: Vec<RowData> = cfg
        .instruments
        .iter()
        .map(|inst| {
            let key = inst.key();
            let q = inp.quotes.get(&key);
            RowData { inst, q, err: inp.errors.get(&key), d: fmt::decimals_for(inst, cfg, q.map(|q| q.price)) }
        })
        .collect();
    let groups = groups_present(cfg);
    let active = inp.tab.filter(|g| groups.contains(g)).or(groups.first().copied());

    let take = |g: Group| -> Vec<RowData> {
        rows.iter().filter(|r| r.inst.group == g).map(|r| RowData { inst: r.inst, q: r.q, err: r.err, d: r.d }).collect()
    };
    let sections: Vec<Section> = if l.grouping == "blocks" && groups.len() > 1 {
        groups.iter().map(|g| Section { title: Some(t(g.label())), rows: take(*g) }).collect()
    } else if l.grouping == "tabs" && groups.len() > 1 {
        vec![Section { title: None, rows: active.map(take).unwrap_or_default() }]
    } else {
        vec![Section { title: None, rows: rows.iter().map(|r| RowData { inst: r.inst, q: r.q, err: r.err, d: r.d }).collect() }]
    };

    let is_ticker = l.mode == "ticker";
    let pad = if is_ticker { vec2(l.padding, (l.padding * 0.6).round()) } else { vec2(l.padding, l.padding) };
    let mut content: Vec<Shape> = vec![];
    let mut clipped = vec![];
    let mut clip = None;
    let mut tabs = vec![];
    let mut y = pad.y;
    let mut width = 0.0f32;
    let mut animating = false;

    // вкладки групп
    if l.grouping == "tabs" && groups.len() > 1 {
        let mut x = pad.x;
        let mut th = 0.0f32;
        for g in &groups {
            let gal = c.galley(t(g.label()), 12.0, 500);
            let r = Rect::from_min_size(pos2(x, y), gal.size() + vec2(16.0, 10.0));
            let on = Some(*g) == active;
            c.text(&mut content, r.min + vec2(8.0, 4.0), &gal, if on { c.m.primary } else { c.m.on_surface_variant });
            if on {
                content.push(Shape::rect_filled(
                    Rect::from_min_max(pos2(r.min.x + 6.0, r.max.y - 3.0), pos2(r.max.x - 6.0, r.max.y)),
                    CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 },
                    c.col(c.m.primary),
                ));
            }
            tabs.push((r, *g));
            x = r.max.x + 2.0;
            th = th.max(r.height());
        }
        content.push(Shape::hline(pad.x..=x, y + th, Stroke::new(1.0, alpha(c.m.outline_variant, 0.6))));
        width = width.max(x - pad.x);
        y += th + 8.0;
    }

    let body_origin = pos2(pad.x, y);
    let body = if rows.is_empty() {
        let g = c.galley(t("Нет инструментов"), 13.0, 400);
        c.text(&mut content, body_origin, &g, c.m.on_surface_variant);
        g.size()
    } else {
        match l.mode.as_str() {
            "table" => table_layout(&c, &sections, &mut content, body_origin),
            "ticker" => {
                let (s, an) = ticker_layout(&c, &sections, &mut clipped, &mut clip, body_origin, inp.time);
                animating = an;
                s
            }
            "grid" => grid_layout(&c, &sections, &mut content, body_origin),
            _ => list_layout(&c, &sections, &mut content, body_origin),
        }
    };
    width = width.max(body.x);
    y += body.y;

    if cfg.display.show_footer && !is_ticker {
        y += 8.0;
        let f = footer(&c, &rows, inp.status, &mut content, pos2(pad.x, y), width.max(220.0));
        width = width.max(f.x);
        y += f.y;
    }
    let size = vec2(width + pad.x * 2.0, y + pad.y);
    let card = Rect::from_min_size(Pos2::ZERO, size);

    // фон-подложка Material You: отдельный слой, чтобы прозрачность фона не трогала текст
    let mut shapes = vec![];
    let radius = if inp.glass { 0 } else { l.radius.round().clamp(0.0, 255.0) as u8 };
    if c.bg > 0.04 {
        if a.card_shadow {
            let sh = Shadow { offset: [0, 3], blur: 12, spread: 0, color: alpha(Color32::BLACK, 0.32 * c.bg) };
            shapes.push(Shape::Rect(sh.as_shape(card, radius)));
        }
        shapes.push(Shape::Rect(RectShape::new(
            card,
            radius,
            alpha(c.m.surface_container, c.bg),
            Stroke::new(1.0, alpha(c.m.outline_variant, (c.bg * 0.6).min(0.6))),
            StrokeKind::Inside,
        )));
    }
    shapes.extend(content);
    Scene { shapes, clipped, clip, size, tabs, animating }
}
