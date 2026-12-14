//! Интерактивный график цены, как в «Акциях» macOS: плавная кривая с градиентной заливкой,
//! пунктирная базовая линия (закрытие прошлого дня для 1D, начало периода для остальных),
//! цвет по росту/падению относительно базы, оси и перекрестие под курсором.
use crate::data::{Series, Timeframe};
use crate::i18n::is_en;
use crate::theme::{alpha, M3};
use chrono::{Local, TimeZone};
use egui::epaint::{Mesh, PathStroke, Vertex, WHITE_UV};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui};

/// Точка под курсором: время, цена.
pub type Scrub = (i64, f64);

/// Что произошло на графике в этом кадре.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChartOut {
    /// Точка под курсором.
    pub hover: Option<Scrub>,
    /// Выбранный отрезок (по времени: раньше → позже), если отмечены обе точки.
    pub range: Option<(Scrub, Scrub)>,
    /// Отмечена только первая точка — ждём вторую.
    pub anchor: Option<Scrub>,
}

/// Выделение на графике: время точек A и B. Живёт в памяти egui, сбрасывается при смене ряда.
#[derive(Clone, Default)]
struct Selection {
    key: String,
    a: Option<i64>,
    b: Option<i64>,
    dragging: bool,
}

pub struct ChartInput<'a> {
    pub series: &'a Series,
    pub tf: Timeframe,
    /// Последняя цена — дорисовывается в конец ряда, чтобы график совпадал с котировкой.
    pub last_price: Option<f64>,
    pub format: &'a dyn Fn(f64) -> String,
    /// Ключ ряда: при смене график плавно проявляется заново.
    pub anim_key: String,
}

fn label_time(ts: i64, tf: Timeframe) -> String {
    let Some(d) = Local.timestamp_millis_opt(ts).single() else { return String::new() };
    let en = is_en();
    match tf {
        Timeframe::D1 => if en { d.format("%-I:%M %p").to_string() } else { d.format("%H:%M").to_string() },
        Timeframe::W1 => if en { d.format("%a %-d").to_string() } else { d.format("%d.%m").to_string() },
        Timeframe::M1 | Timeframe::M3 | Timeframe::M6 | Timeframe::Ytd => {
            if en { d.format("%b %-d").to_string() } else { d.format("%d.%m").to_string() }
        }
        Timeframe::Y1 => if en { d.format("%b %Y").to_string() } else { d.format("%m.%Y").to_string() },
        Timeframe::Y5 => d.format("%Y").to_string(),
    }
}

/// Подпись точки под курсором — с датой и временем.
pub fn label_scrub(ts: i64, tf: Timeframe) -> String {
    let Some(d) = Local.timestamp_millis_opt(ts).single() else { return String::new() };
    let en = is_en();
    if tf.intraday() || tf == Timeframe::M1 {
        if en { d.format("%b %-d, %-I:%M %p").to_string() } else { d.format("%d.%m.%Y %H:%M").to_string() }
    } else if en {
        d.format("%b %-d, %Y").to_string()
    } else {
        d.format("%d.%m.%Y").to_string()
    }
}

