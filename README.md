<div align="center">

<img src="assets/showcase/banner.png" alt="Desktop Clock for Windows — Hero Banner" width="100%" />

<br />

<h1>Desktop Clock for Windows</h1>

<p>
  <strong>Ultra-lightweight native Win32 desktop clock for Windows 11, written in Rust.</strong><br />
  Crisp Space Mono typography, Windows 11 Fluent UI, live timers &amp; daily alarms — engineered for near-zero RAM and CPU usage.
</p>

<p>
  <img src="https://img.shields.io/badge/Windows-11%20%2F%2010-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 11 / 10" />
  <img src="https://img.shields.io/badge/Rust-Native%20Win32-F74C00?style=for-the-badge&logo=rust&logoColor=white" alt="Rust Native Win32" />
  <img src="https://img.shields.io/badge/Footprint-~3%20MB%20RAM%20%C2%B7%200%25%20Idle%20CPU-4CD99B?style=for-the-badge&labelColor=14171C" alt="Low RAM and CPU" />
  <img src="https://img.shields.io/badge/Version-1.4.0-1C2028?style=for-the-badge&labelColor=14171C" alt="Version 1.4.0" />
</p>

<p>
  <strong>English</strong> &nbsp;·&nbsp; <a href="README.tr.md">Türkçe</a>
</p>

</div>

---

## Why Desktop Clock?

Most modern desktop widgets wrap a browser engine (Electron / WebView2) and consume 150–400 MB of RAM just to render the time. **Desktop Clock** is built directly on native **Rust + Win32 GDI** with zero external UI frameworks:

| Architecture Choice | Benefit |
| :--- | :--- |
| **Pure Native Win32 + GDI** | Single lightweight executable, instant cold start, ~3 MB idle RAM. |
| **Coalesced Timer Wakeups** | Sleeps via `SetCoalescableTimer` — wakes once a minute by default (or once a second when seconds/timers are active) for **~0% idle CPU**. |
| **Cached Surface & Font Handles** | Reuses DIB surfaces and `HFONT` handles across ticks to eliminate per-second kernel GDI allocation churn. |
| **Dynamic System DLL Loading** | `dwmapi.dll` and `comdlg32.dll` are loaded on demand and released immediately — keeping shell & DWM DLLs off the idle clock's import table. |
| **On-Demand UI Teardown** | The Fluent context menu, Options window, and modal input dialogs allocate zero memory when closed. |

---

## Redesigned Windows 11 Fluent UI

<div align="center">
  <img src="assets/showcase/ui-showcase.png" alt="Redesigned Fluent Options Window and Right-Click Context Menu" width="100%" />
</div>

- **Automatic Dark & Light Theme Sync** — Reads Windows theme preference and applies native Windows 11 rounded corners and immersive dark/light title bars via DWM.
- **Fluent Right-Click Context Menu** — One-click `0% · 25% · 50% · 75% · 100%` transparency selector, inline seconds toggle, live timer status dots, and clean submenus.
- **Zero-Flicker Options Window** — Double-buffered GDI rendering, smooth hover states, interactive transparency sliders, one-click style presets (**Minimal Mint**, **Obsidian Glass**, **Warm Amber**, **Pure White**), and a **Dark / Light / Grid** live preview backdrop switcher.

---

## Styles, Timers & Multi-Monitor Placement

<div align="center">
  <img src="assets/showcase/features-bento.png" alt="Clock Styles, Timers, Daily Alarms, and Multi-Monitor Map" width="100%" />
</div>

### Getting Started

Run `MasaustuSaati.exe`. The clock opens at the top center of your primary display by default:

- **Move:** Drag anywhere on the clock to reposition it across displays.
- **Menu:** Right-click the clock to open the Fluent context menu. At **100% background transparency**, right-click any digit to open the menu.
- **Click-to-toggle timers:** Click the **Stopwatch** or **Countdown** panel beneath the clock to start, pause, or resume it.

### Options Overview

- **General** — Toggle **Start with Windows** and **Show seconds** (updates once a minute when off, once a second when on).
- **Appearance** — Pick one-click presets or customize font, independent pixel sizes (`14–96 px`) for hours, minutes, and seconds, digit & background colors, and background transparency (`0–100%`). Preview changes live on Dark, Light, or Checkerboard backdrops.
- **Position** — View connected monitors in their real Windows layout with taskbar bounds and center guides. Drag the marker directly, choose an alignment dock, set inset (`0 px` docks flush with the edge), or rotate smoothly (`-180°` to `180°`) with bilinear anti-aliasing and quick `0° / 45° / 90°` buttons.
- **Timers & Alarms** — Independently style the Stopwatch and Countdown panels (visibility toggle, font, digit & background colors, transparency slider), configure the countdown duration (`HH:MM:SS`), and manage up to 12 daily alarms (`HH:MM`).

> Panel styles, countdown duration, and alarms persist in `%LOCALAPPDATA%\MasaustuSaati\settings.txt`. Active stopwatch and countdown runs start fresh when the app reopens.

---

## Build from Source

On Windows, install [Rust](https://www.rust-lang.org/tools/install) and the **Microsoft C++ Build Tools**, then run:

```powershell
cargo build --locked --release
```

The standalone executable is created at `target\release\MasaustuSaati.exe`.

---

## License & Credits

Includes **Space Mono Bold** embedded directly into the binary under the [SIL Open Font License 1.1](assets/Space-Mono-LICENSE.txt).
