<div align="center">

<img src="assets/icon.png" width="88" alt="YumeKey Logo" />

# ✨ YumeKey

**A Fast, Visual, Hardware-Independent Keyboard & Mouse Macro Engine for Windows**

🌐 **English** | [正體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md) | [한국어](README.ko.md) | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#build-from-source)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/tszchun091x)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/preview_light.jpg" alt="YumeKey 5 Light Themes" /><br />
      <sub><b>☀️ Light Themes</b> — Macho Pink · Shiba Gold · Goblin Mint · Sky Blue · Dream Violet</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/preview_dark.jpg" alt="YumeKey 5 Dark Themes" /><br />
      <sub><b>🌙 Dark Themes</b> — Pure Black · Gray Cat · Dark Reaper · Green Pepper · Night Rain</sub>
    </td>
  </tr>
</table>

</div>

---

## 💡 What Is YumeKey?

**YumeKey** is a portable, native Rust macro and background auto-clicker utility for Windows 10/11. It brings flagship-grade visual macro automation to **any keyboard or mouse**—office boards, custom mechanical keyboards, laptops, or gaming peripherals—with **zero brand lock-in, zero scripting, and zero background bloat**.

### Everyday & Gaming Use Cases
| Scenario | How YumeKey Helps |
| :--- | :--- |
| 🎮 **Gaming Combos & Rapid-Fire** | Trigger multi-step sequences by **Hold**, **Toggle**, or **Once** with 1ms ScanCode timing and zero stuck keys. |
| 🖱️ **Background Auto-Clicking** | Click fixed or multi-point coordinates inside a target window in the background (`PostMessageW`) while your real cursor stays free. |
| 💼 **Office & Daily Productivity** | Paste canned replies (Unicode/CJK-safe with automatic clipboard restore), switch exact Windows IME profiles, or launch apps and URLs in one press. |
| 🤝 **Shareable Game Profiles** | Map logical actions in **Keybinds** once and link triggers to them—when a friend imports your `.json` and rebinds their own keys, every macro updates automatically. |

---

## 🆚 Why YumeKey?

| Feature | ✨ YumeKey | 🖱️ Gaming Brand Drivers | 📜 AutoHotkey / Scripts |
| :--- | :---: | :---: | :---: |
| Works with **any** keyboard & mouse | ✅ Yes | ❌ Locked to brand | ✅ Yes |
| **Visual Editor** (zero code needed) | ✅ Live timeline & keyboard | ⚠️ Basic list | ❌ Code only |
| **Compact Mini Floating Mode** + Pin | ✅ `320×440` overlay | ❌ Heavy full window | ❌ DIY |
| **1U Keymap Overview** (Numpad + Mouse) | ✅ Interactive map | ⚠️ Brand-specific | ❌ None |
| **Background Auto Clicker** | ✅ Built-in (multi-point) | ❌ Foreground only | ⚠️ Manual script |
| **Exact Windows TSF IME Switcher** | ✅ Per-IME profile | ❌ None | ⚠️ Complex Win32 |
| **Portable / No Login / No Telemetry** | ✅ Single `.exe` | ❌ Account + bloat | ✅ Yes |

---

## 📸 What Makes YumeKey Different

<table>
  <tr>
    <td align="center" width="33.3%">
      <img src="assets/feature_mini.jpg" alt="Compact Mini Floating Mode" /><br />
      <sub><b>🪟 Compact Mini Mode + Pin</b><br />Float unobtrusively over games with instant macro & guard toggles.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="assets/feature_keymap.jpg" alt="1U Keymap Overview" /><br />
      <sub><b>⌨️ Interactive 1U Keymap</b><br />See every bound key across 15U + Numpad + Mouse; click to jump or bind.</sub>
    </td>
    <td align="center" width="33.3%">
      <img src="assets/feature_clicker.jpg" alt="Background Auto Clicker" /><br />
      <sub><b>🖱️ Background Auto Clicker</b><br />Multi-point <code>PostMessageW</code> clicking while your cursor stays 100% free.</sub>
    </td>
  </tr>
</table>

---

## 🚀 Standout Features

### 🪟 Compact Mini Floating Mode & Always on Top
- Click the title-bar **Mini Mode** button to collapse YumeKey into a sleek, resizable floating widget (`320×440`, shrinkable down to `280×340`) keeping only your **Profile switcher**, **Master toggle**, **Macro list**, **Auto-Clicker crosshair & points**, and **Typing Pause / Alt+Tab Lock**.
- Pair with **Always on Top (📌)** so controls stay reachable without blocking your game or workspace.

### 🎛️ Visual Editor, Live Preview & 1U Keymap Overview
- **Clean Single-Row Toolbar**: Multi-select, `Ctrl+Drag` marquee select, drag-to-reorder, undo/redo, duplicate, and full keyboard navigation. Core steps are one click away while advanced steps stay tucked inside `+ ▾`.
- **Interactive Preview Panel**: Scrub the timeline (with speed control) to watch live pressed/held keys, mouse clicks, and a joystick-style directional indicator for relative movement.
- **Full 1U Keymap Overview**: Precision 15U main layout + full Numpad (`2U +`, `2U Ent`, `Num.`) + minimal Mouse diagram. Click any lit key to jump to its macro, or click any blank key to bind immediately.
- **Built-In Recorder**: Record keyboard edges, mouse clicks, and simple or 1:1 detailed mouse paths directly into editable steps.

### 🔗 Game Keybinds & Auto-Syncing Triggers
- Define logical game actions once in **Keybinds** (e.g., *Dodge*, *Skill 1*).
- Both macro steps **and** macro triggers can link to a Game Keybind (`🔗 Skill 1`)—rebind a key once and every linked macro updates automatically across the entire profile (and stays synced even when the link selector is hidden for clean sharing).

