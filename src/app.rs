//! Приложение: одно окно с двумя режимами — компактный прозрачный виджет и полное окно
//! в духе «Акций» macOS (список + график + показатели, настройки — экраном внутри),
//! фоновый сервис данных, трей и глобальная горячая клавиша.
use crate::config::{self, AppConfig, Group};
use crate::data::service::{self, Charts, Cmd, Shared};
use crate::data::{store, QuoteMap};
use crate::expanded::{self, ExpandedUi, TitleAction, TITLEBAR_H};
use crate::fonts;
use crate::format as fmt;
use crate::i18n::{self, t};
use crate::platform::{self, Hotkey, Tray, TrayAction};
use crate::settings::SettingsUi;
use crate::theme::{alpha, M3};
use crate::view::{self, Input, Status};
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Rect, Sense, Shape, Stroke, UiBuilder, ViewportCommand, WindowLevel};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Поля вокруг карточки, чтобы мягкая тень не обрезалась краем прозрачного окна.
const SHADOW_PAD: f32 = 12.0;
const EXPANDED_DEFAULT: [f32; 2] = [1120.0, 740.0];

/// Что уже применено к окну — чтобы не слать команды каждый кадр
/// (любая ViewportCommand будит следующий кадр).
#[derive(Default, PartialEq, Clone)]
struct Applied {
    mode: String,
    locked: Option<bool>,
    level: String,
    glass: String,
    glass_tint: [u8; 4],
    lang: String,
    hotkey: Option<String>,
    active: Option<bool>,
}

