# CLAUDE.md — Quotes Widget

Десктопный виджет котировок для Windows 10/11: курсы ЦБ РФ, акции Мосбиржи (₽), рынок США ($), крипта.
Стек: **чистый Rust** — eframe/egui 0.37 (glow), `tray-icon`, `ureq` 3 (native-tls), `material-colors`, `rfd`,
`window-vibrancy`, `winreg`, `windows-sys`. Ни WebView, ни Node.js нет: один exe ~6 МБ.
Пользовательская документация — `README.md` (английский, основной для GitHub) и `README.ru.md`; скриншоты лежат в `docs/screenshots/`.
Репозиторий: https://github.com/DmitryGrigorov/widget_currencies. Версия 1.x (Tauri + React) — в ветке `main` до слияния
нативной версии и в релизе v1.0.0.

Общение с пользователем, комментарии в коде и подписи по умолчанию — на русском.

## Команды

```powershell
cargo run                                   # виджет (debug, с консолью)
cargo run -- --settings 2                   # сразу открыть настройки на вкладке 0..3
cargo build                                 # проверка; предупреждений быть не должно
cargo test                                  # юнит-тесты (форматирование чисел)
cargo test -- --ignored --nocapture         # сетевые тесты поиска во всех 4 источниках
powershell -ExecutionPolicy Bypass -File scripts\release.ps1   # release\WidgetCurrencies.exe + .zip
```

Перед `cargo build` останови запущенный `quotes-widget.exe`: Windows не даёт перезаписать работающий exe.
Release-сборка (`lto`, `codegen-units = 1`) идёт ~2 минуты.

## Архитектура (`src/`)

- `main.rs` — единственный экземпляр (`platform::claim_single_instance`: мьютекс + именованное событие; повторный
  запуск будит первый, тот открывает настройки), корневое окно: прозрачное, без рамки, без кнопки на панели задач.
- `app.rs` — `App` (eframe::App):
  - **фоновый поток котировок** (`spawn_worker`): таймер `update.intervalSec`, команды `Cmd::Refresh` и
    `Cmd::Config` по каналу; результаты в `Arc<Mutex<Shared>>`, после каждого опроса `quotes.json` и `request_repaint`;
  - конфиг меняется прямо в `app.cfg`; `sync_config` замечает изменения, шлёт их в поток и сохраняет с задержкой 400 мс;
  - `apply_window` применяет click-through (`MousePassthrough`), уровень окна, стекло и язык трея только при изменении;
  - окно виджета: `view::build` → фигуры → `InnerSize` под размер сцены (+12 px под тень); перетаскивание
    `StartDrag` **по нажатию** (не по `drag_started`), панель кнопок при наведении, вкладки групп;
  - «Призрак»: окно в click-through не получает мышь, поэтому позиция курсора проверяется WinAPI (`platform::cursor_over`).
- `view.rs` — **сцена виджета**: из конфига и котировок строит `Vec<Shape>` от (0,0) и размер. Её рисует и окно
  виджета, и Live Preview (уменьшенная через `TSTransform`). Раскладки list/table/ticker/grid, плашки, спарклайны
  (меш с градиентом), подвал со статусом бирж. Тень текста — тот же galley со сдвигом.
- `settings.rs` — окно настроек как **immediate viewport** (`ctx.show_viewport_immediate`) внутри `App::ui`; 4 вкладки,
  свои M3-контролы (`section`, `row`, `seg`, `switch`, `slider_row`), поиск инструментов в отдельном потоке с задержкой 350 мс.
- `theme.rs` — `M3` из seed через `DynamicScheme::by_variant(.., Variant::TonalSpot, ..)`, цвета роста/падения, стиль egui.
- `config.rs` — тот же `config.json`, что у версии на Tauri (camelCase, `#[serde(default)]` везде), `%APPDATA%\com.quoteswidget.desktop`.
  Новое поле: добавь в структуру с дефолтом — старые файлы читаются. Позиция окна — `window.x/y`.
- `i18n.rs` — `t("Русская строка")`, `tv("… {x}", &[("x", v)])`; словарь `EN` (перенесён из React-версии) + `EXTRA`
  для новых строк. Язык глобальный (`set_lang`). `section/row/slider_row` переводят подписи сами — передавай русский ключ.
