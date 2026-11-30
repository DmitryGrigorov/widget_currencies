//! Приложение: окно виджета (корневое окно eframe), окно настроек (второе окно в том же
//! процессе), фоновый поток котировок и трей.
use crate::config::{self, AppConfig, Group};
use crate::fonts;
use crate::i18n::{self, t};
use crate::platform::{self, Tray, TrayAction};
use crate::quotes::{self, Opts, QuoteMap};
use crate::settings::SettingsUi;
use crate::theme::{alpha, M3};
use crate::view::{self, Input, Status};
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Rect, Sense, Shape, ViewportCommand, WindowLevel};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Поля вокруг карточки, чтобы мягкая тень не обрезалась краем прозрачного окна.
const SHADOW_PAD: f32 = 12.0;

/// Котировки и состояние загрузки — общие для UI и фонового потока.
#[derive(Default)]
pub struct Shared {
    pub quotes: QuoteMap,
    pub errors: HashMap<String, String>,
    pub status: Status,
}

pub enum Cmd {
    Config(Box<AppConfig>),
    Refresh,
}

/// Набор параметров, при смене которых котировки нужно запросить заново.
fn fetch_key(c: &AppConfig) -> String {
    let keys: Vec<String> = c.instruments.iter().map(|i| i.key()).collect();
    format!("{}|{}|{}", keys.join(","), c.display.show_sparkline, c.display.spark_period)
}

/// Фоновый поток: опрос по таймеру, принудительное обновление по команде.
fn spawn_worker(ctx: egui::Context, shared: Arc<Mutex<Shared>>, mut cfg: AppConfig) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    std::thread::spawn(move || {
        let mut force = true;
        let mut next = Instant::now();
        loop {
            let wait = next.saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait) {
                Ok(Cmd::Config(c)) => {
                    let changed = fetch_key(&c) != fetch_key(&cfg);
                    let interval_changed = c.update.interval_sec != cfg.update.interval_sec;
                    cfg = *c;
                    if changed {
                        force = true;
                        next = Instant::now();
                    } else if interval_changed {
                        next = Instant::now() + Duration::from_secs(cfg.update.interval_sec.max(10));
                    }
                    continue;
                }
                Ok(Cmd::Refresh) => force = true,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if Instant::now() < next && !force {
                continue;
            }
            let prev = {
                let mut s = shared.lock().unwrap();
                s.status.loading = true;
                s.quotes.clone()
            };
            ctx.request_repaint();
            let opts = Opts { spark: cfg.display.show_sparkline, week: cfg.display.spark_period == "week" };
            let r = quotes::fetch_quotes(&cfg.instruments, &prev, opts, cfg.update.save_traffic, force);
            quotes::save_cached(&r.quotes);
            {
                let mut s = shared.lock().unwrap();
                let failed = r.errors.len();
                s.status = Status {
                    loading: false,
                    last_run: Some(crate::format::now_ms()),
                    failed,
                    offline: failed > 0 && failed == r.requested,
                };
                s.quotes = r.quotes;
                s.errors = r.errors;
            }
            ctx.request_repaint();
            force = false;
            next = Instant::now() + Duration::from_secs(cfg.update.interval_sec.max(10));
        }
    });
    tx
}

/// Что уже применено к окну — чтобы не слать команды каждый кадр.
#[derive(Default, PartialEq, Clone)]
struct Applied {
    locked: Option<bool>,
    level: String,
    glass: String,
    glass_tint: [u8; 4],
    lang: String,
}

