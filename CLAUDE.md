# CLAUDE.md — Quotes Widget

Десктопный виджет котировок для Windows 10/11: курсы ЦБ РФ, акции Мосбиржи (₽), рынок США ($), крипта.
Стек: **Tauri 2 (Rust) + React 18 + TypeScript + MUI v6**, Material You через `@material/material-color-utilities`.
Пользовательская документация — `README.md` (английский, основной для GitHub) и `README.ru.md`; скриншоты лежат в `docs/screenshots/`.
Репозиторий: https://github.com/DmitryGrigorov/widget_currencies (ветка `main`). Здесь — то, что нужно знать, чтобы работать с кодом.

Общение с пользователем, комментарии в коде и подписи по умолчанию — на русском.

## Команды

```powershell
npm install                 # зависимости
npm run app:dev             # приложение целиком (Vite :1420 + cargo run), окна и трей
npm run dev                 # только UI в обычном браузере: http://localhost:1420/ (виджет), /#settings (настройки)
npx tsc --noEmit            # проверка типов (линтера и тестов в проекте нет)
cd src-tauri; cargo check   # проверка Rust
npm run app:build           # релиз: exe + NSIS + MSI, затем копирование в ./release
npm run release:collect     # заново скопировать уже собранное в ./release
npm run icons               # иконки из app-icon.svg
```

**Релиз при запущенном dev-приложении.** Dev-сборка держит `src-tauri/target/.../quotes-widget.exe` открытым, поэтому релиз собирай в отдельную папку:

```powershell
$env:CARGO_TARGET_DIR='target-release'; npm run app:build
```

Относительный `CARGO_TARGET_DIR` cargo считает **от `src-tauri`**, ведь tauri запускает его оттуда. `scripts/collect-release.mjs` считает так же. Готовые файлы попадают в `release/` в корне: `QuotesWidget-portable.exe`, `Quotes Widget_<ver>_x64-setup.exe`, `Quotes Widget_<ver>_x64_en-US.msi`. Проверяй время изменения файлов, чтобы не отдать пользователю старую сборку.

## Архитектура

Два окна, один фронтенд (`index.html`). Какое окно рисовать, решается по метке окна (`currentView()` в `src/platform.ts`):

- **widget** — прозрачное окно без рамки, `skipTaskbar`. Размер подгоняется под содержимое (`useAutoSize`: ResizeObserver и `setSize`). Есть click-through при блокировке и режим «Призрак», который опрашивает Rust-команду `cursor_over_widget`.
- **settings** — создаётся по требованию (`window::show_settings`). В нём 4 вкладки и Live Preview: `WidgetView` с CSS zoom через `FitToWidth`.

### Конфиг: один источник правды — Rust

- Файл: `%APPDATA%\com.quoteswidget.desktop\config.json`. Rust держит его в `AppState.config`.
- `config::commit(app, cfg, source)` делает три вещи:
  - атомарно пишет файл;
  - вызывает `window::apply`: click-through, уровень окна, галочки трея, **язык трея и заголовок окна настроек**;
  - рассылает событие `config-changed` с телом `{source, config}`.
- Фронт (`src/config/useConfig.ts`) сохраняет изменения с задержкой 200 мс через `save_config`, источником служит метка окна. События **от своего же окна игнорируются**. Без этого слайдеры «откатываются» и превью дёргается.
- Действия из трея идут через `config::update` с источником `"tray"`.
- `mergeConfig` подставляет недостающие поля из `defaultConfig`. Новое поле конфига добавляй в три места: `types.ts`, `defaults.ts`, и в Rust, если оно нужно там (читай через `config::get_str/get_bool` с JSON-pointer).

### Котировки (`src/services`)

- `quotes.ts` вызывает источники параллельно через `Promise.allSettled`. Сбой одного не ломает остальные; при ошибке показывается последняя котировка с `stale: true`.
- `net.ts`: повторы с экспоненциальным backoff и «предохранитель» на каждый хост. `cache.ts`: TTL-memo в памяти и localStorage, дедупликация одновременных запросов.
- Провайдеры: `cbr.ts` (cbr-xml-daily.ru, кросс-курсы), `moex.ts` (ISS, TQBR/SNDX), `yahoo.ts` (chart API, до 4 запросов параллельно, запасной хост query2), `coingecko.ts` (кэш ≥55 с).
- HTTP идёт **через Rust** (`net.rs`, команда `http_get`): без CORS, с User-Agent браузера, таймаутами и белым списком хостов. Новый хост нужно добавить в белый список в `net.rs`.
- **MOEX:** `iss.moex.com` подписан Russian Trusted Root CA, которого нет в Windows. Rust сначала пробует HTTPS, при ошибке TLS переходит на `http://`. Если положить `russian_trusted_root_ca.cer` в папку конфига, он будет доверенным только для MOEX.
- Котировки запрашивает только окно виджета (`useQuotes(config, true)`). Превью в настройках читает кэш из localStorage (`fetchEnabled=false`).