### ⚙️ Hardware-Grade Engine & Rich Actions
- **1ms ScanCode Engine + Smart Key Handoff**: Uses Win32 `SendInput` ScanCodes and reconciles physical key states when a macro stops—so movement keys never stick.
- **3 Trigger Modes + Optional Pass-Through**: **Hold**, **Toggle**, or **Once**, with optional **Swallow / Pass Key** control in Editor Settings.
- **Complete Action Set**:
  - ⌨️ **Keys & Game Keys**: Tap, Down, Up, repeat by count or duration (`ms`), mouse side buttons & 4-way scroll.
  - 🎯 **Absolute Move**: Screen or window-relative coordinates with crosshair drag-to-pick, **Instant** or **Smooth** Bézier path.
  - 🕹️ **Relative Move (Exact Pixel / 3D Raw)**: Default **Exact Pixel** mode is immune to Windows pointer acceleration (100% consistent distance between Instant and Smooth); switch to **3D Raw** for FPS camera rotation.
  - 🈯 **Native Windows TSF IME Switcher**: Enumerate and switch exact IME profiles under the same language plus English/Native mode.
  - 💬 **Send Text**: Unicode/CJK-safe clipboard **Paste** mode (auto-restores your clipboard, works even in legacy ANSI games) or direct **Type** mode.
  - ⏱️ **Wait (Fixed / Random)**, 🔁 **Nested Loops**, 📂 **Open App/URL**, and 📝 **Step Notes**.

### 🖱️ Background Auto Clicker & Smart Guards
- **Background Clicker**: Sends clicks directly to a target window (`PostMessageW`) without hijacking your cursor; supports multi-point cycling, crosshair coordinate picker, and separate preset files.
- **Smart Auto-Switch Profiles**: Match by **Single App**, **Multi-App**, **Regex** (with built-in Regex guide), or **Global**, plus global profile-switching hotkeys.
- **Typing Pause & System Guard**: Automatically pauses macros (or switches to a dedicated typing profile) while chatting, with granular controls for `Alt+Tab`, `Alt+F4`, and `Win` keys.
- **Deep Customization**: 13 built-in light/dark themes, custom accent color, monochrome mode, unified UI scaling, rich Notes with embedded images, custom title/icon, and built-in GitHub auto-updater.

---

## 🧭 3-Step Quick Start

1. **Download & Run**: Grab `YumeKey.exe` (or `YumeKey.zip`) from [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest) and run it from any folder.
2. **Create a Profile & Bindings**: Pick or add a profile at the top, enable **Auto** to match your game window, and optionally map your in-game keys in **Keybinds** before adding steps in **Profile Editor**.
3. **Turn On & Go**: Toggle the top-right **Master Switch** on. Click **Mini Mode** + **Pin (📌)** whenever you want a compact floating control panel.

---

## 📌 Essential Setup Guide & Pro Tips

| Topic | Recommended Setting / Important Note |
| :--- | :--- |
| 🛡️ **Macros Not Working in a Game?** | If the target game runs with elevated privileges, **run YumeKey as Administrator** (or enable auto-elevation in *Settings → System & Startup*) so Windows allows input hooks. |
| 🎯 **Relative Move: Exact Pixel vs. 3D Raw** | Keep **Exact Pixel** (default) for 2D UI or fixed-pixel distances—it bypasses Windows pointer acceleration so *Instant* and *Smooth* travel the exact same distance. Switch to **3D Raw** only for 3D/FPS camera rotation. |
| 💬 **Chatting Without Misfires** | Enable **Typing Pause** in the left sidebar and set your in-game chat key (e.g., `Enter`). You can either pause macros while typing or auto-switch to a dedicated typing profile. |
| 🈯 **Sending CJK Text & Switching IMEs** | Use **Paste** mode for Send Text so legacy ANSI games never garble characters (your original clipboard is restored automatically). Use the **IME Switch** step when you need to jump between specific Windows TSF input methods. |
| 🔄 **Auto Profile Matching Priority** | Matching runs in strict order: **Exact / Multi-App `.exe`** > **Wildcards (`*` / `!exclude`)** > **Regex**. A blank target never auto-matches; use **Global** as your fallback. |
| 🔒 **Alt+Tab Behavior** | **Unchecked**: pressing `Alt+Tab` immediately pauses active macros and lets you switch windows cleanly. **Checked (`Lock Alt+Tab`)**: blocks accidental window switching during gameplay. |
| 🤝 **Sharing Profiles Cleanly** | Map keys in **Keybinds** and link triggers (`🔗 Skill 1`). If you want a cleaner view for friends, hide the link dropdown in *Editor Settings*—automatic keybind syncing still stays active in the background. |

### 🚨 Emergency Panic Hotkeys *(Always Active)*
| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Alt + Shift + X` | Immediately disable all macros and release all keys |
| `Ctrl + Alt + Shift + Q` | Force-quit YumeKey immediately |

### 📁 Portable Data Structure (`YumeKey_Date/`)
All settings live neatly beside `YumeKey.exe`:
- `settings.json` — Preferences, theme, scaling, and language
- `profiles/*.json` — Macro rules, game keybinds, and per-profile notes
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

The compiled executable will be at `target/release/YumeKey.exe`.

---

## ☕ Support & About

- If YumeKey saves you time or elevates your setup, consider supporting the project on [**Buy Me a Coffee**](https://buymeacoffee.com/tszchun091x)!
- **100% AI-Built**: From architecture and Win32 engine code to UI polish and 5-language documentation, YumeKey is built collaboratively with AI.

---

## 📄 License

MIT License — see [LICENSE](LICENSE) for details.
