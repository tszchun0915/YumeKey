<div align="center">

<img src="assets/icon.png" width="88" alt="YumeKey Logo" />

# ✨ YumeKey

**極致順手、免綁硬體品牌的 Windows 視覺化鍵盤滑鼠巨集引擎**

🌐 [English](README.md) | **正體中文** | [简体中文](README.zh-CN.md) | [한국어](README.ko.md) | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#從原始碼建置)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/tszchun091x)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<img src="assets/preview.jpg" width="860" alt="YumeKey 介面預覽" />

</div>

---

## 💡 YumeKey 係咩？30 秒睇明

**YumeKey** 是一款純 Rust 打造的免安裝 Windows 巨集與後台連點工具。無論你用普通辦公鍵盤、客製化機械鍵盤、筆電還是任何品牌滑鼠，都唔使再被臃腫電競驅動綁死、亦唔使寫一行程式碼，即可擁有旗艦級的視覺化巨集體驗。

### 基礎用途與常見場景
| 使用場景 | YumeKey 幫到你乜 |
| :--- | :--- |
| 🎮 **遊戲連招與高頻操作** | 支援 **長按 / 切換 / 一次** 觸發、1ms 硬體掃描碼輸出與智慧防卡鍵交接，順暢相容各類遊戲。 |
| 🖱️ **後台滑鼠自動連點** | 透過 `PostMessageW` 在背景視窗自動點擊多組座標，完全唔搶你真實滑鼠，邊掛機邊正常用電腦。 |
| 💼 **日常辦公與快捷輸入** | 一鍵貼上常用中文／符號（自動還原剪貼簿）、精準切換指定輸入法（如小狼毫／粵拼／US）或開啟工具網址。 |
| 🤝 **設定檔一鍵分享** | 在「鍵位設定」統一映射遊戲按鍵並連結觸發鍵，分享 `.json` 俾朋友後，對方改完自己鍵位全部巨集自動同步。 |

---

## 🆚 為什麼選 YumeKey？（與傳統方案對比）

| 比較項目 | ✨ YumeKey | 🖱️ 電競品牌專屬驅動 | 📜 AutoHotkey / 腳本 |
| :--- | :---: | :---: | :---: |
| 支援 **任何品牌** 鍵盤滑鼠 | ✅ 全面支援 | ❌ 綁定單一品牌 | ✅ 支援 |
| **全視覺化編輯**（免寫程式） | ✅ 即時鍵盤＋時間軸 | ⚠️ 簡陋列表 | ❌ 需手寫腳本 |
| **精簡小視窗模式** ＋ 置頂 | ✅ `320×440` 迷你浮動窗 | ❌ 視窗龐大阻視線 | ❌ 需自行開發 |
| **1U 視覺化鍵位總覽**（含 Numpad／滑鼠） | ✅ 點擊即跳轉或綁定 | ⚠️ 僅限自家型號 | ❌ 無 |
| **後台滑鼠連點器** | ✅ 內建多點後台連點 | ❌ 僅限前台搶鼠標 | ⚠️ 需自行編寫 |
| **Windows TSF 精準輸入法切換** | ✅ 同語系獨立指定 IME | ❌ 無 | ⚠️ 需複雜 Win32 API |
| **免安裝 / 免登入 / 零廣告** | ✅ 單一執行檔 | ❌ 需帳號＋常駐臃腫 | ✅ 支援 |

---

## 📸 實際介面預覽

<table>
  <tr>
    <td align="center" width="38%">
      <img src="assets/preview_editor.png" alt="視覺化巨集編輯器" /><br />
      <sub><b>視覺化巨集編輯器 ＋ 即時鍵鼠時間軸預覽</b></sub>
    </td>
    <td align="center" width="38%">
      <img src="assets/preview_keymap.png" alt="1U 鍵位總覽" /><br />
      <sub><b>精準 1U 鍵位總覽（完整小鍵盤 ＋ 滑鼠）</b></sub>
    </td>
    <td align="center" width="24%">
      <img src="assets/preview_mini.png" alt="精簡小視窗模式" /><br />
      <sub><b>精簡小視窗模式 ＋ 置頂</b></sub>
    </td>
  </tr>
</table>

---

## 🚀 核心賣點與特色功能

### 🪟 精簡小視窗模式 ＋ 視窗置頂
- 點擊標題列切換掣即可一鍵縮成 **`320×440` 迷你浮動窗**（可自由縮放低至 `280×340`），專注保留設定檔切換、總開關、巨集開關、連點準星與底部防護。
- 配搭 **置頂（📌）** 常駐畫面一角，打機時隨時開關巨集與連點又絕不遮擋主視線。

### 🎛️ 視覺化編輯器、時間軸預覽與 1U 鍵位總覽
- **清爽單行工具列**：支援多選、`Ctrl+拖曳` 框選、拖曳排序、復原／重做與完整鍵盤操作；常用 6 大步驟一鍵即加，進階步驟整齊收納於 `+ ▾`。
- **即時預覽面板**：點選步驟或拖曳時間軸（支援倍速播放），即時顯示鍵盤、滑鼠與相對移動搖桿方位。
- **1U 精準鍵位總覽**：標準 15U 主鍵區＋完整 Numpad（含 2 格高 `+`/`Ent` 與獨立 `Num.`）＋極簡滑鼠圖示；亮色鍵一點即跳轉編輯，空白鍵一點即綁定。
- **內建操作錄製器**：直接錄製鍵盤、滑鼠點擊與簡易／1:1 詳盡軌跡，自動轉為可微調步驟。

