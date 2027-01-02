use crate::keys::{KeyCode, KeyCombo};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    ZhTW,
    ZhCN,
    En,
    Ko,
    Th,
}

impl Default for Language {
    fn default() -> Self {
        Language::En
    }
}

impl Language {
    pub const ALL: [Language; 5] = [
        Language::ZhTW,
        Language::ZhCN,
        Language::En,
        Language::Ko,
        Language::Th,
    ];

    pub fn native_name(self) -> &'static str {
        match self {
            Language::ZhTW => "正體中文",
            Language::ZhCN => "简体中文",
            Language::En => "English",
            Language::Ko => "한국어",
            Language::Th => "ไทย",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Auto,
    PureBlack,
    PureWhite,
    #[serde(alias = "DreamVioletA", alias = "DreamVioletB")]
    DreamViolet,
    #[serde(alias = "IcePeakBlue")]
    BugcatCapoo,
    NightRain,
    Goblin,
    GrayCat,
    MilkyWhite,
    ShibaGold,
    MachoPink,
    GreenPepper,
    DarkReaper,
    Custom(String),
}

impl Default for ThemeMode {
    fn default() -> Self {
        // Default Auto (follows Windows Dark/Light -> PureBlack / MilkyWhite #31)
        ThemeMode::Auto
    }
}

/// User-created custom theme (#35)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTheme {
    pub name: String,
    pub is_light: bool,
    pub bg_root: [u8; 3],
    pub bg_bar: [u8; 3],
    pub bg_card: [u8; 3],
    pub bg_row: [u8; 3],
    pub border: [u8; 3],
    pub text_main: [u8; 3],
    pub text_muted: [u8; 3],
    pub accent: [u8; 3],
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            name: "我的主題".to_string(),
            is_light: false,
            bg_root: [24, 24, 34],
            bg_bar: [32, 32, 46],
            bg_card: [40, 40, 58],
            bg_row: [30, 30, 44],
            border: [74, 74, 104],
            text_main: [242, 244, 252],
            text_muted: [164, 170, 192],
            accent: [120, 172, 255],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TapRepeatMode {
    Count,
    DurationMs,
}

impl Default for TapRepeatMode {
    fn default() -> Self {
        TapRepeatMode::Count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefaultDelayMode {
    Fixed(u64),
    RememberLast,
}

impl Default for DefaultDelayMode {
    fn default() -> Self {
        DefaultDelayMode::Fixed(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteImageAlign {
    Left,
    Right,
    Free,
}

impl Default for NoteImageAlign {
    fn default() -> Self {
        NoteImageAlign::Right
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteImage {
    pub path: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default = "default_img_w")]
    pub width: f32,
    #[serde(default = "default_img_h")]
    pub height: f32,
    #[serde(default)]
    pub align: NoteImageAlign,
}

fn default_img_w() -> f32 {
    240.0
}

fn default_img_h() -> f32 {
    160.0
}

fn default_note_font_size() -> f32 {
    14.0
}

/// Per-profile rich Notes page (custom title, font size, bold, movable/resizable images #5, #12)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileNotes {
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_note_font_size")]
    pub font_size: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub images: Vec<NoteImage>,
}

impl Default for ProfileNotes {
    fn default() -> Self {
        Self {
            title: String::new(),
            font_size: 14.0,
            bold: false,
            text: String::new(),
            images: Vec::new(),
        }
    }
}

/// 3-state Shortcut Guard (#19):
/// - Default: Follow Windows/game naturally
/// - Allow: Preserve system shortcut (temporarily bypass macro so Alt+Tab/Win works normally)
/// - Block: Force-block Windows shortcut during game so focus never leaves the game
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardMode {
    Default,
    Allow,
    Block,
}

impl Default for GuardMode {
    fn default() -> Self {
        GuardMode::Default
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScopeMode {
    Global,
    Process {
        process_name: String,
        window_title: String,
        #[serde(default)]
        extra_processes: Vec<String>,
        #[serde(default)]
        use_regex: bool,
    },
}

/// What YumeKey does when Windows typing / IME state is detected
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypingBehavior {
    PauseMacros,
    KeepRunning,
    SwitchProfile(String),
}

impl Default for TypingBehavior {
    fn default() -> Self {
        TypingBehavior::PauseMacros
    }
}

/// Optional collapsed advanced branding / appearance customization
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdvancedBranding {
    #[serde(default)]
    pub custom_window_title: String,
    #[serde(default)]
    pub custom_logo_path: String,
    #[serde(default)]
    pub custom_exe_name: String,
}

impl Default for ScopeMode {
    fn default() -> Self {
        ScopeMode::Global
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MasterHotkeyMode {
    Toggle,
    SeparateOnOff,
}

impl Default for MasterHotkeyMode {
    fn default() -> Self {
        MasterHotkeyMode::Toggle
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerMode {
    Hold,
    Toggle,
    Once,
}

impl Default for TriggerMode {
    fn default() -> Self {
        TriggerMode::Hold
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelayMode {
    Fixed { ms: u64 },
    CustomRange { min_ms: u64, max_ms: u64 },
}

impl Default for DelayMode {
    fn default() -> Self {
        DelayMode::Fixed { ms: 0 }
    }
}

impl DelayMode {
    pub fn sample_ms(self) -> u64 {
        match self {
            DelayMode::Fixed { ms } => ms,
            DelayMode::CustomRange { min_ms, max_ms } => {
                let lo = min_ms.min(max_ms);
                let hi = min_ms.max(max_ms);
                if lo == hi {
                    lo
                } else {
                    use rand::Rng;
                    rand::thread_rng().gen_range(lo..=hi)
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub name: String,
    pub combo: KeyCombo,
}

pub fn merge_key_bindings(
    mine: &[KeyBinding],
    imported: &[KeyBinding],
    keep_mine: bool,
) -> Vec<KeyBinding> {
    let mut result = mine.to_vec();
    for inc in imported {
        if let Some(existing) = result.iter_mut().find(|b| b.name == inc.name) {
            if !keep_mine {
                existing.combo = inc.combo.clone();
            }
        } else {
            result.push(inc.clone());
        }
    }
    result
}

/// Consolidates multiple selected keybind names (e.g. "右", "右方", "Right") into one unified
/// name & combo, and automatically updates every `NamedTap` AND matching raw `KeyTap` across all rules (#21).
pub fn consolidate_key_bindings(
    profile: &mut MacroProfile,
    selected_indices: &[usize],
    keep_name: String,
    keep_combo: KeyCombo,
) {
    let mut old_names: Vec<String> = Vec::new();
    let mut old_combos: Vec<KeyCombo> = Vec::new();
    for &idx in selected_indices {
        if let Some(b) = profile.key_bindings.get(idx) {
            old_names.push(b.name.clone());
            old_combos.push(b.combo.clone());
        }
    }
    if old_names.is_empty() {
        return;
    }

    // Rewrite all NamedTap AND matching raw KeyTap steps referencing any of the merged bindings
    for rule in &mut profile.rules {
        for step in &mut rule.steps {
            match &mut step.action {
                MacroAction::NamedTap { action_name, .. } => {
                    if old_names.contains(action_name) {
                        *action_name = keep_name.clone();
                    }
                }
                MacroAction::KeyTap {
                    combo,
                    press_mode,
                    repeat_mode,
                    count,
                    hold_ms,
                    release_ms,
                } => {
                    if old_combos.contains(combo) {
                        step.action = MacroAction::NamedTap {
                            action_name: keep_name.clone(),
                            press_mode: *press_mode,
                            repeat_mode: *repeat_mode,
                            count: *count,
                            hold_ms: *hold_ms,
                            release_ms: *release_ms,
                        };
                    }
                }
                _ => {}
            }
        }
    }

    // Replace the first selected binding and remove the rest
    let mut sorted = selected_indices.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if let Some(&first) = sorted.first() {
        if let Some(b) = profile.key_bindings.get_mut(first) {
            b.name = keep_name;
            b.combo = keep_combo;
        }
        for &idx in sorted.iter().skip(1).rev() {
            if idx < profile.key_bindings.len() {
                profile.key_bindings.remove(idx);
            }
        }
    }
}

/// Merges `source` profile into `target` profile (rules + keybindings, preserving target's same-named keys #4, #7).
pub fn merge_profiles(target: &mut MacroProfile, source: &MacroProfile) {
    target.key_bindings = merge_key_bindings(&target.key_bindings, &source.key_bindings, true);
    for r in &source.rules {
        if !target.rules.iter().any(|existing| existing.name == r.name) {
            target.rules.push(r.clone());
        }
    }
}

/// IME open/close mode for `MacroAction::SwitchIme`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ImeMode {
    #[default]
    Keep,
    English,
    Native,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl Default for MouseButton {
    fn default() -> Self {
        MouseButton::Left
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopMode {
    Count,
    DurationMs,
}

impl Default for LoopMode {
    fn default() -> Self {
        LoopMode::Count
    }
}

/// A toggleable macro step with optional inline comment (#11)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroStep {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub comment: String,
    pub action: MacroAction,
}

impl MacroStep {
    pub fn new(action: MacroAction) -> Self {
        Self {
            enabled: true,
            comment: String::new(),
            action,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PressMode {
    Tap,
    Down,
    Up,
}

impl Default for PressMode {
    fn default() -> Self {
        PressMode::Tap
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseActionKind {
    Left,
    Right,
    Middle,
    ScrollUp,
    ScrollDown,
}

impl Default for MouseActionKind {
    fn default() -> Self {
        MouseActionKind::Left
    }
}

impl MouseActionKind {
    pub fn is_scroll(self) -> bool {
        matches!(self, MouseActionKind::ScrollUp | MouseActionKind::ScrollDown)
    }

    pub fn label(self) -> &'static str {
        match self {
            MouseActionKind::Left => "左鍵",
            MouseActionKind::Right => "右鍵",
            MouseActionKind::Middle => "中鍵",
            MouseActionKind::ScrollUp => "滾輪上",
            MouseActionKind::ScrollDown => "滾輪下",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroAction {
    NamedTap {
        action_name: String,
        #[serde(default)]
        press_mode: PressMode,
        #[serde(default)]
        repeat_mode: TapRepeatMode,
        #[serde(default = "default_one")]
        count: u32,
        hold_ms: u64,
        #[serde(default)]
        release_ms: u64,
    },
    KeyTap {
        combo: KeyCombo,
        #[serde(default)]
        press_mode: PressMode,
        #[serde(default)]
        repeat_mode: TapRepeatMode,
        #[serde(default = "default_one")]
        count: u32,
        hold_ms: u64,
        #[serde(default)]
        release_ms: u64,
    },
    KeyDown {
        combo: KeyCombo,
    },
    KeyUp {
        combo: KeyCombo,
    },
    /// Unified mouse action: Left/Right/Middle click OR ScrollUp/ScrollDown (#29)
    Mouse {
        kind: MouseActionKind,
        #[serde(default)]
        press_mode: PressMode,
        #[serde(default = "default_one")]
        count: u32,
        #[serde(default)]
        wait_ms: u64,
    },
    MouseClick {
        button: MouseButton,
        #[serde(default)]
        press_mode: PressMode,
        double: bool,
        #[serde(default)]
        wait_ms: u64,
    },
    MouseMoveAbs {
        x: i32,
        y: i32,
        #[serde(default)]
        client_x: i32,
        #[serde(default)]
        client_y: i32,
        #[serde(default)]
        use_window_coord: bool,
        #[serde(default)]
        smooth_ms: u64,
        #[serde(default)]
        delay_ms: u64,
        #[serde(default)]
        target_exe: String,
    },
    MouseMoveRel {
        dx: i32,
        dy: i32,
        #[serde(default)]
        smooth_ms: u64,
        #[serde(default)]
        delay_ms: u64,
        #[serde(default)]
        raw_delta: bool,
    },
    MouseScroll {
        up: bool,
        count: u32,
        interval_ms: u64,
    },
    Delay {
        ms: u64,
        #[serde(default)]
        max_ms: Option<u64>,
    },
    LoopStart {
        mode: LoopMode,
        value: u64,
    },
    LoopEnd,
    /// Pure visual note/section marker in macro editor (zero runtime effect #11, #13)
    Comment {
        text: String,
    },
    /// Open a file, URL, or Windows feature via ShellExecuteW (independent of Win key lock)
    OpenTarget {
        target: String,
        #[serde(default)]
        args: String,
        #[serde(default)]
        run_as_admin: bool,
        #[serde(default)]
        focus_window_only: bool,
        #[serde(default)]
        delay_ms: u64,
    },
    /// Type or paste custom Unicode text
    SendText {
        text: String,
        #[serde(default = "default_true")]
        paste_mode: bool,
        #[serde(default)]
        delay_ms: u64,
    },
    /// Optional Win32/TSF IME / keyboard layout switcher (lang_id == 0 & empty profile_id keeps current)
    SwitchIme {
        #[serde(default)]
        lang_id: u16,
        #[serde(default)]
        profile_id: String,
        #[serde(default)]
        ime_mode: ImeMode,
        #[serde(default)]
        delay_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub enabled: bool,
    pub trigger: KeyCombo,
    /// Optional game keybind name (`KeyBinding::action_name`) that this rule's trigger follows automatically.
    #[serde(default)]
    pub trigger_binding: Option<String>,
    pub trigger_mode: TriggerMode,
    /// When false (default), physical trigger key is swallowed so the game does not receive the raw key.
    #[serde(default)]
    pub passthrough_trigger: bool,
    #[serde(default)]
    pub interval: DelayMode,
    #[serde(default)]
    pub steps: Vec<MacroStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClickPoint {
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub client_x: i32,
    #[serde(default)]
    pub client_y: i32,
    #[serde(default = "default_true")]
    pub use_window_coord: bool,
    #[serde(default)]
    pub button: MouseButton,
    #[serde(default)]
    pub double_click: bool,
    pub note: String,
    pub delay_ms: u64,
    #[serde(default)]
    pub target_exe: String,
    #[serde(default)]
    pub target_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoClickerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub hotkey: KeyCombo,
    #[serde(default = "default_true")]
    pub default_window_coord: bool,
    #[serde(default)]
    pub button: MouseButton,
    #[serde(default)]
    pub double_click: bool,
    #[serde(default = "default_click_delay")]
    pub default_delay_ms: u64,
    #[serde(default)]
    pub max_loops: u64,
    #[serde(default)]
    pub points: Vec<ClickPoint>,
}

fn default_click_delay() -> u64 {
    50
}

impl Default for AutoClickerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: KeyCombo::single(KeyCode::F6),
            default_window_coord: true,
            button: MouseButton::Left,
            double_click: false,
            default_delay_ms: 50,
            max_loops: 0,
            points: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameGuardConfig {
    #[serde(default)]
    pub win_key: GuardMode,
    #[serde(default = "default_true")]
    pub allow_win_combos: bool,
    #[serde(default)]
    pub alt_tab: GuardMode,
    #[serde(default)]
    pub alt_esc: GuardMode,
    #[serde(default = "default_true")]
    pub allow_alt_f4: bool,
    #[serde(default = "default_true")]
    pub allow_ctrl_shift_esc: bool,
    #[serde(default = "default_true")]
    pub use_scancode: bool,
}

fn default_true() -> bool {
    true
}

fn default_one() -> u32 {
    1
}

impl Default for GameGuardConfig {
    fn default() -> Self {
        Self {
            win_key: GuardMode::Block,
            allow_win_combos: true,
            alt_tab: GuardMode::Block,
            alt_esc: GuardMode::Allow,
            allow_alt_f4: true,
            allow_ctrl_shift_esc: true,
            use_scancode: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroProfile {
    pub format_version: u32,
    pub name: String,
    pub scope: ScopeMode,
    /// Preserved target program name even when toggled to Global (#1, #16)
    #[serde(default)]
    pub saved_target_exe: String,
    #[serde(default)]
    pub key_bindings: Vec<KeyBinding>,
    #[serde(default = "default_true")]
    pub master_hotkey_enabled: bool,
    pub master_hotkey_mode: MasterHotkeyMode,
    pub toggle_hotkey: KeyCombo,
    pub enable_hotkey: KeyCombo,
    pub disable_hotkey: KeyCombo,
    pub pause_hotkey_enabled: bool,
    pub pause_hotkey: KeyCombo,
    #[serde(default = "default_true")]
    pub record_hotkey_enabled: bool,
    #[serde(default = "default_record_hotkey")]
    pub record_hotkey: KeyCombo,
    #[serde(default)]
    pub typing_guard_enabled: bool,
    #[serde(default)]
    pub typing_behavior: TypingBehavior,
    /// Remembered target profile for typing mode so the dropdown stays visible regardless of radio selection
    #[serde(default)]
    pub typing_switch_target: String,
    #[serde(default = "default_true")]
    pub typing_unlock_alt_tab: bool,
    /// Whether Typing Pause applies when profile scope is Global
    #[serde(default = "default_true")]
    pub typing_guard_in_global: bool,
    /// Whether Lock Alt+Tab applies when profile scope is Global
    #[serde(default)]
    pub alt_tab_lock_in_global: bool,
    pub game_guard: GameGuardConfig,
    pub rules: Vec<MacroRule>,
    #[serde(default)]
    pub auto_clicker: AutoClickerConfig,
    /// Per-profile Notes tab (text + movable/resizable images #12)
    #[serde(default)]
    pub profile_notes: ProfileNotes,
}

fn default_record_hotkey() -> KeyCombo {
    KeyCombo::single(KeyCode::F9)
}

impl MacroProfile {
    /// Sync any rule whose `trigger_binding` is linked to a named game keybind (`bindings`).
    pub fn sync_trigger_bindings(&mut self) {
        for rule in &mut self.rules {
            if let Some(ref bind_name) = rule.trigger_binding {
                if let Some(kb) = self.key_bindings.iter().find(|b| b.name == *bind_name) {
                    rule.trigger = kb.combo.clone();
                }
            }
        }
    }
    /// Completely blank clean default profile ("空白") with all optional guards/hotkeys OFF by default.
    pub fn empty_blank() -> Self {
        Self {
            format_version: 5,
            name: "空白".to_string(),
            scope: ScopeMode::Global,
            saved_target_exe: String::new(),
            key_bindings: Vec::new(),
            master_hotkey_enabled: false,
            master_hotkey_mode: MasterHotkeyMode::Toggle,
            toggle_hotkey: KeyCombo::single(KeyCode::Delete),
            enable_hotkey: KeyCombo::ctrl(KeyCode::Num2),
            disable_hotkey: KeyCombo::ctrl(KeyCode::Num1),
            pause_hotkey_enabled: false,
            pause_hotkey: KeyCombo::single(KeyCode::F8),
            record_hotkey_enabled: false,
            record_hotkey: KeyCombo::single(KeyCode::F9),
            typing_guard_enabled: false,
            typing_behavior: TypingBehavior::PauseMacros,
            typing_switch_target: String::new(),
            typing_unlock_alt_tab: true,
            typing_guard_in_global: true,
            alt_tab_lock_in_global: false,
            game_guard: GameGuardConfig::default(),
            rules: Vec::new(),
            auto_clicker: AutoClickerConfig::default(),
            profile_notes: ProfileNotes::default(),
        }
    }

    pub fn blank(name: &str) -> Self {
        let mut p = Self::empty_blank();
        p.name = name.to_string();
        p
    }

    pub fn sanitize_filename(name: &str) -> String {
        let mut out = String::new();
        for ch in name.chars() {
            if ch.is_alphanumeric() || ch == '-' || ch == '_' || ch == ' ' {
                out.push(ch);
            } else if ch == '.' {
                out.push('_');
            }
        }
        let trimmed = out.trim();
        if trimmed.is_empty() {
            return "profile".to_string();
        }
        let cleaned = trimmed.replace(' ', "_");
        let upper = cleaned.to_ascii_uppercase();
        let is_reserved = matches!(
            upper.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        );
        if is_reserved {
            format!("profile_{}", cleaned)
        } else {
            cleaned
        }
    }
}

/// Global or app-scoped hotkey binding to switch active profile by priority order (#24, #25)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileHotkey {
    pub profile_file: String,
    pub combo: KeyCombo,
    /// When true, this hotkey only triggers when the target profile's app scope matches the foreground window
    #[serde(default)]
    pub only_in_target_app: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewTarget {
    Both,
    KeyboardOnly,
    MouseOnly,
}

impl Default for PreviewTarget {
    fn default() -> Self {
        PreviewTarget::Both
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewLayout {
    Vertical,
    Horizontal,
}

impl Default for PreviewLayout {
    fn default() -> Self {
        PreviewLayout::Vertical
    }
}

fn default_ui_zoom() -> f32 {
    1.10
}

fn default_text_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: Language,
    #[serde(default)]
    pub theme: ThemeMode,
    /// Pure monochrome style overlay (#33)
    #[serde(default)]
    pub monochrome_mode: bool,
    /// User-created custom themes (#35)
    #[serde(default)]
    pub custom_themes: Vec<CustomTheme>,
    /// Program zoom (default 1.10 = 100% base #30)
    #[serde(default = "default_ui_zoom")]
    pub ui_zoom: f32,
    /// Text font scale multiplier (#30)
    #[serde(default = "default_text_scale")]
    pub text_scale: f32,
    #[serde(default = "default_true")]
    pub show_hints: bool,
    /// Opt-in: show game-keybind sync dropdown on macro triggers and auto-link on capture (default OFF)
    #[serde(default)]
    pub sync_trigger_with_keybinds: bool,
    /// Show the Swallow/Passthrough trigger dropdown in Editor Row 1 (hidden by default)
    #[serde(default)]
    pub show_passthrough_option: bool,
    /// Show the advanced "System Guard" tab in the top navigation bar (hidden by default)
    #[serde(default)]
    pub show_guard_tab: bool,
    /// Enable detailed microsecond-level input/macro debug logging to YumeKey_Date/debug_input.log (off by default)
    #[serde(default)]
    pub debug_log_enabled: bool,
    /// Subtle glowing animation on newly added items (#7)
    #[serde(default = "default_true")]
    pub highlight_new_item: bool,
    /// Default step delay mode (0ms default, or custom fixed / remember last #14)
    #[serde(default)]
    pub default_delay_mode: DefaultDelayMode,
    #[serde(default)]
    pub last_input_delay_ms: u64,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub check_updates_on_startup: bool,
    /// Silently download, replace, and restart without prompting when an update is found (#14)
    #[serde(default)]
    pub auto_update_silent: bool,
    /// Start minimized to taskbar (#24)
    #[serde(default)]
    pub start_minimized: bool,
    /// Lightweight mode: start directly hidden in system tray with full admin engine (#25)
    #[serde(default)]
    pub lightweight_mode: bool,
    /// Master switch for Macro Recording feature (enabled by default in Editor)
    #[serde(default = "default_true")]
    pub recorder_enabled: bool,
    #[serde(default = "default_true")]
    pub record_keyboard: bool,
    #[serde(default)]
    pub record_mouse_click: bool,
    #[serde(default)]
    pub record_mouse_pos: bool,
    /// Mouse coordinate recording mode: false = Simple (click points only), true = Detailed (throttled smooth trajectory, 1:1 timing)
    #[serde(default)]
    pub record_mouse_detailed: bool,
    /// Bottom Step Preview Panel settings (keyboard always shown, toggle mouse #1-#4)
    #[serde(default)]
    pub show_step_preview: bool,
    #[serde(default = "default_true")]
    pub show_preview_mouse: bool,
    /// Preview visual mode: false = Simple (Pressed / Unpressed only, default), true = Detailed (4-state colors)
    #[serde(default)]
    pub preview_detailed: bool,
    /// Show cycle duration as Min~Max range instead of average when random waits exist
    #[serde(default)]
    pub cycle_duration_show_range: bool,
    #[serde(default)]
    pub preview_target: PreviewTarget,
    #[serde(default)]
    pub preview_layout: PreviewLayout,
    #[serde(default = "default_true")]
    pub preview_kb_first: bool,
    pub active_profile_file: String,
    #[serde(default)]
    pub startup_profile_file: String,
    #[serde(default)]
    pub active_clicker_file: String,
    #[serde(default)]
    pub profile_hotkeys: Vec<ProfileHotkey>,
    /// Auto-switch profile when foreground window matches a non-Global profile's process scope
    #[serde(default)]
    pub auto_switch_profile: bool,
    /// Persisted last-used profile branch per lowercase process name (for Auto switching across restarts)
    #[serde(default)]
    pub last_profile_for_proc: std::collections::HashMap<String, String>,
    /// Collapsed advanced branding customization (window title, logo, exe name)
    #[serde(default)]
    pub branding: AdvancedBranding,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: ThemeMode::DreamViolet,
            monochrome_mode: false,
            custom_themes: Vec::new(),
            ui_zoom: 1.10,
            text_scale: 1.0,
            show_hints: true,
            sync_trigger_with_keybinds: false,
            show_passthrough_option: false,
            show_guard_tab: false,
            debug_log_enabled: false,
            highlight_new_item: true,
            default_delay_mode: DefaultDelayMode::Fixed(0),
            last_input_delay_ms: 0,
            minimize_to_tray: false,
            check_updates_on_startup: true,
            auto_update_silent: false,
            start_minimized: false,
            lightweight_mode: false,
            recorder_enabled: true,
            record_keyboard: true,
            record_mouse_click: false,
            record_mouse_pos: false,
            record_mouse_detailed: false,
            show_step_preview: false,
            show_preview_mouse: true,
            preview_detailed: false,
            cycle_duration_show_range: false,
            preview_target: PreviewTarget::Both,
            preview_layout: PreviewLayout::Horizontal,
            preview_kb_first: true,
            active_profile_file: String::new(),
            startup_profile_file: String::new(),
            active_clicker_file: "default.json".to_string(),
            profile_hotkeys: Vec::new(),
            auto_switch_profile: false,
            last_profile_for_proc: std::collections::HashMap::new(),
            branding: AdvancedBranding::default(),
        }
    }
}

impl AppSettings {
    pub fn next_default_delay(&self) -> u64 {
        match self.default_delay_mode {
            DefaultDelayMode::Fixed(ms) => ms,
            DefaultDelayMode::RememberLast => self.last_input_delay_ms,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    exe_dir.join("YumeKey_Date")
}

pub fn profiles_dir() -> PathBuf {
    app_data_dir().join("profiles")
}

pub fn clickers_dir() -> PathBuf {
    app_data_dir().join("clickers")
}

pub fn notes_assets_dir() -> PathBuf {
    app_data_dir().join("notes_assets")
}

pub fn debug_log_path() -> PathBuf {
    app_data_dir().join("debug_input.log")
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn ensure_dirs_and_defaults() -> (AppSettings, Vec<(String, MacroProfile)>) {
    let pdir = profiles_dir();
    let _ = fs::create_dir_all(&pdir);
    let cdir = clickers_dir();
    let _ = fs::create_dir_all(&cdir);

    let def_click = cdir.join("default.json");
    if !def_click.exists() {
        let _ = save_clicker_preset(&def_click, &AutoClickerConfig::default());
    }

    let mut settings = if let Ok(data) = fs::read_to_string(settings_path()) {
        serde_json::from_str::<AppSettings>(&data).unwrap_or_default()
    } else {
        let s = AppSettings::default();
        save_settings(&s);
        s
    };

    // Apply startup default profile if explicitly configured (empty = remember last used!)
    if !settings.startup_profile_file.is_empty()
        && pdir.join(&settings.startup_profile_file).exists()
    {
        settings.active_profile_file = settings.startup_profile_file.clone();
    }

    let profiles = load_all_profiles();
    if settings.active_profile_file.is_empty()
        || !profiles.iter().any(|(f, _)| *f == settings.active_profile_file)
    {
        if let Some((first, _)) = profiles.first() {
            settings.active_profile_file = first.clone();
        }
    }
    (settings, profiles)
}

fn atomic_write_string(path: &Path, content: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, content).is_ok() {
        if fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }
    fs::write(path, content).map_err(|e| e.to_string())
}

pub fn save_settings(settings: &AppSettings) {
    let _ = fs::create_dir_all(app_data_dir());
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = atomic_write_string(&settings_path(), &json);
    }
}

pub fn load_all_profiles() -> Vec<(String, MacroProfile)> {
    let pdir = profiles_dir();
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&pdir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(text) = fs::read_to_string(&path) {
                    if let Ok(profile) = serde_json::from_str::<MacroProfile>(&text) {
                        if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                            list.push((fname.to_string(), profile));
                        }
                    }
                }
            }
        }
    }
    list.sort_by(|a, b| a.0.cmp(&b.0));
    if list.is_empty() {
        let blank = MacroProfile::empty_blank();
        let _ = save_profile("blank.json", &blank);
        list.push(("blank.json".to_string(), blank));
    }
    list
}

pub fn list_clicker_presets() -> Vec<String> {
    let cdir = clickers_dir();
    let _ = fs::create_dir_all(&cdir);
    let mut list = Vec::new();
    if let Ok(entries) = fs::read_dir(&cdir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                    list.push(fname.to_string());
                }
            }
        }
    }
    list.sort();
    list
}

pub fn save_profile(filename: &str, profile: &MacroProfile) -> Result<(), String> {
    let pdir = profiles_dir();
    let _ = fs::create_dir_all(&pdir);
    let json = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    atomic_write_string(&pdir.join(filename), &json)
}

pub fn delete_profile(filename: &str) -> Result<(), String> {
    let path = profiles_dir().join(filename);
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn read_profile_file(path: &Path) -> Result<MacroProfile, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str::<MacroProfile>(&text).map_err(|e| e.to_string())
}

pub fn save_imported_profile(profile: &MacroProfile) -> Result<String, String> {
    let base = MacroProfile::sanitize_filename(&profile.name);
    let mut fname = format!("{}.json", base.to_lowercase());
    let mut idx = 1;
    while profiles_dir().join(&fname).exists() {
        fname = format!("{}_{}.json", base.to_lowercase(), idx);
        idx += 1;
    }
    save_profile(&fname, profile)?;
    Ok(fname)
}

pub fn export_profile_to(profile: &MacroProfile, path: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn save_clicker_preset(path: &Path, cfg: &AutoClickerConfig) -> Result<(), String> {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn load_clicker_preset(path: &Path) -> Result<AutoClickerConfig, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str::<AutoClickerConfig>(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_consolidate_key_bindings_syncs_all_rules() {
        let mut prof = MacroProfile::empty_blank();
        prof.key_bindings.push(KeyBinding {
            name: "右".into(),
            combo: KeyCombo::single(KeyCode::Right),
        });
        prof.key_bindings.push(KeyBinding {
            name: "右方".into(),
            combo: KeyCombo::single(KeyCode::D),
        });
        prof.rules.push(MacroRule {
            id: "r1".into(),
            name: "測試".into(),
            note: String::new(),
            enabled: true,
            trigger: KeyCombo::single(KeyCode::F1),
            trigger_binding: None,
            trigger_mode: TriggerMode::Once,
            passthrough_trigger: false,
            interval: DelayMode::Fixed { ms: 0 },
            steps: vec![MacroStep::new(MacroAction::NamedTap {
                action_name: "右方".into(),
                press_mode: PressMode::Tap,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 10,
                release_ms: 10,
            })],
        });
        consolidate_key_bindings(
            &mut prof,
            &[0, 1],
            "右".into(),
            KeyCombo::single(KeyCode::Right),
        );
        assert!(prof.key_bindings.iter().all(|b| b.name != "右方"));
        if let MacroAction::NamedTap { action_name, .. } = &prof.rules[0].steps[0].action {
            assert_eq!(action_name, "右");
        } else {
            panic!("expected NamedTap");
        }
    }
}