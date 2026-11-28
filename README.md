# Quotes Widget — a Material You desktop widget for Windows

A transparent desktop widget for exchange rates, Moscow Exchange stocks (₽), US stocks ($) and crypto.
Built with **Tauri 2 + React 18 + TypeScript + MUI v6** and Material You Dynamic Color
(`@material/material-color-utilities`). The installer is ~4–5 MB and the app runs as a single WebView2 process.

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
  shadow, CSS backdrop blur and native Windows glass (Acrylic / Blur / Mica).
- **Window behavior.** Drag from anywhere; lock the position with click-through; window levels
  “Always on top”, “Normal” and “On the desktop”; a “Ghost” mode that fades the widget under the cursor.
- **Tray menu.** Settings, Refresh now, Lock position, Reset position, Show / hide, Start with Windows
  (checkbox), Exit. A left click on the icon opens the settings.
- **Autostart** via `tauri-plugin-autostart` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
  with `--autostart`). The release build uses `windows_subsystem = "windows"`, so it starts silently to the tray.
- **Data sources:**
  - Bank of Russia rates via `cbr-xml-daily.ru`, including cross rates such as USD/KZT;
  - MOEX ISS for TQBR stocks and SNDX indices;
  - the Yahoo Finance chart API;
  - CoinGecko.

  Every row has a sparkline for the day or the week, market status and update time. Failures of one source
  never affect the others: the widget falls back to cached quotes.
- **Layouts:** list, table, scrolling or static ticker, grid. Instruments can be grouped into blocks or tabs.
- **Material You settings window** with four tabs and a Live Preview. The config is saved automatically to
  `%APPDATA%\com.quoteswidget.desktop\config.json` and can be exported or imported as JSON.
- **Russian and English UI.** The RU / EN switch sits in the settings header and also changes the widget and the tray menu.

## Download

Grab the latest build from [**Releases**](https://github.com/DmitryGrigorov/widget_currencies/releases/latest):

- `QuotesWidget-<version>-setup.exe` — **recommended**, per-user installer (no admin rights);
- `QuotesWidget-<version>-x64.msi` — MSI package;
- `QuotesWidget-<version>-portable.exe` — portable build, just run it.

Windows 10/11 x64 with WebView2 is required. The binaries are not code-signed, so SmartScreen may warn:
click **More info → Run anyway**.

When you build it yourself (see below), the same files appear in the `release\` folder.

## Building

Requirements:

- Node.js 20+;
- Rust (stable, MSVC toolchain);
- Visual Studio Build Tools with “Desktop development with C++”.

```powershell
npm install
```

Run the app in development mode (Vite on port 1420 + `cargo run`):

```powershell
npm run app:dev
```

Release build (portable `.exe`, NSIS and MSI), copied to `release\` afterwards:

```powershell
npm run app:build
```

Copy already built files into `release\` again without rebuilding:

```powershell
npm run release:collect
```

`npm run dev` opens the UI in a regular browser for layout work. It has no window or tray features, and
Yahoo requests are blocked by CORS there. Icons are regenerated from `app-icon.svg` with `npm run icons`.

## Project structure

```
widget_currencies/
├─ index.html                 # shared entry point for both windows
├─ src/
│  ├─ App.tsx                 # picks the window by its Tauri label, MUI theme, UI language
│  ├─ i18n.ts                 # RU/EN strings: the key is the Russian text, EN dictionary inside
│  ├─ platform.ts             # Tauri bridge (invoke/events/window) with browser fallbacks
│  ├─ config/                 # defaults, merging, config.json load/save, Live Preview events
│  ├─ services/               # retries + circuit breaker, TTL cache, providers (cbr, moex, yahoo, coingecko)
│  ├─ hooks/                  # quotes polling, window auto-size, ghost-mode cursor, system theme
│  ├─ theme/material.ts       # M3 SchemeTonalSpot → MUI theme, presets, gain/loss colors
│  ├─ widget/                 # Widget (window), WidgetView (layouts), Sparkline (SVG)
│  └─ settings/               # settings window, 4 tabs, shared UI pieces
├─ scripts/collect-release.mjs
└─ src-tauri/
   ├─ tauri.conf.json         # transparent widget window, NSIS/MSI bundles
   └─ src/                    # lib.rs, config.rs, window.rs, tray.rs, net.rs, fonts.rs
```

## Notes on data sources

- **MOEX** data is delayed by about 15 minutes without a subscription.
- `iss.moex.com` uses a certificate signed by the **Russian Trusted Root CA**, which Windows does not trust
  by default. The app tries HTTPS first and falls back to `http://iss.moex.com` on a TLS error (public market data).
  To stay on HTTPS, put the root certificate at
  `%APPDATA%\com.quoteswidget.desktop\russian_trusted_root_ca.cer`. It is trusted for MOEX requests only.
- **Yahoo Finance** is an unofficial keyless API: one request per ticker, at most 4 in parallel, with `query2` as a fallback host.
- **CoinGecko** has a small free quota, so responses are cached for at least 55 seconds.
- All HTTP goes through Rust: no CORS, browser User-Agent, timeouts and a host whitelist.

## Limitations

- “On the desktop” keeps the window below others (`always_on_bottom`); Win+D hides it.
- Native glass (Acrylic / Mica) is rectangular and covers the whole window, so card corners are not rounded with it.
- A locked widget ignores clicks; unlock it from the tray or the settings.
