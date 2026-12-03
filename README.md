# Quotes Widget — a Material You desktop widget for Windows

A transparent desktop widget for exchange rates, Moscow Exchange stocks (₽), US stocks ($) and crypto.
Written entirely in **Rust** with [egui](https://github.com/emilk/egui) — no Electron, no WebView, no Node.js:
one ~6 MB `.exe` without an installer. Colors come from Material You Dynamic Color
([`material-colors`](https://crates.io/crates/material-colors), SchemeTonalSpot).

[Русская версия](README.ru.md)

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

### Settings window

![Settings: currencies and tickers](docs/screenshots/settings-instruments-en.png)

![Settings: fonts and layout](docs/screenshots/settings-layout-en.png)

![Settings: light theme and Dynamic Color](docs/screenshots/settings-theme-light-en.png)

## Features

- **Truly transparent, frameless window.** Card background from 0 to 100 %, “floating” numbers with a text
  shadow, and native Windows glass under the widget (Acrylic / Blur / Mica).
- **Window behavior.** Drag from anywhere; lock the position with click-through; window levels
  “Always on top”, “Normal” and “On the desktop”; a “Ghost” mode that fades the widget under the cursor.
  The widget sizes itself to its content and remembers its position.
- **Tray menu.** Settings, Refresh now, Lock position, Reset position, Show / hide, Start with Windows
  (checkbox), Exit. A left click on the icon opens the settings.
- **Autostart** through `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with `--autostart`. The release
  build is a GUI-subsystem app, so it starts silently without a console. Launching the `.exe` a second time
  opens the settings of the running widget.
- **Data sources:**
  - Bank of Russia rates via `cbr-xml-daily.ru`, including cross rates such as USD/KZT;
  - MOEX ISS for TQBR stocks and SNDX indices;
  - the Yahoo Finance chart API;
  - CoinGecko.

  Every row has a sparkline for the day or the week, market status and update time. Sources are polled in
  parallel; a failing one never affects the others, and the widget falls back to the last cached quotes.
- **Layouts:** list, table, scrolling or static ticker, grid. Instruments can be grouped into blocks or tabs.
- **Material You settings window** with four tabs and a Live Preview that draws exactly the same scene as the
  widget. The config is saved automatically to `%APPDATA%\com.quoteswidget.desktop\config.json` and can be
  exported or imported as JSON. Any installed Windows font can be used.
- **Russian and English UI.** The RU / EN switch sits in the settings header and also changes the widget and the tray menu.

## Download

Grab the latest build from [**Releases**](https://github.com/DmitryGrigorov/widget_currencies/releases/latest):
`WidgetCurrencies.exe` (or the same file in a `.zip`). There is nothing to install — put it anywhere and run it.

Windows 10/11 x64 is required. The binary is not code-signed, so SmartScreen may warn:
click **More info → Run anyway**.

## Building

Requirements: Rust (stable, MSVC toolchain) and Visual Studio Build Tools with “Desktop development with C++”.

Run in development mode:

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

Network tests for all four sources (skipped by default):

```powershell
cargo test -- --ignored
```

## Project structure

```
widget_currencies/
├─ Cargo.toml
├─ build.rs                   # exe icon and file description
├─ assets/                    # icon.ico, icon.png, tray.png
├─ scripts/release.ps1        # release build into .\release
└─ src/
   ├─ main.rs                 # single instance, transparent root window, eframe start
   ├─ app.rs                  # widget window, background quotes thread, tray actions, window state
   ├─ view.rs                 # widget scene: list / table / ticker / grid, chips, sparklines, status line
   ├─ settings.rs             # settings window (second native window) with Live Preview
   ├─ theme.rs                # Material You tokens from the seed color, egui style
   ├─ config.rs               # config.json (same format as before), defaults, atomic save
   ├─ i18n.rs                 # RU/EN: the key is the Russian text, EN dictionary inside
   ├─ format.rs               # prices, changes, dates for RU and EN
   ├─ fonts.rs                # Windows fonts from the registry, one egui family per weight
   ├─ platform.rs             # tray, autostart, single instance, click-through cursor check, glass
   └─ quotes/                 # HTTP with retries + circuit breaker, TTL cache, cbr / moex / yahoo / coingecko
```

## Notes on data sources

- **MOEX** data is delayed by about 15 minutes without a subscription.
- `iss.moex.com` uses a certificate signed by the **Russian Trusted Root CA**, which Windows does not trust
  by default. The app tries HTTPS first and falls back to `http://iss.moex.com` on a TLS error (public market data).
  HTTPS uses the Windows certificate store, so installing that root certificate in Windows keeps MOEX on HTTPS.
- **Yahoo Finance** is an unofficial keyless API: one request per ticker, at most 4 in parallel, with `query2` as a fallback host.
- **CoinGecko** has a small free quota, so responses are cached for at least 55 seconds.
- HTTP runs in a background thread (`ureq` + Windows TLS) with a browser User-Agent, timeouts and retries.
- Archived Bank of Russia rates are cached on disk (`memo.json`), the last quotes in `quotes.json`.

## Limitations

- “On the desktop” keeps the window below others (`always_on_bottom`); Win+D hides it.
- Native glass (Acrylic / Mica) is rectangular and covers the whole window, so card corners are not rounded with it.
- There is no CSS-style blur of the card itself any more; use Windows glass to blur what is behind the widget.
- A locked widget ignores clicks; unlock it from the tray or the settings.
