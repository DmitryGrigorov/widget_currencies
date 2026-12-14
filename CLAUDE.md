# CLAUDE.md — Widget Currencies

Нативное приложение котировок для Windows 10/11 в стиле «Акций» macOS: курсы ЦБ РФ, акции Мосбиржи (₽), рынок США ($), крипта.
Два режима одного окна: **полное окно** (список + интерактивный график + показатели, настройки — экраном внутри) и
**компактный прозрачный виджет**. Стек — **чистый Rust**: eframe/egui 0.37 (glow), tokio + reqwest 0.13 (native-tls),
async-trait, rusqlite (bundled), `tray-icon`, `global-hotkey`, `material-colors`, `rfd`, `window-vibrancy`, `winreg`,
`windows-sys`. Один exe ~8,5 МБ.
Документация — `README.md` (английский, основной для GitHub) и `README.ru.md`; скриншоты — `docs/screenshots/`.
Репозиторий: https://github.com/DmitryGrigorov/widget_currencies. Файлы релизов называются `WidgetCurrencies*`.

Общение с пользователем, комментарии в коде и подписи по умолчанию — на русском.

## Команды

```powershell
cargo run                                   # debug, с консолью
cargo run -- --settings 2                   # сразу полное окно с настройками на вкладке 0..3
cargo build                                 # предупреждений быть не должно
cargo test                                  # юнит-тесты
cargo test -- --ignored --nocapture --test-threads=1   # сетевые: поиск, котировки, история 8 периодов у всех источников
powershell -ExecutionPolicy Bypass -File scripts\release.ps1   # release\WidgetCurrencies.exe + .zip
```

Перед `cargo build` останови свой `quotes-widget.exe` (debug) — Windows не даёт перезаписать работающий exe.
**Не трогай `QuotesWidget.exe` / `WidgetCurrencies.exe` пользователя** — это его рабочий виджет.
Release-сборка (`lto`, `codegen-units = 1`) идёт ~2 минуты.

## Архитектура (`src/`)

- `main.rs` — единственный экземпляр (`platform::claim_single_instance`; имена мьютекса/события зависят от папки данных,
  поэтому тестовые запуски с другой `%APPDATA%` не мешают рабочему виджету), корневое окно: прозрачное, без рамки и кнопки на панели задач.
- `app.rs` — `App`: режим окна (`cfg.window.mode` = expanded | compact) применяется в `apply_mode` только при смене;
  `apply_window` — click-through, уровень окна, стекло, язык трея, горячая клавиша (тоже только при изменении);
  `track_position` — позиция виджета (`window.x/y`) и геометрия полного окна (`window.expanded`, `expandedMaximized`);
  `handle_actions` — трей, горячая клавиша, повторный запуск; `update_activity` — `Cmd::Active(false)`, когда окно скрыто/свёрнуто
  (сервис ставит опрос на паузу); подсказка трея — цена `detail.trayTicker`.
- `expanded.rs` — полное окно: `titlebar` (перетаскивание, двойной клик, кнопки), `resize_edges` (BeginResize),
  `sidebar` (поиск сразу по 4 источникам, список, плашки `detail.badge` = pct|abs|range, перетаскивание, контекстное меню),
  `detail` (шапка с подменой цены под курсором, 8 периодов, график, сетка 3×2 со шкалой 52W).
- `chart.rs` — график: Catmull-Rom кривая, градиентная заливка мешем, базовая линия `Series::baseline`, оси, перекрестие;
  выделение отрезка (протяжка или два клика, Esc — сброс; состояние `Selection` в памяти egui, сбрасывается при смене ряда).
  Возвращает `ChartOut { hover, range, anchor }` — шапка и показатель «Изменение» в `expanded::detail` берут их отсюда.
  Для 1D база везде — `Quote.prevClose` (как в списке), а не последняя свеча прошлого дня.
- `view.rs` — сцена компактного виджета (list/table/ticker/grid), она же Live Preview в настройках.
- `settings.rs` — экран настроек (`embedded`) внутри полного окна; 4 вкладки, свои M3-контролы.
- `data/` — `mod.rs` (модель `Quote` c open/prevClose/dayLow/dayHigh/w52, `Timeframe` с TTL, `Series`, трейт `MarketDataProvider`,
  общий `rt()` tokio), `service.rs` (опрос котировок, `enrich` показателей из кэшированных рядов, `Charts::get` — сначала
  SQLite, затем фоновое обновление; вызывается из UI каждый кадр и не ждёт сеть), `store.rs` (SQLite `%APPDATA%\widget_currencies\cache.db`),
  `net.rs` (повторы, «предохранитель», MOEX HTTPS→HTTP), `cache.rs` (memo в памяти + persist в SQLite), провайдеры.
- Запасные пути: CoinGecko → Yahoo (`TICKER-USD`) при ошибке/лимите и для 5Y; пары ЦБ к рублю в 1D/1W → MOEX CETS
  (`moex::fx_history`), история ЦБ 1M–5Y → `cbr.ru/scripts/XML_dynamic.asp`. Для «смешанного» графика пары ЦБ показатели
  считаются по биржевому ряду, а в шапке остаётся официальный курс (флаг `mixed` в `expanded::detail`).
