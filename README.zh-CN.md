<div align="center">

<img src="assets/icon.png" width="88" alt="YumeKey Logo" />

# ✨ YumeKey

**极致顺手、不限硬件品牌的 Windows 可视化键盘鼠标宏引擎**

🌐 [English](README.md) | [正體中文](README.zh-TW.md) | **简体中文** | [한국어](README.ko.md) | [ภาษาไทย](README.th.md)

[![Release](https://img.shields.io/github/v/release/tszchun0915/YumeKey?color=a855f7&style=for-the-badge&logo=github)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=for-the-badge&logo=windows)](https://github.com/tszchun0915/YumeKey/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-f97316?style=for-the-badge&logo=rust)](#从源码构建)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/tszchun091x)
[![License: MIT](https://img.shields.io/badge/License-MIT-6366f1?style=for-the-badge)](LICENSE)

<br />

<img src="assets/preview.jpg" width="860" alt="YumeKey 界面预览" />

</div>

---

## 💡 YumeKey 是什么？30 秒看懂

**YumeKey** 是一款纯 Rust 打造的免安装 Windows 宏与后台连点工具。无论你使用普通办公键盘、客制化机械键盘、笔记本还是任意品牌鼠标，都无需被臃肿的电竞驱动绑定，也无需写一行代码，即可享受旗舰级可视化宏体验。

### 基础用途与常见场景
| 使用场景 | YumeKey 能为你做什么 |
| :--- | :--- |
| 🎮 **游戏连招与高频操作** | 支持 **长按 / 切换 / 一次** 触发、1ms 硬件扫描码输出与智能防卡键交接，稳定兼容各类游戏。 |
| 🖱️ **后台鼠标自动连点** | 通过 `PostMessageW` 在后台窗口自动轮询点击多组坐标，完全不抢占真实鼠标。 |
| 💼 **日常办公与快捷输入** | 一键粘贴常用中文／短语（自动还原剪贴板）、精准切换指定输入法（如小狼毫／微软拼音／US）或启动程序网址。 |
| 🤝 **配置档一键分享** | 在「键位设定」统一映射游戏按键并链接触发键，分享 `.json` 给朋友后，对方改完自己的键位即可全部自动同步。 |

---

## 🆚 为什么选择 YumeKey？（对比一览）

| 对比项目 | ✨ YumeKey | 🖱️ 电竞品牌专属驱动 | 📜 AutoHotkey / 脚本 |
| :--- | :---: | :---: | :---: |
| 支持 **任何品牌** 键鼠外设 | ✅ 全面支持 | ❌ 绑定单一品牌 | ✅ 支持 |
| **全可视化编辑**（免写代码） | ✅ 实时键盘＋时间轴 | ⚠️ 基础列表 | ❌ 需手写脚本 |
| **精简小窗口模式** ＋ 置顶 | ✅ `320×440` 迷你浮窗 | ❌ 窗口庞大挡视线 | ❌ 需自行开发 |
| **1U 可视化键位总览**（含小键盘／鼠标） | ✅ 点击即跳转或绑定 | ⚠️ 仅限自家型号 | ❌ 无 |
| **后台鼠标连点器** | ✅ 内置多点后台连点 | ❌ 仅限前台抢鼠标 | ⚠️ 需自行编写 |
| **Windows TSF 精准输入法切换** | ✅ 同语系独立指定 IME | ❌ 无 | ⚠️ 需复杂 Win32 API |
| **免安装 / 免登录 / 零广告** | ✅ 单一执行文件 | ❌ 需账号＋常驻臃肿 | ✅ 支持 |

---

## 📸 实际界面预览

<table>
  <tr>
    <td align="center" width="38%">
      <img src="assets/preview_editor.png" alt="可视化宏编辑器" /><br />
      <sub><b>可视化宏编辑器 ＋ 实时键鼠时间轴预览</b></sub>
    </td>
    <td align="center" width="38%">
      <img src="assets/preview_keymap.png" alt="1U 键位总览" /><br />
      <sub><b>精准 1U 键位总览（完整小键盘 ＋ 鼠标）</b></sub>
    </td>
    <td align="center" width="24%">
      <img src="assets/preview_mini.png" alt="精简小窗口模式" /><br />
      <sub><b>精简小窗口模式 ＋ 置顶</b></sub>
    </td>
  </tr>
</table>

---

## 🚀 核心卖点与特色功能

### 🪟 精简小窗口模式 ＋ 窗口置顶
- 点击标题栏切换按钮即可一键缩成 **`320×440` 迷你浮窗**（支持自由缩放低至 `280×340`），只保留配置档切换、总开关、宏清单、连点准星与底部防护。
- 配合 **置顶（📌）** 常驻屏幕一角，游玩时随时启停宏与连点，毫不遮挡游戏画面。

### 🎛️ 可视化编辑器、时间轴预览与 1U 键位总览
- **清爽单行工具栏**：支持多选、`Ctrl+拖拽` 框选、拖拽排序、撤销／重做与全键盘导航；常用 6 大步骤一键添加，进阶步骤收纳于 `+ ▾`。
- **实时预览面板**：点选步骤或拖动时间轴（支持倍速播放），直观查看键盘、鼠标与相对移动摇杆方位。
- **1U 精准键位总览**：标准 15U 主键区＋完整 Numpad（含 2 格高 `+`/`Ent` 与独立 `Num.`）＋极简鼠标图示；亮色键点击直达编辑，空白键点击即绑定。
- **内置操作录制器**：直接录制键盘、鼠标点击及简易／1:1 详尽移动轨迹，自动生成可微调步骤。

### 🔗 游戏键位抽象与触发键自动同步
- 在「键位设定」集中管理游戏动作（如「跳跃」、「道具」）。
- 宏步骤与**宏触发键**均可链接游戏键位（显示 `🔗 跳跃`），日后更改游戏键位时所有关联宏自动同步；即使隐藏链接下拉菜单（方便分享配置），自动同步依然持续生效。

### ⚙️ 硬件级扫描码引擎与丰富指令
- **1ms 硬件 ScanCode ＋ 智能按键交接**：宏结束时自动比对物理按键状态，按住的方向键无缝交还控制权，绝不卡死。
- **三种触发模式 ＋ 可选拦截／放行原键**：支持 **长按 / 切换 / 一次**，需要时可在编辑器设置开启原键放行切换。
- **完整指令集**：
  - ⌨️ **游戏键／直接按键与鼠标**：点击、按下、松开、按次数或时长重复、鼠标侧键与四向滚轮。
  - 🎯 **绝对坐标移动**：支持屏幕／窗口相对坐标、准星拖拽取点，可选 **瞬移** 或 **平滑贝塞尔轨迹**。
  - 🕹️ **相对移动（精准像素 / 3D 原始）**：默认 **精准像素** 模式免疫 Windows 鼠标加速（瞬移与轨迹距离 100% 一致）；亦提供 **3D 原始** 模式供 FPS 转视角使用。
  - 🈯 **Windows TSF 原生输入法切换**：直接枚举并精准切换同语系下的独立输入法（如 **小狼毫 / 微软拼音 / US**）及中英输入状态。
  - 💬 **输入文字**：默认中文友好的 **粘贴模式**（兼容旧版 ANSI 游戏不乱码，并自动还原剪贴板），亦支持直接 **逐字** 输入。
  - ⏱️ **固定／随机等待**、🔁 **嵌套循环（Loop）**、📂 **打开程序／网址**、📝 **步骤备注**。

### 🖱️ 后台鼠标连点与智能安全防护
- **后台鼠标连点**：独立于宏运行，支持准星拖拽取点、多点轮询、固定／随机间隔与独立预设档管理。
- **Auto 自动检测切换**：支持 **单一程序 / 多程序 / 正则表达式（内置教学）/ 全局**，配合全局配置档快捷键秒切方案。
- **打字暂停与系统放行**：打字时自动暂停宏（或切换至打字专用配置档），并可细粒度管理 `Alt+Tab`、`Alt+F4`、`Win` 键放行规则。
- **深度界面定制**：13 套亮／暗主题、自定义强调色、极简单色模式、统一界面缩放、支持插图的配置档备注、自定义窗口标题／图标，以及内置 GitHub 一键自动更新。

---

## 🧭 3 步快速上手指南

1. **下载即用**：前往 [**GitHub Releases**](https://github.com/tszchun0915/YumeKey/releases/latest) 下载 `YumeKey.exe`（或 `YumeKey.zip`），放在任意文件夹直接运行 *（若目标游戏以管理员身份运行，请以管理员身份启动 YumeKey）*。
2. **创建配置档与宏**：在顶部选择或新增配置档，勾选 **Auto** 自动匹配游戏窗口；如有需要可先在「键位设定」填入游戏键位，再到「配置档编辑」添加步骤。
3. **开启总开关**：打开右上角总开关即可生效；需要常驻不挡视线时，点击右上角 **精简小窗口 ＋ 置顶（📌）**。

### 🚨 紧急刹车快捷键 *（任何情况强制生效）*
| 快捷键 | 功能 |
| :--- | :--- |
| `Ctrl + Alt + Shift + X` | 立即停用所有宏并释放按键 |
| `Ctrl + Alt + Shift + Q` | 立即强制关闭 YumeKey |

### 📁 绿色便携数据结构（`YumeKey_Date/`）
所有数据整齐保存在程序同目录：
- `settings.json` — 程序偏好、主题、缩放与语言设置
- `profiles/*.json` — 宏配置档、游戏键位与专属备注
- `clickers/*.json` — 后台鼠标连点预设档
- `notes_assets/` — 备注分页嵌入的图片素材

---

## 🛠️ 从源码构建

需要 Windows 10/11 与 Rust 工具链（`cargo`）：

```bash
git clone https://github.com/tszchun0915/YumeKey.git
cd YumeKey
cargo build --release
```

编译完成后的可执行文件位于 `target/release/YumeKey.exe`。

---

## ☕ 支持与关于本项目

- 如果 YumeKey 提升了你的游戏或办公体验，欢迎请作者喝杯咖啡：[**Buy Me a Coffee**](https://buymeacoffee.com/tszchun091x)！
- **100% AI 制作**：从架构设计、Win32 底层引擎、界面打磨到五语文档，全程由 AI 协作完成。

---

## 📄 开源协议

MIT License — 详见 [LICENSE](LICENSE)。
