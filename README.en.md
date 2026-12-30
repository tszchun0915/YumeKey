<p align="center">
  <img src="assets/icon.png" width="96" alt="YumeKey Logo" />
</p>

<h1 align="center">YumeKey</h1>

<p align="center">
  <b>100% AI-Built</b> — A native Rust keyboard macro &amp; background mouse auto-clicker for Windows<br/>
  <sub>Local &amp; portable · Hardware scan codes · Auto-update · 5 languages supported</sub>
</p>

<p align="center">
  <b>🌐 Languages</b><br/>
  <a href="README.md">正體中文</a> · <a href="README.zh-CN.md">简体中文</a> · <b>English</b> · <a href="README.ko.md">한국어</a> · <a href="README.th.md">ไทย</a>
</p>

---

## ⬇ Direct Download (v5.3.0)

Go to **[Releases](../../releases/latest)** on the right to download:
- **`YumeKey.exe`**: Single portable executable, ready to run (built-in one-click background download & replace, with optional silent auto-update).
- **`YumeKey.zip`**: Zip archive containing `YumeKey.exe` and this README.

---

## 🚨 Emergency Hotkeys (Always Active)

| Hotkey | Action | Description |
| :--- | :--- | :--- |
| **`Ctrl + Alt + Shift + Q`** | Force Quit | Immediately exits YumeKey (even while looping or locking hotkeys) |
| **`Ctrl + Alt + Shift + X`** | Emergency Stop Macros | Immediately stops all running macros and releases all keys |

---

## ✨ Key Features

- **Local & Portable**: No account, no ads, no telemetry. Optionally checks GitHub for updates on launch (can be disabled or set to silent background auto-update in Settings).
- **Lightweight & Fast Native Rust**: Hardware scan-code output, automatic re-detection after game anti-cheat restarts, and self-healing keyboard/mouse hooks.
- **Easy Sharing**: All settings and macros are stored as plain JSON, supporting key remapping and merge-by-name—share with friends and remap game keys once.
- **13 Themes in 4 Groups + Custom Theme Creator**: `Auto / Black / White`, `Light Themes`, `Dark Themes`, and `Custom Themes` in 4 horizontal rows (mouse-wheel scrolls sideways), with OSD notifications synced to the active theme.
- **5 Unicode Languages**: Built-in Traditional Chinese, Simplified Chinese, English (default), Korean, and Thai—instant switching with no garbled text.

---

## 🧭 Quick Start Guide

### 1. Create & Auto-Match Target Apps
1. Click **`＋`** on the title bar to add a profile (or **`Rename`**), switch between **`[Single]` / `[Multi]` / `[Regex]`**, and drag the crosshair onto the target game or app window.
2. Check **`Auto`** at the top right to automatically switch profiles when the foreground window changes.

### 2. Build Macros & Actions
1. Go to **`Macros → Profile Editor`**, click **`＋`** to create a macro, set the trigger key and mode (**Hold / Toggle / Once**).
2. Supported step types:
   - **`+ Game Key` / `+ Key`**: Press, release, click, and combos (distinguishes left/right Ctrl, Alt, Shift, Win, and mouse side buttons/wheel).
   - **`+ Open`**: Launch files, PowerShell, Snipping Tool, or **Voice Typing (two-stage bypass for game `DISCL_NOWINKEY`)** even when Win is locked, with "Focus Window" and "Run as Admin" options.
   - **`+ Text`**: Supports "Paste Mode" (restores clipboard automatically) and character-by-character Unicode typing.
   - **`+ Loop` / `+ Wait` / `+ Coords` / `+ Note`**: Loop control and timeline keyboard/mouse preview.
3. **List Shortcuts**: `Ctrl` multi-select, marquee box-select, `↑↓ / Shift+↑↓`, `Space` to toggle enable/disable, **Right-click / `F2` to rename**, and `Ctrl+Z` to undo.

### 3. Typing Detection
- Check **`Pause on Typing`** in the left sidebar and click **`⚙`** next to it to choose whether to **Pause Macros**, **Keep Running**, or **Switch to a Typing Profile** (single-layer overlay that auto-reverts when leaving the input box or closing the game), plus an independent option to temporarily unlock `Alt+Tab` while typing.

### 4. Background Mouse Clicker
- Switch to the **`Auto Clicker`** tab at the top (independent from macro profiles). Drag the crosshair onto the target window and release to add coordinates—clicks run completely in the background without moving your physical cursor.

---

## 📁 Interface Layout & Local Files

- **Top-left Logo**: Quick menu (Settings, Open Config Folder, Save, Import).
- **Top-right Nav Bar**: Fixed **`⛶ Best Fit`** button (calculates optimal window size for the current scale, matching the default startup size).
- **Bottom-left Sidebar**: `Pause on Typing ⚙`, `Lock Alt+Tab`, `⌨ Profile Hotkeys`, `⚙ Settings` (includes the interactive "Features & Guide").
- **Local Data Folder**: Automatically created next to the executable as **`YumeKey_Date/`**:
  - `YumeKey_Date/settings.json` — Theme, scale, language, and app preferences
  - `YumeKey_Date/profiles/*.json` — Macro profiles
  - `YumeKey_Date/clickers/*.json` — Independent auto-clicker profiles
  - `YumeKey_Date/notes_assets/` — Images inserted into notes

---

## 🛡 Administrator Mode & Build from Source

- **Administrator Privileges**: If the target game runs as Administrator, click "Restart as Administrator" in the top banner or enable permanent admin launch in Settings.
- **Build from Source**: Install Rust (`x86_64-pc-windows-msvc`) and run `cargo build --release`.
- **Disclaimer**: This tool is intended for general automation and personal learning. Please follow all applicable software and game terms of service.
