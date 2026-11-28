# Quotes Widget — виджет котировок для Windows (Material You)

Прозрачный десктопный виджет курсов валют, акций Мосбиржи (₽), рынка США ($) и криптовалют.
Стек: **Tauri 2 + React 18 + TypeScript + MUI v6**, Dynamic Color из `@material/material-color-utilities`.
Установщик ~4–5 МБ, в памяти — один процесс WebView2.

[English version](README.md)

<p align="center">
  <img src="docs/screenshots/widget-list.png" alt="Виджет: тёмная тема" width="400">
  <img src="docs/screenshots/widget-light.png" alt="Виджет: светлая тема" width="400">
</p>

<p align="center">
  <img src="docs/screenshots/widget-ticker.png" alt="Бегущая лента" width="820">
</p>

<p align="center">
  <img src="docs/screenshots/widget-table.png" alt="Таблица" width="400">
  <img src="docs/screenshots/widget-grid.png" alt="Сетка" width="400">
</p>

### Окно настроек

![Настройки: валюты и тикеры](docs/screenshots/settings-instruments.png)

![Настройки: светлая тема и Dynamic Color](docs/screenshots/settings-theme-light.png)

## Возможности

- Полностью прозрачное окно без рамок: фон карточки 0–100 %, «парящие» цифры с тенью, CSS-blur и
  нативное стекло Windows (Acrylic / Blur / Mica).
- Перетаскивание за любую область; блокировка позиции с click-through; уровни «Поверх всех окон»,
  «Обычное», «На рабочем столе»; режим «Призрак».
- Трей: Настройки, Обновить сейчас, Заблокировать позицию, Сбросить позицию, Показать/скрыть,
  Автозапуск с Windows (чекбокс), Выход. Левый клик по иконке открывает настройки.
- Автозапуск через `tauri-plugin-autostart` (запись в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
  с ключом `--autostart`), релиз собирается с `windows_subsystem = "windows"` — без консоли.
- Источники: ЦБ РФ (`cbr-xml-daily.ru`, кросс-курсы вида USD/KZT), MOEX ISS (акции TQBR, индексы SNDX),
  Yahoo Finance chart API, CoinGecko. Спарклайны за день/неделю, статус биржи, время обновления.
- Раскладки: список, таблица, бегущая/статичная лента, сетка; группировка блоками или вкладками.
- Интерфейс на русском или английском: переключатель RU / EN в шапке окна настроек (меняет и виджет, и меню трея).
- Окно настроек на MUI с 4 вкладками и Live Preview; конфиг автосохраняется в
  `%APPDATA%\com.quoteswidget.desktop\config.json`, экспорт/импорт в JSON.

## Структура проекта

```
widget_currencies/
├─ index.html                 # общий вход для обоих окон (виджет / настройки)
├─ vite.config.ts
├─ app-icon.svg               # исходник иконок (npm run icons)
├─ src/
│  ├─ main.tsx                # шрифты @fontsource, монтирование React
│  ├─ App.tsx                 # выбор окна по метке Tauri, тема MUI
│  ├─ platform.ts             # мост к Tauri (invoke/events/окно) + фолбэки для браузера
│  ├─ types.ts                # Instrument, Quote, AppConfig
│  ├─ config/
│  │  ├─ defaults.ts          # конфиг по умолчанию, слияние, подписи групп
│  │  └─ useConfig.ts         # загрузка/сохранение config.json, Live Preview через события
│  ├─ services/
│  │  ├─ net.ts               # повторы с backoff, «предохранитель» на хост
│  │  ├─ cache.ts             # TTL-кэш в памяти + localStorage, последние котировки
│  │  ├─ quotes.ts            # оркестратор: источники параллельно и независимо, stale-фолбэк
│  │  └─ providers/           # cbr.ts, moex.ts, yahoo.ts, coingecko.ts, common.ts
│  ├─ hooks/                  # useQuotes, авто-размер окна, курсор для «Призрака», системная тема
│  ├─ theme/material.ts       # M3 SchemeTonalSpot → MUI Theme, пресеты, цвета роста/падения
│  ├─ utils/format.ts         # форматирование цен, ₽/$/€…, знаки, точность
│  ├─ widget/                 # Widget (окно), WidgetView (раскладки), Sparkline (SVG)
│  └─ settings/               # SettingsWindow + 4 вкладки, общие UI-компоненты
└─ src-tauri/
   ├─ tauri.conf.json         # прозрачное окно widget, бандл NSIS/MSI
   ├─ capabilities/default.json
   └─ src/
      ├─ lib.rs               # плагины, состояние, обработчики окон
      ├─ config.rs            # config.json: чтение, атомарная запись, рассылка изменений
      ├─ window.rs            # click-through, уровень окна, стекло, сброс позиции, автозапуск
      ├─ tray.rs              # меню трея
      ├─ net.rs               # HTTP из Rust: белый список хостов, UA, таймауты, MOEX-фолбэк
      └─ fonts.rs             # список шрифтов Windows из реестра
```