/// Catmull-Rom → гладкая ломаная (по 6 промежуточных точек на отрезок).
fn smooth(pts: &[Pos2]) -> Vec<Pos2> {
    if pts.len() < 3 || pts.len() > 260 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * 6);
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        for k in 0..6 {
            let t = k as f32 / 6.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let f = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
            };
            let mut y = f(p0.y, p1.y, p2.y, p3.y);
            // без выбросов за соседние точки — кривая не «перелетает» экстремумы
            let (lo, hi) = (p1.y.min(p2.y), p1.y.max(p2.y));
            y = y.clamp(lo - (hi - lo) * 0.15, hi + (hi - lo) * 0.15);
            out.push(pos2(f(p0.x, p1.x, p2.x, p3.x), y));
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// Рисует график в `rect`. Отрезок выбирается протяжкой мышью или двумя кликами
/// (третий клик начинает заново, Esc — сброс).
pub fn chart(ui: &mut Ui, rect: Rect, m: &M3, inp: &ChartInput) -> ChartOut {
    let painter = ui.painter_at(rect);
    let mut pts_data: Vec<(i64, f64)> = inp.series.points.clone();
    if let (Some(lp), Some(last)) = (inp.last_price, pts_data.last().copied()) {
        // последняя цена из котировки свежее, чем последняя свеча
        if inp.tf.intraday() && (lp - last.1).abs() > f64::EPSILON {
            let now = crate::format::now_ms().max(last.0 + 1);
            if now - last.0 < 30 * 60_000 {
                pts_data.push((now, lp));
            }
        }
    }
    if pts_data.len() < 2 {
        return ChartOut::default();
    }
    let baseline = inp.series.baseline(inp.tf).unwrap_or(pts_data[0].1);
    let last = pts_data.last().unwrap().1;
    let color = if last >= baseline { m.up } else { m.down };

    // плавное проявление при смене ряда
    let anim_id = ui.scope_id().with("chart-anim");
    let now = ui.input(|i| i.time);
    let (key, start) = ui.ctx().memory_mut(|mem| {
        let slot = mem.data.get_temp_mut_or_insert_with(anim_id, || (inp.anim_key.clone(), now));
        if slot.0 != inp.anim_key {
            *slot = (inp.anim_key.clone(), now);
        }
        slot.clone()
    });
    let _ = key;
    let k = (((now - start) / 0.35) as f32).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - k).powi(3);
    if k < 1.0 {
        ui.ctx().request_repaint();
    }

    let axis_w = 62.0;
    let axis_h = 20.0;
    let plot = Rect::from_min_max(rect.min + vec2(0.0, 10.0), rect.max - vec2(axis_w, axis_h));
    let (mut lo, mut hi) = pts_data.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let span0 = (hi - lo).max(hi.abs() * 1e-4).max(1e-9);
    if baseline > lo - span0 * 0.5 && baseline < hi + span0 * 0.5 {
        lo = lo.min(baseline);
        hi = hi.max(baseline);
    }
    let pad = (hi - lo).max(span0) * 0.08;
    lo -= pad;
    hi += pad;
    let (t0, t1) = (pts_data.first().unwrap().0, pts_data.last().unwrap().0);
    let tx = |ts: i64| plot.left() + ((ts - t0) as f64 / (t1 - t0).max(1) as f64) as f32 * plot.width();
    let ty = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();

    // сетка и подписи цены справа
    let grid = alpha(m.outline_variant, 0.35);
    let font = FontId::proportional(11.0);
    for i in 0..=4 {
        let v = lo + pad + (hi - lo - 2.0 * pad) * i as f64 / 4.0;
        let y = ty(v);
        painter.hline(plot.left()..=plot.right(), y, Stroke::new(1.0, grid));
        painter.text(pos2(plot.right() + 8.0, y), Align2::LEFT_CENTER, (inp.format)(v), font.clone(), m.on_surface_variant);
    }
    // подписи времени снизу
    let ticks = ((plot.width() / 110.0) as usize).clamp(2, 7);
    for i in 0..=ticks {
        let ts = t0 + (t1 - t0) * i as i64 / ticks as i64;
        let x = tx(ts);
        let align = if i == 0 { Align2::LEFT_TOP } else if i == ticks { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
        painter.text(pos2(x, plot.bottom() + 5.0), align, label_time(ts, inp.tf), font.clone(), m.on_surface_variant);
    }

    // кривая (не больше ~1.5 точки на пиксель)
    let max_pts = (plot.width() * 1.5) as usize;
    let data = crate::data::downsample_points(&pts_data, max_pts.max(16));
    let raw: Vec<Pos2> = data.iter().map(|p| pos2(tx(p.0), ty(p.1))).collect();
    let line = smooth(&raw);
    let reveal_x = plot.left() + plot.width() * ease;
    let shown: Vec<Pos2> = line.iter().copied().filter(|p| p.x <= reveal_x + 0.5).collect();

    // заливка под линией: сверху 26 % цвета, к низу — прозрачно
    if shown.len() >= 2 {
        let mut mesh = Mesh::default();
        let top = alpha(color, 0.26);
        for (i, p) in shown.iter().enumerate() {
            let t = 1.0 - ((p.y - plot.top()) / plot.height()).clamp(0.0, 1.0);
            let col = alpha(color, 0.26 * (0.25 + 0.75 * t));
            let _ = top;
            mesh.vertices.push(Vertex { pos: *p, uv: WHITE_UV, color: col });
            mesh.vertices.push(Vertex { pos: pos2(p.x, plot.bottom()), uv: WHITE_UV, color: Color32::TRANSPARENT });
            if i > 0 {
                let k = (i * 2) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        painter.add(Shape::mesh(mesh));
    }
    // базовая линия
    let by = ty(baseline);
    if by >= plot.top() && by <= plot.bottom() {
        painter.extend(Shape::dashed_line(&[pos2(plot.left(), by), pos2(plot.right(), by)], Stroke::new(1.0, alpha(m.on_surface_variant, 0.6)), 3.0, 4.0));
    }
    if shown.len() >= 2 {
        painter.add(Shape::line(shown.clone(), PathStroke::new(2.0, color)));
    }

    // ближайшая точка ряда к моменту времени
    let nearest = |ts: i64| -> (i64, f64) {
        let i = match pts_data.binary_search_by_key(&ts, |q| q.0) {
            Ok(i) => i,
            Err(i) if i == 0 => 0,
            Err(i) if i >= pts_data.len() => pts_data.len() - 1,
            Err(i) => {
                if ts - pts_data[i - 1].0 < pts_data[i].0 - ts { i - 1 } else { i }
            }
        };
        pts_data[i]
    };
    let ts_at = |x: f32| t0 + ((((x - plot.left()) / plot.width()).clamp(0.0, 1.0)) as f64 * (t1 - t0) as f64) as i64;

    // выделение отрезка: протяжка или два клика
    let sel_id = ui.scope_id().with("chart-selection");
    let mut sel: Selection = ui.ctx().data(|d| d.get_temp(sel_id)).unwrap_or_default();
    if sel.key != inp.anim_key {
        sel = Selection { key: inp.anim_key.clone(), ..Default::default() };
    }
    let resp = ui.interact(plot, ui.scope_id().with("chart-hover"), Sense::click_and_drag());
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        sel.a = None;
        sel.b = None;
    }
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            sel.a = Some(nearest(ts_at(p.x)).0);
            sel.b = None;
            sel.dragging = true;
        }
    }
    if sel.dragging {
        if let Some(p) = resp.interact_pointer_pos().or(resp.hover_pos()) {
            sel.b = Some(nearest(ts_at(p.x)).0);
        }
        if resp.drag_stopped() {
            sel.dragging = false;
            if sel.a == sel.b {
                sel.b = None; // протянули на месте — считаем это первой точкой
            }
        }
    } else if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let ts = nearest(ts_at(p.x)).0;
            match (sel.a, sel.b) {
                (Some(a), None) if a != ts => sel.b = Some(ts),
                _ => {
                    sel.a = Some(ts);
                    sel.b = None;
                }
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(sel_id, sel.clone()));

    let point = |ts: i64| nearest(ts);
    let range = match (sel.a, sel.b) {
        (Some(a), Some(b)) if a != b => {
            let (pa, pb) = (point(a.min(b)), point(a.max(b)));
            Some((pa, pb))
        }
        _ => None,
    };
    let anchor = if range.is_none() { sel.a.map(point) } else { None };

    let pill = |painter: &egui::Painter, x: f32, text: String| {
        let g = painter.layout_no_wrap(text, FontId::proportional(11.5), m.inverse_on_surface);
        let w = g.size().x + 14.0;
        let lx = (x - w / 2.0).min(plot.right() - w).max(rect.left());
        let r = Rect::from_min_size(pos2(lx, rect.top()), vec2(w, g.size().y + 6.0));
        painter.rect_filled(r, CornerRadius::same(8), alpha(m.inverse_surface, 0.92));
        painter.galley(r.min + vec2(7.0, 3.0), g, m.inverse_on_surface);
        r
    };
    let marker = |painter: &egui::Painter, p: (i64, f64), c: Color32| {
        let (x, y) = (tx(p.0), ty(p.1));
        painter.vline(x, plot.top()..=plot.bottom(), Stroke::new(1.0, alpha(m.on_surface, 0.55)));
        painter.circle_filled(pos2(x, y), 6.0, m.surface);
        painter.circle_filled(pos2(x, y), 4.0, c);
    };

    // подсветка выбранного отрезка
    if let Some((pa, pb)) = range {
        let c = if pb.1 >= pa.1 { m.up } else { m.down };
        let band = Rect::from_x_y_ranges(tx(pa.0)..=tx(pb.0), plot.y_range());
        painter.rect_filled(band, CornerRadius::ZERO, alpha(c, 0.10));
        marker(&painter, pa, c);
        marker(&painter, pb, c);
        let text = format!("{} → {}", label_scrub(pa.0, inp.tf), label_scrub(pb.0, inp.tf));
        pill(&painter, (tx(pa.0) + tx(pb.0)) / 2.0, text);
    } else if let Some(pa) = anchor {
        marker(&painter, pa, if pa.1 >= baseline { m.up } else { m.down });
    }

    // перекрестие под курсором
    let hover = resp.hover_pos().filter(|p| plot.contains(*p)).map(|p| point(ts_at(p.x)));
    if let Some(h) = hover {
        if range.is_none() || sel.dragging {
            let c = if h.1 >= baseline { m.up } else { m.down };
            if !sel.dragging {
                marker(&painter, h, c);
                if anchor.is_none() {
                    pill(&painter, tx(h.0), label_scrub(h.0, inp.tf));
                }
            }
        }
        if anchor.is_some() || range.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }
    if hover.is_none() && range.is_none() && anchor.is_none() && ease >= 1.0 {
        // точка на конце линии
        if let Some(lp) = raw.last() {
            painter.circle_filled(*lp, 3.5, color);
        }
    }
    // пока выбрана только первая точка — показываем отрезок от неё до курсора
    let live = match (anchor, hover) {
        (Some(a), Some(h)) if a.0 != h.0 => Some(if a.0 < h.0 { (a, h) } else { (h, a) }),
        _ => None,
    };
    if let Some((pa, pb)) = live {
        let c = if pb.1 >= pa.1 { m.up } else { m.down };
        let band = Rect::from_x_y_ranges(tx(pa.0)..=tx(pb.0), plot.y_range());
        painter.rect_filled(band, CornerRadius::ZERO, alpha(c, 0.07));
        marker(&painter, pb, c);
        pill(&painter, (tx(pa.0) + tx(pb.0)) / 2.0, format!("{} → {}", label_scrub(pa.0, inp.tf), label_scrub(pb.0, inp.tf)));
    }
    ChartOut { hover, range: range.or(live), anchor: if live.is_some() { None } else { anchor } }
}