pub struct App {
    pub cfg: AppConfig,
    saved: AppConfig,
    save_at: Option<Instant>,
    pub shared: Arc<Mutex<Shared>>,
    tx: tokio::sync::mpsc::UnboundedSender<Cmd>,
    pub charts: Charts,
    m3: M3,
    m3_key: String,
    fonts_family: String,
    tray: Option<Tray>,
    hotkey: Option<Hotkey>,
    hotkey_error: Option<String>,
    show_signal: Arc<AtomicBool>,
    settings: SettingsUi,
    exp: ExpandedUi,
    /// Полное окно показывает экран настроек.
    in_settings: bool,
    visible: bool,
    tab: Option<Group>,
    hwnd: isize,
    applied: Applied,
    last_pos: Option<egui::Pos2>,
    last_size: egui::Vec2,
    started: Instant,
    pending_reset: bool,
    /// Момент смены режима — для плавного проявления содержимого.
    mode_changed: f64,
    /// Время прошлого нажатия на виджет — для двойного клика.
    last_press: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings_tab: Option<usize>) -> Self {
        let mut cfg = config::load();
        if settings_tab.is_some() {
            cfg.window.mode = "expanded".into();
        }
        i18n::set_lang(&cfg.display.language);
        cc.egui_ctx.set_fonts(fonts::build(&cfg.typography.family));
        let shared = Arc::new(Mutex::new(Shared { quotes: store::load_quotes(), ..Default::default() }));
        let tx = service::spawn_worker(cc.egui_ctx.clone(), shared.clone(), cfg.clone());
        let show_signal = Arc::new(AtomicBool::new(false));
        {
            let flag = show_signal.clone();
            let ctx = cc.egui_ctx.clone();
            platform::listen_second_instance(move || {
                flag.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            });
        }
        let on_top = if cfg.window.mode == "expanded" { cfg.window.expanded_on_top } else { cfg.window.level == "top" };
        let tray = Tray::new(cc.egui_ctx.clone(), cfg.window.locked, on_top);
        let hotkey = Hotkey::new(cc.egui_ctx.clone());
        let hwnd = platform::hwnd_of(cc);
        Self {
            m3: M3::build(&cfg.appearance, true),
            m3_key: String::new(),
            fonts_family: cfg.typography.family.clone(),
            saved: cfg.clone(),
            cfg,
            save_at: None,
            shared,
            tx,
            charts: Charts::default(),
            tray,
            hotkey,
            hotkey_error: None,
            show_signal,
            settings: SettingsUi::with_tab(settings_tab.unwrap_or(0)),
            exp: ExpandedUi::default(),
            in_settings: settings_tab.is_some(),
            visible: true,
            tab: None,
            hwnd,
            applied: Applied::default(),
            last_pos: None,
            last_size: egui::Vec2::ZERO,
            started: Instant::now(),
            pending_reset: false,
            mode_changed: 0.0,
            last_press: -1.0,
        }
    }

    pub fn m3(&self) -> &M3 {
        &self.m3
    }

    pub fn refresh_now(&self) {
        let _ = self.tx.send(Cmd::Refresh);
    }

    pub fn expanded_mode(&self) -> bool {
        self.cfg.window.mode == "expanded"
    }

    /// Индекс выбранного в полном окне инструмента (по id; иначе первый).
    pub fn selected_index(&self) -> Option<usize> {
        let list = &self.cfg.instruments;
        list.iter().position(|i| i.id == self.cfg.detail.selected).or(if list.is_empty() { None } else { Some(0) })
    }

    pub fn hotkey_error(&self) -> Option<&str> {
        self.hotkey_error.as_deref()
    }

    /// Пересчёт темы при смене внешнего вида или системной темы.
    fn update_theme(&mut self, ctx: &egui::Context) {
        let a = &self.cfg.appearance;
        let system_dark = ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true);
        let dark = match a.mode.as_str() {
            "light" => false,
            "dark" => true,
            _ => system_dark,
        };
        let key = format!("{dark}|{}|{}|{}|{}", a.seed, a.trend, a.up_color, a.down_color);
        if key != self.m3_key {
            self.m3 = M3::build(a, dark);
            self.m3_key = key;
            crate::theme::apply_settings_style(ctx, &self.m3);
        }
        if self.cfg.typography.family != self.fonts_family {
            self.fonts_family = self.cfg.typography.family.clone();
            ctx.set_fonts(fonts::build(&self.fonts_family));
        }
    }

    /// Изменения конфига: сохранение с задержкой и рассылка сервису данных.
    fn sync_config(&mut self) {
        if self.cfg != self.saved {
            i18n::set_lang(&self.cfg.display.language);
            let _ = self.tx.send(Cmd::Config(Box::new(self.cfg.clone())));
            self.saved = self.cfg.clone();
            self.save_at = Some(Instant::now() + Duration::from_millis(400));
        }
        if self.save_at.is_some_and(|t| Instant::now() >= t) {
            config::save(&self.cfg);
            self.save_at = None;
        }
    }

    fn monitor(ctx: &egui::Context) -> egui::Vec2 {
        ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0))
    }

    /// Переключение режима окна: размеры, уровень, рамка, скругление.
    fn apply_mode(&mut self, ctx: &egui::Context) {
        let mode = self.cfg.window.mode.clone();
        if self.applied.mode == mode {
            return;
        }
        let first = self.applied.mode.is_empty();
        self.applied.mode = mode.clone();
        self.applied.locked = None;
        self.applied.level.clear();
        self.mode_changed = ctx.input(|i| i.time);
        if mode == "expanded" {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(780.0, 500.0)));
            let mon = Self::monitor(ctx);
            let [x, y, w, h] = self.cfg.window.expanded.unwrap_or([
                ((mon.x - EXPANDED_DEFAULT[0]) / 2.0).max(0.0),
                ((mon.y - EXPANDED_DEFAULT[1]) / 2.0).max(0.0),
                EXPANDED_DEFAULT[0],
                EXPANDED_DEFAULT[1],
            ]);
            // окно могло остаться за экраном после смены мониторов
            let (x, y) = if x > mon.x * 3.0 || y > mon.y * 3.0 || x < -mon.x || y < -200.0 { (40.0, 40.0) } else { (x, y) };
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(w.max(780.0), h.max(500.0))));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
            if self.cfg.window.expanded_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            platform::set_round_corners(self.hwnd, true);
            if !first {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        } else {
            self.in_settings = false;
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(40.0, 40.0)));
            platform::set_round_corners(self.hwnd, false);
            self.last_size = egui::Vec2::ZERO; // размер подстроится под сцену
            match (self.cfg.window.x, self.cfg.window.y) {
                (Some(x), Some(y)) => {
                    let mon = Self::monitor(ctx);
                    if x > mon.x * 3.0 || y > mon.y * 3.0 || x < -mon.x || y < -200.0 {
                        self.pending_reset = true;
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
                        self.last_pos = Some(pos2(x, y));
                    }
                }
                _ => self.pending_reset = true,
            }
        }
        if let Some(tr) = &self.tray {
            tr.set_on_top(self.on_top());
        }
    }

    fn on_top(&self) -> bool {
        if self.expanded_mode() { self.cfg.window.expanded_on_top } else { self.cfg.window.level == "top" }
    }

    /// Блокировка (click-through), уровень окна, стекло, язык трея, горячая клавиша.
    fn apply_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let expanded = self.expanded_mode();
        let w = &self.cfg.window;
        let locked = w.locked && !expanded;
        if self.applied.locked != Some(locked) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(locked));
            if let Some(tr) = &self.tray {
                tr.set_locked(w.locked);
            }
            self.applied.locked = Some(locked);
        }
        let level = if expanded { if w.expanded_on_top { "top" } else { "normal" }.to_string() } else { w.level.clone() };
        if self.applied.level != level {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(match level.as_str() {
                "desktop" => WindowLevel::AlwaysOnBottom,
                "normal" => WindowLevel::Normal,
                _ => WindowLevel::AlwaysOnTop,
            }));
            self.applied.level = level;
            if let Some(tr) = &self.tray {
                tr.set_on_top(self.on_top());
            }
        }
        let glass = self.cfg.appearance.glass.clone();
        let s = self.m3.surface_container;
        let tint = [s.r(), s.g(), s.b(), (self.cfg.appearance.bg_opacity as f32 * 2.55).round() as u8];
        if self.applied.glass != glass || (glass != "none" && self.applied.glass_tint != tint) {
            platform::set_glass(frame, &glass, tint, self.m3.dark);
            self.applied.glass = glass;
            self.applied.glass_tint = tint;
        }
        if self.applied.lang != self.cfg.display.language {
            if let Some(tr) = &mut self.tray {
                tr.set_lang(self.cfg.display.language == "en");
            }
            self.applied.lang = self.cfg.display.language.clone();
        }
        if self.applied.hotkey.as_deref() != Some(self.cfg.window.hotkey.as_str()) {
            let spec = self.cfg.window.hotkey.clone();
            self.hotkey_error = match &mut self.hotkey {
                Some(h) => h.set(&spec).err(),
                None => Some(t("горячие клавиши недоступны")),
            };
            self.applied.hotkey = Some(spec);
        }
    }

    fn set_visible(&mut self, ctx: &egui::Context, v: bool) {
        self.visible = v;
        ctx.send_viewport_cmd(ViewportCommand::Visible(v));
        if v {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn handle_actions(&mut self, ctx: &egui::Context) {
        let mut actions: Vec<TrayAction> = match &self.tray {
            Some(t) => t.rx.try_iter().collect(),
            None => vec![],
        };
        if let Some(h) = &self.hotkey {
            actions.extend(h.rx.try_iter());
        }
        if self.show_signal.swap(false, Ordering::Relaxed) {
            // повторный запуск exe — показать окно
            actions.push(TrayAction::Show);
            if !self.visible {
                actions.pop();
                self.set_visible(ctx, true);
            } else {
                actions.pop();
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        for a in actions {
            match a {
                TrayAction::Settings => {
                    self.cfg.window.mode = "expanded".into();
                    self.in_settings = true;
                    self.set_visible(ctx, true);
                }
                TrayAction::Show => {
                    let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
                    let v = !self.visible || minimized;
                    self.set_visible(ctx, v);
                }
                TrayAction::Mode => {
                    self.cfg.window.mode = if self.expanded_mode() { "compact" } else { "expanded" }.into();
                    self.set_visible(ctx, true);
                }
                TrayAction::OnTop => {
                    if self.expanded_mode() {
                        self.cfg.window.expanded_on_top = !self.cfg.window.expanded_on_top;
                    } else {
                        self.cfg.window.level = if self.cfg.window.level == "top" { "normal" } else { "top" }.into();
                    }
                }
                TrayAction::Refresh => self.refresh_now(),
                TrayAction::Lock => self.cfg.window.locked = !self.cfg.window.locked,
                TrayAction::Reset => {
                    if self.expanded_mode() {
                        self.cfg.window.expanded = None;
                        self.applied.mode.clear();
                    } else {
                        self.reset_position(ctx);
                    }
                }
                TrayAction::Autostart => {
                    let on = !platform::autostart_enabled();
                    let _ = platform::set_autostart(on);
                    if let Some(tr) = &self.tray {
                        tr.set_autostart(platform::autostart_enabled());
                    }
                }
                TrayAction::Quit => {
                    config::save(&self.cfg);
                    std::process::exit(0);
                }
            }
        }
    }

    /// Правый верхний угол основного монитора (компактный виджет).
    pub fn reset_position(&mut self, ctx: &egui::Context) {
        let monitor = Self::monitor(ctx);
        let size = self.last_size.max(vec2(200.0, 100.0));
        let p = pos2((monitor.x - size.x - 16.0).max(0.0), 16.0);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
        self.cfg.window.x = Some(p.x);
        self.cfg.window.y = Some(p.y);
        self.last_pos = Some(p);
        if !self.visible {
            self.set_visible(ctx, true);
        }
    }

    pub fn snapshot(&self) -> (QuoteMap, HashMap<String, String>, Status) {
        let s = self.shared.lock().unwrap();
        (s.quotes.clone(), s.errors.clone(), s.status.clone())
    }

    /// Подсказка значка трея: цена главного тикера.
    fn update_tray_tooltip(&mut self) {
        let list = &self.cfg.instruments;
        let inst = list.iter().find(|i| i.id == self.cfg.detail.tray_ticker).or(list.first());
        let text = match inst {
            Some(i) => {
                let q = self.shared.lock().unwrap().quotes.get(&i.key()).cloned();
                match q {
                    Some(q) => {
                        let d = fmt::decimals_for(i, &self.cfg, Some(q.price));
                        let loc = &self.cfg.display.number_locale;
                        format!("{}  {}  {}", i.ticker, fmt::price(q.price, &q.currency, d, loc, true), fmt::pct(q.change_pct, loc))
                    }
                    None => format!("Widget Currencies — {}", i.ticker),
                }
            }
            None => "Widget Currencies".to_string(),
        };
        if let Some(tr) = &mut self.tray {
            tr.set_tooltip(&text);
        }
    }

    /// Пауза опроса, когда окно никто не видит.
    fn update_activity(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let active = self.visible && !minimized;
        if self.applied.active != Some(active) {
            let _ = self.tx.send(Cmd::Active(active));
            self.applied.active = Some(active);
        }
    }

    /* ───────────── компактный виджет ───────────── */

    fn widget_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (quotes, errors, status) = self.snapshot();
        let glass = self.cfg.appearance.glass != "none";
        let time = self.started.elapsed().as_secs_f64();
        let scene = view::build(
            ctx,
            &Input { cfg: &self.cfg, m3: &self.m3, quotes: &quotes, errors: &errors, status: &status, tab: self.tab, glass, time },
        );
        let pad = if glass { 0.0 } else { SHADOW_PAD };
        let offset = vec2(pad, pad);
        let want = scene.size + offset * 2.0;
        if (want - self.last_size).length() > 0.5 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            self.last_size = want;
        }

        let locked = self.cfg.window.locked;
        let ghost = locked && self.cfg.window.ghost;
        let mut painter = ui.painter().clone();
        // мягкое проявление после переключения режима
        let k = ((ctx.input(|i| i.time) - self.mode_changed) / 0.25).clamp(0.0, 1.0) as f32;
        if k < 1.0 {
            painter.set_opacity(k);
            ctx.request_repaint();
        }
        if ghost {
            ctx.request_repaint_after(Duration::from_millis(150));
            if platform::cursor_over(self.hwnd) {
                painter.set_opacity(self.cfg.window.ghost_opacity as f32 / 100.0);
            }
        }
        let (shapes, clipped, clip) = scene.place(offset, 1.0);
        painter.extend(shapes);
        if let Some(c) = clip {
            painter.with_clip_rect(c).extend(clipped);
        }
        if scene.animating {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let card = Rect::from_min_size(offset.to_pos2(), scene.size);
        let resp = ui.interact(card, ui.scope_id().with("card"), Sense::click());
        let toolbar = Rect::from_min_size(pos2(card.max.x - 154.0, card.min.y), vec2(154.0, 42.0));
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let on_tab = |p: egui::Pos2| scene.tabs.iter().find(|(r, _)| r.translate(offset).contains(p)).map(|(_, g)| *g);
        // перетаскивание начинается сразу по нажатию — как у заголовка окна
        if !locked && ctx.input(|i| i.pointer.primary_pressed()) {
            if let Some(p) = pointer {
                if card.contains(p) && on_tab(p).is_none() && !toolbar.contains(p) {
                    let now = ctx.input(|i| i.time);
                    if now - self.last_press < 0.4 {
                        self.cfg.window.mode = "expanded".into();
                        self.last_press = -1.0;
                    } else {
                        self.last_press = now;
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }
            }
        }
        if resp.clicked() {
            if let Some(g) = resp.interact_pointer_pos().and_then(on_tab) {
                self.tab = Some(g);
            }
        }
        if !locked && ui.rect_contains_pointer(card) {
            self.toolbar(ui, card, status.loading, time);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, card: Rect, loading: bool, time: f64) {
        let m = self.m3.clone();
        // Segoe Fluent Icons / MDL2: перетаскивание, обновить, замок, полное окно, шестерёнка
        let icons = ['\u{E76F}', '\u{E72C}', '\u{E785}', '\u{E740}', '\u{E713}'];
        let tips = ["", "Обновить", "Заблокировать (клики сквозь окно)", "Полное окно", "Настройки"];
        let bw = 26.0;
        let size = vec2(bw * icons.len() as f32 + 8.0, 30.0);
        let rect = Rect::from_min_size(pos2(card.max.x - size.x - 6.0, card.min.y + 6.0), size);
        let p = ui.painter();
        p.add(egui::epaint::Shadow { offset: [0, 1], blur: 6, spread: 0, color: alpha(Color32::BLACK, 0.25) }.as_shape(rect, 255));
        p.rect_filled(rect, CornerRadius::same(255), alpha(m.surface_container_highest, 0.96));
        for (i, ic) in icons.iter().enumerate() {
            let r = Rect::from_min_size(pos2(rect.min.x + 4.0 + i as f32 * bw, rect.min.y + 2.0), vec2(bw, 26.0));
            let id = ui.scope_id().with(("tb", i));
            let resp = ui.interact(r, id, if i == 0 { Sense::drag() } else { Sense::click() });
            if resp.hovered() && i > 0 {
                p.circle_filled(r.center(), 12.0, alpha(m.on_surface, 0.08));
            }
            let col = if i == 0 { m.outline } else { m.on_surface_variant };
            let font = FontId::new(15.0, fonts::icons());
            if i == 1 && loading {
                // вращающийся значок обновления
                let g = ui.ctx().fonts_mut(|f| f.layout_no_wrap(ic.to_string(), font, col));
                let ang = (time * 6.0) as f32;
                let rot = egui::emath::Rot2::from_angle(ang);
                let pos = r.center() - rot * (g.size() / 2.0);
                p.add(Shape::Text(egui::epaint::TextShape::new(pos, g, col).with_angle(ang)));
                ui.ctx().request_repaint();
            } else {
                p.text(r.center(), egui::Align2::CENTER_CENTER, ic, font, col);
            }
            if i == 0 && resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if i > 0 {
                let resp = resp.on_hover_text(t(tips[i]));
                if resp.clicked() {
                    match i {
                        1 => self.refresh_now(),
                        2 => self.cfg.window.locked = true,
                        3 => self.cfg.window.mode = "expanded".into(),
                        _ => {
                            self.cfg.window.mode = "expanded".into();
                            self.in_settings = true;
                        }
                    }
                }
            }
        }
    }

    /// Запоминаем позицию компактного виджета или геометрию полного окна.
    fn track_position(&mut self, ctx: &egui::Context) {
        let (outer, inner, maximized, minimized, down) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false), v.minimized.unwrap_or(false), i.pointer.any_down())
        });
        let Some(outer) = outer else { return };
        if down || minimized || !self.visible {
            return;
        }
        if self.expanded_mode() {
            if self.cfg.window.expanded_maximized != maximized {
                self.cfg.window.expanded_maximized = maximized;
            }
            if !maximized {
                let size = inner.map(|r| r.size()).unwrap_or(outer.size());
                let rect = [outer.min.x.round(), outer.min.y.round(), size.x.round(), size.y.round()];
                if self.cfg.window.expanded != Some(rect) && size.x >= 700.0 {
                    self.cfg.window.expanded = Some(rect);
                }
            }
        } else {
            let p = outer.min;
            if self.last_pos.is_none_or(|l| (l - p).length() > 1.0) {
                self.last_pos = Some(p);
                self.cfg.window.x = Some(p.x.round());
                self.cfg.window.y = Some(p.y.round());
            }
        }
    }

    /* ───────────── полное окно ───────────── */

    fn expanded_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let m = self.m3.clone();
        let full = ui.max_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        // фон: читаемый даже без стекла; со стеклом — полупрозрачный поверх Mica/Acrylic
        let glass = self.cfg.appearance.glass != "none";
        let bg = if glass { alpha(m.surface, 0.55) } else { alpha(m.surface, (self.cfg.appearance.bg_opacity as f32 / 100.0).max(0.94)) };
        ui.painter().rect_filled(full, CornerRadius::ZERO, bg);
        let k = ((ctx.input(|i| i.time) - self.mode_changed) / 0.25).clamp(0.0, 1.0) as f32;
        if k < 1.0 {
            ctx.request_repaint();
        }

        let title = Rect::from_min_size(full.min, vec2(full.width(), TITLEBAR_H));
        let body = Rect::from_min_max(pos2(full.left(), title.bottom()), full.max);
        let action = expanded::titlebar(ui, self, title, self.in_settings);

        let mut exp = std::mem::take(&mut self.exp);
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_opacity(k);
            if self.in_settings {
                let mut st = std::mem::take(&mut self.settings);
                crate::settings::embedded(ui, self, &mut st);
                self.settings = st;
            } else {
                let sw = self.cfg.detail.sidebar.clamp(280.0, (body.width() * 0.45).max(280.0));
                let side = Rect::from_min_max(body.min, pos2(body.left() + sw, body.bottom()));
                let main = Rect::from_min_max(pos2(side.right() + 1.0, body.top()), body.max);
                ui.painter().vline(side.right(), body.top()..=body.bottom(), Stroke::new(1.0, alpha(m.outline_variant, 0.6)));
                // ширина списка — перетаскиванием разделителя
                let handle = Rect::from_center_size(pos2(side.right(), body.center().y), vec2(8.0, body.height()));
                let hr = ui.interact(handle, ui.scope_id().with("split"), Sense::drag());
                if hr.hovered() || hr.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if hr.dragged() {
                    self.cfg.detail.sidebar = (sw + hr.drag_delta().x).clamp(280.0, 520.0).round();
                }
                expanded::sidebar(ui, self, &mut exp, side);
                expanded::detail(ui, self, main);
            }
        });
        expanded::snackbar(ui, &mut exp, &m);
        self.exp = exp;
        // края окна — изменение размера (рисуем последними, чтобы перекрыть содержимое)
        expanded::resize_edges(ui, full, maximized);

        match action {
            TitleAction::None => {}
            TitleAction::Compact => self.cfg.window.mode = "compact".into(),
            TitleAction::Settings => self.in_settings = true,
            TitleAction::Back => self.in_settings = false,
            TitleAction::Close => self.close_window(ctx),
        }
    }

    fn close_window(&mut self, ctx: &egui::Context) {
        if self.cfg.window.close_to_tray || !self.expanded_mode() {
            self.set_visible(ctx, false);
        } else {
            config::save(&self.cfg);
            std::process::exit(0);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_actions(ctx);
        self.sync_config();
        self.update_activity(ctx);
        if self.save_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(450));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // QW_DEBUG_REPAINT=1 — печатать, что будит перерисовку (поиск лишней нагрузки на CPU)
        if std::env::var_os("QW_DEBUG_REPAINT").is_some() {
            eprintln!("{:>8.3} {:?}", self.started.elapsed().as_secs_f64(), ctx.repaint_causes());
        }
        // Alt+F4 / закрытие: компактный виджет прячется; полное окно — в трей или выход
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close_window(&ctx);
        }
        self.update_theme(&ctx);
        self.apply_mode(&ctx);
        self.apply_window(&ctx, frame);
        if std::mem::take(&mut self.pending_reset) {
            self.reset_position(&ctx);
        }
        self.track_position(&ctx);
        if self.expanded_mode() {
            self.expanded_ui(ui, &ctx);
        } else {
            self.widget_ui(ui, &ctx);
        }
        self.update_tray_tooltip();
        // часы и статус бирж обновляются раз в секунду
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        config::save(&self.cfg);
    }
}

impl App {
    /// Сброс позиции из настроек: выполняется в кадре окна.
    pub fn request_reset(&mut self) {
        if self.expanded_mode() {
            self.cfg.window.expanded = None;
            self.applied.mode.clear();
        } else {
            self.pending_reset = true;
        }
    }
    pub fn tab(&self) -> Option<Group> {
        self.tab
    }
    pub fn tray_set_autostart(&self, on: bool) {
        if let Some(tr) = &self.tray {
            tr.set_autostart(on);
        }
    }
}
