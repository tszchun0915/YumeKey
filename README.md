<div align="center">

# YumeKey

**The Ultra-User-Friendly, Deeply Customizable Windows Keyboard & Mouse Macro Engine**

**English** | [正體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | [한국어](README.ko.md) | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=flat-square)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-blue?style=flat-square)](#)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square)](#)

</div>

---

## Why YumeKey? Break Free from Gaming-Brand Lock-In

Tired of buying expensive gaming keyboards and mice just to get macro support — only to be stuck with bloated, 500MB+ proprietary drivers like Razer Synapse, Logitech G HUB, or Corsair iCUE that require cloud accounts, hog RAM, and lock your macros to one hardware brand?

**YumeKey sets you free.**

- **Works with ANY keyboard & mouse** — office keyboards, custom mechanical boards, ergonomic mice, laptops, or gaming gear. Never buy a peripheral just for its macro software again.
- **Beyond gaming-brand drivers** — packed with features even flagship gaming suites don't offer: visual keyboard/mouse/joystick preview, playback timeline scrubbing, human-like Bézier mouse trajectories, random-range waits, background auto-clicking, Regex window matching, cross-profile copy/paste, and one-click macro sharing.
- **UI-level customization** — customize themes, accent colors, monochrome mode, unified UI scaling, window title/icon branding, and rich built-in Notes with embedded images.
- **Native Rust, zero bloat, 100% portable** — tiny single executable (`YumeKey.exe`), zero telemetry, zero cloud sign-in, and all settings stored cleanly in a portable `YumeKey_Date/` folder.

---

## Key Features

### Visual Macro Editor & Live Preview
- **Intuitive Step Editor**: Build complex macros visually without writing a single line of script. Supports multi-select, marquee box-select, drag-to-reorder with auto-scroll, undo/redo, duplicate, and keyboard navigation (`↑`/`↓`, `Shift+↑`/`↓`, `Ctrl+A`, `Ctrl+C`/`Ctrl+V`, `Delete`).
- **Real-Time Keyboard, Mouse & Joystick Preview**: Click any step or scrub the playback timeline (with adjustable playback speed) to watch pressed/held/released keys, mouse clicks, coordinates, and a gamepad-style joystick indicator for relative pixel moves.
- **Cycle Duration Display**: View single-cycle duration as either **Average** or **Min ~ Max** range when using random waits.
- **Built-In Action Recorder**: Record keyboard edges, mouse clicks, and cursor positions directly into editable macro steps.

### Complete Action & Trigger Suite
- **Flexible Trigger Modes**: **Hold** (repeat while held), **Toggle** (press once to start/stop), and **Once** (fire once per press) — triggered by any keyboard key, modifier combo, or mouse button.
- **Hardware-Level Input Engine**: Uses Windows `SendInput` with hardware ScanCodes and 1ms timer resolution so macros work reliably across games (including DirectInput titles) and desktop apps alike.
- **Smart Key Handoff**: When a macro finishes, YumeKey automatically checks your real physical keyboard state so held keys seamlessly return control to you without getting stuck.
- **Rich Step Actions**:
  - **Game Keybinds**: Abstract action names mapped once per profile — rebind a key in one place and every macro updates automatically.
  - **Direct Keys & Mouse Actions**: Tap, Down, Up, repeat by count or duration (`ms`), mouse buttons, and scroll wheels.
  - **Coordinate Move (Foreground)**: Screen or app-relative coordinates with crosshair drag-to-pick, supporting **Instant** jump or **Trajectory** (human-like quadratic Bézier curve with ease-in-out timing).
  - **Relative Move (Foreground)**: Move the cursor or camera by exact relative pixels (`X` left/right, `Y` up/down) with **Instant** or **Trajectory** mode and zero rounding drift.
  - **Wait / Delay**: Choose **Fixed** (`ms`) or **Random Range** (`min ~ max ms`).
  - **Nested Loops**: Repeat blocks by exact count or duration (`ms`).
  - **Open Target**: Launch apps, folders, URLs, or Windows utilities (with optional admin elevation or focus-existing-window).
  - **Send Text**: Type Unicode text directly or paste reliably via clipboard (automatically restoring your previous clipboard).
  - **Visual Comments**: Organize long macros with zero-overhead note dividers.

### Background Auto Clicker
- Runs independently in the **background** (`PostMessageW`) inside your target window without hijacking your real cursor.
- Supports multi-point clicking, crosshair drag-to-pick window coordinates, left/right/middle/double clicks, fixed or random intervals, and separate preset files.

### Smart Profiles, Sharing & Automation
- **Flexible Target Scoping**: Scope each profile to a **Single App**, **Multiple Apps**, **Regex pattern** (with built-in Regex cheat sheet & crosshair drag-to-add), or **Global**.
- **Auto Profile Switching**: Optionally auto-detect the foreground window and switch to the matching profile automatically.
- **Global Profile Hotkeys**: Bind hotkeys to jump directly to a profile or cycle through multiple profiles bound to the same shortcut.
- **Startup Profile**: Choose **Remember Last Used** or lock startup to any specific profile.
- **Effortless Sharing**: Export/import a **single macro**, **selected macros**, or **all macros** (automatically bundling any referenced Game Keybinds), or copy & paste macros directly across profiles with `Ctrl+C` / `Ctrl+V`.

### Smart Guards & Safety
- **Typing Pause**: Automatically detects Windows IME / caret typing state so macros pause (or switch to a dedicated typing profile) while you chat, then resume immediately when you're done. Configurable for Global mode.
- **Alt+Tab Lock (Off by default)**: Optional guard to prevent accidental Alt+Tab window switching while gaming, with configurable Global mode behavior and clean unlocked Alt+Tab switching when disabled.
- **Emergency Panic Hotkeys** (always active):
  - `Ctrl + Alt + Shift + X` — Immediately disable all macros and release keys.
  - `Ctrl + Alt + Shift + Q` — Force-quit YumeKey immediately.

### Deep UI Customization & Rich Notes
- **Custom Themes**: Built-in light & dark palettes, custom accent color themes, monochrome mode, and unified UI scaling with one-click Fit Size.
- **Advanced Branding**: Customize the window title and icon to match your personal setup.
- **Per-Profile Notes**: Word-style rich text notes with embedded, resizable images stored locally in `YumeKey_Date/notes_assets/`.
- **Built-In Auto-Updater**: Check and update directly from GitHub Releases without losing any data.

---

## Quick Start

1. Download `YumeKey.exe` (or `YumeKey.zip`) from [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest).
2. Place `YumeKey.exe` in any folder and run it (run as Administrator if targeting elevated games/apps).
3. All data is saved right next to the executable in `YumeKey_Date/`:
   - `settings.json` — App preferences, theme & language
   - `profiles/*.json` — Macro profiles, keybinds & notes
   - `clickers/*.json` — Background auto-clicker presets
   - `notes_assets/` — Embedded images for the Notes tab

---

## Build from Source

Requires Windows 10/11 and the Rust toolchain (`cargo`):

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

The compiled binary will be at `target/release/YumeKey.exe`.

---

## License

MIT License — see [LICENSE](LICENSE).