pub struct App {
    pub cfg: AppConfig,
    saved: AppConfig,
    save_at: Option<Instant>,
    pub shared: Arc<Mutex<Shared>>,
    tx: Sender<Cmd>,
    m3: M3,
    m3_key: String,
    fonts_family: String,
    tray: Option<Tray>,
    open_settings: Arc<AtomicBool>,
    settings: SettingsUi,
    settings_open: bool,
    widget_visible: bool,
    tab: Option<Group>,
    hwnd: isize,
    applied: Applied,
    last_pos: Option<egui::Pos2>,
    positioned: bool,
    last_size: egui::Vec2,
    started: Instant,
    pending_reset: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings_tab: Option<usize>) -> Self {
        let cfg = config::load();
        i18n::set_lang(&cfg.display.language);
        cc.egui_ctx.set_fonts(fonts::build(&cfg.typography.family));
        let shared = Arc::new(Mutex::new(Shared { quotes: quotes::load_cached(), ..Default::default() }));
        let tx = spawn_worker(cc.egui_ctx.clone(), shared.clone(), cfg.clone());
        let open_settings = Arc::new(AtomicBool::new(false));
        {
            let flag = open_settings.clone();
            let ctx = cc.egui_ctx.clone();
            platform::listen_second_instance(move || {
                flag.store(true, Ordering::Relaxed);
                ctx.request_repaint();
            });
        }
        let tray = Tray::new(cc.egui_ctx.clone(), cfg.window.locked);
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
            tray,
            open_settings,
            settings: SettingsUi::with_tab(settings_tab.unwrap_or(0)),
            settings_open: settings_tab.is_some(),
            widget_visible: true,
            tab: None,
            hwnd,
            applied: Applied::default(),
            last_pos: None,
            positioned: false,
            last_size: egui::Vec2::ZERO,
            started: Instant::now(),
            pending_reset: false,
        }
    }

    pub fn m3(&self) -> &M3 {
        &self.m3
    }

    pub fn refresh_now(&self) {
        let _ = self.tx.send(Cmd::Refresh);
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

    /// Изменения конфига: сохранение с задержкой и рассылка фоновому потоку.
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

    /// Применяет к окну виджета блокировку (click-through), уровень окна, стекло и язык трея.
    fn apply_window(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let w = &self.cfg.window;
        if self.applied.locked != Some(w.locked) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(w.locked));
            if let Some(tr) = &self.tray {
                tr.set_locked(w.locked);
            }
            self.applied.locked = Some(w.locked);
        }
        if self.applied.level != w.level {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(match w.level.as_str() {
                "desktop" => WindowLevel::AlwaysOnBottom,
                "normal" => WindowLevel::Normal,
                _ => WindowLevel::AlwaysOnTop,
            }));
            self.applied.level = w.level.clone();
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
    }

    fn handle_tray(&mut self, ctx: &egui::Context) {
        let actions: Vec<TrayAction> = match &self.tray {
            Some(t) => t.rx.try_iter().collect(),
            None => vec![],
        };
        for a in actions {
            match a {
                TrayAction::Settings => self.settings_open = true,
                TrayAction::Refresh => self.refresh_now(),
                TrayAction::Lock => self.cfg.window.locked = !self.cfg.window.locked,
                TrayAction::Reset => self.reset_position(ctx),
                TrayAction::Toggle => {
                    self.widget_visible = !self.widget_visible;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(self.widget_visible));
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
        if self.open_settings.swap(false, Ordering::Relaxed) {
            self.settings_open = true;
        }
    }

    /// Правый верхний угол основного монитора.
    pub fn reset_position(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
        let size = self.last_size.max(vec2(200.0, 100.0));
        let p = pos2((monitor.x - size.x - 16.0).max(0.0), 16.0);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
        self.cfg.window.x = Some(p.x);
        self.cfg.window.y = Some(p.y);
        self.last_pos = Some(p);
        if !self.widget_visible {
            self.widget_visible = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
    }

    pub fn snapshot(&self) -> (QuoteMap, HashMap<String, String>, Status) {
        let s = self.shared.lock().unwrap();
        (s.quotes.clone(), s.errors.clone(), s.status.clone())
    }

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
        let toolbar = Rect::from_min_size(pos2(card.max.x - 124.0, card.min.y), vec2(124.0, 42.0));
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let on_tab = |p: egui::Pos2| scene.tabs.iter().find(|(r, _)| r.translate(offset).contains(p)).map(|(_, g)| *g);
        // перетаскивание начинается сразу по нажатию — как у заголовка окна
        if !locked && ctx.input(|i| i.pointer.primary_pressed()) {
            if let Some(p) = pointer {
                if card.contains(p) && on_tab(p).is_none() && !toolbar.contains(p) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
        }
        if resp.clicked() {
            if let Some(g) = resp.interact_pointer_pos().and_then(on_tab) {
                self.tab = Some(g);
            }
        }

        // панель действий при наведении: перетащить, обновить, заблокировать, настройки
        if !locked && ui.rect_contains_pointer(card) {
            self.toolbar(ui, card, status.loading, time);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, card: Rect, loading: bool, time: f64) {
        let m = self.m3.clone();
        // Segoe Fluent Icons / MDL2: перетаскивание, обновить, замок, шестерёнка
        let icons = ['\u{E76F}', '\u{E72C}', '\u{E785}', '\u{E713}'];
        let tips = ["", "Обновить", "Заблокировать (клики сквозь окно)", "Настройки"];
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
                let center = r.center();
                let half = g.size() / 2.0;
                let rot = egui::emath::Rot2::from_angle(ang);
                let pos = center - rot * half;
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
                        _ => self.settings_open = true,
                    }
                }
            }
        }
    }

    /// Запоминаем позицию окна виджета после перетаскивания.
    fn track_position(&mut self, ctx: &egui::Context) {
        if !self.positioned {
            self.positioned = true;
            match (self.cfg.window.x, self.cfg.window.y) {
                (Some(x), Some(y)) => {
                    // окно могло остаться за пределами экрана после смены мониторов
                    let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
                    if x > monitor.x * 3.0 || y > monitor.y * 3.0 || x < -monitor.x || y < -200.0 {
                        self.reset_position(ctx);
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
                        self.last_pos = Some(pos2(x, y));
                    }
                }
                _ => self.reset_position(ctx),
            }
            return;
        }
        let Some(p) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) else { return };
        let dragging = ctx.input(|i| i.pointer.any_down());
        if !dragging && self.last_pos.is_none_or(|l| (l - p).length() > 1.0) {
            self.last_pos = Some(p);
            self.cfg.window.x = Some(p.x.round());
            self.cfg.window.y = Some(p.y.round());
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_tray(ctx);
        // пока виджет скрыт, ui() не вызывается — а окно настроек живёт внутри него
        if !self.widget_visible && self.settings_open {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
        self.sync_config();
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
        // закрытие корневого окна (Alt+F4) прячет виджет, приложение остаётся в трее
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.widget_visible = false;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        self.update_theme(&ctx);
        self.apply_window(&ctx, frame);
        if std::mem::take(&mut self.pending_reset) {
            self.reset_position(&ctx);
        }
        self.track_position(&ctx);
        self.widget_ui(ui, &ctx);
        if self.settings_open {
            let mut open = true;
            crate::settings::show(&ctx, self, &mut open);
            self.settings_open = open;
        }
        // часы в подвале и статус бирж обновляются раз в секунду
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
    /// Сброс позиции из окна настроек: выполняется в кадре корневого окна.
    pub fn request_reset(&mut self) {
        self.pending_reset = true;
    }
    pub fn tab(&self) -> Option<Group> {
        self.tab
    }
    pub fn tray_set_autostart(&self, on: bool) {
        if let Some(tr) = &self.tray {
            tr.set_autostart(on);
        }
    }
    pub fn take_settings(&mut self) -> SettingsUi {
        std::mem::take(&mut self.settings)
    }
    pub fn put_settings(&mut self, s: SettingsUi) {
        self.settings = s;
    }
}