- `config.rs` — `%APPDATA%\widget_currencies\config.json`; при первом запуске копируется из старой `com.quoteswidget.desktop`.
  Новое поле — в структуру с дефолтом (`#[serde(default)]`), старые файлы читаются.
- `i18n.rs` — `t("Русская строка")`, словари `EN` + `EXTRA` (новые строки добавляй в `EXTRA`).

## Правила интерфейса (по гайду «LLM UI Smells», проверено в 3.1.0)

- Тексты — о задаче пользователя, не об устройстве программы: никаких имён файлов (config.json), путей реестра, DWM,
  CSS-терминов (padding, border-radius, elevation), названий API и кодов режимов торгов (TQBR, ISS, CETS), «кэша».
  Устаревшие данные — «данные на 21:30», «· устарело»; источники — «Мосбиржа», «ЦБ РФ», «Yahoo Finance».
- Индикаторы — только для отклонений: точка у времени обновления появляется, когда часть данных устарела или нет сети.
  Статус рынка (торги / закрыта) — меняющееся состояние, ему точка положена.
- Без карточек в карточках: секции настроек и сетка показателей — заголовок, отступ и тонкий разделитель.
- Подсказки не повторяют подписи и кнопки; цвет по умолчанию — `#246B8F`, не индиго.

## Грабли egui 0.37 / Windows, на которые уже наступали

- `App::ui(&mut self, ui, frame)`; панели `egui::Panel::*(..).show(ui, ..)`; `ui.scope_id()` вместо `ui.id()`;
  `CornerRadius` (u8), `Margin` (i8); области — `ui.scope_builder(UiBuilder::new().max_rect(r), ..)`.
- **Не шли `ViewportCommand` каждый кадр** — любая команда будит следующий кадр (так было в 2.0.0: 88 % CPU). Всё применяется
  через `Applied` только при изменении. Что будит кадры, показывает `QW_DEBUG_REPAINT=1` (debug, вывод в консоль).
- `StartDrag` — по нажатию кнопки (после `drag_started` Windows уже не начинает перенос). Поэтому двойной клик по компактному
  виджету ловится вручную (`last_press`, 0,4 с); очень быстрый второй клик (<150 мс) Windows может съесть циклом переноса.
- `MenuEvent::set_event_handler` требует `Arc`; `GlobalHotKeyEvent` — фильтруй `HotKeyState::Pressed`.
- Встроенных шрифтов egui `NotoEmoji-Regular`/`emoji-icon-font` в 0.37 нет — ссылка на отсутствующий = паника при старте.
- **`f32::clamp(min, max)` паникует, если min > max** — в первом кадре ячейки бывают уже подписи. Для прижатия к краям
  используй `.min(right - w).max(left)`.
- Разделитель разрядов — U+00A0 (узкий U+202F в Segoe UI после «1» не виден).
- Внутри `Layout::right_to_left` горизонтальная группа идёт справа налево — `seg` добавляет кнопки с конца.
- CoinGecko быстро отвечает 429 на частые запуски — сработает запасной Yahoo; в тестах не долби его подряд.
- reqwest без фичи `charset` декодирует ответ как UTF-8 — для XML ЦБ (windows-1251) парсим только ASCII-поля.

## Как проверять

- Тестовые запуски — с отдельной папкой: `$env:APPDATA = '<scratchpad>\appdata_x'` перед `Start-Process`.
- Снимок окна: `PrintWindow(hwnd, dc, 2)` + обрезка рамки `DwmGetWindowAttribute(9)`; окно ищи по PID процесса, а не по
  заголовку (заголовок «Widget Currencies» может быть и у рабочего виджета пользователя).
- Клики: `SetProcessDpiAwarenessContext(-4)`, `SetCursorPos` + `mouse_event`; клавиши — `keybd_event` (горячую клавишу так
  тоже можно проверить); в P/Invoke передавай `[NullString]::Value`, а не `$null` (`$null` становится `""`).
- Ресурсы: рабочий набор/личная память/CPU процесса, VRAM — счётчики `\GPU Process Memory(*)\Dedicated Usage` по `pid_<id>_`.
  Ориентир v3.x: полное окно ~158 МБ / 0,1 % CPU / 21 МБ VRAM, компактный ~106 МБ / 13 МБ VRAM.
- Значок трея по умолчанию в скрытых значках Windows 11 — проверяй по окну класса `tray_icon_app`; меню трея кликами не открыть.
- PowerShell 5.1: `.ps1` с кириллицей — UTF-8 с BOM; `Set-Content -Encoding utf8` добавляет BOM (не пиши так Cargo.toml / .rs).
  Bash-heredoc портит `\` и кириллицу — правки делай Python-скриптом из файла или Edit.
  **Python `open(p, 'w', newline=...)` с неверным `newline` обнуляет файл до ошибки** — используй `newline=chr(10)`.
- Перед выдачей: `cargo build` без предупреждений, `cargo test`, сетевые тесты, release-сборка, время файлов в `release\`.