- `fonts.rs` — шрифты из реестра; для виджета регистрируются семейства `w300…w800` (egui не умеет толщину),
  `icons` (Segoe Fluent Icons / MDL2 — значки панели и вкладок), `ui-bold`.
- `quotes/` — `net.rs` (ureq, повторы, «предохранитель», MOEX HTTPS→HTTP), `cache.rs` (TTL-memo; `persist` → `memo.json`),
  провайдеры `cbr/moex/yahoo/coingecko`, `mod.rs` (оркестратор `fetch_quotes`, `search`, `map_limit`).
- `platform.rs` — трей (`TrayAction` через канал), автозапуск (HKCU Run, `QuotesWidget`), стекло, hwnd.

## Грабли egui 0.37 / Windows, на которые уже наступали

- `App::ui(&mut self, ui: &mut Ui, frame)` вместо `update`; панели: `egui::Panel::top/left/right(..).show(ui, ..)`;
  `Ui::id()` устарел → `scope_id()`; `Rounding` → `CornerRadius` (u8), `Margin` — i8.
- Пока корневое окно скрыто, `ui()` не вызывается — а окно настроек живёт внутри него; поэтому при скрытом виджете
  и открытых настройках шлётся `ViewportCommand::RequestPaintWhileHidden`.
- `MenuEvent::set_event_handler(Some(Arc::new(..)))` в muda 0.22 требует `Arc`, а `TrayIconEvent` — просто замыкание.
- Встроенных в egui 0.37 шрифтов `NotoEmoji-Regular`/`emoji-icon-font` нет — ссылка на отсутствующий шрифт = паника
  при старте. Запасные берутся только из реально загруженных.
- `StartDrag` надо слать в момент нажатия кнопки: после `drag_started` (сдвиг на несколько px) Windows уже не начинает перенос.
- Разделитель разрядов — U+00A0: узкий U+202F в Segoe UI после «1» визуально пропадает.
- У immediate viewport нет AccessKit — окно настроек через UI Automation не управляется. Для проверки вкладок
  используй `--settings N`.
- **Не шли `ViewportCommand` каждый кадр** (например `Title`): любая команда будит следующий кадр → бесконечная
  перерисовка на частоте монитора (так было в 2.0.0: 88 % CPU с открытыми настройками). Параметры окна настроек задаются
  через `ViewportBuilder` — egui сам применяет изменения. Что будит кадры, показывает `QW_DEBUG_REPAINT=1` (debug-сборка, вывод в консоль).
- В простое виджет перерисовывается раз в секунду (часы в подвале); при перетаскивании — с частотой монитора, это нормально.
- CoinGecko быстро режет частые перезапуски (429): memo только в памяти. При серии тестовых запусков крипта уйдёт в «кэш» — подожди минуту.

## Как проверять

- Тестовые запуски — с отдельной папкой конфига, чтобы не трогать настройки пользователя:
  `$env:APPDATA = '<scratchpad>\appdata'` перед `Start-Process` (дочерний процесс её наследует).
- Скриншоты окна: `PrintWindow(hwnd, dc, 2)` + обрезка рамки через `DwmGetWindowAttribute(9)`; прозрачные поля
  получаются чёрными. Для README карточку делают непрозрачной (`bgOpacity: 100`) и кладут на градиентную подложку.
- Клики/перетаскивание в окно виджета для проверки: `SetProcessDpiAwarenessContext(-4)`, `SetCursorPos` + `mouse_event`.
  В PowerShell передавай `[NullString]::Value`, а не `$null`, в строковые параметры P/Invoke (`$null` становится `""`).
- Click-through проверяется флагом `WS_EX_TRANSPARENT` (0x20) в `GetWindowLong(hwnd, -20)`.
- Значок трея по умолчанию попадает в скрытые значки Windows 11 — UIA его не видит; наличие проверяй по окну класса `tray_icon_app`.
- Контекстное меню трея автоматически не открыть (computer use даёт для Explorer только левый клик, синтетические
  клики в панель задач запрещены) — попроси пользователя.
- PowerShell 5.1 читает `.ps1` без BOM как ANSI — скрипты с кириллицей сохраняй в UTF-8 с BOM. Bash-heredoc с
  кириллицей и `\` портит экранирование — длинные правки делай Python-скриптом из файла или инструментом Edit.
- Перед выдачей: `cargo build` без предупреждений, `cargo test`, release-сборка и проверка времени файлов в `release\`.