### Локализация (RU/EN)

- `src/i18n.ts`: функция `t('Русская строка', {vars})`. **Ключ — сама русская строка**, словарь `EN` переводит её на английский; если перевода нет, показывается ключ. Плейсхолдеры пишутся как `{name}`.
- Язык хранится в `config.display.language`, по умолчанию `'ru'`. `App.tsx` вызывает `setLang()` при каждом рендере до рендера детей, поэтому `t()` работает без контекста.
- Переключатель RU/EN есть **только в шапке окна настроек**, в виджете его быть не должно (так решил пользователь). Переключение меняет и `numberLocale`.
- `Section`, `Row`, `SliderRow` из `settings/ui.tsx` сами переводят `title/subtitle/label/hint/unit`, поэтому в них передавай русскую строку без `t()`. Названия групп, источников и встроенных инструментов переводятся там, где выводятся (`t(GROUP_LABELS[g])`, `displayName()`).
- Новая строка в UI: оберни её в `t()` и добавь перевод в `EN`. Не называй локальную переменную `t`: она затеняет импорт (в коде уже есть `ty`, `ty0`, `timer`).
- Трей и заголовок окна настроек переводятся в Rust: `tray::labels(lang)`, `TrayHandles::set_lang`, `window::settings_title`.

### Rust (`src-tauri/src`)

- `lib.rs`:
  - плагины autostart (флаг `--autostart`, старт сразу в трей), single-instance (повторный запуск открывает настройки), dialog, window-state (только позиция);
  - `CloseRequested` у виджета прячет окно;
  - `ExitRequested` без кода отменяется, чтобы приложение жило в трее.
- `window.rs`: `apply`, `show_settings`, `reset_position`, `set_glass` (Acrylic/Blur/Mica через window-vibrancy), команды автозапуска.
- `tray.rs`: меню трея; левый клик по значку открывает настройки.
- `fonts.rs`: список шрифтов из реестра.
- Права окон описаны в `capabilities/default.json`. Новый вызов `@tauri-apps/api/window` требует нового разрешения там.

## Грабли, на которые уже наступали

- **В колбэке single-instance нельзя запускать async-команду**: future выбрасывается, и окно не открывается. Используй синхронную `window::show_settings`.
- **Vite перезагружал окна** из-за файлов в `src-tauri/target*`. Теперь там `server.watch.ignored: ['**/src-tauri/**']`, не убирай это.
- **Превью дёргалось** из-за обратной связи CSS zoom. `FitToWidth` делит измеренную ширину на текущий zoom и меняет его только при разнице ≥0,02. У контейнера `scrollbarGutter: 'stable'`.
- MUI `shape.borderRadius = 4`: в `sx` значение `borderRadius: 4` даёт 16 px, а `7` даёт 28 px.
- Нативное стекло прямоугольное, поэтому при нём скругление карточки отключается (`glassActive`).
- WebView2 не попадает на скриншоты через CopyFromScreen/BitBlt. Снимать окно нужно через `PrintWindow` с флагом 2.
- PowerShell 5.1 читает `.ps1` без BOM как ANSI, и кириллица в скрипте ломается. Сохраняй скрипты в UTF-8 **с BOM**.
- Bash-heredoc с кириллицей и кавычками иногда падает. Длинные скрипты пиши в файл в scratchpad и запускай оттуда.

## Как проверять

- UI без Rust: `npm run dev`, затем открой `http://localhost:1420/#settings` во встроенном браузере. Конфиг тогда хранится в localStorage, и Yahoo в браузере блокируется CORS — это нормально.
- Реальное приложение: `npm run app:dev` или `release\QuotesWidget-portable.exe`.
- UI Automation (PowerShell, `UIAutomationClient`) читает дерево окна настроек: WebView2 его отдаёт, но заполняет лениво, поэтому первый поиск может ничего не найти. Кнопки-переключатели MUI поддерживают `TogglePattern`, а не `InvokePattern`. Имя значка трея в UIA совпадает с его подсказкой (класс `SystemTray.NormalButton`).
- Контекстное меню трея автоматически не открыть: computer use даёт для Explorer только левый клик, а синтетические клики в панель задач слать нельзя. Попроси пользователя открыть меню правым кликом.
- Перед выдачей: `npx tsc --noEmit`, `cargo check`, сборка релиза и проверка времени файлов в `release/`.
