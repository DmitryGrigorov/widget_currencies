# Widget Currencies — a Stocks-style quotes app and desktop widget for Windows

A native Windows 10/11 app for exchange rates, Moscow Exchange stocks (₽), US stocks ($) and crypto, inspired by
the macOS **Stocks** app and styled with Material You. Written entirely in **Rust**
([egui](https://github.com/emilk/egui), tokio, reqwest, SQLite) — no Electron, no WebView, no Node.js:
one ~8.5 MB `.exe` without an installer.

[Русская версия](README.ru.md)

![Full window: watchlist, interactive chart and key metrics](docs/screenshots/expanded-en.png)

![Scrubbing the chart shows the price and date under the cursor](docs/screenshots/expanded-scrub-en.png)

![Selecting a range shows the change between two points](docs/screenshots/expanded-range-en.png)

### Compact widget mode

<p align="center">
  <img src="docs/screenshots/widget-list-en.png" alt="Widget: dark theme" width="400">
  <img src="docs/screenshots/widget-light-en.png" alt="Widget: light theme" width="400">
</p>

<p align="center">
  <img src="docs/screenshots/widget-ticker-en.png" alt="Widget: ticker" width="820">
</p>

<p align="center">
  <img src="docs/screenshots/widget-table-en.png" alt="Widget: table" width="400">
  <img src="docs/screenshots/widget-grid-en.png" alt="Widget: grid" width="400">
</p>

## Features

- **Two window modes**, switched from the title bar, the tray, or by double-clicking the widget:
  - *Full window* — a frameless window with its own title bar: the watchlist on the left, the selected ticker on the right;
  - *Compact widget* — a transparent desktop widget (list, table, ticker or grid) that remembers its position.
- **Watchlist:** search across all sources at once with autocomplete, 1D mini charts, prices and colored change
  badges. Clicking a badge cycles the whole list between **percent → points → day range**. Drag rows to reorder;
  right-click to remove a ticker or show it in the tray tooltip.
- **Ticker details:** big price, change over the selected period, market status and update time, timeframes
  **1D · 1W · 1M · 3M · 6M · YTD · 1Y · 5Y**, and a 3×2 grid of key metrics: open, previous close, day range,
  the range over the selected period (the year on 1D) as a bar with low, high and the current price, period change,
  currency and source.
- **Interactive chart:** a smooth line with a gradient fill, a dashed baseline (previous close for 1D, period start
  otherwise), green or red depending on where the price ends. Hover to scrub: a crosshair and marker follow the
  cursor, and the header shows the exact price and date of that point.
- **Change between two points:** drag across the chart or click two points to see the change between them — in points,
  percent and the dates of both ends. Esc or switching the ticker or timeframe clears the selection.
- **Windows integration:** Mica / Acrylic / Blur glass, rounded corners, resize from the edges, “Always on top”,
  close to tray, a global hotkey (**Alt+Shift+C** by default) to show or hide the window, start with Windows
  (`HKCU\…\Run`). The tray menu toggles visibility, mode and “always on top”; its tooltip shows the main ticker’s price.
- **Data:** Bank of Russia, MOEX ISS, Yahoo Finance and CoinGecko behind one `MarketDataProvider` trait, with fallbacks
  (CoinGecko → Yahoo when rate-limited or for 5Y, Bank of Russia pairs → MOEX FX market intraday). Requests run
  in parallel on tokio; one failing source never affects the others.
- **Local cache in SQLite:** last quotes, chart series per timeframe (90 s for 1D up to 6 h for 1Y/5Y) and long-lived
  API responses. Switching tickers and timeframes is instant from the cache, with a background refresh. Offline, the
  app shows cached data with an indicator.
- **Low resource use:** polling pauses while the window is minimized or hidden; idle CPU stays around 0.1 %.
- **Settings** (theme, Dynamic Color, fonts, layouts, update interval, window behavior, JSON export/import) open as
  a screen inside the full window. **Russian and English UI.**

## Download

Grab the latest build from [**Releases**](https://github.com/DmitryGrigorov/widget_currencies/releases/latest):
`WidgetCurrencies.exe` (or the same file in a `.zip`). There is nothing to install — put it anywhere and run it.
Settings from version 2 are picked up automatically.

Windows 10/11 x64 is required. The binary is not code-signed, so SmartScreen may warn:
click **More info → Run anyway**.

## Resource use (v3.1.1, 14 tickers, Windows 11)

| Mode | RAM (working set) | CPU idle | Dedicated VRAM |
| --- | --- | --- | --- |
| Full window | 158 MB | 0.09 % | 21 MB |
| Compact widget | 106 MB | 0.07 % | 13 MB |
| Full window minimized (polling paused) | 92 MB | 0.1 % | 21 MB |

## Building

Requirements: Rust (stable, MSVC toolchain) and Visual Studio Build Tools with “Desktop development with C++”.

```powershell
cargo run
```

Open the settings right away (tab 0–3):

```powershell
cargo run -- --settings 2
```

Release build — `WidgetCurrencies.exe` and a `.zip` in the `release\` folder:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\release.ps1
```

Network tests for all sources and all timeframes (skipped by default):

```powershell
cargo test -- --ignored --nocapture --test-threads=1
```

## Project structure

```
src/
├─ main.rs          single instance, transparent root window, eframe start
├─ app.rs           window modes, title bar actions, tray and hotkey actions, pause when hidden
├─ expanded.rs      full window: title bar, resize edges, watchlist with search and drag-and-drop, detail panel
├─ chart.rs         interactive chart: smooth curve, gradient fill, baseline, axes, scrubbing, range selection
├─ view.rs          compact widget scene: list / table / ticker / grid
├─ settings.rs      settings screen with Live Preview
├─ theme.rs         Material You tokens from the seed color, egui style
├─ config.rs        config.json in %APPDATA%\widget_currencies (migrated from v2)
├─ i18n.rs, format.rs, fonts.rs, platform.rs (tray, hotkey, autostart, glass, DWM corners)
└─ data/
   ├─ mod.rs        model, timeframes, MarketDataProvider trait, tokio runtime
   ├─ service.rs    quote polling, chart series: cache first, then background refresh
   ├─ store.rs      SQLite cache: quotes, candles + series_meta, http_cache
   ├─ net.rs        reqwest with retries, per-host circuit breaker, MOEX HTTPS→HTTP fallback
   ├─ cache.rs      TTL memo in memory and SQLite
   └─ cbr.rs, moex.rs, yahoo.rs, coingecko.rs
```

## Notes on data sources

- **Bank of Russia:** today’s rates from `cbr-xml-daily.ru`, history from the official `cbr.ru/scripts/XML_dynamic.asp`.
  The official rate is set once a day, so 1D/1W charts for ruble pairs use the MOEX FX market (CETS); the chart says so.
- **MOEX** data is delayed by about 15 minutes without a subscription. `iss.moex.com` uses a certificate signed by the
  Russian Trusted Root CA; without it in the Windows store the app falls back to HTTP for this public data.
- **Yahoo Finance** is an unofficial keyless API (at most 4 requests in parallel, `query2` as a fallback host).
- **CoinGecko** free access is rate-limited and gives one year of history; the app falls back to Yahoo (`BTC-USD`).

## Limitations

- The full window has no taskbar button; use the tray icon or the hotkey.
- Native glass (Acrylic / Mica) is rectangular in compact mode, so the card corners are not rounded with it.
- A locked compact widget ignores clicks; unlock it from the tray or the settings.