## Скачать

Готовые сборки — на странице [**Releases**](https://github.com/DmitryGrigorov/widget_currencies/releases/latest):

- `QuotesWidget-<версия>-setup.exe` — **рекомендуется**, установка для текущего пользователя без прав администратора;
- `QuotesWidget-<версия>-x64.msi` — MSI-пакет;
- `QuotesWidget-<версия>-portable.exe` — портативная версия, просто запустить.

Нужна Windows 10/11 x64 с WebView2. Файлы не подписаны, поэтому SmartScreen может предупредить:
«Подробнее → Выполнить в любом случае».

## Сборка

Нужны: Node.js 20+, Rust (stable, MSVC), Visual Studio Build Tools с компонентом
«Desktop development with C++». WebView2 уже есть в Windows 10/11 (установщик докачает при отсутствии).

```powershell
npm install
```

```powershell
npm run app:dev
```

Релиз (`.exe` + установщики NSIS и MSI):

```powershell
npm run app:build
```

После сборки готовые файлы копируются в папку **`release\`** в корне проекта:

- `release\QuotesWidget-portable.exe` — портативный exe (нужен WebView2);
- `release\Quotes Widget_1.0.0_x64-setup.exe` — установщик для текущего пользователя;
- `release\Quotes Widget_1.0.0_x64_en-US.msi`.

Папка пересоздаётся при каждой сборке. Чтобы заново скопировать уже собранное, без пересборки:

```powershell
npm run release:collect
```

Иконки пересоздаются из `app-icon.svg` командой `npm run icons`.
`npm run dev` открывает интерфейс в обычном браузере для вёрстки: там нет окна и трея, а Yahoo блокирует запросы по CORS.

## Заметки по источникам данных

- **Мосбиржа** без подписки отдаёт котировки с задержкой ~15 минут.
- `iss.moex.com` подписан сертификатом **Russian Trusted Root CA** (Минцифры), которого нет в
  Windows по умолчанию. Приложение сначала пробует HTTPS, а при ошибке TLS переходит на
  `http://iss.moex.com` (публичные рыночные данные). Чтобы работать только по HTTPS, положите
  корневой сертификат в `%APPDATA%\com.quoteswidget.desktop\russian_trusted_root_ca.cer` — он будет
  доверенным только для запросов к MOEX.
- **Yahoo Finance** — неофициальный API без ключа: один запрос на тикер, не больше 4 параллельно,
  резервный хост `query2`.
- **CoinGecko** — бесплатный лимит невелик, поэтому ответ кэшируется минимум на 55 секунд.
- При сбое источника виджет показывает последние котировки из кэша с пометкой «кэш», а индикатор
  в строке статуса становится жёлтым или красным. Ошибки одного источника не влияют на остальные.

## Ограничения

- «На рабочем столе» — окно держится под остальными (`always_on_bottom`); сочетание Win+D его скрывает.
- Нативное стекло (Acrylic/Mica) прямоугольное и закрывает всё окно, поэтому при нём скругление карточки отключается.
- В заблокированном режиме виджет не принимает клики: разблокировка — через трей или настройки.
