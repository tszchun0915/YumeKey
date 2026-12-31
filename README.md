<div align="center">

<img src="assets/icon.png" width="84" alt="YumeKey Logo" />

# ✨ YumeKey

**The Ultra-User-Friendly, Deeply Customizable Windows Keyboard & Mouse Macro Engine**

🌐 **English** | [正體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | [한국어](README.ko.md) | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#build-from-source)
[![100% AI Built](https://img.shields.io/badge/100%25%20AI--Built-✨-ec4899?style=for-the-badge)](#-about-this-project)
[![Portable](https://img.shields.io/badge/Portable-Zero%20Install-10b981?style=for-the-badge)](#quick-start)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<img src="assets/preview.jpg" width="860" alt="YumeKey UI Preview" />

</div>

---

## 🌟 Why YumeKey? Freedom from Hardware Lock-In

Many people end up buying expensive gaming-brand keyboards or mice solely for macro support — only to deal with heavy, vendor-locked driver suites that require accounts, run background bloat, and tie every macro to a single brand.

**YumeKey gives you flagship-grade automation on ANY hardware:**

| ✨ Advantage | 💡 What You Get |
| :--- | :--- |
| ⌨️ **Works with Any Peripheral** | Office keyboards, custom mechanical boards, ergonomic mice, laptops, or gaming gear — no brand lock-in, ever. |
| 🎨 **UI-Level Deep Customization** | Light & dark themes, custom accent colors, monochrome mode, unified UI scaling, custom window title/icon, and rich Notes with embedded images. |
| 👀 **Visual-First Workflow** | Real-time keyboard, mouse, and joystick-style relative-move preview with playback timeline scrubbing — zero scripting required. |
| ⚡ **Pure Native Rust & Portable** | Single lightweight executable (`YumeKey.exe`), zero telemetry, zero login, all data neatly stored in `YumeKey_Date/`. |

---

## 🚀 Key Features

### 🎛️ Visual Macro Editor & Live Preview
- **Intuitive Step Editing**: Build complex macros visually with multi-select, `Ctrl+Drag` marquee selection, drag-to-reorder with edge auto-scroll, undo/redo, duplicate, and full keyboard navigation (`↑`/`↓`, `Shift+↑`/`↓`, `Ctrl+A`, `Ctrl+C`/`Ctrl+V`, `Delete`, `Enter`/`Esc`/`Tab` in dialogs).
- **Interactive Keyboard, Mouse & Joystick Preview**: Click any step or scrub the playback timeline (with adjustable speed) to watch pressed/held/released keys, mouse buttons, coordinates, and a gamepad-style joystick indicator for relative pixel movement.
- **Cycle Duration Display**: Switch between **Average** or **Min ~ Max** range display in Editor Settings when using random waits.
- **Built-In Recorder**: Capture keyboard edges, mouse clicks, and cursor positions directly into editable steps.

### ⚙️ Complete Trigger & Action Engine
- **3 Flexible Trigger Modes**: **Hold** (repeat while held), **Toggle** (press to start/stop), and **Once** (fire once per press) — supporting single keys, modifier combos, and mouse buttons.
- **Hardware ScanCode Engine**: Powered by Windows `SendInput` ScanCodes and 1ms timer resolution for smooth compatibility with both DirectInput games and desktop apps.
- **Smart Key Handoff**: When a macro finishes, YumeKey reconciles with your real physical keyboard so held keys seamlessly return control to you without sticking.
- **Rich Macro Actions**:
  - 🎮 **Game Keybinds**: Map action names once per profile — rebind a key in one place and every macro updates automatically.
  - ⌨️ **Direct Keys & Mouse**: Tap, Down, Up, repeat by count or duration (`ms`), mouse buttons, and scroll wheels.
  - 🎯 **Coordinate Move (Foreground)**: Screen or app-relative coordinates with crosshair drag-to-pick, supporting **Instant** jump or **Path** (human-like quadratic Bézier curve with ease-in-out timing).
  - 🕹️ **Relative Move (Foreground)**: Move by exact relative pixels (`X` left/right, `Y` up/down) with **Instant** or **Path** mode and zero rounding drift.
  - ⏱️ **Wait / Delay**: Choose **Fixed** (`ms`) or **Random Range** (`min ~ max ms`).
  - 🔁 **Nested Loops**: Repeat blocks by exact count or duration (`ms`).
  - 📂 **Open Target**: Launch apps, folders, URLs, or Windows utilities (with optional admin elevation or focus-existing-window).
  - 💬 **Send Text**: Type Unicode directly or paste reliably via clipboard (auto-restoring your previous clipboard).
  - 📝 **Visual Notes**: Add clean section markers inside long macros with zero runtime overhead.

### 🖱️ Background Auto Clicker
- Runs independently in the **background** (`PostMessageW`) inside your target window without hijacking your cursor.
- Supports multi-point cycling, crosshair drag-to-pick window coordinates, left/right/middle/double clicks, fixed or random intervals, and separate preset files.

### 📁 Smart Profiles & Effortless Sharing
- **Flexible Window Scoping**: Target a **Single App**, **Multiple Apps**, **Regex pattern** (with built-in Regex cheat sheet & crosshair drag-to-add), or **Global**.
- **Auto Profile Switching**: Optionally detect the foreground window and switch to the matching profile automatically.
- **Global Profile Hotkeys**: Jump straight to any profile or cycle through multiple profiles bound to the same shortcut.
- **Startup Profile**: Choose **Remember Last Used** or lock startup to a specific profile.
- **One-Click Share & Cross-Profile Paste**: Export/import a **single macro**, **selected macros**, or **all macros** (automatically bundling referenced Game Keybinds), or copy & paste across profiles with `Ctrl+C` / `Ctrl+V`.

### 🛡️ Smart Guards & Safety
- **Typing Pause**: Detects Windows IME / caret typing state to pause macros (or switch to a dedicated typing profile) while chatting, then resumes immediately. Configurable for Global mode.
- **Alt+Tab Lock (Off by default)**: Optional guard to prevent accidental window switches, with configurable Global mode behavior and smooth native Alt+Tab when disabled.
- **Emergency Panic Hotkeys** *(always active)*:
  - `Ctrl + Alt + Shift + X` — Immediately disable all macros and release keys.
  - `Ctrl + Alt + Shift + Q` — Force-quit YumeKey immediately.

### 🎨 Deep UI Customization & Notes
- **Themes & Scaling**: Built-in light & dark palettes, custom accent themes, monochrome mode, unified UI scaling, and one-click **Fit Size**.
- **Custom Branding**: Personalize the window title and icon.
- **Per-Profile Notes**: Clean Word-like notes editor with embedded resizable images saved in `YumeKey_Date/notes_assets/`.
- **One-Click Updater**: Check and update directly from GitHub Releases while keeping all your data intact.

---

## 📦 Quick Start

1. Download `YumeKey.exe` (or `YumeKey.zip`) from [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest).
2. Place `YumeKey.exe` in any folder and run it *(run as Administrator if targeting elevated apps/games)*.
3. All data is stored portably next to the executable in `YumeKey_Date/`:
   - `settings.json` — App preferences, theme & language
   - `profiles/*.json` — Macro profiles, keybinds & notes
   - `clickers/*.json` — Background auto-clicker presets
   - `notes_assets/` — Embedded images for the Notes tab

---

## 🛠️ Build from Source

Requires Windows 10/11 and the Rust toolchain (`cargo`):

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

The compiled binary will be at `target/release/YumeKey.exe`.

---

## 🤖 About This Project

> **Note:** This application is **100% AI-built** — designed, coded, refined, and documented collaboratively through AI-driven development.

---

## 📄 License

MIT License — see [LICENSE](LICENSE).