### 🔗 遊戲鍵位抽象與觸發鍵自動同步
- 在「鍵位設定」統一管理遊戲動作（例如「跳躍」、「道具」）。
- 巨集步驟與**巨集觸發鍵**皆可連結遊戲鍵位（顯示 `🔗 跳躍`），日後更改遊戲鍵位時全部巨集自動更新；即使隱藏連結下拉選單（方便分享設定檔），自動同步仍持續生效。

### ⚙️ 硬體級掃描碼引擎與豐富步驟指令
- **1ms 硬體 ScanCode ＋ 智慧按鍵交接**：巨集結束時自動比對實體按鍵狀態，按住的方向鍵無縫交還控制權，絕不卡死。
- **三種觸發模式 ＋ 可選攔截／放行原鍵**：支援 **長按 / 切換 / 一次**，需要時可於編輯器設定開啟原鍵放行控制。
- **完整指令支援**：
  - ⌨️ **遊戲鍵／直接按鍵與滑鼠**：點擊、按下、鬆開、按次數或時間重複、滑鼠側鍵與四向滾輪。
  - 🎯 **絕對座標移動**：支援螢幕／視窗相對座標、準星拖曳取點，並可選 **瞬移** 或 **平滑貝茲軌跡**。
  - 🕹️ **相對移動（精準像素 / 3D 原始）**：預設 **精準像素** 模式完全免疫 Windows 滑鼠加速（瞬移與軌跡距離 100% 一致）；亦提供 **3D 原始** 模式供 FPS 轉視角使用。
  - 🈯 **Windows TSF 原生輸入法切換**：直接枚舉並精準切換同語系下的獨立輸入法（如繁中下的 **小狼毫 / 粵拼 / US**）及中英輸入狀態。
  - 💬 **輸入文字**：預設中文友善的 **貼上模式**（相容舊版 ANSI 遊戲不亂碼，並自動還原剪貼簿），亦支援直接 **逐字** 輸入。
  - ⏱️ **固定／隨機等待**、🔁 **巢狀迴圈（Loop）**、📂 **打開程式／網址**、📝 **步驟備註**。

### 🖱️ 後台滑鼠連點與智慧安全防護
- **後台滑鼠連點**：獨立於巨集運作，準星拖曳取點、多點輪巡、固定／隨機間隔與獨立預設檔管理。
- **Auto 自動偵測切換**：支援 **單一程式 / 多程式 / 正則表達式（內建教學）/ 全局**，搭配全局設定檔快捷鍵秒切設定。
- **打字暫停與系統放行**：打字時自動暫停巨集（或切換至打字專用設定檔），並可細緻管理 `Alt+Tab`、`Alt+F4`、`Win` 鍵放行規則。
- **深度客製化**：13 套亮／暗主題、自訂強調色、極簡單色模式、統一介面縮放、支援插圖的設定檔備註、自訂視窗標題／圖示，以及內建 GitHub 一鍵自動更新。

---

## 🧭 3 步快速上手指南

1. **下載即用**：前往 [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest) 下載 `YumeKey.exe`（或 `YumeKey.zip`），放喺任意資料夾直接執行 *（若目標遊戲以管理員身份運行，請以管理員身份開啟 YumeKey）*。
2. **建立設定檔與巨集**：於頂欄選擇或新增設定檔，勾選 **Auto** 自動對應遊戲視窗；如有需要可先在「鍵位設定」填入遊戲鍵位，再到「設定檔編輯」建立步驟。
3. **開啟總開關**：打開右上角總開關即生效；打機想常駐不阻視線，點擊右上角 **精簡小視窗 ＋ 置頂（📌）** 即可。

### 🚨 緊急煞車快捷鍵 *（任何情況強制生效）*
| 快捷鍵 | 功能 |
| :--- | :--- |
| `Ctrl + Alt + Shift + X` | 立即停用所有巨集並釋放按鍵 |
| `Ctrl + Alt + Shift + Q` | 立即強制關閉 YumeKey |

### 📁 綠色便攜資料結構（`YumeKey_Date/`）
所有資料整齊保存於程式同目錄：
- `settings.json` — 程式偏好、主題、縮放與語言設定
- `profiles/*.json` — 巨集設定檔、遊戲鍵位與專屬備註
- `clickers/*.json` — 後台滑鼠連點預設檔
- `notes_assets/` — 備註分頁嵌入的圖片素材

---

## 🛠️ 從原始碼建置

需要 Windows 10/11 與 Rust 工具鏈（`cargo`）：

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

編譯完成後的執行檔位於 `target/release/YumeKey.exe`。

---

## ☕ 支持與關於本專案

- 如果 YumeKey 幫到你提升遊戲或工作體驗，歡迎請作者飲杯咖啡：[**Buy Me a Coffee**](https://buymeacoffee.com/tszchun091x)！
- **100% AI 製作**：從架構設計、Win32 底層引擎、介面打磨到五語文件，全程由 AI 協作完成。

---

## 📄 授權條款

MIT License — 詳見 [LICENSE](LICENSE)。
