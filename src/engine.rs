use crate::config::{
    AutoClickerConfig, GuardMode, ImeMode, KeyBinding, LoopMode, MacroAction, MacroProfile, MacroStep,
    MasterHotkeyMode, MouseActionKind, MouseButton, PressMode, ProfileHotkey, ScopeMode,
    TapRepeatMode, TriggerMode, TypingBehavior,
};
use crate::keys::{KeyCode, KeyCombo};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden_cmd(program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const INJECTED_MAGIC: usize = 0x594B_4559;
const INJECTED_SAFE_TAB_MAGIC: usize = INJECTED_MAGIC + 1;
const INJECTED_RESTORE_MAGIC: usize = 0x5955_4D45_5245_5354;

const ZERO_ATOMIC_U64: AtomicU64 = AtomicU64::new(0);
static ENGINE_MONO_EPOCH: OnceLock<Instant> = OnceLock::new();
/// Monotonic milliseconds since engine start (+1 so 0 always means "unset").
#[inline]
fn engine_mono_ms() -> u64 {
    ENGINE_MONO_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1
}
/// Per-VK timestamp of the last `send_key(..., down=false)` actually transmitted by a macro.
static LAST_MACRO_UP_MS: [AtomicU64; 256] = [ZERO_ATOMIC_U64; 256];
/// Per-VK timestamp of the last `INJ_RESTORE_PASS` DOWN passed through `keyboard_proc`.
static LAST_RESTORE_PASS_MS: [AtomicU64; 256] = [ZERO_ATOMIC_U64; 256];
/// Per-VK deadline (engine_mono_ms) during which `yumekey-healer` watches for a downstream-inverted
/// stuck key (`!phys_held && is_async_down(vk)`) and immediately releases it.
static HEAL_UP_START_MS: [AtomicU64; 256] = [ZERO_ATOMIC_U64; 256];
static HEAL_UP_DEADLINE_MS: [AtomicU64; 256] = [ZERO_ATOMIC_U64; 256];
static HEAL_WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();
static LAST_RESTORE_USE_SCANCODE: AtomicBool = AtomicBool::new(true);

fn wake_heal_loop() {
    let pair = HEAL_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
    if let Ok(mut woken) = pair.0.lock() {
        *woken = true;
        pair.1.notify_one();
    }
}

pub struct EngineState {
    pub profile: MacroProfile,
    pub clicker: AutoClickerConfig,
    pub active_profile_file: String,
    pub profile_hotkeys: Vec<ProfileHotkey>,
    pub pending_profile_switch: Option<String>,
    pub pending_profile_switch_is_auto: bool,
    pub auto_switch_profile: bool,
    pub all_profile_scopes: Vec<(String, ScopeMode)>,
    pub last_profile_for_proc: HashMap<String, String>,
    /// Single-level runtime typing profile overlay (prevents infinite loops when typing!)
    pub typing_override_profile: Option<(String, MacroProfile)>,
    pub master_enabled: bool,
    pub paused: bool,
    pub typing_active: bool,
    pub caret_typing: bool,
    pub clicker_running: bool,
    pub target_matched: bool,
    pub active_window_proc: String,
    pub active_window_title: String,
    pub physical_down: HashSet<u32>,
    pub polled_down: HashSet<u32>,
    pub toggle_active: HashMap<String, bool>,
    pub once_queue: Vec<String>,
    // Key capture (isolated from UI mouse clicks, allows LMB after 180ms #6)
    pub capturing_key: bool,
    pub capture_started_at: Option<Instant>,
    pub capture_keys_down: HashSet<u32>,
    pub capture_mods_ctrl: bool,
    pub capture_mods_shift: bool,
    pub capture_mods_alt: bool,
    pub capture_main_vk: Option<u32>,
    pub capture_last_mod_vk: Option<u32>,
    pub capture_swallow_until_up: HashSet<u32>,
    pub capture_finished_at: Option<Instant>,
    pub captured_combo: Option<KeyCombo>,
    // Operation Recorder (#1, #7, #15: optional feature toggle)
    pub recorder_enabled: bool,
    pub recording: bool,
    pub record_keyboard: bool,
    pub record_mouse_click: bool,
    pub record_mouse_pos: bool,
    pub record_mouse_detailed: bool,
    pub record_last_time: Option<Instant>,
    pub record_last_move_at: Option<Instant>,
    pub record_last_move_pos: Option<(i32, i32)>,
    pub swallowed_mouse_down: HashSet<u32>,
    pub record_started_at: Option<Instant>,
    pub record_down_keys: HashSet<u32>,
    pub record_last_edge_at: HashMap<(u32, bool), Instant>,
    pub record_buffer: Vec<MacroStep>,
    /// Populated automatically when recording finishes so UI creates a new macro rule directly
    pub completed_recording: Option<Vec<MacroStep>>,
    // Win key & Alt+Tab Allow bypass tracking (#8)
    pub win_down: bool,
    pub win_used_as_combo: bool,
    pub bypass_until_mod_up: bool,
    pub last_event: String,
    pub clicker_count: u64,
    pub last_kb_hook_at: Option<Instant>,
}

impl EngineState {
    fn new(
        profile: MacroProfile,
        clicker: AutoClickerConfig,
        active_file: String,
        profile_hotkeys: Vec<ProfileHotkey>,
    ) -> Self {
        Self {
            profile,
            clicker,
            active_profile_file: active_file,
            profile_hotkeys,
            pending_profile_switch: None,
            pending_profile_switch_is_auto: false,
            auto_switch_profile: false,
            all_profile_scopes: Vec::new(),
            last_profile_for_proc: HashMap::new(),
            typing_override_profile: None,
            master_enabled: true,
            paused: false,
            typing_active: false,
            caret_typing: false,
            clicker_running: false,
            target_matched: true,
            active_window_proc: String::new(),
            active_window_title: String::new(),
            physical_down: HashSet::new(),
            polled_down: HashSet::new(),
            toggle_active: HashMap::new(),
            once_queue: Vec::new(),
            capturing_key: false,
            capture_started_at: None,
            capture_keys_down: HashSet::new(),
            capture_mods_ctrl: false,
            capture_mods_shift: false,
            capture_mods_alt: false,
            capture_main_vk: None,
            capture_last_mod_vk: None,
            capture_swallow_until_up: HashSet::new(),
            capture_finished_at: None,
            captured_combo: None,
            recorder_enabled: false,
            recording: false,
            record_keyboard: true,
            record_mouse_click: false,
            record_mouse_pos: false,
            record_mouse_detailed: false,
            record_last_time: None,
            record_last_move_at: None,
            record_last_move_pos: None,
            swallowed_mouse_down: HashSet::new(),
            record_started_at: None,
            record_down_keys: HashSet::new(),
            record_last_edge_at: HashMap::new(),
            record_buffer: Vec::new(),
            completed_recording: None,
            win_down: false,
            win_used_as_combo: false,
            bypass_until_mod_up: false,
            last_event: String::new(),
            clicker_count: 0,
            last_kb_hook_at: None,
        }
    }

    fn reset_runtime_keys(&mut self) {
        let keep_lalt = PHYS_LALT_DOWN.load(Ordering::Relaxed);
        let keep_ralt = PHYS_RALT_DOWN.load(Ordering::Relaxed);
        let keep_alt_bypass =
            BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) && (keep_lalt || keep_ralt);
        self.physical_down.clear();
        if keep_lalt {
            self.physical_down.insert(VK_LMENU as u32);
        }
        if keep_ralt {
            self.physical_down.insert(VK_RMENU as u32);
        }
        self.toggle_active.clear();
        self.once_queue.clear();
        self.typing_active = false;
        self.win_down = false;
        self.win_used_as_combo = false;
        self.capture_swallow_until_up.clear();
        self.swallowed_mouse_down.clear();
        self.capture_finished_at = None;
        self.bypass_until_mod_up = keep_alt_bypass;
        INJ_LALT_DOWN.store(false, Ordering::Relaxed);
        INJ_RALT_DOWN.store(false, Ordering::Relaxed);
        if !keep_alt_bypass {
            BYPASS_ALT_TAB_SWITCH.store(false, Ordering::Relaxed);
            INJECTED_SWITCH_LALT.store(false, Ordering::Relaxed);
        }
    }

    fn reset_capture_buffers(&mut self) {
        self.capture_keys_down.clear();
        self.capture_mods_ctrl = false;
        self.capture_mods_shift = false;
        self.capture_mods_alt = false;
        self.capture_main_vk = None;
        self.capture_last_mod_vk = None;
    }

    pub fn is_typing_now(&self) -> bool {
        let global_ok = !matches!(self.profile.scope, ScopeMode::Global)
            || self.profile.typing_guard_in_global;
        self.profile.typing_guard_enabled && global_ok && self.caret_typing
    }

    /// Whether macros are paused right now due to typing behavior (`PauseMacros`)
    pub fn macros_paused_by_typing(&self) -> bool {
        self.is_typing_now() && self.profile.typing_behavior == TypingBehavior::PauseMacros
    }

    /// Active rules & key bindings: uses single-level typing overlay profile when typing + SwitchProfile
    pub fn active_rules_and_bindings(&self) -> (&[crate::config::MacroRule], &[KeyBinding]) {
        if self.is_typing_now() {
            if let Some((_, ref ov)) = self.typing_override_profile {
                return (&ov.rules, &ov.key_bindings);
            }
        }
        (&self.profile.rules, &self.profile.key_bindings)
    }

    /// Shortcut blocking (Win / Alt+Tab / Alt+Esc):
    /// strictly OFF when master switch is OFF; during typing, respects `typing_unlock_alt_tab`!
    pub fn is_guard_active(&self) -> bool {
        self.master_enabled
            && !self.paused
            && self.target_matched
            && (!self.is_typing_now() || !self.profile.typing_unlock_alt_tab)
    }

    /// Whether Alt+Tab blocking is actively enforced (respects `alt_tab_lock_in_global` when ScopeMode::Global)
    pub fn is_alt_tab_lock_active(&self) -> bool {
        let global_ok = !matches!(self.profile.scope, ScopeMode::Global)
            || self.profile.alt_tab_lock_in_global;
        self.is_guard_active() && self.profile.game_guard.alt_tab == GuardMode::Block && global_ok
    }

    pub fn current_pressing_label(&self) -> String {
        let mut set: HashSet<u32> = self.physical_down.clone();
        for &vk in &self.polled_down {
            set.insert(vk);
        }
        if set.is_empty() {
            return String::new();
        }
        let mut names: Vec<String> = set
            .iter()
            .map(|&vk| KeyCode::from_vk(vk).display())
            .collect();
        names.sort();
        names.dedup();
        names.join(" + ")
    }
}

static GLOBAL_STATE: OnceLock<Arc<Mutex<EngineState>>> = OnceLock::new();
static MACRO_WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn wake_macro_loop() {
    let pair = MACRO_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
    if let Ok(mut woken) = pair.0.lock() {
        *woken = true;
        pair.1.notify_one();
    }
}

static DEBUG_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static DEBUG_LOG_START: OnceLock<Instant> = OnceLock::new();
static DEBUG_LOG_LAST_US: AtomicU64 = AtomicU64::new(0);
static DEBUG_LOG_TX: OnceLock<std::sync::mpsc::Sender<String>> = OnceLock::new();

fn ensure_debug_log_writer() -> &'static std::sync::mpsc::Sender<String> {
    DEBUG_LOG_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let _ = thread::Builder::new()
            .name("yumekey-dlog".into())
            .spawn(move || {
                use std::io::Write;
                let path = crate::config::debug_log_path();
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let mut buf = String::with_capacity(4096);
                while let Ok(first) = rx.recv() {
                    buf.clear();
                    buf.push_str(&first);
                    buf.push('\n');
                    let mut count = 1usize;
                    while count < 128 {
                        match rx.try_recv() {
                            Ok(line) => {
                                buf.push_str(&line);
                                buf.push('\n');
                                count += 1;
                            }
                            Err(_) => break,
                        }
                    }
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                    {
                        let _ = f.write_all(buf.as_bytes());
                        let _ = f.flush();
                    }
                }
            });
        tx
    })
}

#[inline]
fn dlog(f: impl FnOnce() -> String) {
    if !DEBUG_LOG_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if let Some(tx) = DEBUG_LOG_TX.get() {
        let t0 = DEBUG_LOG_START.get_or_init(Instant::now);
        let now_us = t0.elapsed().as_micros() as u64;
        let prev_us = DEBUG_LOG_LAST_US.swap(now_us, Ordering::Relaxed);
        let delta_ms = if prev_us == 0 || now_us < prev_us {
            0.0
        } else {
            (now_us - prev_us) as f64 / 1000.0
        };
        let ms = now_us as f64 / 1000.0;
        let _ = tx.send(format!("[{:10.2}ms | Δ+{:7.2}ms] {}", ms, delta_ms, f()));
    }
}

fn fmt_os_arrow_state() -> String {
    format!(
        "OS(U={} D={} L={} R={} LCtrl={} LShift={} LAlt={})",
        if is_async_down(VK_UP as u32) { 1 } else { 0 },
        if is_async_down(VK_DOWN as u32) { 1 } else { 0 },
        if is_async_down(VK_LEFT as u32) { 1 } else { 0 },
        if is_async_down(VK_RIGHT as u32) { 1 } else { 0 },
        if is_async_down(VK_LCONTROL as u32) { 1 } else { 0 },
        if is_async_down(VK_LSHIFT as u32) { 1 } else { 0 },
        if is_async_down(VK_LMENU as u32) { 1 } else { 0 },
    )
}

fn fmt_vk_set(set: &HashSet<u32>) -> String {
    let mut v: Vec<String> = set
        .iter()
        .map(|&vk| format!("{}(0x{:02X})", KeyCode::from_vk(vk).display(), vk))
        .collect();
    v.sort();
    format!("[{}]", v.join(", "))
}

pub fn set_debug_log_enabled(enabled: bool) {
    if enabled {
        let tx = ensure_debug_log_writer();
        let t0 = DEBUG_LOG_START.get_or_init(Instant::now);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        DEBUG_LOG_ENABLED.store(true, Ordering::Relaxed);
        let _ = tx.send(format!(
            "[{:10.2}ms] === YumeKey Debug Log ENABLED (v{}) ===",
            ms, CURRENT_VERSION
        ));
    } else {
        if DEBUG_LOG_ENABLED.swap(false, Ordering::Relaxed) {
            if let Some(tx) = DEBUG_LOG_TX.get() {
                let t0 = DEBUG_LOG_START.get_or_init(Instant::now);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                let _ = tx.send(format!(
                    "[{:10.2}ms] === YumeKey Debug Log DISABLED ===",
                    ms
                ));
            }
        }
    }
}

pub fn clear_debug_log() {
    let path = crate::config::debug_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, "");
}

pub fn open_debug_log() {
    let path = crate::config::debug_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !path.exists() {
        let _ = std::fs::write(&path, "");
    }
    open_url_in_browser(&path.to_string_lossy());
}
static RUNNING: AtomicBool = AtomicBool::new(false);
static TOTAL_ACTIONS: AtomicU64 = AtomicU64::new(0);
static KB_HOOK_OK: AtomicBool = AtomicBool::new(false);
static GUARD_ALT_TAB_LOCK: AtomicBool = AtomicBool::new(false);
static CAPTURE_CANCEL_HOVERED: AtomicBool = AtomicBool::new(false);
static CAPTURING_KEY_FAST: AtomicBool = AtomicBool::new(false);
static CAPTURE_SWALLOW_WIN_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static PHYS_LALT_DOWN: AtomicBool = AtomicBool::new(false);
static PHYS_RALT_DOWN: AtomicBool = AtomicBool::new(false);
static INJ_LALT_DOWN: AtomicBool = AtomicBool::new(false);
static INJ_RALT_DOWN: AtomicBool = AtomicBool::new(false);
static TYPING_GUARD_ENABLED: AtomicBool = AtomicBool::new(true);
static INJECTED_SWITCH_LALT: AtomicBool = AtomicBool::new(false);
static BYPASS_ALT_TAB_SWITCH: AtomicBool = AtomicBool::new(false);
static BYPASS_ALT_TAB_SINCE_MS: AtomicU64 = AtomicU64::new(0);
static RECORD_MOUSE_DETAILED_ACTIVE: AtomicBool = AtomicBool::new(false);
static SEND_INPUT_LOCK: Mutex<()> = Mutex::new(());
static KB_HOOK_EVENTS: AtomicU64 = AtomicU64::new(0);
static HOOK_NEEDS_REINSTALL: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
pub struct MacroEngine {
    pub state: Arc<Mutex<EngineState>>,
}

impl MacroEngine {
    pub fn start(
        initial_profile: MacroProfile,
        initial_clicker: AutoClickerConfig,
        active_file: String,
        profile_hotkeys: Vec<ProfileHotkey>,
    ) -> Self {
        let state = GLOBAL_STATE
            .get_or_init(|| {
                Arc::new(Mutex::new(EngineState::new(
                    initial_profile.clone(),
                    initial_clicker.clone(),
                    active_file.clone(),
                    profile_hotkeys.clone(),
                )))
            })
            .clone();

        if !RUNNING.swap(true, Ordering::SeqCst) {
            #[link(name = "winmm")]
            extern "system" {
                fn timeBeginPeriod(uPeriod: u32) -> u32;
            }
            unsafe {
                timeBeginPeriod(1);
            }

            thread::Builder::new()
                .name("yumekey-hooks".into())
                .spawn(|| unsafe {
                    run_hook_loop();
                })
                .ok();

            let state_watch = state.clone();
            thread::Builder::new()
                .name("yumekey-watcher".into())
                .spawn(move || {
                    run_window_watcher_loop(state_watch);
                })
                .ok();

            let state_poll = state.clone();
            thread::Builder::new()
                .name("yumekey-poller".into())
                .spawn(move || {
                    run_key_poller_loop(state_poll);
                })
                .ok();

            let state_macro = state.clone();
            thread::Builder::new()
                .name("yumekey-macro".into())
                .spawn(move || {
                    run_macro_loop(state_macro);
                })
                .ok();

            let state_click = state.clone();
            thread::Builder::new()
                .name("yumekey-clicker".into())
                .spawn(move || {
                    run_clicker_loop(state_click);
                })
                .ok();

            let state_heal = state.clone();
            thread::Builder::new()
                .name("yumekey-healer".into())
                .spawn(move || {
                    run_heal_stuck_keys_loop(state_heal);
                })
                .ok();
        }

        Self { state }
    }

    pub fn update_profile(&self, profile: MacroProfile, active_file: String) {
        if let Ok(mut s) = self.state.lock() {
            s.profile = profile;
            s.active_profile_file = active_file;
            s.typing_override_profile = None;
            s.toggle_active.clear();
            s.once_queue.clear();
            GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);
        }
    }

    pub fn update_auto_switch(&self, enabled: bool, scopes: Vec<(String, ScopeMode)>) {
        if let Ok(mut s) = self.state.lock() {
            s.auto_switch_profile = enabled;
            s.all_profile_scopes = scopes;
        }
    }

    pub fn update_clicker(&self, clicker: AutoClickerConfig) {
        if let Ok(mut s) = self.state.lock() {
            if !clicker.enabled {
                s.clicker_running = false;
            }
            s.clicker = clicker;
        }
    }

    pub fn update_profile_hotkeys(&self, hotkeys: Vec<ProfileHotkey>) {
        if let Ok(mut s) = self.state.lock() {
            s.profile_hotkeys = hotkeys;
        }
    }

    pub fn take_profile_switch_with_source(&self) -> Option<(String, bool)> {
        if let Ok(mut s) = self.state.lock() {
            let is_auto = s.pending_profile_switch_is_auto;
            s.pending_profile_switch_is_auto = false;
            return s.pending_profile_switch.take().map(|f| (f, is_auto));
        }
        None
    }

    pub fn set_last_profile_map(&self, map: HashMap<String, String>) {
        if let Ok(mut s) = self.state.lock() {
            s.last_profile_for_proc = map;
        }
    }

    pub fn get_last_profile_map(&self) -> HashMap<String, String> {
        if let Ok(s) = self.state.lock() {
            return s.last_profile_for_proc.clone();
        }
        HashMap::new()
    }

    pub fn set_master(&self, enabled: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.master_enabled = enabled;
            if !enabled {
                s.paused = false;
                s.reset_runtime_keys();
            }
            s.last_event = if enabled { "已開啟".into() } else { "已關閉".into() };
            if enabled {
                crate::osd::show("巨集已開啟", (72, 214, 152));
            } else {
                crate::osd::show("巨集已關閉", (235, 96, 112));
            }
        }
    }

    pub fn set_capture_cancel_hovered(&self, hovered: bool) {
        CAPTURE_CANCEL_HOVERED.store(hovered, Ordering::Relaxed);
    }

    pub fn toggle_clicker(&self) {
        if let Ok(mut s) = self.state.lock() {
            if !s.clicker.enabled {
                s.clicker_running = false;
                return;
            }
            s.clicker_running = !s.clicker_running;
            if s.clicker_running {
                s.clicker_count = 0;
                s.last_event = "連點開啟".into();
                crate::osd::show("滑鼠連點已開啟", (72, 214, 152));
            } else {
                s.last_event = "連點關閉".into();
                crate::osd::show("滑鼠連點已關閉", (235, 96, 112));
            }
        }
    }

    pub fn start_capture(&self) {
        CAPTURING_KEY_FAST.store(true, Ordering::Release);
        CAPTURE_CANCEL_HOVERED.store(false, Ordering::Relaxed);
        if let Ok(mut s) = self.state.lock() {
            s.reset_capture_buffers();
            s.capture_swallow_until_up.clear();
            s.capture_finished_at = None;
            s.capturing_key = true;
            s.capture_started_at = Some(Instant::now());
            s.captured_combo = None;
            if !KB_HOOK_OK.load(Ordering::Relaxed) {
                HOOK_NEEDS_REINSTALL.store(true, Ordering::Release);
                dlog(|| "CAPTURE_START       hook unhealthy -> requested immediate reinstall".into());
            } else {
                dlog(|| "CAPTURE_START       lock-free fast capture armed".into());
            }
        }
    }

    pub fn update_record_options(
        &self,
        enabled: bool,
        kb: bool,
        ms_click: bool,
        ms_pos: bool,
        ms_detailed: bool,
    ) {
        if let Ok(mut s) = self.state.lock() {
            s.recorder_enabled = enabled;
            if !enabled {
                s.recording = false;
                s.record_last_time = None;
                s.record_last_move_at = None;
                s.record_last_move_pos = None;
            }
            s.record_keyboard = kb;
            s.record_mouse_click = ms_click;
            s.record_mouse_pos = ms_pos;
            s.record_mouse_detailed = ms_detailed;
            RECORD_MOUSE_DETAILED_ACTIVE.store(
                s.recording && s.record_mouse_pos && s.record_mouse_detailed,
                Ordering::Relaxed,
            );
        }
    }

    pub fn cancel_capture(&self) {
        CAPTURING_KEY_FAST.store(false, Ordering::Release);
        if let Ok(mut s) = self.state.lock() {
            s.capturing_key = false;
            s.capture_swallow_until_up.clear();
            s.capture_finished_at = None;
            s.reset_capture_buffers();
            s.captured_combo = None;
            dlog(|| "CAPTURE_CANCEL      capture aborted by user".into());
        }
    }

    pub fn take_captured(&self) -> Option<KeyCombo> {
        if let Ok(mut s) = self.state.lock() {
            if let Some(combo) = s.captured_combo.take() {
                s.capturing_key = false;
                CAPTURING_KEY_FAST.store(false, Ordering::Release);
                s.reset_capture_buffers();
                return Some(combo);
            }
        }
        None
    }

    pub fn toggle_recording(&self) {
        if let Ok(mut s) = self.state.lock() {
            if s.recording {
                s.recording = false;
                RECORD_MOUSE_DETAILED_ACTIVE.store(false, Ordering::Relaxed);
                s.record_last_time = None;
                s.record_last_move_at = None;
                s.record_last_move_pos = None;
                s.record_started_at = None;
                s.record_down_keys.clear();
                crate::osd::show("停止錄影", (72, 214, 152));
                if !s.record_buffer.is_empty() {
                    let raw = std::mem::take(&mut s.record_buffer);
                    let raw_len = raw.len();
                    let steps = optimize_recorded_steps(raw);
                    let opt_len = steps.len();
                    let mode_lbl = if s.record_mouse_detailed { "DETAILED" } else { "SIMPLE" };
                    dlog(|| format!(
                        "REC_STOP            mouse_mode={} raw_steps={} optimized_steps={}",
                        mode_lbl, raw_len, opt_len
                    ));
                    s.last_event = format!("已錄製 {} 步驟", opt_len);
                    s.completed_recording = Some(steps);
                } else {
                    dlog(|| "REC_STOP            empty recording".into());
                }
            } else {
                s.recording = true;
                s.record_buffer.clear();
                s.record_last_time = None;
                s.record_last_move_at = None;
                s.record_last_move_pos = None;
                s.record_started_at = Some(Instant::now());
                s.record_down_keys.clear();
                s.record_last_edge_at.clear();
                let detailed = s.record_mouse_pos && s.record_mouse_detailed;
                RECORD_MOUSE_DETAILED_ACTIVE.store(detailed, Ordering::Relaxed);
                let kb = s.record_keyboard;
                let mc = s.record_mouse_click;
                let mp = s.record_mouse_pos;
                dlog(|| format!(
                    "REC_START           kb={} mouse_click={} mouse_pos={} mouse_mode={}",
                    kb, mc, mp, if detailed { "DETAILED" } else { "SIMPLE" }
                ));
                s.last_event = "錄製中...".into();
                crate::osd::show("開始錄影", (235, 96, 112));
            }
        }
    }

    pub fn take_completed_recording(&self) -> Option<Vec<MacroStep>> {
        if let Ok(mut s) = self.state.lock() {
            return s.completed_recording.take();
        }
        None
    }

    pub fn get_record_snapshot(&self) -> Vec<MacroStep> {
        if let Ok(s) = self.state.lock() {
            s.record_buffer.clone()
        } else {
            Vec::new()
        }
    }

    pub fn clear_record_buffer(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.record_buffer.clear();
            s.record_last_time = None;
        }
    }

    pub fn total_actions() -> u64 {
        TOTAL_ACTIONS.load(Ordering::Relaxed)
    }

    pub fn kb_hook_status() -> (bool, u64) {
        (
            KB_HOOK_OK.load(Ordering::Relaxed),
            KB_HOOK_EVENTS.load(Ordering::Relaxed),
        )
    }
}

// =========================================================================
// Tray / Window Helpers (#1 Rounded Corners, #6 Direct Tray Toggle)
// =========================================================================

pub fn toggle_master_global() -> bool {
    if let Some(state_arc) = GLOBAL_STATE.get() {
        if let Ok(mut s) = state_arc.lock() {
            s.master_enabled = !s.master_enabled;
            if !s.master_enabled {
                s.paused = false;
                s.reset_runtime_keys();
            }
            s.last_event = if s.master_enabled {
                "已開啟".into()
            } else {
                "已關閉".into()
            };
            if s.master_enabled {
                crate::osd::show("巨集已開啟", (72, 214, 152));
            } else {
                crate::osd::show("巨集已關閉", (235, 96, 112));
            }
            return s.master_enabled;
        }
    }
    false
}

/// Native Win32 titlebar drag (preserves Windows Aero Snap & maximized drag-to-restore under cursor #5)
pub fn begin_native_titlebar_drag(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ReleaseCapture();
        PostMessageW(hwnd as HWND, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
    }
}

struct OwnWinSearch {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn enum_own_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let search = &mut *(lparam as *mut OwnWinSearch);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == search.pid {
        let mut rect: RECT = std::mem::zeroed();
        if IsIconic(hwnd) != 0
            || (GetWindowRect(hwnd, &mut rect) != 0 && (rect.right - rect.left) > 200)
        {
            search.found = hwnd;
            return 0;
        }
    }
    1
}

pub fn find_own_main_hwnd() -> isize {
    let mut search = OwnWinSearch {
        pid: std::process::id(),
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_own_win_cb), &mut search as *mut _ as LPARAM);
    }
    search.found as isize
}

/// Applies native Windows 11 rounded corners (DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND) (#1)
pub fn apply_rounded_corners(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_ROUND: u32 = 2;
        let pref: u32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

// =========================================================================
// Windows System Shortcuts, Admin Elevation & Auto-Start Helpers (#20-#22)
// =========================================================================

pub fn is_running_as_admin() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn open_keyboard_speed_settings() {
    let _ = std::process::Command::new("control.exe")
        .arg("keyboard")
        .spawn();
}

pub fn open_accessibility_keyboard() {
    let _ = hidden_cmd("cmd.exe")
        .args(["/c", "start", "ms-settings:easeofaccess-keyboard"])
        .spawn();
}

pub const GITHUB_REPO: &str = "tszchun0915/YumeKey";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub exe_url: String,
}

pub fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Remove leftover `.bak` / `.new` files from a previous self-update.
pub fn cleanup_old_update_files() {
    if let Ok(exe) = std::env::current_exe() {
        let bak = exe.with_extension("exe.bak");
        let newf = exe.with_extension("exe.new");
        let _ = std::fs::remove_file(bak);
        let _ = std::fs::remove_file(newf);
    }
}

/// Silently checks GitHub Releases latest tag in background (CREATE_NO_WINDOW, 6s timeout).
pub fn check_github_release_update() -> Result<Option<UpdateInfo>, String> {
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);
    let out = hidden_cmd("curl.exe")
        .args([
            "-fsSL",
            "--max-time",
            "6",
            "-H",
            "User-Agent: YumeKey",
            "-H",
            "Accept: application/vnd.github+json",
            &api_url,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("無法連線至 GitHub".to_string());
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let html_url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://github.com/{}/releases/latest", GITHUB_REPO));
    let exe_url = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|item| {
                let name = item.get("name")?.as_str()?;
                if name.eq_ignore_ascii_case("YumeKey.exe") {
                    item.get("browser_download_url")?
                        .as_str()
                        .map(|s| s.to_string())
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| {
            format!(
                "https://github.com/{}/releases/download/{}/YumeKey.exe",
                GITHUB_REPO, tag
            )
        });
    if !tag.is_empty() && is_newer_version(&tag, CURRENT_VERSION) {
        Ok(Some(UpdateInfo {
            version: tag,
            url: html_url,
            exe_url,
        }))
    } else {
        Ok(None)
    }
}

/// Downloads the new `YumeKey.exe` to `YumeKey.exe.new`, reports stage progress, respects cancellation,
/// and verifies the downloaded file is a valid Windows PE binary (`MZ` + >= 1 MB).
pub fn download_update_binary(
    exe_url: &str,
    progress: Arc<Mutex<(f32, String)>>,
    cancel: Arc<AtomicBool>,
) -> Result<std::path::PathBuf, String> {
    let set_prog = |p: f32, msg: &str| {
        if let Ok(mut g) = progress.lock() {
            *g = (p, msg.to_string());
        }
    };
    let exe_path = std::env::current_exe().map_err(|e| format!("無法取得執行檔路徑: {}", e))?;
    let new_path = exe_path.with_extension("exe.new");
    let _ = std::fs::remove_file(&new_path);

    if cancel.load(Ordering::Relaxed) {
        return Err("已取消更新".to_string());
    }
    set_prog(0.18, "正在連線至 GitHub 下載新版本...");

    let mut child = hidden_cmd("curl.exe")
        .args([
            "-fsSL",
            "--connect-timeout",
            "20",
            "--retry",
            "2",
            "--max-time",
            "900",
            "-H",
            "User-Agent: YumeKey",
            "-o",
            &new_path.to_string_lossy(),
            exe_url,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("下載失敗: {}", e))?;

    let mut pct = 0.22_f32;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&new_path);
            return Err("已取消更新".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = std::fs::remove_file(&new_path);
                    return Err("下載新版本失敗，請檢查網路連線".to_string());
                }
                break;
            }
            Ok(None) => {
                let bytes = std::fs::metadata(&new_path).map(|m| m.len()).unwrap_or(0);
                let est = (bytes as f32 / 8_400_000.0).clamp(0.0, 0.72);
                pct = (0.20 + est).max(pct).min(0.88);
                let mb = bytes as f32 / (1024.0 * 1024.0);
                set_prog(pct, &format!("正在下載新版本... ({:.2} MB)", mb));
                thread::sleep(Duration::from_millis(120));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&new_path);
                return Err(format!("下載發生錯誤: {}", e));
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&new_path);
        return Err("已取消更新".to_string());
    }

    set_prog(0.92, "正在驗證新版本檔案完整性...");
    let meta = std::fs::metadata(&new_path).map_err(|_| "下載檔案無效".to_string())?;
    if meta.len() < 1_000_000 {
        let _ = std::fs::remove_file(&new_path);
        return Err("下載檔案大小異常，已取消取代".to_string());
    }
    let mut header = [0u8; 2];
    if let Ok(mut f) = std::fs::File::open(&new_path) {
        use std::io::Read;
        if f.read_exact(&mut header).is_err() || &header != b"MZ" {
            let _ = std::fs::remove_file(&new_path);
            return Err("下載檔案非有效執行檔，已取消取代".to_string());
        }
    } else {
        return Err("無法讀取下載檔案".to_string());
    }

    set_prog(1.0, "下載完成，準備套用更新！");
    Ok(new_path)
}

/// Swaps `YumeKey.exe` (keeping `YumeKey_Date/` untouched) via a detached hidden PowerShell helper script
/// that waits for this process to exit, retries while antivirus/handles lock the file, logs to
/// `YumeKey_Date/update.log`, and optionally relaunches the new exe.
pub fn apply_downloaded_update(
    new_path: &std::path::Path,
    auto_relaunch: bool,
    target_version: &str,
) -> Result<(), String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("無法取得執行檔路徑: {}", e))?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "無法取得程式目錄".to_string())?;
    let bak_path = exe_path.with_extension("exe.bak");

    let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    const TEMPLATE: &str = r#"$p=__PID__; $exe='__EXE__'; $new='__NEW__'; $bak='__BAK__'; $dir='__DIR__'; $relaunch=__RELAUNCH__
$logdir=Join-Path $dir 'YumeKey_Date'; $log=Join-Path $logdir 'update.log'
function Log($m){ try{ if(-not (Test-Path -LiteralPath $logdir)){ New-Item -ItemType Directory -Path $logdir -Force | Out-Null }; Add-Content -LiteralPath $log -Value ((Get-Date -Format 's')+' '+$m) }catch{} }
for($i=0;$i -lt 120;$i++){ if(-not (Get-Process -Id $p -ErrorAction SilentlyContinue)){ break }; Start-Sleep -Milliseconds 250 }
Start-Sleep -Milliseconds 400
$ok=$false
for($k=0;$k -lt 60 -and -not $ok;$k++){
  try {
    if(Test-Path -LiteralPath $bak){ Remove-Item -LiteralPath $bak -Force -ErrorAction SilentlyContinue }
    Move-Item -LiteralPath $exe -Destination $bak -Force -ErrorAction Stop
    try { Move-Item -LiteralPath $new -Destination $exe -Force -ErrorAction Stop; $ok=$true }
    catch { Move-Item -LiteralPath $bak -Destination $exe -Force -ErrorAction SilentlyContinue; throw }
  } catch { Log ('retry '+$k+': '+$_.Exception.Message); Start-Sleep -Milliseconds 500 }
}
if($ok){ Remove-Item -LiteralPath $bak -Force -ErrorAction SilentlyContinue; Log 'update applied (__VER_INFO__)' } else { Log 'update FAILED (__VER_INFO__), kept old version' }
if($relaunch){ Start-Process -FilePath $exe -ArgumentList '--relaunch' -WorkingDirectory $dir }
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue
"#;
    let ver_info = format!("v{} -> {}", CURRENT_VERSION, target_version).replace('\'', "''");
    let script = TEMPLATE
        .replace("__PID__", &std::process::id().to_string())
        .replace("__EXE__", &esc(&exe_path))
        .replace("__NEW__", &esc(new_path))
        .replace("__BAK__", &esc(&bak_path))
        .replace("__DIR__", &esc(exe_dir))
        .replace("__VER_INFO__", &ver_info)
        .replace("__RELAUNCH__", if auto_relaunch { "$true" } else { "$false" });

    let script_path = std::env::temp_dir().join(format!("yumekey_update_{}.ps1", std::process::id()));
    let mut bytes: Vec<u8> = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(script.as_bytes());
    std::fs::write(&script_path, bytes).map_err(|e| format!("無法寫入更新腳本: {}", e))?;

    const DETACHED_PROCESS: u32 = 0x0000_0200; // CREATE_NEW_PROCESS_GROUP (never DETACHED_PROCESS: it cancels CREATE_NO_WINDOW and flashes a console)
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("無法啟動自動更新程序: {}", e))?;

    // Remove tray icon so no ghost icon is left behind when this process exits.
    crate::tray::TrayController::remove_icon();
    Ok(())
}

/// Checks GitHub up to 4 times (0s / 8s / 20s / 45s) so a slow network right after Windows login
/// (autostart) doesn't silently skip the update check.
pub fn check_github_release_update_with_retry() -> Result<Option<UpdateInfo>, String> {
    let delays = [0u64, 8, 20, 45];
    let mut last_err = String::new();
    for d in delays {
        if d > 0 {
            thread::sleep(Duration::from_secs(d));
        }
        match check_github_release_update() {
            Ok(v) => return Ok(v),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

pub fn open_url_in_browser(url: &str) {
    let _ = hidden_cmd("cmd.exe")
        .args(["/c", "start", "", url])
        .spawn();
}

/// Opens any file, URL, or Windows feature (`ms-screenclip:`, `powershell.exe`, `__VOICE_TYPING__`, etc.)
/// via `ShellExecuteW` (with optional `"runas"` admin elevation), OR brings an existing window to foreground
/// when `focus_window_only` is true. Completely unaffected by Win-key blocking.
pub fn open_target_shell(target: &str, args: &str, run_as_admin: bool, focus_window_only: bool) {
    let t = target.trim();
    if t.is_empty() {
        return;
    }
    if t.eq_ignore_ascii_case("__VOICE_TYPING__") {
        // Two-stage DISCL_NOWINKEY bypass:
        // Stage 1: Briefly yield focus from game to Shell_TrayWnd so DirectInput releases DISCL_NOWINKEY
        // Stage 2: Send Win+H to launch Windows Voice Typing, then restore focus back to the game window!
        std::thread::spawn(|| unsafe {
            let prev_hwnd = GetForegroundWindow();
            let tray_class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
            let tray_hwnd = FindWindowW(tray_class.as_ptr(), std::ptr::null());
            let yielded = !tray_hwnd.is_null() && tray_hwnd != prev_hwnd;
            if yielded {
                let _ = SetForegroundWindow(tray_hwnd);
                thread::sleep(Duration::from_millis(45));
            }

            release_active_modifiers_for_text();
            let mk = |vk: u16, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        wScan: MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                        time: 0,
                        dwExtraInfo: INJECTED_MAGIC,
                    },
                },
            };
            let down_win = mk(VK_LWIN, false);
            SendInput(1, &down_win, std::mem::size_of::<INPUT>() as i32);
            thread::sleep(Duration::from_millis(15));
            let down_h = mk(b'H' as u16, false);
            SendInput(1, &down_h, std::mem::size_of::<INPUT>() as i32);
            thread::sleep(Duration::from_millis(25));
            let up_h = mk(b'H' as u16, true);
            SendInput(1, &up_h, std::mem::size_of::<INPUT>() as i32);
            thread::sleep(Duration::from_millis(15));
            let up_win = mk(VK_LWIN, true);
            SendInput(1, &up_win, std::mem::size_of::<INPUT>() as i32);

            if yielded && !prev_hwnd.is_null() {
                thread::sleep(Duration::from_millis(90));
                let _ = SetForegroundWindow(prev_hwnd);
            }
        });
        return;
    }
    if focus_window_only {
        let hwnd = find_hwnd_for_target(t, t);
        if !hwnd.is_null() {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
    }
    let verb = if run_as_admin { "runas\0" } else { "open\0" };
    let op_w: Vec<u16> = verb.encode_utf16().collect();
    let target_w: Vec<u16> = t.encode_utf16().chain(std::iter::once(0)).collect();
    let args_w: Vec<u16> = args.trim().encode_utf16().chain(std::iter::once(0)).collect();
    let args_ptr = if args.trim().is_empty() {
        std::ptr::null()
    } else {
        args_w.as_ptr()
    };
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op_w.as_ptr(),
            target_w.as_ptr(),
            args_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL as i32,
        );
    }
}

/// Releases any currently-held Ctrl/Alt/Shift modifiers briefly so text/paste injection is never corrupted.
fn release_active_modifiers_for_text() {
    unsafe {
        let mods = [
            VK_LCONTROL,
            VK_RCONTROL,
            VK_LMENU,
            VK_RMENU,
            VK_LSHIFT,
            VK_RSHIFT,
        ];
        let mut ups: Vec<INPUT> = Vec::new();
        for vk in mods {
            if (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 {
                ups.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: INJECTED_MAGIC,
                        },
                    },
                });
            }
        }
        if !ups.is_empty() {
            SendInput(
                ups.len() as u32,
                ups.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
            thread::sleep(Duration::from_millis(8));
        }
    }
}

/// Reliable Ctrl+V paste using standard Win32 VK codes (works across Notepad, Chrome, Discord, UWP & games!)
fn send_ctrl_v_reliable() {
    release_active_modifiers_for_text();
    unsafe {
        let mk = |vk: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        let down = [mk(VK_CONTROL, false), mk(b'V' as u16, false)];
        SendInput(
            down.len() as u32,
            down.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        thread::sleep(Duration::from_millis(20));
        let up = [mk(b'V' as u16, true), mk(VK_CONTROL, true)];
        SendInput(
            up.len() as u32,
            up.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

/// Types arbitrary Unicode text directly using Win32 `SendInput` (`KEYEVENTF_UNICODE`),
/// releasing held modifiers first and spacing characters slightly so zero apps drop input.
pub fn send_unicode_text(text: &str) {
    send_unicode_text_cancellable(text, None);
}

fn send_unicode_text_cancellable(text: &str, state_arc: Option<&Arc<Mutex<EngineState>>>) {
    if text.is_empty() {
        return;
    }
    release_active_modifiers_for_text();
    unsafe {
        for ch in text.chars() {
            if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) {
                break;
            }
            if let Some(st) = state_arc {
                if !should_continue_loop(st) {
                    break;
                }
            }
            if ch == '\r' {
                continue;
            }
            if ch == '\n' {
                let seq = [
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VK_RETURN,
                                wScan: 0,
                                dwFlags: 0,
                                time: 0,
                                dwExtraInfo: INJECTED_MAGIC,
                            },
                        },
                    },
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VK_RETURN,
                                wScan: 0,
                                dwFlags: KEYEVENTF_KEYUP,
                                time: 0,
                                dwExtraInfo: INJECTED_MAGIC,
                            },
                        },
                    },
                ];
                SendInput(2, seq.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                thread::sleep(Duration::from_millis(3));
                continue;
            }
            let mut buf = [0u16; 2];
            for &mut unit in ch.encode_utf16(&mut buf) {
                let pair = [
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: 0,
                                wScan: unit,
                                dwFlags: KEYEVENTF_UNICODE,
                                time: 0,
                                dwExtraInfo: INJECTED_MAGIC,
                            },
                        },
                    },
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: 0,
                                wScan: unit,
                                dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                                time: 0,
                                dwExtraInfo: INJECTED_MAGIC,
                            },
                        },
                    },
                ];
                SendInput(2, pair.as_ptr(), std::mem::size_of::<INPUT>() as i32);
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Safely renames the current executable (e.g. `YumeKey.exe` -> `<custom>.exe` or back to `YumeKey.exe`)
/// via a detached hidden PowerShell helper, then relaunches it.
pub fn rename_current_exe_and_restart(new_exe_name: &str) -> Result<(), String> {
    let clean = new_exe_name.trim();
    if clean.is_empty() {
        return Err("請輸入有效的 .exe 名稱".to_string());
    }
    let file_name = if clean.to_lowercase().ends_with(".exe") {
        clean.to_string()
    } else {
        format!("{}.exe", clean)
    };
    if file_name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("檔名包含不合法字元".to_string());
    }
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = cur.parent().ok_or_else(|| "無法取得目錄".to_string())?;
    let target = dir.join(&file_name);
    if cur == target {
        return Ok(());
    }
    let pid = std::process::id();
    let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$p={pid}; $src='{src}'; $dst='{dst}'; $dir='{dir}'; \
         for($i=0;$i -lt 60;$i++){{ if(-not (Get-Process -Id $p -ErrorAction SilentlyContinue)){{ break }}; Start-Sleep -Milliseconds 250 }}; \
         Start-Sleep -Milliseconds 250; \
         if(Test-Path $src){{ Move-Item -LiteralPath $src -Destination $dst -Force; Start-Process -FilePath $dst -WorkingDirectory $dir }}",
        pid = pid,
        src = esc(&cur),
        dst = esc(&target),
        dir = esc(dir),
    );
    const DETACHED_PROCESS: u32 = 0x0000_0200; // CREATE_NEW_PROCESS_GROUP (never DETACHED_PROCESS: it cancels CREATE_NO_WINDOW and flashes a console)
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps,
        ])
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Validates a regex pattern (case-insensitive) for the Scope editor UI.
pub fn validate_regex(pattern: &str) -> Result<(), String> {
    if pattern.trim().is_empty() {
        return Ok(());
    }
    regex::RegexBuilder::new(pattern.trim())
        .case_insensitive(true)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Lists unique visible top-level window `(process_name, window_title)` pairs for multi-exe selection.
pub fn list_running_window_exes() -> Vec<(String, String)> {
    struct Collect {
        my_pid: u32,
        seen: HashSet<String>,
        items: Vec<(String, String)>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ctx = &mut *(lparam as *mut Collect);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == ctx.my_pid {
            return 1;
        }
        let (proc_name, title) = window_info_from_hwnd(hwnd);
        if !proc_name.is_empty() && !title.is_empty() {
            let key = proc_name.to_lowercase();
            if ctx.seen.insert(key) {
                ctx.items.push((proc_name, title));
            }
        }
        1
    }
    let mut c = Collect {
        my_pid: std::process::id(),
        seen: HashSet::new(),
        items: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(cb), &mut c as *mut Collect as LPARAM);
    }
    c.items.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    c.items
}

/// Native Win32 Unicode clipboard read for Notes context menu (#5)
pub fn clipboard_get_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let result = if !h.is_null() {
            let ptr = GlobalLock(h) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(h);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

/// Native Win32 Unicode clipboard write with retry (prevents transient OpenClipboard lock failures!)
pub fn clipboard_set_text(text: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return false;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if h.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(h) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            GlobalUnlock(h);
            let ok = !SetClipboardData(CF_UNICODETEXT, h).is_null();
            CloseClipboard();
            ok
        } else {
            CloseClipboard();
            false
        }
    }
}

/// Reliable Admin Elevation Relaunch via native Win32 ShellExecuteW("runas") + mutex handoff (#23)
pub fn relaunch_as_admin() {
    if let Ok(exe) = std::env::current_exe() {
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = format!("{}\0", exe.display()).encode_utf16().collect();
        let params: Vec<u16> = "--relaunch\0".encode_utf16().collect();

        // Release single-instance mutex so the newly elevated process can immediately claim it
        crate::single_instance::release_for_relaunch();
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) > 32 {
            crate::tray::TrayController::remove_icon();
            std::process::exit(0);
        }
    }
}

pub fn is_permanent_admin_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let out = hidden_cmd("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers",
            "/v",
            &exe.display().to_string(),
        ])
        .output();
    out.map(|o| {
        o.status.success()
            && String::from_utf8_lossy(&o.stdout)
                .to_uppercase()
                .contains("RUNASADMIN")
    })
    .unwrap_or(false)
}

pub fn set_permanent_admin(enable: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.display().to_string();
    let status = if enable {
        hidden_cmd("reg.exe")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers",
                "/v",
                &exe_str,
                "/t",
                "REG_SZ",
                "/d",
                "~ RUNASADMIN",
                "/f",
            ])
            .status()
    } else {
        hidden_cmd("reg.exe")
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers",
                "/v",
                &exe_str,
                "/f",
            ])
            .status()
    };
    status.map(|s| s.success()).unwrap_or(false)
}

/// Cached & completely silent Windows light-theme check (CREATE_NO_WINDOW + 3s cache — ZERO console flash! #3)
pub fn is_windows_light_theme() -> bool {
    static CACHE: OnceLock<Mutex<(bool, Instant)>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| {
        let initial = query_windows_light_theme_silent();
        Mutex::new((initial, Instant::now()))
    });
    if let Ok(mut guard) = lock.lock() {
        if guard.1.elapsed() >= Duration::from_secs(3) {
            guard.0 = query_windows_light_theme_silent();
            guard.1 = Instant::now();
        }
        return guard.0;
    }
    false
}

fn query_windows_light_theme_silent() -> bool {
    let out = hidden_cmd("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output();
    out.map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("0x1"))
        .unwrap_or(false)
}

/// Checks Windows Task Scheduler (`YumeKey_AutoStart`), Startup folder shortcut, and HKCU Run key
pub fn is_autostart_enabled() -> bool {
    let task_ok = hidden_cmd("schtasks.exe")
        .args(["/Query", "/TN", "YumeKey_AutoStart"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if task_ok {
        return true;
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let lnk = std::path::PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup\YumeKey.lnk");
        if lnk.exists() {
            return true;
        }
    }
    hidden_cmd("reg.exe")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "YumeKey",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn delete_autostart_entries() {
    let _ = hidden_cmd("schtasks.exe")
        .args(["/Delete", "/TN", "YumeKey_AutoStart", "/F"])
        .status();
    let _ = hidden_cmd("reg.exe")
        .args(["delete", RUN_KEY, "/v", "YumeKey", "/f"])
        .status();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let lnk = std::path::PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup\YumeKey.lnk");
        let _ = std::fs::remove_file(lnk);
    }
}

/// Windows autostart (exactly ONE entry, so no duplicate instance pops the window up at login):
/// - Admin: elevated Task Scheduler task (`AtLogOn`, 10s delay so tray/network are ready, no battery/timeout limits).
/// - Non-admin (or task creation failed): a single `HKCU\...\Run` entry.
pub fn set_autostart(enable: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.display().to_string();
    let dir_str = exe
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let esc = |s: &str| s.replace('\'', "''");

    // Always clear previous entries first (stale paths / duplicates).
    delete_autostart_entries();
    if !enable {
        return true;
    }

    if is_running_as_admin() {
        let ps = format!(
            "$ErrorActionPreference='Stop'; \
             $u = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name; \
             $a = New-ScheduledTaskAction -Execute '{exe}' -Argument '--autostart' -WorkingDirectory '{dir}'; \
             $t = New-ScheduledTaskTrigger -AtLogOn -User $u; \
             $t.Delay = 'PT10S'; \
             $p = New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive -RunLevel Highest; \
             $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Seconds 0); \
             Register-ScheduledTask -TaskName 'YumeKey_AutoStart' -Action $a -Trigger $t -Principal $p -Settings $s -Force | Out-Null",
            exe = esc(&exe_str),
            dir = esc(&dir_str),
        );
        let ok = hidden_cmd("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .stdin(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && hidden_cmd("schtasks.exe")
            .args(["/Query", "/TN", "YumeKey_AutoStart"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return true;
        }
    }

    let tr = format!("\"{}\" --autostart", exe_str);
    hidden_cmd("reg.exe")
        .args(["add", RUN_KEY, "/v", "YumeKey", "/t", "REG_SZ", "/d", &tr, "/f"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// If the exe was moved/renamed after autostart was enabled, the saved path is stale and Windows
/// silently launches nothing. Re-register with the current path (best effort, background thread).
pub fn refresh_autostart_if_stale() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_lc = exe.display().to_string().to_lowercase();
    let reg = hidden_cmd("reg.exe")
        .args(["query", RUN_KEY, "/v", "YumeKey"])
        .output();
    let (reg_has, reg_ok) = match reg {
        Ok(o) if o.status.success() => (
            true,
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&exe_lc),
        ),
        _ => (false, false),
    };
    let task = hidden_cmd("schtasks.exe")
        .args(["/Query", "/TN", "YumeKey_AutoStart", "/XML"])
        .output();
    let (task_has, task_ok) = match task {
        Ok(o) if o.status.success() => {
            let mut s = String::from_utf8_lossy(&o.stdout).to_lowercase();
            if s.contains('\0') {
                s = s.replace('\0', "");
            }
            (true, s.contains(&exe_lc))
        }
        _ => (false, false),
    };
    let admin = is_running_as_admin();
    if (reg_has && !reg_ok) || (task_has && !task_ok && admin) {
        let _ = set_autostart(true);
    }
}

/// Smart Recording Optimizer (#17): collapses pure single-key Down(hold) + immediate Up(wait) into Tap!
/// Preserves separate Down/Up whenever keys overlap (chords/combos).
pub fn optimize_recorded_steps(raw: Vec<MacroStep>) -> Vec<MacroStep> {
    let mut out: Vec<MacroStep> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if i + 1 < raw.len() {
            if let (
                MacroAction::KeyTap {
                    combo: c1,
                    press_mode: PressMode::Down,
                    hold_ms,
                    ..
                },
                MacroAction::KeyTap {
                    combo: c2,
                    press_mode: PressMode::Up,
                    release_ms,
                    ..
                },
            ) = (&raw[i].action, &raw[i + 1].action)
            {
                if c1 == c2 {
                    out.push(MacroStep::new(MacroAction::KeyTap {
                        combo: c1.clone(),
                        press_mode: PressMode::Tap,
                        repeat_mode: TapRepeatMode::Count,
                        count: 1,
                        hold_ms: *hold_ms,
                        release_ms: *release_ms,
                    }));
                    i += 2;
                    continue;
                }
            }
        }
        out.push(raw[i].clone());
        i += 1;
    }
    out
}

/// Computes total execution duration (in ms) of one full cycle of `steps` (#27)
pub fn compute_rule_duration_range_ms(steps: &[MacroStep]) -> (u64, u64) {
    const CAP_MS: u64 = 600_001; // > 10 min cap
    let mut total_min: u64 = 0;
    let mut total_max: u64 = 0;
    let mut i = 0;
    while i < steps.len() {
        if !steps[i].enabled {
            i += 1;
            continue;
        }
        match &steps[i].action {
            MacroAction::LoopStart { mode, value } => {
                let end_idx = find_matching_loop_end(steps, i);
                let body = &steps[i + 1..end_idx.min(steps.len())];
                let (lmin, lmax) = match mode {
                    LoopMode::Count => {
                        let (bmin, bmax) = compute_rule_duration_range_ms(body);
                        (bmin.saturating_mul(*value), bmax.saturating_mul(*value))
                    }
                    LoopMode::DurationMs => (*value, *value),
                };
                total_min = total_min.saturating_add(lmin).min(CAP_MS);
                total_max = total_max.saturating_add(lmax).min(CAP_MS);
                i = end_idx + 1;
                continue;
            }
            MacroAction::LoopEnd | MacroAction::Comment { .. } => {}
            MacroAction::OpenTarget { delay_ms, .. }
            | MacroAction::SendText { delay_ms, .. }
            | MacroAction::SwitchIme { delay_ms, .. } => {
                total_min = total_min.saturating_add(*delay_ms).min(CAP_MS);
                total_max = total_max.saturating_add(*delay_ms).min(CAP_MS);
            }
            MacroAction::NamedTap {
                press_mode,
                repeat_mode,
                count,
                hold_ms,
                release_ms,
                ..
            }
            | MacroAction::KeyTap {
                press_mode,
                repeat_mode,
                count,
                hold_ms,
                release_ms,
                ..
            } => {
                let step_ms = match press_mode {
                    PressMode::Tap => match repeat_mode {
                        TapRepeatMode::Count => {
                            hold_ms.saturating_add(*release_ms).saturating_mul((*count).max(1) as u64)
                        }
                        TapRepeatMode::DurationMs => (*count).max(1) as u64,
                    },
                    PressMode::Down => *hold_ms,
                    PressMode::Up => *release_ms,
                };
                total_min = total_min.saturating_add(step_ms).min(CAP_MS);
                total_max = total_max.saturating_add(step_ms).min(CAP_MS);
            }
            MacroAction::Mouse {
                kind,
                count,
                wait_ms,
                ..
            } => {
                let n = (*count).max(1) as u64;
                let ms = if kind.is_scroll() {
                    wait_ms.saturating_mul(n.saturating_sub(1))
                } else {
                    wait_ms.saturating_mul(n)
                };
                total_min = total_min.saturating_add(ms).min(CAP_MS);
                total_max = total_max.saturating_add(ms).min(CAP_MS);
            }
            MacroAction::MouseClick { wait_ms, .. } => {
                total_min = total_min.saturating_add(*wait_ms).min(CAP_MS);
                total_max = total_max.saturating_add(*wait_ms).min(CAP_MS);
            }
            MacroAction::MouseMoveAbs {
                smooth_ms,
                delay_ms,
                ..
            }
            | MacroAction::MouseMoveRel {
                smooth_ms,
                delay_ms,
                ..
            } => {
                let ms = smooth_ms.saturating_add(*delay_ms);
                total_min = total_min.saturating_add(ms).min(CAP_MS);
                total_max = total_max.saturating_add(ms).min(CAP_MS);
            }
            MacroAction::MouseScroll {
                count, interval_ms, ..
            } => {
                let n = (*count).max(1) as u64;
                let ms = interval_ms.saturating_mul(n.saturating_sub(1));
                total_min = total_min.saturating_add(ms).min(CAP_MS);
                total_max = total_max.saturating_add(ms).min(CAP_MS);
            }
            MacroAction::Delay { ms, max_ms } => {
                let hi = max_ms.map(|m| m.max(*ms)).unwrap_or(*ms);
                total_min = total_min.saturating_add(*ms).min(CAP_MS);
                total_max = total_max.saturating_add(hi).min(CAP_MS);
            }
            MacroAction::KeyDown { .. } | MacroAction::KeyUp { .. } => {}
        }
        i += 1;
    }
    (total_min, total_max)
}

pub fn compute_rule_duration_ms(steps: &[MacroStep]) -> u64 {
    let (lo, hi) = compute_rule_duration_range_ms(steps);
    lo.saturating_add(hi) / 2
}

pub fn format_duration_ms(ms: u64) -> String {
    if ms > 600_000 {
        ">10min".to_string()
    } else if ms >= 60_000 {
        format!("{:.1}m", ms as f64 / 60_000.0)
    } else if ms >= 1_000 {
        format!("{:.2}s", ms as f64 / 1_000.0)
    } else {
        format!("{}ms", ms)
    }
}

// =========================================================================
// Win32 Caret / Typing Detection (#18) & Window Coordinate Helpers (#10/#11)
// =========================================================================

/// Checks Windows IME input state (`ImmGetDefaultIMEWnd` + `WM_IME_CONTROL` `IMC_GETOPENSTATUS`)
/// AND active Win32 text caret (`GetGUIThreadInfo`) so macros pause while typing and
/// immediately resume once the input box / IME closes.

pub fn ime_lang_label(lang_id: u16) -> String {
    match lang_id {
        0x0409 => "English (US)".into(),
        0x0809 => "English (UK)".into(),
        0x0404 => "繁體中文 (台灣)".into(),
        0x0C04 => "繁體中文 (香港)".into(),
        0x0804 => "简体中文".into(),
        0x0412 => "한국어 (韓文)".into(),
        0x041E => "ไทย (泰文)".into(),
        0x0411 => "日本語".into(),
        _ => format!("Lang 0x{:04X}", lang_id),
    }
}

/// Enumerate Windows keyboard layouts currently installed on this PC (deduplicated by LANGID).
pub fn list_installed_ime_languages() -> Vec<(u16, String)> {
    unsafe {
        let count = GetKeyboardLayoutList(0, std::ptr::null_mut());
        if count <= 0 {
            return Vec::new();
        }
        let mut hkls = vec![std::ptr::null_mut(); count as usize];
        let got = GetKeyboardLayoutList(count, hkls.as_mut_ptr());
        let mut out: Vec<(u16, String)> = Vec::new();
        for hkl in hkls.into_iter().take(got.max(0) as usize) {
            let lang_id = ((hkl as usize) & 0xFFFF) as u16;
            if lang_id != 0 && !out.iter().any(|(id, _)| *id == lang_id) {
                out.push((lang_id, ime_lang_label(lang_id)));
            }
        }
        out
    }
}


/// Detailed installed Windows input method / keyboard layout profile (supports Windows TSF
/// profiles such as 小狼毫 / 粵拼 / US under the same zh-HK LANGID!).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImeProfileInfo {
    pub lang_id: u16,
    pub profile_id: String,
    pub label: String,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct ComGuid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl ComGuid {
    const fn new(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Self {
        Self { data1: d1, data2: d2, data3: d3, data4: d4 }
    }
    fn to_braced(&self) -> String {
        format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            self.data1, self.data2, self.data3,
            self.data4[0], self.data4[1],
            self.data4[2], self.data4[3], self.data4[4], self.data4[5], self.data4[6], self.data4[7],
        )
    }
    fn parse_braced(s: &str) -> Option<Self> {
        let h: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if h.len() != 32 {
            return None;
        }
        let d1 = u32::from_str_radix(&h[0..8], 16).ok()?;
        let d2 = u16::from_str_radix(&h[8..12], 16).ok()?;
        let d3 = u16::from_str_radix(&h[12..16], 16).ok()?;
        let mut d4 = [0u8; 8];
        for i in 0..8 {
            d4[i] = u8::from_str_radix(&h[16 + i * 2..18 + i * 2], 16).ok()?;
        }
        Some(Self { data1: d1, data2: d2, data3: d3, data4: d4 })
    }
}

#[repr(C)]
struct TfInputProcessorProfile {
    dw_profile_type: u32,
    langid: u16,
    clsid: ComGuid,
    guid_profile: ComGuid,
    catid: ComGuid,
    hkl_substitute: isize,
    dw_caps: u32,
    hkl: isize,
    dw_flags: u32,
}

const CLSID_TF_INPUT_PROCESSOR_PROFILES: ComGuid = ComGuid::new(
    0x33C53A50, 0xF456, 0x4884, [0xB0, 0x49, 0x85, 0xFD, 0x64, 0x3E, 0xCF, 0xED],
);
const IID_ITF_INPUT_PROCESSOR_PROFILE_MGR: ComGuid = ComGuid::new(
    0x71C6E74C, 0x0F28, 0x11D8, [0xA8, 0x2A, 0x00, 0x06, 0x5B, 0x84, 0x43, 0x5C],
);
const TF_PROFILETYPE_INPUTPROCESSOR: u32 = 1;
const TF_PROFILETYPE_KEYBOARDLAYOUT: u32 = 2;
const TF_IPP_FLAG_ENABLED: u32 = 0x0000_0002;
const TF_IPPMF_FORSESSION: u32 = 0x2000_0000;
const TF_IPPMF_ENABLEPROFILE: u32 = 0x0000_0001;

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pvReserved: *mut std::ffi::c_void, dwCoInit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const ComGuid,
        pUnkOuter: *mut std::ffi::c_void,
        dwClsContext: u32,
        riid: *const ComGuid,
        ppv: *mut *mut std::ffi::c_void,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: isize,
        lpSubKey: *const u16,
        lpValue: *const u16,
        dwFlags: u32,
        pdwType: *mut u32,
        pvData: *mut std::ffi::c_void,
        pcbData: *mut u32,
    ) -> i32;
}

#[link(name = "shlwapi")]
extern "system" {
    fn SHLoadIndirectString(
        pszSource: *const u16,
        pszOutBuf: *mut u16,
        cchOutBuf: u32,
        ppvReserved: *mut *mut std::ffi::c_void,
    ) -> i32;
}

fn reg_read_hklm_string(subkey: &str, value: &str) -> Option<String> {
    const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const RRF_RT_REG_EXPAND_SZ: u32 = 0x0000_0004;
    let sk: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 512];
    let mut bytes = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sk.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            &mut bytes,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with('@') {
        let src: Vec<u16> = raw.encode_utf16().chain(std::iter::once(0)).collect();
        let mut out = [0u16; 512];
        let hr = unsafe {
            SHLoadIndirectString(src.as_ptr(), out.as_mut_ptr(), out.len() as u32, std::ptr::null_mut())
        };
        if hr >= 0 {
            let olen = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            let resolved = String::from_utf16_lossy(&out[..olen]).trim().to_string();
            if !resolved.is_empty() {
                return Some(resolved);
            }
        }
    }
    Some(raw)
}

fn describe_tsf_profile(p: &TfInputProcessorProfile) -> String {
    let lang = ime_lang_label(p.langid);
    if p.dw_profile_type == TF_PROFILETYPE_INPUTPROCESSOR {
        let key = format!(
            "SOFTWARE\\Microsoft\\CTF\\TIP\\{}\\LanguageProfile\\0x{:08X}\\{}",
            p.clsid.to_braced(),
            p.langid as u32,
            p.guid_profile.to_braced()
        );
        if let Some(desc) = reg_read_hklm_string(&key, "Display Description")
            .or_else(|| reg_read_hklm_string(&key, "Description"))
        {
            return format!("{} - {}", lang, desc);
        }
        return format!("{} - IME", lang);
    }
    // Keyboard layout (e.g. US keyboard under zh-HK)
    let dev_id = ((p.hkl as usize) >> 16) & 0xFFFF;
    let klid = if dev_id != 0 { dev_id } else { p.langid as usize };
    let key = format!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{:08X}", klid);
    if let Some(desc) = reg_read_hklm_string(&key, "Layout Display Name")
        .or_else(|| reg_read_hklm_string(&key, "Layout Text"))
    {
        return format!("{} - {}", lang, desc);
    }
    if dev_id == 0x0409 {
        return format!("{} - US", lang);
    }
    lang
}

static IME_PROFILE_CACHE: OnceLock<Mutex<(Instant, Vec<ImeProfileInfo>)>> = OnceLock::new();

/// Enumerate all enabled Windows TSF input method profiles + keyboard layouts (cached 5s).
pub fn list_installed_ime_profiles() -> Vec<ImeProfileInfo> {
    let cache = IME_PROFILE_CACHE.get_or_init(|| {
        Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))
    });
    if let Ok(g) = cache.lock() {
        if g.0.elapsed() < Duration::from_secs(5) && !g.1.is_empty() {
            return g.1.clone();
        }
    }

    let mut out: Vec<ImeProfileInfo> = Vec::new();
    unsafe {
        let co_hr = CoInitializeEx(std::ptr::null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let mut mgr_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_TF_INPUT_PROCESSOR_PROFILES,
            std::ptr::null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ITF_INPUT_PROCESSOR_PROFILE_MGR,
            &mut mgr_ptr,
        );
        if hr >= 0 && !mgr_ptr.is_null() {
            let vtbl = *(mgr_ptr as *const *const usize);
            type EnumProfilesFn = unsafe extern "system" fn(*mut std::ffi::c_void, u16, *mut *mut std::ffi::c_void) -> i32;
            type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
            let enum_fn: EnumProfilesFn = std::mem::transmute(*vtbl.add(6));
            let mgr_release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

            let mut enum_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            if enum_fn(mgr_ptr, 0, &mut enum_ptr) >= 0 && !enum_ptr.is_null() {
                let evtbl = *(enum_ptr as *const *const usize);
                type NextFn = unsafe extern "system" fn(*mut std::ffi::c_void, u32, *mut TfInputProcessorProfile, *mut u32) -> i32;
                let next_fn: NextFn = std::mem::transmute(*evtbl.add(4));
                let enum_release: ReleaseFn = std::mem::transmute(*evtbl.add(2));

                let mut prof: TfInputProcessorProfile = std::mem::zeroed();
                let mut fetched: u32 = 0;
                while next_fn(enum_ptr, 1, &mut prof, &mut fetched) == 0 && fetched == 1 {
                    if (prof.dw_flags & TF_IPP_FLAG_ENABLED) == 0 {
                        continue;
                    }
                    let pid = if prof.dw_profile_type == TF_PROFILETYPE_INPUTPROCESSOR {
                        format!(
                            "tip:{:04X}|{}|{}",
                            prof.langid,
                            prof.clsid.to_braced(),
                            prof.guid_profile.to_braced()
                        )
                    } else if prof.dw_profile_type == TF_PROFILETYPE_KEYBOARDLAYOUT {
                        format!("hkl:{:04X}|{:X}", prof.langid, prof.hkl as usize)
                    } else {
                        continue;
                    };
                    if !out.iter().any(|x| x.profile_id == pid) {
                        out.push(ImeProfileInfo {
                            lang_id: prof.langid,
                            profile_id: pid,
                            label: describe_tsf_profile(&prof),
                        });
                    }
                }
                enum_release(enum_ptr);
            }
            mgr_release(mgr_ptr);
        }
        if co_hr == 0 || co_hr == 1 {
            CoUninitialize();
        }
    }

    if out.is_empty() {
        for (id, lbl) in list_installed_ime_languages() {
            out.push(ImeProfileInfo {
                lang_id: id,
                profile_id: String::new(),
                label: lbl,
            });
        }
    }
    if let Ok(mut g) = cache.lock() {
        *g = (Instant::now(), out.clone());
    }
    out
}

fn activate_tsf_profile_id(profile_id: &str) -> bool {
    let mut parts = profile_id.split('|');
    let head = match parts.next() {
        Some(h) => h,
        None => return false,
    };
    unsafe {
        let co_hr = CoInitializeEx(std::ptr::null_mut(), 0x2);
        let mut mgr_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_TF_INPUT_PROCESSOR_PROFILES,
            std::ptr::null_mut(),
            1,
            &IID_ITF_INPUT_PROCESSOR_PROFILE_MGR,
            &mut mgr_ptr,
        );
        let mut ok = false;
        if hr >= 0 && !mgr_ptr.is_null() {
            let vtbl = *(mgr_ptr as *const *const usize);
            type ActivateFn = unsafe extern "system" fn(
                *mut std::ffi::c_void,
                u32,
                u16,
                *const ComGuid,
                *const ComGuid,
                isize,
                u32,
            ) -> i32;
            type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
            let activate_fn: ActivateFn = std::mem::transmute(*vtbl.add(3));
            let mgr_release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

            let null_guid = ComGuid::new(0, 0, 0, [0; 8]);
            if let Some(hex_lang) = head.strip_prefix("tip:") {
                if let (Ok(langid), Some(clsid_s), Some(guid_s)) =
                    (u16::from_str_radix(hex_lang, 16), parts.next(), parts.next())
                {
                    if let (Some(clsid), Some(guid)) =
                        (ComGuid::parse_braced(clsid_s), ComGuid::parse_braced(guid_s))
                    {
                        ok = activate_fn(
                            mgr_ptr,
                            TF_PROFILETYPE_INPUTPROCESSOR,
                            langid,
                            &clsid,
                            &guid,
                            0,
                            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE,
                        ) >= 0;
                    }
                }
            } else if let Some(hex_lang) = head.strip_prefix("hkl:") {
                if let (Ok(langid), Some(hkl_s)) =
                    (u16::from_str_radix(hex_lang, 16), parts.next())
                {
                    if let Ok(hkl_val) = usize::from_str_radix(hkl_s, 16) {
                        ok = activate_fn(
                            mgr_ptr,
                            TF_PROFILETYPE_KEYBOARDLAYOUT,
                            langid,
                            &null_guid,
                            &null_guid,
                            hkl_val as isize,
                            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE,
                        ) >= 0;
                    }
                }
            }
            mgr_release(mgr_ptr);
        }
        if co_hr == 0 || co_hr == 1 {
            CoUninitialize();
        }
        ok
    }
}

/// Switch foreground window keyboard layout / Windows TSF IME profile and/or IME open/close state.
/// Completely opt-in: only called when a macro explicitly contains a `SwitchIme` step.
pub fn switch_foreground_ime(lang_id: u16, profile_id: &str, ime_mode: ImeMode) {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            dlog(|| format!("IME_SWITCH          skipped (no foreground hwnd) lang=0x{:04X} mode={:?}", lang_id, ime_mode));
            return;
        }
        let mut hkl_posted = false;
        if !profile_id.is_empty() && activate_tsf_profile_id(profile_id) {
            hkl_posted = true;
            thread::sleep(Duration::from_millis(12));
        } else if lang_id != 0 {
            let count = GetKeyboardLayoutList(0, std::ptr::null_mut());
            if count > 0 {
                let mut hkls = vec![std::ptr::null_mut(); count as usize];
                let got = GetKeyboardLayoutList(count, hkls.as_mut_ptr());
                if let Some(&target_hkl) = hkls
                    .iter()
                    .take(got.max(0) as usize)
                    .find(|&&h| (((h as usize) & 0xFFFF) as u16) == lang_id)
                {
                    const WM_INPUTLANGCHANGEREQUEST_MSG: u32 = 0x0050;
                    PostMessageW(
                        hwnd,
                        WM_INPUTLANGCHANGEREQUEST_MSG,
                        0,
                        target_hkl as isize,
                    );
                    hkl_posted = true;
                    thread::sleep(Duration::from_millis(12));
                }
            }
        }
        let mut ime_ctl_ok = false;
        if ime_mode != ImeMode::Keep {
            const IMC_SETOPENSTATUS: WPARAM = 0x0006;
            let open_val: LPARAM = if ime_mode == ImeMode::Native { 1 } else { 0 };
            let mut pid: u32 = 0;
            let tid = GetWindowThreadProcessId(hwnd, &mut pid);
            let mut info: GUITHREADINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            let target_h = if tid != 0
                && GetGUIThreadInfo(tid, &mut info) != 0
                && !info.hwndFocus.is_null()
            {
                info.hwndFocus
            } else {
                hwnd
            };
            let ime_wnd = ImmGetDefaultIMEWnd(target_h);
            if !ime_wnd.is_null() {
                let mut res: usize = 0;
                SendMessageTimeoutW(
                    ime_wnd,
                    WM_IME_CONTROL,
                    IMC_SETOPENSTATUS,
                    open_val,
                    SMTO_ABORTIFHUNG,
                    15,
                    &mut res,
                );
                ime_ctl_ok = true;
            }
        }
        dlog(|| format!(
            "IME_SWITCH          lang=0x{:04X}({}) mode={:?} hkl_posted={} ime_ctl={}",
            lang_id,
            ime_lang_label(lang_id),
            ime_mode,
            hkl_posted,
            ime_ctl_ok
        ));
    }
}

fn is_windows_ime_or_typing_active() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        let tid = GetWindowThreadProcessId(hwnd, &mut pid);
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        let has_gui_info = tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0;

        // 1. Check Windows IME open status on BOTH focused control AND top-level foreground window
        const IMC_GETOPENSTATUS: WPARAM = 0x0005;
        let check_ime = |h: HWND| -> bool {
            let ime_wnd = ImmGetDefaultIMEWnd(h);
            if ime_wnd.is_null() {
                return false;
            }
            let mut result: usize = 0;
            let ok = SendMessageTimeoutW(
                ime_wnd,
                WM_IME_CONTROL,
                IMC_GETOPENSTATUS,
                0,
                SMTO_ABORTIFHUNG,
                8,
                &mut result,
            );
            ok != 0 && result != 0
        };
        if has_gui_info && !info.hwndFocus.is_null() && check_ime(info.hwndFocus) {
            return true;
        }
        if check_ime(hwnd) {
            return true;
        }
        // 2. Check active Win32 text caret (ignore stale/hidden zero-sized carets)
        if has_gui_info && !info.hwndCaret.is_null() {
            const GUI_CARETBLINKING: u32 = 0x0000_0001;
            let caret_visible = (info.flags & GUI_CARETBLINKING) != 0
                || info.rcCaret.right > info.rcCaret.left
                || info.rcCaret.bottom > info.rcCaret.top;
            if caret_visible {
                return true;
            }
        }
        false
    }
}

fn is_vk_win(vk: u32) -> bool {
    vk == VK_LWIN as u32 || vk == VK_RWIN as u32
}

fn has_ctrl(down: &HashSet<u32>) -> bool {
    down.contains(&(VK_CONTROL as u32))
        || down.contains(&(VK_LCONTROL as u32))
        || down.contains(&(VK_RCONTROL as u32))
}

fn has_shift(down: &HashSet<u32>) -> bool {
    down.contains(&(VK_SHIFT as u32))
        || down.contains(&(VK_LSHIFT as u32))
        || down.contains(&(VK_RSHIFT as u32))
}

fn has_alt(down: &HashSet<u32>) -> bool {
    down.contains(&(VK_MENU as u32))
        || down.contains(&(VK_LMENU as u32))
        || down.contains(&(VK_RMENU as u32))
}

fn is_async_down(vk: u32) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub fn is_left_mouse_down() -> bool {
    is_async_down(VK_LBUTTON as u32)
}

fn combo_is_held_in_set(combo: &KeyCombo, down: &HashSet<u32>) -> bool {
    let main_ok = down.iter().any(|&vk| combo.key.matches_vk(vk));
    if !main_ok {
        return false;
    }
    let ctrl_ok = !combo.ctrl || has_ctrl(down);
    let shift_ok = !combo.shift || has_shift(down);
    let alt_ok = !combo.alt || has_alt(down);
    ctrl_ok && shift_ok && alt_ok
}

/// Fallback PID -> `.exe` lookup using `CreateToolhelp32Snapshot` (does NOT call `OpenProcess`,
/// so game anti-cheats / elevated processes cannot block process-name detection after restart!).
fn process_name_via_toolhelp(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    static SNAP_CACHE: OnceLock<Mutex<(Instant, HashMap<u32, String>)>> = OnceLock::new();
    let lock = SNAP_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now()
                .checked_sub(Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            HashMap::new(),
        ))
    });
    if let Ok(mut guard) = lock.lock() {
        if guard.0.elapsed() < Duration::from_millis(800) {
            if let Some(cached) = guard.1.get(&pid) {
                return Some(cached.clone());
            }
        }
        let mut map = HashMap::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE && !snap.is_null() {
                let mut pe: PROCESSENTRY32W = std::mem::zeroed();
                pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(snap, &mut pe) != 0 {
                    loop {
                        let len = pe
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(pe.szExeFile.len());
                        let name = String::from_utf16_lossy(&pe.szExeFile[..len]);
                        if !name.is_empty() {
                            map.insert(pe.th32ProcessID, name);
                        }
                        if Process32NextW(snap, &mut pe) == 0 {
                            break;
                        }
                    }
                }
                CloseHandle(snap);
            }
        }
        let found = map.get(&pid).cloned();
        guard.0 = Instant::now();
        guard.1 = map;
        return found;
    }
    None
}

fn window_info_from_hwnd(hwnd: HWND) -> (String, String) {
    unsafe {
        if hwnd.is_null() {
            return (String::new(), String::new());
        }
        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let title = if tlen > 0 {
            String::from_utf16_lossy(&title_buf[..tlen as usize])
        } else {
            String::new()
        };

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut proc_name = String::new();
        if pid != 0 {
            let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !hproc.is_null() {
                let mut path_buf = [0u16; 512];
                let mut size = path_buf.len() as u32;
                if QueryFullProcessImageNameW(hproc, 0, path_buf.as_mut_ptr(), &mut size) != 0 {
                    let full = String::from_utf16_lossy(&path_buf[..size as usize]);
                    if let Some(name) = std::path::Path::new(&full)
                        .file_name()
                        .and_then(|n| n.to_str())
                    {
                        proc_name = name.to_string();
                    }
                }
                CloseHandle(hproc);
            }
            // Fallback when OpenProcess is blocked by game anti-cheat / UAC after game relaunch!
            if proc_name.is_empty() {
                if let Some(name) = process_name_via_toolhelp(pid) {
                    proc_name = name;
                }
            }
        }
        (proc_name, title)
    }
}

pub fn get_foreground_info() -> (String, String) {
    unsafe { window_info_from_hwnd(GetForegroundWindow()) }
}

pub fn get_cursor_pos() -> (i32, i32) {
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) != 0 {
            (pt.x, pt.y)
        } else {
            (0, 0)
        }
    }
}

/// Returns (proc_name, title, client_x, client_y) for the top-level window at screen (x, y),
/// ignoring YumeKey's own PID.
pub fn window_and_client_at_point(x: i32, y: i32) -> (String, String, i32, i32) {
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        if hwnd.is_null() {
            return (String::new(), String::new(), x, y);
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        let target = if root.is_null() { hwnd } else { root };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(target, &mut pid);
        if pid == std::process::id() {
            return (String::new(), String::new(), x, y);
        }
        let (proc_name, title) = window_info_from_hwnd(target);
        let mut pt = POINT { x, y };
        ScreenToClient(target, &mut pt);
        (proc_name, title, pt.x, pt.y)
    }
}

struct EnumSearch {
    target_exe: String,
    target_title: String,
    found: HWND,
}

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let search = &mut *(lparam as *mut EnumSearch);
    let (proc_name, title) = window_info_from_hwnd(hwnd);
    let exe_ok = !search.target_exe.is_empty()
        && proc_name.eq_ignore_ascii_case(&search.target_exe);
    let title_ok = !search.target_title.is_empty()
        && title
            .to_lowercase()
            .contains(&search.target_title.to_lowercase());
    if exe_ok || (search.target_exe.is_empty() && title_ok) {
        search.found = hwnd;
        return 0;
    }
    1
}

fn find_hwnd_for_target(target_exe: &str, target_title: &str) -> HWND {
    let mut search = EnumSearch {
        target_exe: target_exe.trim().to_string(),
        target_title: target_title.trim().to_string(),
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(enum_win_cb), &mut search as *mut _ as LPARAM);
    }
    search.found
}

/// Sends a true background click (`PostMessageW`) to `hwnd` at window-relative `(client_x, client_y)`
/// without moving the user's physical mouse cursor! (#10, #11)
fn send_background_click(hwnd: HWND, cx: i32, cy: i32, button: MouseButton, double: bool) {
    unsafe {
        let lparam = (((cy as u32) & 0xFFFF) << 16 | ((cx as u32) & 0xFFFF)) as LPARAM;
        let (down_msg, up_msg, wparam) = match button {
            MouseButton::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0x0001 as WPARAM),
            MouseButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0x0002 as WPARAM),
            MouseButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0x0010 as WPARAM),
        };
        let count = if double { 2 } else { 1 };
        for i in 0..count {
            PostMessageW(hwnd, down_msg, wparam, lparam);
            thread::sleep(Duration::from_millis(8));
            PostMessageW(hwnd, up_msg, 0, lparam);
            if i + 1 < count {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn regex_matches_cached(pattern: &str, text: &str) -> bool {
    static RE_CACHE: OnceLock<Mutex<HashMap<String, Option<regex::Regex>>>> = OnceLock::new();
    let cache = RE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 128 {
            guard.clear();
        }
        let entry = guard.entry(pattern.to_string()).or_insert_with(|| {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .ok()
        });
        return entry.as_ref().map(|re| re.is_match(text)).unwrap_or(false);
    }
    false
}

/// Returns true only when a profile has a non-Global scope with at least one non-empty filter.
/// Prevents empty local profiles from matching desktop/random windows during Auto switching.
pub fn scope_has_filter(scope: &ScopeMode) -> bool {
    match scope {
        ScopeMode::Global => false,
        ScopeMode::Process {
            process_name,
            window_title,
            extra_processes,
            ..
        } => {
            !process_name.trim().is_empty()
                || !window_title.trim().is_empty()
                || extra_processes.iter().any(|e| !e.trim().is_empty())
        }
    }
}

/// Case-insensitive glob wildcard matcher supporting `*` (any chars) and `?` (single char).
fn glob_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let s: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let (mut star_p, mut star_s) = (None, 0usize);
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_s = si;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_s += 1;
            si = star_s;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Returns match priority tier:
/// - `3`: Exact single/multi `.exe` or title match (no `*`/`?`, no regex)
/// - `2`: Wildcard (`*` / `?`) match
/// - `1`: Regex match
/// - `0`: No match (or empty Process scope — reserved for manual / typing overlay)
pub fn scope_match_priority(scope: &ScopeMode, proc_name: &str, title: &str) -> u8 {
    match scope {
        ScopeMode::Global => 0,
        ScopeMode::Process {
            process_name,
            window_title,
            extra_processes,
            use_regex,
        } => {
            let mut inc_patterns: Vec<&str> = Vec::new();
            let mut exc_patterns: Vec<&str> = Vec::new();
            for raw in std::iter::once(process_name.as_str())
                .chain(extra_processes.iter().map(|s| s.as_str()))
            {
                for tok in raw.split(',') {
                    let t = tok.trim();
                    if t.is_empty() {
                        continue;
                    }
                    if let Some(ex) = t.strip_prefix('!') {
                        let ex = ex.trim();
                        if !ex.is_empty() {
                            exc_patterns.push(ex);
                        }
                    } else {
                        inc_patterns.push(t);
                    }
                }
            }
            let t_filter = window_title.trim();
            // Empty Process scope NEVER matches automatically (reserved for manual / typing overlay)
            if inc_patterns.is_empty() && exc_patterns.is_empty() && t_filter.is_empty() {
                return 0;
            }
            let proc_l = proc_name.to_lowercase();
            let title_l = title.to_lowercase();
            // Check exclusions first (!pattern)
            for ex in &exc_patterns {
                let hit = if *use_regex {
                    regex_matches_cached(ex, proc_name) || regex_matches_cached(ex, title)
                } else if ex.contains('*') || ex.contains('?') {
                    glob_match_ci(ex, proc_name)
                } else {
                    proc_l.contains(&ex.to_lowercase())
                };
                if hit {
                    return 0;
                }
            }
            // Exclude-only profile acts as wildcard fallback for everything not excluded
            if inc_patterns.is_empty() && t_filter.is_empty() && !exc_patterns.is_empty() {
                return if *use_regex { 1 } else { 2 };
            }
            if *use_regex {
                let p_ok = inc_patterns
                    .iter()
                    .any(|pat| regex_matches_cached(pat, proc_name));
                let t_ok = !t_filter.is_empty() && regex_matches_cached(t_filter, title);
                return if p_ok || t_ok { 1 } else { 0 };
            }
            let mut best: u8 = 0;
            for pat in &inc_patterns {
                if pat.contains('*') || pat.contains('?') {
                    if glob_match_ci(pat, proc_name) {
                        best = best.max(2);
                    }
                } else if proc_l.contains(&pat.to_lowercase()) {
                    best = best.max(3);
                }
            }
            if !t_filter.is_empty() {
                if t_filter.contains('*') || t_filter.contains('?') {
                    if glob_match_ci(t_filter, title) {
                        best = best.max(2);
                    }
                } else if title_l.contains(&t_filter.to_lowercase()) {
                    best = best.max(3);
                }
            }
            best
        }
    }
}

pub fn scope_matches(scope: &ScopeMode, proc_name: &str, title: &str) -> bool {
    match scope {
        ScopeMode::Global => true,
        ScopeMode::Process { .. } => scope_match_priority(scope, proc_name, title) > 0,
    }
}

fn process_capture_event(s: &mut EngineState, vk: u32, is_down: bool) {
    let is_ctrl = vk == VK_CONTROL as u32 || vk == VK_LCONTROL as u32 || vk == VK_RCONTROL as u32;
    let is_shift = vk == VK_SHIFT as u32 || vk == VK_LSHIFT as u32 || vk == VK_RSHIFT as u32;
    let is_alt = vk == VK_MENU as u32 || vk == VK_LMENU as u32 || vk == VK_RMENU as u32;
    if is_down {
        s.capture_keys_down.insert(vk);
        // Track every key pressed during capture so its UP event is STILL swallowed even after capture finishes
        // (prevents Win Start Menu / Win combos / Alt menu bar from ever popping up!).
        s.capture_swallow_until_up.insert(vk);
        if is_ctrl {
            s.capture_mods_ctrl = true;
            s.capture_last_mod_vk = Some(vk);
        } else if is_shift {
            s.capture_mods_shift = true;
            s.capture_last_mod_vk = Some(vk);
        } else if is_alt {
            s.capture_mods_alt = true;
            s.capture_last_mod_vk = Some(vk);
        } else {
            // Instant 1-press capture for any non-modifier key (A-Z, F1-F12, Win, Space, arrows, etc.)!
            // Modifiers currently held down are combined cleanly (e.g. Ctrl+F1, Alt+F1).
            let combo = KeyCombo {
                ctrl: s.capture_mods_ctrl,
                shift: s.capture_mods_shift,
                alt: s.capture_mods_alt,
                key: KeyCode::from_vk(vk),
            };
            let elapsed_ms = s
                .capture_started_at
                .map(|t| t.elapsed().as_millis())
                .unwrap_or(0);
            let disp = combo.display();
            if vk == VK_LWIN as u32 || vk == VK_RWIN as u32 {
                CAPTURE_SWALLOW_WIN_UNTIL_MS.store(engine_mono_ms() + 400, Ordering::Release);
            }
            s.captured_combo = Some(combo);
            s.capturing_key = false;
            CAPTURING_KEY_FAST.store(false, Ordering::Release);
            s.capture_finished_at = Some(Instant::now());
            s.reset_capture_buffers();
            dlog(|| format!(
                "CAPTURE_DONE        combo={} (vk=0x{:02X}, elapsed={}ms)",
                disp, vk, elapsed_ms
            ));
        }
    } else {
        s.capture_keys_down.remove(&vk);
        s.capture_swallow_until_up.remove(&vk);
        // Pure modifier tap (e.g. LCtrl / LShift / LAlt alone) commits cleanly on release
        if let Some(mod_vk) = s.capture_last_mod_vk {
            if s.capture_keys_down.is_empty() {
                let combo = KeyCombo::single(KeyCode::from_vk(mod_vk));
                let disp = combo.display();
                s.captured_combo = Some(combo);
                s.capturing_key = false;
                CAPTURING_KEY_FAST.store(false, Ordering::Release);
                s.reset_capture_buffers();
                dlog(|| format!("CAPTURE_DONE        mod_tap={} (vk=0x{:02X})", disp, mod_vk));
            }
        }
    }
}

/// Priority-ordered global profile switch hotkeys (#24, #25):
/// Same combo can map to multiple profiles; cycles in strict priority order (1 -> 2 -> ... -> 1).
fn check_profile_switch_hotkeys(
    s: &mut EngineState,
    vk: u32,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> bool {
    let matches: Vec<String> = s
        .profile_hotkeys
        .iter()
        .filter(|ph| ph.combo.matches(vk, ctrl, shift, alt))
        .filter(|ph| {
            if !ph.only_in_target_app {
                return true;
            }
            s.all_profile_scopes.iter().any(|(f, sc)| {
                *f == ph.profile_file
                    && scope_has_filter(sc)
                    && scope_matches(sc, &s.active_window_proc, &s.active_window_title)
            })
        })
        .map(|ph| ph.profile_file.clone())
        .collect();
    if matches.is_empty() {
        return false;
    }
    let next_file = if let Some(pos) = matches.iter().position(|f| *f == s.active_profile_file) {
        matches[(pos + 1) % matches.len()].clone()
    } else {
        matches[0].clone()
    };
    s.pending_profile_switch = Some(next_file.clone());
    s.pending_profile_switch_is_auto = false;
    s.last_event = format!("切換設定檔 → {}", next_file);
    true
}

/// Fold timing gap directly into the preceding step's wait field instead of adding separate Delay rows (#13)
fn fold_record_gap(s: &mut EngineState, gap: u64) {
    if gap < 5 {
        return;
    }
    if let Some(last) = s.record_buffer.last_mut() {
        match &mut last.action {
            MacroAction::KeyTap {
                press_mode,
                hold_ms,
                release_ms,
                ..
            }
            | MacroAction::NamedTap {
                press_mode,
                hold_ms,
                release_ms,
                ..
            } => {
                match press_mode {
                    PressMode::Down => *hold_ms += gap,
                    PressMode::Up | PressMode::Tap => *release_ms += gap,
                }
                return;
            }
            MacroAction::Mouse { wait_ms, .. } | MacroAction::MouseClick { wait_ms, .. } => {
                *wait_ms += gap;
                return;
            }
            _ => {}
        }
    }
    s.record_buffer.push(MacroStep::new(MacroAction::Delay {
        ms: gap,
        max_ms: None,
    }));
}

/// Records exact Key Down AND Key Up events with timing folded into each step (filters stray startup edges #8)
fn record_key_edge(s: &mut EngineState, vk: u32, is_down: bool) {
    if !s.record_keyboard {
        return;
    }
    let now = Instant::now();
    // 120ms startup grace window prevents clicking Record / releasing F9 or Space from leaking into step 1 (#8)
    if let Some(started) = s.record_started_at {
        if now.duration_since(started) < Duration::from_millis(120) {
            return;
        }
    }
    if is_down {
        s.record_down_keys.insert(vk);
    } else if !s.record_down_keys.remove(&vk) {
        // Ignore orphan KeyUp for keys pressed before recording began (#8)
        return;
    }
    if let Some(prev) = s.record_last_edge_at.get(&(vk, is_down)) {
        if now.duration_since(*prev) < Duration::from_millis(10) {
            return;
        }
    }
    s.record_last_edge_at.insert((vk, is_down), now);

    if let Some(prev) = s.record_last_time {
        let gap = now.duration_since(prev).as_millis() as u64;
        fold_record_gap(s, gap);
    }
    s.record_last_time = Some(now);
    s.record_buffer.push(MacroStep::new(MacroAction::KeyTap {
        combo: KeyCombo::single(KeyCode::from_vk(vk)),
        press_mode: if is_down { PressMode::Down } else { PressMode::Up },
        repeat_mode: TapRepeatMode::Count,
        count: 1,
        hold_ms: 0,
        release_ms: 0,
    }));
}

fn handle_key_press_edge(s: &mut EngineState, vk: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
    // Tier-1: Global Profile Switch Hotkeys (#24, #25) — highest priority over macro triggers
    if check_profile_switch_hotkeys(s, vk, ctrl, shift, alt) {
        if alt || ctrl || shift {
            s.bypass_until_mod_up = true;
        }
        return true;
    }

    // Record hotkey (only active when both recorder_enabled and record_hotkey_enabled are ON)
    if s.recorder_enabled
        && s.profile.record_hotkey_enabled
        && s.profile.record_hotkey.matches(vk, ctrl, shift, alt)
    {
        if s.recording {
            s.recording = false;
            RECORD_MOUSE_DETAILED_ACTIVE.store(false, Ordering::Relaxed);
            s.record_last_time = None;
            s.record_last_move_at = None;
            s.record_last_move_pos = None;
            s.record_started_at = None;
            s.record_down_keys.clear();
            crate::osd::show("停止錄影", (72, 214, 152));
            if !s.record_buffer.is_empty() {
                let raw = std::mem::take(&mut s.record_buffer);
                let steps = optimize_recorded_steps(raw);
                s.last_event = format!("已錄製 {} 步驟", steps.len());
                s.completed_recording = Some(steps);
            }
        } else {
            s.recording = true;
            s.record_buffer.clear();
            s.record_last_time = None;
            s.record_last_move_at = None;
            s.record_last_move_pos = None;
            s.record_started_at = Some(Instant::now());
            s.record_down_keys.clear();
            s.record_last_edge_at.clear();
            RECORD_MOUSE_DETAILED_ACTIVE.store(
                s.record_mouse_pos && s.record_mouse_detailed,
                Ordering::Relaxed,
            );
            s.last_event = "錄製中...".into();
            crate::osd::show("開始錄影", (235, 96, 112));
        }
        return true;
    }

    // Operation Recorder (#1: exact Down edge; mouse clicks are recorded in mouse_proc)
    if s.recording && !KeyCode::from_vk(vk).is_mouse() {
        record_key_edge(s, vk, true);
    }

    // Master hotkeys (respects master_hotkey_enabled toggle)
    // Master switch & Pause shortcuts ALWAYS have higher priority than macro rule triggers (#17!)
    if s.profile.master_hotkey_enabled {
        match s.profile.master_hotkey_mode {
            MasterHotkeyMode::Toggle => {
                if s.profile.toggle_hotkey.matches(vk, ctrl, shift, alt) {
                    s.master_enabled = !s.master_enabled;
                    if !s.master_enabled {
                        s.paused = false;
                        s.reset_runtime_keys();
                    }
                    GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);
                    s.physical_down.remove(&vk);
                    s.last_event = if s.master_enabled { "已開啟".into() } else { "已關閉".into() };
                    if s.master_enabled {
                        crate::osd::show("巨集已開啟", (72, 214, 152));
                    } else {
                        crate::osd::show("巨集已關閉", (235, 96, 112));
                    }
                    return true;
                }
            }
            MasterHotkeyMode::SeparateOnOff => {
                if s.profile.enable_hotkey.matches(vk, ctrl, shift, alt) {
                    s.master_enabled = true;
                    s.paused = false;
                    GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);
                    s.physical_down.remove(&vk);
                    s.last_event = "已開啟".into();
                    crate::osd::show("巨集已開啟", (72, 214, 152));
                    return true;
                } else if s.profile.disable_hotkey.matches(vk, ctrl, shift, alt) {
                    s.master_enabled = false;
                    s.paused = false;
                    s.reset_runtime_keys();
                    GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);
                    s.physical_down.remove(&vk);
                    s.last_event = "已關閉".into();
                    crate::osd::show("巨集已關閉", (235, 96, 112));
                    return true;
                }
            }
        }
    }

    if s.profile.pause_hotkey_enabled && s.profile.pause_hotkey.matches(vk, ctrl, shift, alt) {
        s.paused = !s.paused;
        GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);
        s.physical_down.remove(&vk);
        s.last_event = if s.paused { "已暫停".into() } else { "已恢復".into() };
        if s.paused {
            crate::osd::show("巨集已暫停", (240, 184, 72));
        } else {
            crate::osd::show("巨集已恢復", (72, 214, 152));
        }
        return true;
    }

    if s.clicker.enabled && s.clicker.hotkey.matches(vk, ctrl, shift, alt) {
        s.clicker_running = !s.clicker_running;
        if s.clicker_running {
            s.clicker_count = 0;
            crate::osd::show("滑鼠連點已開啟", (72, 214, 152));
        } else {
            crate::osd::show("滑鼠連點已關閉", (235, 96, 112));
        }
        s.last_event = if s.clicker_running { "連點開啟".into() } else { "連點關閉".into() };
        return true;
    }

    // Typing state is driven solely by real-time Windows IME / Caret detection (`caret_typing`),
    // so macros automatically pause while typing and immediately resume after finishing typing.

    // Rule triggers (Toggle & Once) - zero heap allocation when no rule matches
    if s.master_enabled
        && !s.paused
        && !s.macros_paused_by_typing()
        && !s.bypass_until_mod_up
        && s.target_matched
    {
        let mut matched_triggers: Vec<(String, TriggerMode)> = Vec::new();
        for rule in s.active_rules_and_bindings().0 {
            if rule.enabled
                && !matches!(rule.trigger_mode, TriggerMode::Hold)
                && rule.trigger.key.matches_vk(vk)
                && (!rule.trigger.ctrl || ctrl)
                && (!rule.trigger.shift || shift)
                && (!rule.trigger.alt || alt)
            {
                matched_triggers.push((rule.id.clone(), rule.trigger_mode));
            }
        }
        let woke = !matched_triggers.is_empty();
        for (rule_id, mode) in matched_triggers {
            match mode {
                TriggerMode::Toggle => {
                    let entry = s.toggle_active.entry(rule_id).or_insert(false);
                    *entry = !*entry;
                }
                TriggerMode::Once => {
                    s.once_queue.push(rule_id);
                }
                TriggerMode::Hold => {}
            }
        }
        if woke {
            wake_macro_loop();
        }
    }

    false
}

fn run_key_poller_loop(state_arc: Arc<Mutex<EngineState>>) {
    let mut prev_down: HashSet<u32> = HashSet::new();
    let mut scan_vks: Vec<u32> = Vec::with_capacity(140);
    scan_vks.extend([
        VK_LBUTTON as u32, VK_RBUTTON as u32, VK_MBUTTON as u32,
        VK_XBUTTON1 as u32, VK_XBUTTON2 as u32,
        VK_BACK as u32, VK_TAB as u32, VK_RETURN as u32,
        VK_LSHIFT as u32, VK_RSHIFT as u32,
        VK_LCONTROL as u32, VK_RCONTROL as u32,
        VK_LMENU as u32, VK_RMENU as u32,
        VK_PAUSE as u32, VK_CAPITAL as u32, VK_ESCAPE as u32, VK_SPACE as u32,
        VK_PRIOR as u32, VK_NEXT as u32, VK_END as u32, VK_HOME as u32, VK_LEFT as u32,
        VK_UP as u32, VK_RIGHT as u32, VK_DOWN as u32, VK_INSERT as u32, VK_DELETE as u32,
        VK_LWIN as u32, VK_RWIN as u32, VK_APPS as u32, VK_SNAPSHOT as u32,
    ]);
    for vk in 0x30u32..=0x39 {
        scan_vks.push(vk);
    }
    for vk in 0x41u32..=0x5A {
        scan_vks.push(vk);
    }
    for vk in (VK_NUMPAD0 as u32)..=(VK_F24 as u32) {
        scan_vks.push(vk);
    }
    scan_vks.extend([0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE]);

    let mut last_hook_events = KB_HOOK_EVENTS.load(Ordering::Relaxed);
    let mut last_hook_seen = Instant::now();

    loop {
        let cur_hook_events = KB_HOOK_EVENTS.load(Ordering::Relaxed);
        if cur_hook_events != last_hook_events {
            last_hook_events = cur_hook_events;
            last_hook_seen = Instant::now();
        }

        let mut cur_down: HashSet<u32> = HashSet::new();
        for &vk in &scan_vks {
            if is_async_down(vk) {
                cur_down.insert(vk);
            }
        }

        let pressed: Vec<u32> = cur_down.difference(&prev_down).copied().collect();
        let released: Vec<u32> = prev_down.difference(&cur_down).copied().collect();

        if !pressed.is_empty() || !released.is_empty() {
            if let Ok(mut s) = state_arc.lock() {
                s.polled_down = cur_down.clone();
                let ctrl = has_ctrl(&cur_down);
                let shift = has_shift(&cur_down);
                let alt = has_alt(&cur_down);

                // Always record BOTH key down AND key up via GetAsyncKeyState (#1!)
                if s.recording && !s.capturing_key {
                    for vk in &pressed {
                        if !s.profile.record_hotkey.matches(*vk, ctrl, shift, alt) {
                            record_key_edge(&mut s, *vk, true);
                        }
                    }
                    for vk in &released {
                        if !s.profile.record_hotkey.matches(*vk, ctrl, shift, alt) {
                            record_key_edge(&mut s, *vk, false);
                        }
                    }
                }

                let alive_ms = if s.capturing_key { 120 } else { 500 };
                let hook_alive_recently = last_hook_seen.elapsed() < Duration::from_millis(alive_ms)
                    || s.last_kb_hook_at
                        .map(|t| t.elapsed() < Duration::from_millis(alive_ms))
                        .unwrap_or(false);

                // Self-heal: ONLY request reinstall if WH_KEYBOARD_LL received ZERO events (including
                // injected events) for >3s while keys are changing, and throttle so it never spams!
                let has_kb_press = pressed.iter().any(|&vk| vk > 0x06);
                if has_kb_press && last_hook_seen.elapsed() > Duration::from_secs(3) {
                    HOOK_NEEDS_REINSTALL.store(true, Ordering::Relaxed);
                    last_hook_seen = Instant::now();
                }

                if !hook_alive_recently {
                    if s.capturing_key {
                        for vk in &pressed {
                            process_capture_event(&mut s, *vk, true);
                        }
                        for vk in &released {
                            process_capture_event(&mut s, *vk, false);
                        }
                    } else {
                        for vk in &pressed {
                            handle_key_press_edge(&mut s, *vk, ctrl, shift, alt);
                        }
                    }
                }
            }
        }

        prev_down = cur_down;
        thread::sleep(Duration::from_millis(3));
    }
}

unsafe fn run_hook_loop() {
    let mut kb_hook =
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), std::ptr::null_mut(), 0);
    let mut ms_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), std::ptr::null_mut(), 0);
    KB_HOOK_OK.store(!kb_hook.is_null(), Ordering::Relaxed);

    // Periodic 2s watchdog timer so genuinely dropped hooks can be cleanly reinstalled without lag
    let timer_id = SetTimer(std::ptr::null_mut(), 0, 2000, None);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        if msg.message == WM_TIMER && HOOK_NEEDS_REINSTALL.swap(false, Ordering::Relaxed) {
            if !kb_hook.is_null() {
                UnhookWindowsHookEx(kb_hook);
            }
            if !ms_hook.is_null() {
                UnhookWindowsHookEx(ms_hook);
            }
            kb_hook =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), std::ptr::null_mut(), 0);
            ms_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), std::ptr::null_mut(), 0);
            KB_HOOK_OK.store(!kb_hook.is_null(), Ordering::Relaxed);
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if timer_id != 0 {
        KillTimer(std::ptr::null_mut(), timer_id);
    }
    if !kb_hook.is_null() {
        UnhookWindowsHookEx(kb_hook);
    }
    if !ms_hook.is_null() {
        UnhookWindowsHookEx(ms_hook);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        // Count every callback (including injected events) as proof that WH_KEYBOARD_LL is alive!
        KB_HOOK_EVENTS.fetch_add(1, Ordering::Relaxed);
        let kbd = &*(lparam as *const KBDLLHOOKSTRUCT);
        if kbd.dwExtraInfo == INJECTED_SAFE_TAB_MAGIC {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        if kbd.dwExtraInfo == INJECTED_RESTORE_MAGIC {
            let is_down = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
            if is_down {
                let key = KeyCode::from_vk(kbd.vkCode);
                let still_phys_held = GLOBAL_STATE
                    .get()
                    .and_then(|st| st.lock().ok())
                    .map(|s| s.physical_down.iter().any(|&pvk| key.matches_vk(pvk)))
                    .unwrap_or(false);
                if !still_phys_held {
                    dlog(|| format!(
                        "INJ_RESTORE_BLOCKED {:<8} (0x{:02X}) DOWN (already physically released!) | {}",
                        key.display(),
                        kbd.vkCode,
                        fmt_os_arrow_state()
                    ));
                    return 1;
                }
            }
            if is_down {
                LAST_RESTORE_PASS_MS[(kbd.vkCode as usize) & 0xFF]
                    .store(engine_mono_ms(), Ordering::Release);
            }
                        dlog(|| format!(
                "INJ_RESTORE_PASS    {:<8} (0x{:02X}) {} hw_t={} | {}",
                KeyCode::from_vk(kbd.vkCode).display(),
                kbd.vkCode,
                if is_down { "DOWN" } else { "UP  " },
                kbd.time,
                fmt_os_arrow_state()
            ));
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        let is_down = wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN;
        let is_up = wparam as u32 == WM_KEYUP || wparam as u32 == WM_SYSKEYUP;

        if kbd.dwExtraInfo == INJECTED_MAGIC {
            dlog(|| format!(
                "INJ_HOOK  {:<8} (0x{:02X}) {} hw_t={} flags=0x{:02X} scan=0x{:02X} os_vk={} | {}",
                KeyCode::from_vk(kbd.vkCode).display(),
                kbd.vkCode,
                if is_down { "DOWN" } else if is_up { "UP  " } else { "OTH " },
                kbd.time,
                kbd.flags,
                kbd.scanCode,
                if is_async_down(kbd.vkCode) { 1 } else { 0 },
                fmt_os_arrow_state()
            ));
            if kbd.vkCode == VK_LMENU as u32 || kbd.vkCode == VK_MENU as u32 {
                INJ_LALT_DOWN.store(is_down, Ordering::Relaxed);
            } else if kbd.vkCode == VK_RMENU as u32 {
                INJ_RALT_DOWN.store(is_down, Ordering::Relaxed);
            }
            // Safety net: any normal INJECTED_MAGIC Tab down while Alt is held is swallowed
            // (normal send_key already routes Tab down through send_safe_tab_down).
            if kbd.vkCode == VK_TAB as u32
                && is_down
                && GUARD_ALT_TAB_LOCK.load(Ordering::Relaxed)
                && any_alt_down_now((kbd.flags & LLKHF_ALTDOWN) != 0)
            {
                return 1;
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        if kbd.vkCode == VK_LMENU as u32 || kbd.vkCode == VK_MENU as u32 {
            PHYS_LALT_DOWN.store(is_down, Ordering::Relaxed);
        } else if kbd.vkCode == VK_RMENU as u32 {
            PHYS_RALT_DOWN.store(is_down, Ordering::Relaxed);
        }

        // Preserve exact Left/Right VK codes (LCtrl/RCtrl/LAlt/RAlt/LShift/RShift/LWin/RWin/Apps #10)
        let vk = kbd.vkCode;
        let alt_flag = (kbd.flags & LLKHF_ALTDOWN) != 0;

        // Lock-free instant capture fast-path: ALWAYS swallow Win/all keys immediately during capture
        // and swallow trailing Win UP for 400ms after capturing Win so Start Menu NEVER pops up!
        if CAPTURING_KEY_FAST.load(Ordering::Acquire) {
            if let Some(state_arc) = GLOBAL_STATE.get() {
                if let Ok(mut s) = state_arc.lock() {
                    s.last_kb_hook_at = Some(Instant::now());
                    if s.capturing_key {
                        if is_down {
                            process_capture_event(&mut s, vk, true);
                        } else if is_up {
                            process_capture_event(&mut s, vk, false);
                        }
                    }
                }
            }
            return 1;
        }
        if (vk == VK_LWIN as u32 || vk == VK_RWIN as u32)
            && engine_mono_ms() < CAPTURE_SWALLOW_WIN_UNTIL_MS.load(Ordering::Acquire)
        {
            if is_up {
                CAPTURE_SWALLOW_WIN_UNTIL_MS.store(0, Ordering::Release);
            }
            return 1;
        }
        let mut reinject_safe_tab = false;
        let mut reinject_alt_tab_switch = false;
        let mut release_switch_lalt = false;
        let mut reinject_alt_f4 = false;
        let mut reinject_ctrl_shift_esc = false;
        let mut swallow_event = false;

        if let Some(state_arc) = GLOBAL_STATE.get() {
            if let Ok(mut s) = state_arc.lock() {
                s.last_kb_hook_at = Some(Instant::now());

                // Capture mode swallows ALL keys including Win / Win+combos / Alt+Space so Windows never interrupts!
                if s.capturing_key {
                    if is_down {
                        process_capture_event(&mut s, vk, true);
                    } else if is_up {
                        process_capture_event(&mut s, vk, false);
                    }
                    return 1;
                }
                // Auto-expire post-capture swallow guard after 2s so a missed UP (e.g. UAC) can never stick
                if !s.capture_swallow_until_up.is_empty() {
                    let expired = s
                        .capture_finished_at
                        .map(|t| t.elapsed() >= Duration::from_secs(2))
                        .unwrap_or(false);
                    if expired {
                        s.capture_swallow_until_up.clear();
                        s.capture_finished_at = None;
                    } else if s.capture_swallow_until_up.contains(&vk) {
                        if is_up {
                            s.capture_swallow_until_up.remove(&vk);
                        }
                        return 1;
                    }
                }

                let was_down = s.physical_down.contains(&vk);
                let vk_idx = (vk as usize) & 0xFF;
                if is_down {
                    s.physical_down.insert(vk);
                    HEAL_UP_START_MS[vk_idx].store(0, Ordering::Release);
                    HEAL_UP_DEADLINE_MS[vk_idx].store(0, Ordering::Release);
                    if !was_down && s.master_enabled && !s.paused && s.target_matched {
                        wake_macro_loop();
                    }
                } else if is_up {
                    s.physical_down.remove(&vk);
                    let last_restore = LAST_RESTORE_PASS_MS[vk_idx].load(Ordering::Acquire);
                    if last_restore > 0 {
                        let now = engine_mono_ms();
                        let delta = now.saturating_sub(last_restore);
                        if delta <= 40 {
                            // Wait 12ms before polling is_async_down so CallNextHookEx finishes first
                            HEAL_UP_START_MS[vk_idx].store(now + 12, Ordering::Release);
                            HEAL_UP_DEADLINE_MS[vk_idx].store(now + 90, Ordering::Release);
                            wake_heal_loop();
                            dlog(|| format!(
                                "HEAL_ARMED          {:<8} (0x{:02X}) UP raced RESTORE_DOWN (+{}ms, settle=12ms)",
                                KeyCode::from_vk(vk).display(),
                                vk,
                                delta
                            ));
                        }
                    }
                }
                // Privacy guard: only log physical keystrokes while macros are actively armed on a matched target
                // (never log general typing in browsers/chat/blank profile or while typing-paused).
                if s.master_enabled && !s.paused && s.target_matched && !s.macros_paused_by_typing() {
                    dlog(|| format!(
                        "PHYS_HOOK {:<8} (0x{:02X}) {} {} hw_t={} flags=0x{:02X} os_vk={} | PHYS={} | {}",
                        KeyCode::from_vk(vk).display(),
                        vk,
                        if is_down { "DOWN" } else if is_up { "UP  " } else { "OTH " },
                        if is_down && was_down { "RPT" } else { "NEW" },
                        kbd.time,
                        kbd.flags,
                        if is_async_down(vk) { 1 } else { 0 },
                        fmt_vk_set(&s.physical_down),
                        fmt_os_arrow_state()
                    ));
                }

                if is_vk_win(kbd.vkCode) {
                    if is_down && !was_down {
                        s.win_down = true;
                        s.win_used_as_combo = false;
                    } else if is_up {
                        s.win_down = false;
                    }
                } else if s.win_down && is_down {
                    s.win_used_as_combo = true;
                }

                let ctrl = has_ctrl(&s.physical_down);
                let shift = has_shift(&s.physical_down);
                let phys_alt = has_alt(&s.physical_down);
                let alt = any_alt_down_now(alt_flag) || phys_alt;

                // Fixed Emergency Panic Hotkeys (ALWAYS active, even if locked/typing/looping!):
                // Ctrl + Alt + Shift + Q -> Force-quit YumeKey immediately
                // Ctrl + Alt + Shift + X -> Force-disable macros & release all keys
                if is_down && !was_down && ctrl && has_alt(&s.physical_down) && shift {
                    if vk == KeyCode::Q.to_vk() {
                        std::process::exit(0);
                    } else if vk == KeyCode::X.to_vk() {
                        s.master_enabled = false;
                        s.paused = false;
                        s.typing_override_profile = None;
                        s.reset_runtime_keys();
                        s.last_event = "🚨 緊急關閉巨集".into();
                        crate::osd::show("🚨 緊急關閉巨集", (235, 96, 112));
                        return 1;
                    }
                }

                // Release BYPASS_ALT_TAB_SWITCH & bypass_until_mod_up immediately when physical Alt/Ctrl/Win
                // is released (never on Tab/F4/Esc UP!), so Hold Alt + Tab/Tab/Tab keeps switching!
                let is_alt_vk =
                    vk == VK_LMENU as u32 || vk == VK_RMENU as u32 || vk == VK_MENU as u32;
                let is_ctrl_vk =
                    vk == VK_LCONTROL as u32 || vk == VK_RCONTROL as u32 || vk == VK_CONTROL as u32;
                if is_up && is_alt_vk && !has_alt(&s.physical_down) {
                    if INJECTED_SWITCH_LALT.swap(false, Ordering::Relaxed) {
                        release_switch_lalt = true;
                    }
                    BYPASS_ALT_TAB_SWITCH.store(false, Ordering::SeqCst);
                }
                if is_up
                    && (is_alt_vk || is_ctrl_vk || is_vk_win(vk))
                    && s.bypass_until_mod_up
                    && !has_alt(&s.physical_down)
                    && !has_ctrl(&s.physical_down)
                    && !s.physical_down.iter().any(|&k| is_vk_win(k))
                {
                    s.bypass_until_mod_up = false;
                }

                // Sync lock-free flag for INJECTED_MAGIC & send_key safe-Tab wrapper
                let alt_tab_locked = s.is_alt_tab_lock_active();
                GUARD_ALT_TAB_LOCK.store(alt_tab_locked, Ordering::Relaxed);

                // 3-State Shortcut Guard: strictly disabled whenever Master Switch is OFF, paused, or typing!
                if s.is_guard_active() {
                    let g = s.profile.game_guard.clone();

                    if is_vk_win(kbd.vkCode) {
                        match g.win_key {
                            GuardMode::Block => {
                                if !g.allow_win_combos {
                                    if is_down {
                                        s.last_event = "已攔截 Win 鍵".into();
                                    }
                                    return 1;
                                } else if is_up && !s.win_used_as_combo {
                                    send_vk_tap_dummy();
                                    s.last_event = "已攔截 Win 選單".into();
                                }
                            }
                            GuardMode::Allow => {
                                s.bypass_until_mod_up = is_down;
                            }
                            GuardMode::Default => {}
                        }
                    }

                    if alt_tab_locked && vk == VK_TAB as u32 {
                        // Lock Alt+Tab ON: physical Alt passes through natively (real hardware key!),
                        // while physical Tab DOWN is always routed through serialized `send_safe_tab_down`
                        // so Windows NEVER sees Alt+Tab yet DirectInput games receive real Tab & Alt!
                        if is_down {
                            if !was_down {
                                let _ = handle_key_press_edge(&mut s, vk, ctrl, shift, phys_alt);
                                let tab_has_macro = s.master_enabled
                                    && !s.paused
                                    && !s.macros_paused_by_typing()
                                    && s.target_matched
                                    && s.active_rules_and_bindings()
                                        .0
                                        .iter()
                                        .any(|r| {
                                            r.enabled
                                                && !r.passthrough_trigger
                                                && r.trigger.key == KeyCode::Tab
                                        });
                                if !tab_has_macro {
                                    reinject_safe_tab = true;
                                }
                            }
                            if alt {
                                s.last_event = "已攔截 Alt+Tab".into();
                            }
                            swallow_event = true;
                        }
                        // Tab UP passes through natively so physical Tab DOWN/UP are cleanly paired!
                    } else if !alt_tab_locked
                        && vk == VK_TAB as u32
                        && (phys_alt || alt_flag || BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed))
                    {
                        // When Lock Alt+Tab is OFF, pressing Alt+Tab immediately bypasses all macros
                        // until physical Alt is released, so Alt(0~1ms) macros never drop Alt during switching!
                        s.bypass_until_mod_up = true;
                        if !BYPASS_ALT_TAB_SWITCH.swap(true, Ordering::SeqCst) {
                            BYPASS_ALT_TAB_SINCE_MS.store(engine_mono_ms(), Ordering::Release);
                            dlog(|| format!(
                                "ALT_TAB_BYPASS ON  (phys_alt={} alt_flag={}) | {}",
                                phys_alt,
                                alt_flag,
                                fmt_os_arrow_state()
                            ));
                        } else {
                            BYPASS_ALT_TAB_SINCE_MS.store(engine_mono_ms(), Ordering::Release);
                        }
                        if is_down {
                            reinject_alt_tab_switch = true;
                        } else {
                            return CallNextHookEx(
                                std::ptr::null_mut(),
                                code,
                                wparam,
                                lparam,
                            );
                        }
                    }

                    // Tier-1: Alt+F4 (Close Window) — per-profile allow_alt_f4 (default true)
                    if !swallow_event
                        && !reinject_alt_tab_switch
                        && vk == VK_F4 as u32
                        && phys_alt
                    {
                        if g.allow_alt_f4 {
                            s.bypass_until_mod_up = true;
                            BYPASS_ALT_TAB_SINCE_MS.store(engine_mono_ms(), Ordering::Release);
                            BYPASS_ALT_TAB_SWITCH.store(true, Ordering::SeqCst);
                            if is_down {
                                reinject_alt_f4 = true;
                            } else {
                                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                            }
                        } else {
                            if is_down {
                                s.last_event = "已攔截 Alt+F4".into();
                            }
                            swallow_event = true;
                        }
                    }

                    // Tier-1: Ctrl+Shift+Esc (Task Manager) — per-profile allow_ctrl_shift_esc (default true)
                    if !swallow_event
                        && !reinject_alt_tab_switch
                        && !reinject_alt_f4
                        && kbd.vkCode == VK_ESCAPE as u32
                        && ctrl
                        && shift
                    {
                        if g.allow_ctrl_shift_esc {
                            s.bypass_until_mod_up = true;
                            if is_down {
                                reinject_ctrl_shift_esc = true;
                            } else {
                                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                            }
                        } else {
                            if is_down {
                                s.last_event = "已攔截 Ctrl+Shift+Esc".into();
                            }
                            swallow_event = true;
                        }
                    }

                    if !swallow_event
                        && !reinject_alt_tab_switch
                        && !reinject_alt_f4
                        && !reinject_ctrl_shift_esc
                        && kbd.vkCode == VK_ESCAPE as u32
                        && (alt || ctrl)
                    {
                        match g.alt_esc {
                            GuardMode::Block => {
                                if is_down {
                                    s.last_event = "已攔截 Alt/Ctrl+Esc".into();
                                }
                                swallow_event = true;
                            }
                            GuardMode::Allow => {
                                s.bypass_until_mod_up = true;
                                return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
                            }
                            GuardMode::Default => {}
                        }
                    }
                }

                if !swallow_event
                    && !reinject_alt_tab_switch
                    && !reinject_alt_f4
                    && !reinject_ctrl_shift_esc
                {
                    // Tier-2: Uniform trigger swallowing for all enabled rules with !passthrough_trigger (default).
                    // Check modifier constraints only when the rule requires them so modifier-only triggers (LAlt/LShift/LCtrl) match cleanly.
                    let swallow_trigger = s.master_enabled
                        && !s.paused
                        && !s.macros_paused_by_typing()
                        && !s.bypass_until_mod_up
                        && s.target_matched
                        && {
                            let active_rules = s.active_rules_and_bindings().0;
                            active_rules.iter().any(|r| {
                                r.enabled
                                    && !r.passthrough_trigger
                                    && r.trigger.key.matches_vk(vk)
                                    && (!r.trigger.ctrl || ctrl)
                                    && (!r.trigger.shift || shift)
                                    && (!r.trigger.alt || phys_alt)
                            })
                        };

                    if is_down && !was_down {
                        if handle_key_press_edge(&mut s, vk, ctrl, shift, phys_alt) || swallow_trigger {
                            swallow_event = true;
                        }
                    } else if is_up && s.recording {
                        if !s.profile.record_hotkey.matches(vk, ctrl, shift, alt) {
                            record_key_edge(&mut s, vk, false);
                        }
                        if swallow_trigger {
                            swallow_event = true;
                        }
                    } else if swallow_trigger {
                        swallow_event = true;
                    }
                }
            }
        }

        if release_switch_lalt {
            std::thread::spawn(|| {
                let _guard = SEND_INPUT_LOCK.lock().ok();
                let up = make_kbd_input(VK_LMENU, false, true, false, INJECTED_SAFE_TAB_MAGIC);
                unsafe {
                    SendInput(1, &up, std::mem::size_of::<INPUT>() as i32);
                }
            });
        }

        if reinject_alt_tab_switch {
            // Fast check WITHOUT locking SEND_INPUT_LOCK or calling SendInput inside WH_KEYBOARD_LL:
            // calling SendInput([LAlt DOWN, Tab DOWN]) synchronously inside a low-level hook triggers
            // Windows's ~300ms LowLevelHooksTimeout re-entrancy stall during Alt+Tab Task Switcher activation!
            let alt_still_down =
                alt_flag && (is_async_down(VK_LMENU as u32) || is_async_down(VK_RMENU as u32));
            if !alt_still_down {
                INJECTED_SWITCH_LALT.store(true, Ordering::Relaxed);
                BYPASS_ALT_TAB_SINCE_MS.store(engine_mono_ms(), Ordering::Release);
                dlog(|| format!("ALT_TAB_REINJECT async [LAlt DOWN + Tab DOWN] | {}", fmt_os_arrow_state()));
                std::thread::spawn(|| {
                    let _guard = SEND_INPUT_LOCK.lock().ok();
                    if !BYPASS_ALT_TAB_SWITCH.load(Ordering::Acquire) {
                        return;
                    }
                    let batch = [
                        make_kbd_input(VK_LMENU, true, true, false, INJECTED_SAFE_TAB_MAGIC),
                        make_kbd_input(VK_TAB, true, true, false, INJECTED_SAFE_TAB_MAGIC),
                    ];
                    unsafe {
                        SendInput(
                            batch.len() as u32,
                            batch.as_ptr(),
                            std::mem::size_of::<INPUT>() as i32,
                        );
                    }
                });
                return 1;
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        if reinject_alt_f4 {
            let alt_still_down =
                alt_flag && (is_async_down(VK_LMENU as u32) || is_async_down(VK_RMENU as u32));
            if !alt_still_down {
                INJECTED_SWITCH_LALT.store(true, Ordering::Relaxed);
                BYPASS_ALT_TAB_SINCE_MS.store(engine_mono_ms(), Ordering::Release);
                std::thread::spawn(|| {
                    let _guard = SEND_INPUT_LOCK.lock().ok();
                    if !BYPASS_ALT_TAB_SWITCH.load(Ordering::Acquire) {
                        return;
                    }
                    let batch = [
                        make_kbd_input(VK_LMENU, true, true, false, INJECTED_SAFE_TAB_MAGIC),
                        make_kbd_input(VK_F4, true, true, false, INJECTED_SAFE_TAB_MAGIC),
                    ];
                    unsafe {
                        SendInput(
                            batch.len() as u32,
                            batch.as_ptr(),
                            std::mem::size_of::<INPUT>() as i32,
                        );
                    }
                });
                return 1;
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        if reinject_ctrl_shift_esc {
            let _guard = SEND_INPUT_LOCK.lock().ok();
            let ctrl_down = is_async_down(VK_LCONTROL as u32) || is_async_down(VK_RCONTROL as u32);
            let shift_down = is_async_down(VK_LSHIFT as u32) || is_async_down(VK_RSHIFT as u32);
            if !ctrl_down || !shift_down {
                let mut batch: Vec<INPUT> = Vec::with_capacity(6);
                if !ctrl_down {
                    batch.push(make_kbd_input(VK_LCONTROL, true, true, false, INJECTED_SAFE_TAB_MAGIC));
                }
                if !shift_down {
                    batch.push(make_kbd_input(VK_LSHIFT, true, true, false, INJECTED_SAFE_TAB_MAGIC));
                }
                batch.push(make_kbd_input(VK_ESCAPE, true, true, false, INJECTED_SAFE_TAB_MAGIC));
                batch.push(make_kbd_input(VK_ESCAPE, false, true, false, INJECTED_SAFE_TAB_MAGIC));
                if !shift_down {
                    batch.push(make_kbd_input(VK_LSHIFT, false, true, false, INJECTED_SAFE_TAB_MAGIC));
                }
                if !ctrl_down {
                    batch.push(make_kbd_input(VK_LCONTROL, false, true, false, INJECTED_SAFE_TAB_MAGIC));
                }
                SendInput(
                    batch.len() as u32,
                    batch.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                );
                return 1;
            }
            drop(_guard);
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        if swallow_event {
            if reinject_safe_tab {
                send_safe_tab_down(true);
            }
            return 1;
        }
    }

    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let wp = wparam as u32;
        let ms = &*(lparam as *const MSLLHOOKSTRUCT);
        if ms.dwExtraInfo == INJECTED_MAGIC {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        if wp == WM_MOUSEMOVE {
            // Lock-free fast exit: zero overhead when Detailed mouse trajectory recording is OFF!
            if RECORD_MOUSE_DETAILED_ACTIVE.load(Ordering::Relaxed) {
                if let Some(state_arc) = GLOBAL_STATE.get() {
                    if let Ok(mut s) = state_arc.lock() {
                        if s.recording && s.record_mouse_pos && s.record_mouse_detailed {
                            let now = Instant::now();
                            let past_grace = s
                                .record_started_at
                                .map(|st| now.duration_since(st) >= Duration::from_millis(120))
                                .unwrap_or(true);
                            if past_grace {
                                let mx = ms.pt.x;
                                let my = ms.pt.y;
                                let time_ok = s
                                    .record_last_move_at
                                    .map(|t| now.duration_since(t) >= Duration::from_millis(45))
                                    .unwrap_or(true);
                                let dist_ok = s
                                    .record_last_move_pos
                                    .map(|(lx, ly)| {
                                        let dx = (mx - lx) as i64;
                                        let dy = (my - ly) as i64;
                                        dx * dx + dy * dy >= 18 * 18
                                    })
                                    .unwrap_or(true);
                                if time_ok && dist_ok {
                                    let seg_ms = s
                                        .record_last_time
                                        .map(|prev| now.duration_since(prev).as_millis() as u64)
                                        .unwrap_or(0)
                                        .clamp(16, 2000);
                                    s.record_last_move_at = Some(now);
                                    s.record_last_move_pos = Some((mx, my));
                                    s.record_last_time = Some(now);
                                    let (proc_name, _, cx, cy) = window_and_client_at_point(mx, my);
                                    s.record_buffer.push(MacroStep::new(MacroAction::MouseMoveAbs {
                                        x: mx,
                                        y: my,
                                        client_x: cx,
                                        client_y: cy,
                                        use_window_coord: false,
                                        smooth_ms: seg_ms,
                                        delay_ms: 0,
                                        target_exe: proc_name,
                                    }));
                                }
                            }
                        }
                    }
                }
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        // Direct Mouse Wheel capture, recording, and macro triggering (Vertical Up/Down & Horizontal Left/Right!)
        if wp == WM_MOUSEWHEEL || wp == WM_MOUSEHWHEEL {
            let delta = ((ms.mouseData >> 16) as u16) as i16;
            if delta != 0 {
                let key = if wp == WM_MOUSEWHEEL {
                    if delta > 0 { KeyCode::ScrollUp } else { KeyCode::ScrollDown }
                } else if delta > 0 {
                    KeyCode::ScrollRight
                } else {
                    KeyCode::ScrollLeft
                };
                if let Some(state_arc) = GLOBAL_STATE.get() {
                    if let Ok(mut s) = state_arc.lock() {
                        if s.capturing_key {
                            s.captured_combo = Some(KeyCombo::single(key));
                            s.capturing_key = false;
                            s.reset_capture_buffers();
                            return 1;
                        }
                        if s.recording && s.record_mouse_click && wp == WM_MOUSEWHEEL {
                            let now = Instant::now();
                            if let Some(prev) = s.record_last_time {
                                let gap = now.duration_since(prev).as_millis() as u64;
                                fold_record_gap(&mut s, gap);
                            }
                            s.record_last_time = Some(now);
                            s.record_buffer.push(MacroStep::new(MacroAction::Mouse {
                                kind: if delta > 0 {
                                    MouseActionKind::ScrollUp
                                } else {
                                    MouseActionKind::ScrollDown
                                },
                                press_mode: PressMode::Tap,
                                count: 1,
                                wait_ms: 0,
                            }));
                        }
                        let wheel_vk = key.to_vk();
                        let ctrl = has_ctrl(&s.physical_down);
                        let shift = has_shift(&s.physical_down);
                        let phys_alt = has_alt(&s.physical_down);
                        let swallow_wheel = s.master_enabled
                            && !s.paused
                            && !s.macros_paused_by_typing()
                            && !s.bypass_until_mod_up
                            && s.target_matched
                            && {
                                let active_rules = s.active_rules_and_bindings().0;
                                active_rules.iter().any(|r| {
                                    r.enabled
                                        && !r.passthrough_trigger
                                        && r.trigger.key.matches_vk(wheel_vk)
                                        && (!r.trigger.ctrl || ctrl)
                                        && (!r.trigger.shift || shift)
                                        && (!r.trigger.alt || phys_alt)
                                })
                            };
                        let handled = handle_key_press_edge(&mut s, wheel_vk, ctrl, shift, phys_alt);
                        if handled || swallow_wheel {
                            return 1;
                        }
                    }
                }
            }
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }

        let (vk_opt, is_down) = match wp {
            WM_LBUTTONDOWN => (Some(VK_LBUTTON as u32), true),
            WM_LBUTTONUP => (Some(VK_LBUTTON as u32), false),
            WM_RBUTTONDOWN => (Some(VK_RBUTTON as u32), true),
            WM_RBUTTONUP => (Some(VK_RBUTTON as u32), false),
            WM_MBUTTONDOWN => (Some(VK_MBUTTON as u32), true),
            WM_MBUTTONUP => (Some(VK_MBUTTON as u32), false),
            WM_XBUTTONDOWN => {
                let btn = (ms.mouseData >> 16) as u16;
                let vk = if btn == XBUTTON1 { VK_XBUTTON1 as u32 } else { VK_XBUTTON2 as u32 };
                (Some(vk), true)
            }
            WM_XBUTTONUP => {
                let btn = (ms.mouseData >> 16) as u16;
                let vk = if btn == XBUTTON1 { VK_XBUTTON1 as u32 } else { VK_XBUTTON2 as u32 };
                (Some(vk), false)
            }
            _ => (None, false),
        };

        if let Some(vk) = vk_opt {
            if let Some(state_arc) = GLOBAL_STATE.get() {
                if let Ok(mut s) = state_arc.lock() {
                    let was_down = s.physical_down.contains(&vk);
                    if is_down {
                        s.physical_down.insert(vk);
                    } else {
                        s.physical_down.remove(&vk);
                    }

                    // Allow capturing Left Mouse Button after 180ms grace period (#6!)
                    if s.capturing_key && is_down {
                        let past_grace = s
                            .capture_started_at
                            .map(|t| t.elapsed() >= Duration::from_millis(180))
                            .unwrap_or(true);
                        let cancel_hovered = vk == VK_LBUTTON as u32 && CAPTURE_CANCEL_HOVERED.load(Ordering::Relaxed);
                        if !cancel_hovered && (vk != VK_LBUTTON as u32 || past_grace) {
                            let combo = KeyCombo {
                                ctrl: is_async_down(VK_CONTROL as u32),
                                shift: is_async_down(VK_SHIFT as u32),
                                alt: is_async_down(VK_MENU as u32),
                                key: KeyCode::from_vk(vk),
                            };
                            let disp = combo.display();
                            s.captured_combo = Some(combo);
                            s.capturing_key = false;
                            CAPTURING_KEY_FAST.store(false, Ordering::Release);
                            s.reset_capture_buffers();
                            dlog(|| format!("CAPTURE_DONE        mouse={} (vk=0x{:02X})", disp, vk));
                            return 1;
                        }
                    }

                    // Record mouse clicks (including X1/X2 side buttons) and/or coordinates when enabled
                    if is_down && !was_down && s.recording && (s.record_mouse_click || s.record_mouse_pos) {
                        let kind_opt = match vk {
                            x if x == VK_RBUTTON as u32 => Some(MouseActionKind::Right),
                            x if x == VK_MBUTTON as u32 => Some(MouseActionKind::Middle),
                            x if x == VK_LBUTTON as u32 => Some(MouseActionKind::Left),
                            _ => None,
                        };
                        let xbtn_opt = match vk {
                            x if x == VK_XBUTTON1 as u32 => Some(KeyCode::MouseX1),
                            x if x == VK_XBUTTON2 as u32 => Some(KeyCode::MouseX2),
                            _ => None,
                        };
                        if kind_opt.is_some() || xbtn_opt.is_some() {
                            let now = Instant::now();
                            if let Some(prev) = s.record_last_time {
                                let gap = now.duration_since(prev).as_millis() as u64;
                                fold_record_gap(&mut s, gap);
                            }
                            s.record_last_time = Some(now);
                            if s.record_mouse_pos {
                                let (mx, my) = get_cursor_pos();
                                s.record_last_move_at = Some(now);
                                s.record_last_move_pos = Some((mx, my));
                                let (proc_name, _, cx, cy) = window_and_client_at_point(mx, my);
                                s.record_buffer.push(MacroStep::new(MacroAction::MouseMoveAbs {
                                    x: mx,
                                    y: my,
                                    client_x: cx,
                                    client_y: cy,
                                    use_window_coord: false,
                                    smooth_ms: 0,
                                    delay_ms: 0,
                                    target_exe: proc_name,
                                }));
                            }
                            if s.record_mouse_click {
                                if let Some(kind) = kind_opt {
                                    s.record_buffer.push(MacroStep::new(MacroAction::Mouse {
                                        kind,
                                        press_mode: PressMode::Tap,
                                        count: 1,
                                        wait_ms: 0,
                                    }));
                                } else if let Some(xkey) = xbtn_opt {
                                    s.record_buffer.push(MacroStep::new(MacroAction::KeyTap {
                                        combo: KeyCombo::single(xkey),
                                        press_mode: PressMode::Tap,
                                        repeat_mode: TapRepeatMode::Count,
                                        count: 1,
                                        hold_ms: 0,
                                        release_ms: 0,
                                    }));
                                }
                            }
                        }
                    }

                    let ctrl = has_ctrl(&s.physical_down);
                    let shift = has_shift(&s.physical_down);
                    let phys_alt = has_alt(&s.physical_down);
                    let swallow_mouse_trigger = vk != VK_LBUTTON as u32
                        && s.master_enabled
                        && !s.paused
                        && !s.macros_paused_by_typing()
                        && !s.bypass_until_mod_up
                        && s.target_matched
                        && {
                            let active_rules = s.active_rules_and_bindings().0;
                            active_rules.iter().any(|r| {
                                r.enabled
                                    && !r.passthrough_trigger
                                    && r.trigger.key.matches_vk(vk)
                                    && (!r.trigger.ctrl || ctrl)
                                    && (!r.trigger.shift || shift)
                                    && (!r.trigger.alt || phys_alt)
                            })
                        };
                    if is_down && !was_down {
                        let handled_hotkey = handle_key_press_edge(&mut s, vk, ctrl, shift, phys_alt);
                        // Never swallow Left Click so UI/game clicking can never get locked out
                        if (handled_hotkey || swallow_mouse_trigger) && vk != VK_LBUTTON as u32 {
                            s.swallowed_mouse_down.insert(vk);
                            return 1;
                        }
                    } else if !is_down && s.swallowed_mouse_down.remove(&vk) {
                        // Always swallow the matching UP of a swallowed mouse DOWN so releasing a modifier
                        // early never leaks an orphan RIGHTUP / XBUTTONUP (prevents stray context menus).
                        return 1;
                    } else if swallow_mouse_trigger {
                        return 1;
                    }
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Dedicated background watcher for foreground window, auto profile switching, and IME typing state.
/// Keeping this off `run_macro_loop` guarantees zero Win32 query stalls during macro execution!
fn run_window_watcher_loop(state_arc: Arc<Mutex<EngineState>>) {
    let mut prev_matched = true;
    let mut bypass_alt_up_streak: u8 = 0;
    loop {
        let (proc_name, title) = get_foreground_info();
        let caret_now = if TYPING_GUARD_ENABLED.load(Ordering::Relaxed) {
            is_windows_ime_or_typing_active()
        } else {
            false
        };

        let mut need_release_switch_lalt = false;
        if let Ok(mut s) = state_arc.lock() {
            TYPING_GUARD_ENABLED.store(s.profile.typing_guard_enabled, Ordering::Relaxed);
            s.active_window_proc = proc_name;
            s.active_window_title = title;
            s.caret_typing = caret_now;

            // Auto-detect foreground window & auto-switch profile (ignore YumeKey's own exe!)
            if s.auto_switch_profile && !s.active_window_proc.is_empty() {
                let proc_l = s.active_window_proc.to_lowercase();
                let my_exe = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
                    .unwrap_or_default();
                if proc_l != my_exe {
                    let cur_matches = scope_has_filter(&s.profile.scope)
                        && scope_matches(
                            &s.profile.scope,
                            &s.active_window_proc,
                            &s.active_window_title,
                        );
                    if cur_matches {
                        // Already on a matching branch for this app -> remember it and never yank away!
                        let cur_file = s.active_profile_file.clone();
                        s.last_profile_for_proc.insert(proc_l, cur_file);
                    } else {
                        let mut scored: Vec<(u8, &String)> = s
                            .all_profile_scopes
                            .iter()
                            .filter_map(|(f, sc)| {
                                if !scope_has_filter(sc) {
                                    return None;
                                }
                                let prio = scope_match_priority(
                                    sc,
                                    &s.active_window_proc,
                                    &s.active_window_title,
                                );
                                if prio > 0 { Some((prio, f)) } else { None }
                            })
                            .collect();
                        let max_prio = scored.iter().map(|(p, _)| *p).max().unwrap_or(0);
                        let matches: Vec<&String> = scored
                            .drain(..)
                            .filter(|(p, _)| *p == max_prio)
                            .map(|(_, f)| f)
                            .collect();
                        if !matches.is_empty() {
                            let preferred = s
                                .last_profile_for_proc
                                .get(&proc_l)
                                .and_then(|lf| matches.iter().copied().find(|m| *m == lf))
                                .unwrap_or(matches[0])
                                .clone();
                            if preferred != s.active_profile_file
                                && s.pending_profile_switch.as_deref() != Some(preferred.as_str())
                            {
                                let tier_lbl = match max_prio {
                                    3 => "EXACT",
                                    2 => "WILDCARD",
                                    1 => "REGEX",
                                    _ => "NONE",
                                };
                                let fg_proc = s.active_window_proc.clone();
                                let pref_log = preferred.clone();
                                dlog(|| format!(
                                    "AUTO_SWITCH         proc={} -> profile={} (tier={}({}))",
                                    fg_proc, pref_log, tier_lbl, max_prio
                                ));
                                s.last_profile_for_proc.insert(proc_l, preferred.clone());
                                s.pending_profile_switch = Some(preferred);
                                s.pending_profile_switch_is_auto = true;
                            }
                        }
                    }
                }
            }

            let matched = scope_matches(
                &s.profile.scope,
                &s.active_window_proc,
                &s.active_window_title,
            );
            if matched != prev_matched {
                s.reset_runtime_keys();
                s.typing_override_profile = None;
                prev_matched = matched;
            }
            s.target_matched = matched;

            // Safety net: ONLY when BYPASS_ALT_TAB_SWITCH is active (macros paused, so no 1ms Alt
            // macro is sending synthetic Alt UP), check if Windows reports Alt is no longer down
            // (e.g. LAlt UP missed during fullscreen/UAC transition) and clear bypass cleanly.
            // Require >= 400ms since bypass activation AND 3 consecutive 100ms polls (~300ms) so
            // transient OS(LAlt=0) glitches during async reinject or Tab UP NEVER prematurely wipe
            // physical LAlt or wake up Tab/Alt macros mid-Alt+Tab!
            if BYPASS_ALT_TAB_SWITCH.load(Ordering::Acquire) {
                let since_ms = BYPASS_ALT_TAB_SINCE_MS.load(Ordering::Acquire);
                let elapsed_ms = engine_mono_ms().saturating_sub(since_ms);
                let alt_async_now =
                    is_async_down(VK_LMENU as u32) || is_async_down(VK_RMENU as u32);
                if elapsed_ms < 400 {
                    bypass_alt_up_streak = 0;
                } else if !alt_async_now {
                    bypass_alt_up_streak = bypass_alt_up_streak.saturating_add(1);
                    if bypass_alt_up_streak >= 3 {
                        bypass_alt_up_streak = 0;
                        dlog(|| "ALT_TAB_BYPASS OFF (safety net: 3x !alt_async_now)".into());
                        s.physical_down.remove(&(VK_LMENU as u32));
                        s.physical_down.remove(&(VK_RMENU as u32));
                        s.physical_down.remove(&(VK_MENU as u32));
                        PHYS_LALT_DOWN.store(false, Ordering::Relaxed);
                        PHYS_RALT_DOWN.store(false, Ordering::Relaxed);
                        BYPASS_ALT_TAB_SWITCH.store(false, Ordering::SeqCst);
                        s.bypass_until_mod_up = false;
                        if INJECTED_SWITCH_LALT.swap(false, Ordering::Relaxed) {
                            need_release_switch_lalt = true;
                        }
                    }
                } else {
                    bypass_alt_up_streak = 0;
                    if INJECTED_SWITCH_LALT.load(Ordering::Relaxed)
                        && !PHYS_LALT_DOWN.load(Ordering::Relaxed)
                        && !PHYS_RALT_DOWN.load(Ordering::Relaxed)
                    {
                        dlog(|| "ALT_TAB_BYPASS OFF (physical Alt released)".into());
                        INJECTED_SWITCH_LALT.store(false, Ordering::Relaxed);
                        BYPASS_ALT_TAB_SWITCH.store(false, Ordering::SeqCst);
                        s.bypass_until_mod_up = false;
                        need_release_switch_lalt = true;
                    }
                }
            } else {
                bypass_alt_up_streak = 0;
            }

            GUARD_ALT_TAB_LOCK.store(s.is_alt_tab_lock_active(), Ordering::Relaxed);

            // Anti-infinite-loop single-level Typing Profile Overlay management:
            // Only loads when typing starts on a matched target; ALWAYS clears when typing ends or focus leaves!
            if s.master_enabled && s.target_matched && s.is_typing_now() {
                if let TypingBehavior::SwitchProfile(ref target_file) = s.profile.typing_behavior {
                    if !target_file.is_empty() && *target_file != s.active_profile_file {
                        let need_load = s
                            .typing_override_profile
                            .as_ref()
                            .map(|(f, _)| f != target_file)
                            .unwrap_or(true);
                        if need_load {
                            let path = crate::config::profiles_dir().join(target_file);
                            if let Ok(data) = std::fs::read_to_string(&path) {
                                if let Ok(ov_prof) = serde_json::from_str::<MacroProfile>(&data) {
                                    s.typing_override_profile =
                                        Some((target_file.clone(), ov_prof));
                                }
                            }
                        }
                    } else {
                        s.typing_override_profile = None;
                    }
                } else {
                    s.typing_override_profile = None;
                }
            } else if s.typing_override_profile.is_some() {
                s.typing_override_profile = None;
                s.toggle_active.clear();
                s.once_queue.clear();
            }
        }

        if need_release_switch_lalt {
            let _guard = SEND_INPUT_LOCK.lock().ok();
            unsafe {
                let up = make_kbd_input(VK_LMENU, false, true, false, INJECTED_SAFE_TAB_MAGIC);
                SendInput(1, &up, std::mem::size_of::<INPUT>() as i32);
            }
        }

        thread::sleep(Duration::from_millis(100));
    }
}

fn run_macro_loop(state_arc: Arc<Mutex<EngineState>>) {
    let running_rules: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));

    loop {
        let mut actions_to_run: Vec<(
            String,
            KeyCombo,
            TriggerMode,
            crate::config::DelayMode,
            Vec<MacroStep>,
            Vec<KeyBinding>,
            bool,
        )> = Vec::new();
        let mut any_active = false;

        if let Ok(mut s) = state_arc.lock() {
            let bypassed = s.bypass_until_mod_up;

            if s.master_enabled
                && !s.paused
                && !s.macros_paused_by_typing()
                && !bypassed
                && s.target_matched
            {
                // Hardware ScanCode is always enabled (#9)
                let use_scancode = true;
                let once_ids: Vec<String> = if s.once_queue.is_empty() {
                    Vec::new()
                } else {
                    s.once_queue.drain(..).collect()
                };

                let hook_alive_recently = !s.physical_down.is_empty()
                    || s.last_kb_hook_at
                        .map(|t| t.elapsed() < Duration::from_millis(1500))
                        .unwrap_or(false);
                let active_down = if hook_alive_recently {
                    &s.physical_down
                } else {
                    &s.polled_down
                };

                let (rules_slice, bindings_slice) = s.active_rules_and_bindings();

                for id in once_ids {
                    if let Some(rule) = rules_slice.iter().find(|r| r.id == id && r.enabled) {
                        actions_to_run.push((
                            rule.id.clone(),
                            rule.trigger.clone(),
                            rule.trigger_mode,
                            rule.interval,
                            rule.steps.clone(),
                            bindings_slice.to_vec(),
                            use_scancode,
                        ));
                    }
                }

                for rule in rules_slice {
                    if !rule.enabled {
                        continue;
                    }
                    let should_fire = match rule.trigger_mode {
                        TriggerMode::Hold => combo_is_held_in_set(&rule.trigger, active_down),
                        TriggerMode::Toggle => {
                            s.toggle_active.get(&rule.id).copied().unwrap_or(false)
                        }
                        TriggerMode::Once => false,
                    };

                    if should_fire {
                        any_active = true;
                        let already_running = running_rules
                            .lock()
                            .map(|r| r.contains(&rule.id))
                            .unwrap_or(false);
                        if already_running {
                            continue;
                        }
                        actions_to_run.push((
                            rule.id.clone(),
                            rule.trigger.clone(),
                            rule.trigger_mode,
                            rule.interval,
                            rule.steps.clone(),
                            bindings_slice.to_vec(),
                            use_scancode,
                        ));
                    }
                }
            }
        }

        for (rule_id, trigger, trigger_mode, rule_interval, steps, bindings, use_scancode) in
            actions_to_run
        {
            if let Ok(mut rr) = running_rules.lock() {
                if !rr.insert(rule_id.clone()) {
                    continue;
                }
            }
            let st = state_arc.clone();
            let rr = running_rules.clone();
            // Keep Hold/Toggle repetitions inside a single persistent worker thread instead of
            // spawning/destroying OS threads on every 1ms cycle.
            thread::spawn(move || {
                let macro_t0 = Instant::now();
                let macro_start_mono = engine_mono_ms();
                dlog(|| format!(
                    "MACRO_START id={} mode={:?} steps={}",
                    rule_id, trigger_mode, steps.len()
                ));
                let mut aborted = false;
                loop {
                    let iter_start = Instant::now();
                    if !execute_steps(&steps, &bindings, use_scancode, &st) {
                        aborted = true;
                        break;
                    }
                    let still_active = if matches!(trigger_mode, TriggerMode::Once) {
                        false
                    } else if let Ok(s) = st.lock() {
                        if !s.master_enabled
                            || s.paused
                            || s.macros_paused_by_typing()
                            || s.bypass_until_mod_up
                            || !s.target_matched
                        {
                            false
                        } else {
                            match trigger_mode {
                                TriggerMode::Once => false,
                                TriggerMode::Toggle => {
                                    s.toggle_active.get(&rule_id).copied().unwrap_or(false)
                                }
                                TriggerMode::Hold => {
                                    let hook_alive_recently = !s.physical_down.is_empty()
                                        || s.last_kb_hook_at
                                            .map(|t| t.elapsed() < Duration::from_millis(1500))
                                            .unwrap_or(false);
                                    let active_down = if hook_alive_recently {
                                        &s.physical_down
                                    } else {
                                        &s.polled_down
                                    };
                                    combo_is_held_in_set(&trigger, active_down)
                                }
                            }
                        }
                    } else {
                        false
                    };
                    if !still_active {
                        break;
                    }
                    let wait_ms = rule_interval.sample_ms();
                    if wait_ms > 0 {
                        thread::sleep(Duration::from_millis(wait_ms));
                    } else if iter_start.elapsed() < Duration::from_millis(1) {
                        // Safety 1ms pacing floor for 0ms macros so they never spin at 100% CPU or starve hooks
                        thread::sleep(Duration::from_millis(1));
                    }
                }
                dlog(|| format!(
                    "MACRO_END   id={} aborted={} elapsed={:.2}ms",
                    rule_id,
                    aborted,
                    macro_t0.elapsed().as_secs_f64() * 1000.0
                ));
                reconcile_keys_after_macro(&steps, &bindings, use_scancode, &st, aborted, macro_start_mono);
                if let Ok(mut set) = rr.lock() {
                    set.remove(&rule_id);
                }
            });
        }

        let pair = MACRO_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
        if let Ok(mut woken) = pair.0.lock() {
            if !*woken {
                let wait_dur = Duration::from_millis(if any_active { 2 } else { 4 });
                if let Ok((mut g, _)) = pair.1.wait_timeout(woken, wait_dur) {
                    *g = false;
                }
            } else {
                *woken = false;
            }
        }
    }
}

/// Auto-clicker loop with optional Background Click (`PostMessageW`) & window-relative coords (#10, #11)
fn run_clicker_loop(state_arc: Arc<Mutex<EngineState>>) {
    let mut point_idx: usize = 0;
    let mut loops_done: u64 = 0;

    loop {
        let (cfg, bypassed) = if let Ok(s) = state_arc.lock() {
            if s.clicker_running {
                (Some(s.clicker.clone()), s.bypass_until_mod_up || BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed))
            } else {
                point_idx = 0;
                loops_done = 0;
                (None, false)
            }
        } else {
            (None, false)
        };

        if let Some(c) = cfg {
            if bypassed {
                thread::sleep(Duration::from_millis(15));
                continue;
            }
            if c.max_loops > 0 && loops_done >= c.max_loops {
                if let Ok(mut s) = state_arc.lock() {
                    s.clicker_running = false;
                    s.last_event = format!("連點已完成 {} 輪", loops_done);
                }
                point_idx = 0;
                loops_done = 0;
                continue;
            }

            let active_points: Vec<_> = c.points.iter().filter(|p| p.enabled).cloned().collect();

            let delay_ms = if active_points.is_empty() {
                send_mouse_click(c.button, c.double_click);
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
                loops_done = loops_done.saturating_add(1);
                c.default_delay_ms
            } else {
                let pt = &active_points[point_idx % active_points.len()];
                // Always background click (`PostMessageW`) without moving user's cursor! (#14)
                if pt.use_window_coord && (!pt.target_exe.is_empty() || !pt.target_title.is_empty()) {
                    let hwnd = find_hwnd_for_target(&pt.target_exe, &pt.target_title);
                    if !hwnd.is_null() {
                        send_background_click(hwnd, pt.client_x, pt.client_y, pt.button, pt.double_click);
                    }
                } else {
                    unsafe {
                        let hwnd = WindowFromPoint(POINT { x: pt.x, y: pt.y });
                        if !hwnd.is_null() {
                            let mut cpt = POINT { x: pt.x, y: pt.y };
                            ScreenToClient(hwnd, &mut cpt);
                            send_background_click(hwnd, cpt.x, cpt.y, pt.button, pt.double_click);
                        }
                    }
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
                point_idx += 1;
                if point_idx >= active_points.len() {
                    point_idx = 0;
                    loops_done = loops_done.saturating_add(1);
                }
                pt.delay_ms
            };

            if let Ok(mut s) = state_arc.lock() {
                s.clicker_count += 1;
                if c.max_loops > 0 && loops_done >= c.max_loops {
                    s.clicker_running = false;
                    s.last_event = format!("連點已完成 {} 輪", loops_done);
                    point_idx = 0;
                    loops_done = 0;
                    continue;
                }
            }

            let total_wait = delay_ms.max(1);
            if total_wait <= 25 {
                thread::sleep(Duration::from_millis(total_wait));
            } else {
                let deadline = Instant::now() + Duration::from_millis(total_wait);
                while Instant::now() < deadline {
                    let still_on = state_arc
                        .lock()
                        .ok()
                        .map(|s| s.clicker_running)
                        .unwrap_or(false);
                    if !still_on {
                        break;
                    }
                    let rem = deadline.saturating_duration_since(Instant::now());
                    thread::sleep(rem.min(Duration::from_millis(20)));
                }
            }
        } else {
            thread::sleep(Duration::from_millis(12));
        }
    }
}

fn should_continue_loop(state_arc: &Arc<Mutex<EngineState>>) -> bool {
    if let Ok(s) = state_arc.lock() {
        s.master_enabled
            && !s.paused
            && !s.macros_paused_by_typing()
            && !s.bypass_until_mod_up
            && s.target_matched
    } else {
        false
    }
}

fn find_matching_loop_end(steps: &[MacroStep], start_idx: usize) -> usize {
    let mut depth = 0usize;
    for (i, st) in steps.iter().enumerate().skip(start_idx) {
        if !st.enabled {
            continue;
        }
        match st.action {
            MacroAction::LoopStart { .. } => depth += 1,
            MacroAction::LoopEnd => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    steps.len()
}

/// When a macro finishes (Once ends, Toggle turns off, or Hold trigger is released),
/// synchronize every keyboard key touched by the macro with the user's ACTUAL physical
/// keyboard state:
/// - If the user's finger is still physically holding a key that the macro released (`UP`),
///   re-press it (`DOWN`) so control seamlessly returns to their finger until they let go!
/// - If the user is NOT holding a key that the macro left `DOWN`, release it (`UP`) so
///   it never gets stuck held down!
fn reconcile_keys_after_macro(
    steps: &[MacroStep],
    bindings: &[KeyBinding],
    use_scancode: bool,
    state_arc: &Arc<Mutex<EngineState>>,
    aborted: bool,
    macro_start_mono: u64,
) {
    let mut final_macro_state: HashMap<KeyCode, bool> = HashMap::new();
    let mut final_mouse_state: HashMap<KeyCode, bool> = HashMap::new();
    let mut needs_break_gap = false;
    let record_combo = |combo: &KeyCombo, left_down: bool, kb_map: &mut HashMap<KeyCode, bool>, ms_map: &mut HashMap<KeyCode, bool>| {
        if combo.ctrl {
            kb_map.insert(KeyCode::Ctrl, left_down);
        }
        if combo.alt {
            kb_map.insert(KeyCode::Alt, left_down);
        }
        if combo.shift {
            kb_map.insert(KeyCode::Shift, left_down);
        }
        if combo.key.is_mouse() {
            ms_map.insert(combo.key, left_down);
        } else {
            kb_map.insert(combo.key, left_down);
        }
    };
    for st in steps {
        if !st.enabled {
            continue;
        }
        match &st.action {
            MacroAction::NamedTap {
                action_name,
                press_mode,
                release_ms,
                ..
            } => {
                if let Some(kb) = bindings.iter().find(|b| b.name == *action_name) {
                    record_combo(&kb.combo, matches!(press_mode, PressMode::Down), &mut final_macro_state, &mut final_mouse_state);
                }
                needs_break_gap = matches!(press_mode, PressMode::Up) && *release_ms == 0;
            }
            MacroAction::KeyTap {
                combo,
                press_mode,
                release_ms,
                ..
            } => {
                record_combo(combo, matches!(press_mode, PressMode::Down), &mut final_macro_state, &mut final_mouse_state);
                needs_break_gap = matches!(press_mode, PressMode::Up) && *release_ms == 0;
            }
            MacroAction::KeyDown { combo } => {
                record_combo(combo, true, &mut final_macro_state, &mut final_mouse_state);
                needs_break_gap = false;
            }
            MacroAction::KeyUp { combo } => {
                record_combo(combo, false, &mut final_macro_state, &mut final_mouse_state);
                needs_break_gap = true;
            }
            MacroAction::Mouse { kind, press_mode, .. } => {
                let mk = match kind {
                    MouseActionKind::Left => Some(KeyCode::MouseLeft),
                    MouseActionKind::Right => Some(KeyCode::MouseRight),
                    MouseActionKind::Middle => Some(KeyCode::MouseMiddle),
                    _ => None,
                };
                if let Some(k) = mk {
                    final_mouse_state.insert(k, matches!(press_mode, PressMode::Down));
                }
                needs_break_gap = false;
            }
            MacroAction::MouseClick { button, press_mode, .. } => {
                let k = match button {
                    MouseButton::Left => KeyCode::MouseLeft,
                    MouseButton::Right => KeyCode::MouseRight,
                    MouseButton::Middle => KeyCode::MouseMiddle,
                };
                final_mouse_state.insert(k, matches!(press_mode, PressMode::Down));
                needs_break_gap = false;
            }
            MacroAction::Delay { ms, .. } => {
                if *ms > 0 {
                    needs_break_gap = false;
                }
            }
            _ => {
                needs_break_gap = false;
            }
        }
    }
    if final_macro_state.is_empty() && final_mouse_state.is_empty() {
        return;
    }

    // If the macro ended with a 0ms release (e.g. Break Dash `煞跳`), give a minimal 1ms release window
    // so the game registers the break, then immediately sync back to the live physical keyboard state!
    if needs_break_gap && !aborted {
        thread::sleep(Duration::from_millis(1));
    }

    // Acquire SEND_INPUT_LOCK first, then take an up-to-the-microsecond physical snapshot
    // so a light Left/Right tap released milliseconds earlier can NEVER be falsely re-pressed!
    let mut need_safe_tab = false;
    {
        let _guard = SEND_INPUT_LOCK.lock().ok();
        let phys_snapshot: HashSet<u32> = if let Ok(s) = state_arc.lock() {
            let hook_alive = KB_HOOK_EVENTS.load(Ordering::Relaxed) > 0;
            if hook_alive {
                s.physical_down.clone()
            } else {
                s.polled_down.clone()
            }
        } else {
            return;
        };

        dlog(|| {
            let fms: Vec<String> = final_macro_state
                .iter()
                .map(|(k, ld)| {
                    format!(
                        "{}(left_down={},async={})",
                        k.display(),
                        ld,
                        is_async_down(k.to_vk())
                    )
                })
                .collect();
            format!(
                "RECONCILE   aborted={} break_gap={} | PHYS={} | {} | macro_keys=[{}]",
                aborted,
                needs_break_gap,
                fmt_vk_set(&phys_snapshot),
                fmt_os_arrow_state(),
                fms.join(", ")
            )
        });
        let mut batch: Vec<INPUT> = Vec::with_capacity(final_macro_state.len());
        let mut batch_desc: Vec<String> = Vec::new();
        let mut restored_keys: Vec<KeyCode> = Vec::new();
        for (key, left_down) in final_macro_state {
            if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed)
                && matches!(key, KeyCode::Alt | KeyCode::LAlt | KeyCode::RAlt | KeyCode::Tab)
            {
                continue;
            }
            let phys_held = phys_snapshot.iter().any(|&pvk| key.matches_vk(pvk));
            if phys_held && !left_down && !aborted {
                // Only restore keys that this macro run ACTUALLY sent UP (skip untouched keys so
                // a brand-new physical press right after MACRO_END never gets a duplicate RESTORE_DOWN).
                let vk_idx = (key.to_vk() as usize) & 0xFF;
                let was_sent_up = LAST_MACRO_UP_MS[vk_idx].load(Ordering::Acquire) >= macro_start_mono;
                if !was_sent_up {
                    continue;
                }
                if key == KeyCode::Tab && GUARD_ALT_TAB_LOCK.load(Ordering::Relaxed) {
                    need_safe_tab = true;
                } else {
                    // Restore all physically held keys (e.g. 前 + 左/右) together in one atomic SendInput batch!
                    let vk = key.to_vk() as u16;
                    if DEBUG_LOG_ENABLED.load(Ordering::Relaxed) {
                        batch_desc.push(format!("RESTORE_DOWN:{}", key.display()));
                    }
                    restored_keys.push(key);
                    batch.push(make_kbd_input(vk, true, use_scancode, key.is_extended(), INJECTED_RESTORE_MAGIC));
                }
            } else if !phys_held && (left_down || aborted) {
                // User is NOT holding this key -> make sure it is cleanly released (especially if aborted mid-combo)!
                let vk = key.to_vk() as u16;
                if DEBUG_LOG_ENABLED.load(Ordering::Relaxed) {
                    batch_desc.push(format!("RELEASE_UP:{}", key.display()));
                }
                batch.push(make_kbd_input(vk, false, use_scancode, key.is_extended(), INJECTED_MAGIC));
            }
        }
        if !batch.is_empty() {
            LAST_RESTORE_USE_SCANCODE.store(use_scancode, Ordering::Relaxed);
            dlog(|| format!("RECONCILE_SEND [{}]", batch_desc.join(", ")));
            unsafe {
                SendInput(
                    batch.len() as u32,
                    batch.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                );
            }
            // Immediate post-SendInput audit: if the user physically released a restored key
            // WHILE a downstream game hook stalled CallNextHookEx, Windows can invert the order
            // (PHYS UP commits first, RESTORE_DOWN commits second -> stuck OS=1). Catch and heal
            // immediately here, or arm yumekey-healer if RESTORE_DOWN hasn't committed yet.
            if !restored_keys.is_empty() {
                let now = engine_mono_ms();
                let mut need_wake = false;
                if let Ok(s) = state_arc.lock() {
                    let hook_alive = KB_HOOK_EVENTS.load(Ordering::Relaxed) > 0;
                    let live_phys = if hook_alive { &s.physical_down } else { &s.polled_down };
                    for &key in &restored_keys {
                        let vk = key.to_vk();
                        let still_phys = live_phys.iter().any(|&pvk| key.matches_vk(pvk));
                        if !still_phys {
                            let vk_idx = (vk as usize) & 0xFF;
                            // Defer to yumekey-healer after a 12ms settle window so in-flight hook
                            // events finish committing before checking is_async_down (avoids 0ms false positives).
                            HEAL_UP_START_MS[vk_idx].store(now + 12, Ordering::Release);
                            HEAL_UP_DEADLINE_MS[vk_idx].store(now + 90, Ordering::Release);
                            need_wake = true;
                        }
                    }
                }
                if need_wake {
                    wake_heal_loop();
                }
            }
        }
        for (mkey, left_down) in final_mouse_state {
            let phys_held = phys_snapshot.iter().any(|&pvk| mkey.matches_vk(pvk));
            if !phys_held && (left_down || aborted) {
                match mkey {
                    KeyCode::MouseLeft => send_mouse_button(MouseButton::Left, false),
                    KeyCode::MouseRight => send_mouse_button(MouseButton::Right, false),
                    KeyCode::MouseMiddle => send_mouse_button(MouseButton::Middle, false),
                    KeyCode::MouseX1 => send_mouse_xbutton(XBUTTON1 as u32, false),
                    KeyCode::MouseX2 => send_mouse_xbutton(XBUTTON2 as u32, false),
                    _ => {}
                }
            }
        }
    }
    if need_safe_tab {
        send_safe_tab_down(use_scancode);
    }
}

/// Zero-overhead background healer: sleeps indefinitely on `HEAL_WAKE` until `keyboard_proc`
/// or `reconcile_keys_after_macro` arms a key whose physical `UP` raced an in-flight
/// `INJ_RESTORE_PASS` `DOWN`. Polls every 2ms for at most 80ms; the instant Windows flips
/// `is_async_down(vk)` to `true` while the key is NOT physically held, it fires a single
/// compensating `KEYUP` and disarms.
fn run_heal_stuck_keys_loop(state_arc: Arc<Mutex<EngineState>>) {
    loop {
        let pair = HEAL_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()));
        if let Ok(mut woken) = pair.0.lock() {
            while !*woken {
                woken = match pair.1.wait(woken) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            *woken = false;
        }

        loop {
            let now = engine_mono_ms();
            let mut any_armed = false;
            let mut to_heal: Vec<u32> = Vec::new();

            for vk in 1u32..256u32 {
                let idx = vk as usize;
                let deadline = HEAL_UP_DEADLINE_MS[idx].load(Ordering::Acquire);
                if deadline == 0 {
                    continue;
                }
                if now > deadline {
                    HEAL_UP_START_MS[idx].store(0, Ordering::Release);
                    HEAL_UP_DEADLINE_MS[idx].store(0, Ordering::Release);
                    continue;
                }
                any_armed = true;
                let start = HEAL_UP_START_MS[idx].load(Ordering::Acquire);
                if now < start {
                    continue;
                }
                if is_async_down(vk) {
                    to_heal.push(vk);
                }
            }

            if !to_heal.is_empty() {
                let _guard = SEND_INPUT_LOCK.lock().ok();
                let use_scancode = LAST_RESTORE_USE_SCANCODE.load(Ordering::Relaxed);
                let mut batch: Vec<INPUT> = Vec::new();
                let mut healed_desc: Vec<String> = Vec::new();
                if let Ok(s) = state_arc.lock() {
                    let hook_alive = KB_HOOK_EVENTS.load(Ordering::Relaxed) > 0;
                    let live_phys = if hook_alive { &s.physical_down } else { &s.polled_down };
                    for &vk in &to_heal {
                        let key = KeyCode::from_vk(vk);
                        let still_phys = live_phys.iter().any(|&pvk| key.matches_vk(pvk));
                        if still_phys {
                            HEAL_UP_START_MS[vk as usize].store(0, Ordering::Release);
                            HEAL_UP_DEADLINE_MS[vk as usize].store(0, Ordering::Release);
                            continue;
                        }
                        if is_async_down(vk) {
                            batch.push(make_kbd_input(
                                vk as u16,
                                false,
                                use_scancode,
                                key.is_extended(),
                                INJECTED_MAGIC,
                            ));
                            if DEBUG_LOG_ENABLED.load(Ordering::Relaxed) {
                                healed_desc.push(format!("{}(0x{:02X})", key.display(), vk));
                            }
                            HEAL_UP_START_MS[vk as usize].store(0, Ordering::Release);
                            HEAL_UP_DEADLINE_MS[vk as usize].store(0, Ordering::Release);
                        }
                    }
                }
                if !batch.is_empty() {
                    dlog(|| format!(
                        "HEAL_STUCK_UP       [{}] (phys=0 os=1 after restore!) | {}",
                        healed_desc.join(", "),
                        fmt_os_arrow_state()
                    ));
                    unsafe {
                        SendInput(
                            batch.len() as u32,
                            batch.as_ptr(),
                            std::mem::size_of::<INPUT>() as i32,
                        );
                    }
                }
            }

            if !any_armed {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

fn execute_steps(
    steps: &[MacroStep],
    bindings: &[KeyBinding],
    use_scancode: bool,
    state_arc: &Arc<Mutex<EngineState>>,
) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if !should_continue_loop(state_arc) {
            return false;
        }
        if !steps[i].enabled {
            i += 1;
            continue;
        }
        match &steps[i].action {
            MacroAction::LoopStart { mode, value } => {
                let end_idx = find_matching_loop_end(steps, i);
                let body = &steps[i + 1..end_idx.min(steps.len())];
                match mode {
                    LoopMode::Count => {
                        for _ in 0..(*value) {
                            if !should_continue_loop(state_arc) {
                                break;
                            }
                            execute_steps(body, bindings, use_scancode, state_arc);
                        }
                    }
                    LoopMode::DurationMs => {
                        let start = Instant::now();
                        while start.elapsed() < Duration::from_millis(*value)
                            && should_continue_loop(state_arc)
                        {
                            let iter_t = Instant::now();
                            execute_steps(body, bindings, use_scancode, state_arc);
                            if iter_t.elapsed() < Duration::from_millis(1) {
                                thread::sleep(Duration::from_millis(1));
                            }
                        }
                    }
                }
                i = end_idx + 1;
                continue;
            }
            MacroAction::LoopEnd | MacroAction::Comment { .. } => {}
            MacroAction::NamedTap {
                action_name,
                press_mode,
                repeat_mode,
                count,
                hold_ms,
                release_ms,
            } => {
                if let Some(binding) = bindings.iter().find(|b| b.name == *action_name) {
                    let n = (*count).max(1);
                    match press_mode {
                        PressMode::Tap => match repeat_mode {
                            TapRepeatMode::Count => {
                                for _ in 0..n {
                                    if !should_continue_loop(state_arc) {
                                        break;
                                    }
                                    send_combo_tap(&binding.combo, *hold_ms, use_scancode);
                                    if *release_ms > 0 {
                                        thread::sleep(Duration::from_millis(*release_ms));
                                    }
                                }
                            }
                            TapRepeatMode::DurationMs => {
                                let start = Instant::now();
                                while start.elapsed() < Duration::from_millis(n as u64)
                                    && should_continue_loop(state_arc)
                                {
                                    send_combo_tap(&binding.combo, *hold_ms, use_scancode);
                                    if *release_ms > 0 {
                                        thread::sleep(Duration::from_millis(*release_ms));
                                    } else if *hold_ms == 0 {
                                        thread::sleep(Duration::from_millis(1));
                                    }
                                }
                            }
                        },
                        PressMode::Down => {
                            send_combo_edge(&binding.combo, true, use_scancode);
                            if *hold_ms > 0 {
                                thread::sleep(Duration::from_millis(*hold_ms));
                            }
                        }
                        PressMode::Up => {
                            let need_up = if !binding.combo.key.is_mouse()
                                && !binding.combo.ctrl
                                && !binding.combo.shift
                                && !binding.combo.alt
                            {
                                let vk = binding.combo.key.to_vk();
                                is_async_down(vk)
                                    || state_arc
                                        .lock()
                                        .ok()
                                        .map(|s| s.physical_down.iter().any(|&pvk| binding.combo.key.matches_vk(pvk)))
                                        .unwrap_or(true)
                            } else {
                                true
                            };
                            if need_up {
                                send_combo_edge(&binding.combo, false, use_scancode);
                            }
                            if *release_ms > 0 {
                                thread::sleep(Duration::from_millis(*release_ms));
                            }
                        }
                    }
                    TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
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
                let n = (*count).max(1);
                if combo.key.is_scroll() {
                    for c in 0..n {
                        match combo.key {
                            KeyCode::ScrollUp => send_mouse_scroll(1),
                            KeyCode::ScrollDown => send_mouse_scroll(-1),
                            KeyCode::ScrollRight => send_mouse_hscroll(1),
                            KeyCode::ScrollLeft => send_mouse_hscroll(-1),
                            _ => {}
                        }
                        if *release_ms > 0 && c + 1 < n {
                            thread::sleep(Duration::from_millis(*release_ms));
                        }
                    }
                } else {
                    match press_mode {
                        PressMode::Tap => match repeat_mode {
                            TapRepeatMode::Count => {
                                for _ in 0..n {
                                    if !should_continue_loop(state_arc) {
                                        break;
                                    }
                                    send_combo_tap(combo, *hold_ms, use_scancode);
                                    if *release_ms > 0 {
                                        thread::sleep(Duration::from_millis(*release_ms));
                                    }
                                }
                            }
                            TapRepeatMode::DurationMs => {
                                let start = Instant::now();
                                while start.elapsed() < Duration::from_millis(n as u64)
                                    && should_continue_loop(state_arc)
                                {
                                    send_combo_tap(combo, *hold_ms, use_scancode);
                                    if *release_ms > 0 {
                                        thread::sleep(Duration::from_millis(*release_ms));
                                    } else if *hold_ms == 0 {
                                        thread::sleep(Duration::from_millis(1));
                                    }
                                }
                            }
                        },
                        PressMode::Down => {
                            send_combo_edge(combo, true, use_scancode);
                            if *hold_ms > 0 {
                                thread::sleep(Duration::from_millis(*hold_ms));
                            }
                        }
                        PressMode::Up => {
                            let need_up = if !combo.key.is_mouse()
                                && !combo.ctrl
                                && !combo.shift
                                && !combo.alt
                            {
                                let vk = combo.key.to_vk();
                                is_async_down(vk)
                                    || state_arc
                                        .lock()
                                        .ok()
                                        .map(|s| s.physical_down.iter().any(|&pvk| combo.key.matches_vk(pvk)))
                                        .unwrap_or(true)
                            } else {
                                true
                            };
                            if need_up {
                                send_combo_edge(combo, false, use_scancode);
                            }
                            if *release_ms > 0 {
                                thread::sleep(Duration::from_millis(*release_ms));
                            }
                        }
                    }
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::KeyDown { combo } => {
                send_combo_edge(combo, true, use_scancode);
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::KeyUp { combo } => {
                send_combo_edge(combo, false, use_scancode);
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::Mouse {
                kind,
                press_mode,
                count,
                wait_ms,
            } => {
                let n = (*count).max(1);
                match kind {
                    MouseActionKind::ScrollUp | MouseActionKind::ScrollDown => {
                        let dir = if *kind == MouseActionKind::ScrollUp { 1 } else { -1 };
                        for c in 0..n {
                            send_mouse_scroll(dir);
                            if *wait_ms > 0 && c + 1 < n {
                                thread::sleep(Duration::from_millis(*wait_ms));
                            }
                        }
                    }
                    MouseActionKind::Left | MouseActionKind::Right | MouseActionKind::Middle => {
                        let btn = match kind {
                            MouseActionKind::Right => MouseButton::Right,
                            MouseActionKind::Middle => MouseButton::Middle,
                            _ => MouseButton::Left,
                        };
                        for c in 0..n {
                            match press_mode {
                                PressMode::Tap => send_mouse_click(btn, false),
                                PressMode::Down => send_mouse_button(btn, true),
                                PressMode::Up => send_mouse_button(btn, false),
                            }
                            if *wait_ms > 0 && (c + 1 < n || *press_mode != PressMode::Tap || n == 1)
                            {
                                thread::sleep(Duration::from_millis(*wait_ms));
                            }
                        }
                    }
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::MouseClick {
                button,
                press_mode,
                double,
                wait_ms,
            } => {
                match press_mode {
                    PressMode::Tap => send_mouse_click(*button, *double),
                    PressMode::Down => send_mouse_button(*button, true),
                    PressMode::Up => send_mouse_button(*button, false),
                }
                if *wait_ms > 0 {
                    thread::sleep(Duration::from_millis(*wait_ms));
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::MouseMoveAbs {
                x,
                y,
                client_x,
                client_y,
                use_window_coord,
                smooth_ms,
                delay_ms,
                target_exe,
            } => {
                let (tx, ty) = unsafe {
                    if *use_window_coord && !target_exe.is_empty() {
                        let hwnd = find_hwnd_for_target(target_exe, "");
                        if !hwnd.is_null() {
                            let mut pt = POINT {
                                x: *client_x,
                                y: *client_y,
                            };
                            ClientToScreen(hwnd, &mut pt);
                            (pt.x, pt.y)
                        } else {
                            (*x, *y)
                        }
                    } else {
                        (*x, *y)
                    }
                };
                move_mouse_smooth_abs(tx, ty, *smooth_ms, state_arc);
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
            }
            MacroAction::MouseMoveRel {
                dx,
                dy,
                smooth_ms,
                delay_ms,
                raw_delta,
            } => {
                move_mouse_smooth_rel(*dx, *dy, *smooth_ms, *raw_delta, state_arc);
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
            }
            MacroAction::MouseScroll {
                up,
                count,
                interval_ms,
            } => {
                let dir = if *up { 1 } else { -1 };
                for c in 0..(*count).max(1) {
                    send_mouse_scroll(dir);
                    if *interval_ms > 0 && c + 1 < *count {
                        thread::sleep(Duration::from_millis(*interval_ms));
                    }
                }
            }
            MacroAction::Delay { ms, max_ms } => {
                let dur = match max_ms {
                    Some(max) if *max > *ms => {
                        use rand::Rng;
                        rand::thread_rng().gen_range(*ms..=*max)
                    }
                    _ => *ms,
                };
                if dur > 0 {
                    thread::sleep(Duration::from_millis(dur));
                }
            }
            MacroAction::OpenTarget {
                target,
                args,
                run_as_admin,
                focus_window_only,
                delay_ms,
            } => {
                open_target_shell(target, args, *run_as_admin, *focus_window_only);
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::SendText {
                text,
                paste_mode,
                delay_ms,
            } => {
                if !text.is_empty() {
                    if *paste_mode {
                        let prev = clipboard_get_text();
                        if clipboard_set_text(text) {
                            thread::sleep(Duration::from_millis(25));
                            send_ctrl_v_reliable();
                            thread::sleep(Duration::from_millis(120));
                            if let Some(old) = prev {
                                clipboard_set_text(&old);
                            }
                        } else {
                            // Fallback to direct Unicode typing if clipboard is locked
                            send_unicode_text_cancellable(text, Some(state_arc));
                        }
                    } else {
                        send_unicode_text_cancellable(text, Some(state_arc));
                    }
                }
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
            MacroAction::SwitchIme {
                lang_id,
                profile_id,
                ime_mode,
                delay_ms,
            } => {
                switch_foreground_ime(*lang_id, profile_id, *ime_mode);
                if *delay_ms > 0 {
                    thread::sleep(Duration::from_millis(*delay_ms));
                }
                TOTAL_ACTIONS.fetch_add(1, Ordering::Relaxed);
            }
        }
        i += 1;
    }
    true
}

fn send_combo_edge(combo: &KeyCombo, down: bool, use_scancode: bool) {
    if down {
        if combo.ctrl {
            send_key(KeyCode::Ctrl, true, use_scancode);
        }
        if combo.alt {
            send_key(KeyCode::Alt, true, use_scancode);
        }
        if combo.shift {
            send_key(KeyCode::Shift, true, use_scancode);
        }
        send_key(combo.key, true, use_scancode);
    } else {
        send_key(combo.key, false, use_scancode);
        if combo.shift {
            send_key(KeyCode::Shift, false, use_scancode);
        }
        if combo.alt {
            send_key(KeyCode::Alt, false, use_scancode);
        }
        if combo.ctrl {
            send_key(KeyCode::Ctrl, false, use_scancode);
        }
    }
}

fn send_combo_tap(combo: &KeyCombo, hold_ms: u64, use_scancode: bool) {
    send_combo_edge(combo, true, use_scancode);
    if hold_ms > 0 {
        thread::sleep(Duration::from_millis(hold_ms));
    }
    send_combo_edge(combo, false, use_scancode);
}

fn send_vk_tap_dummy() {
    unsafe {
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0xFF,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0xFF,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(2, [down, up].as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

fn any_alt_down_now(alt_flag: bool) -> bool {
    alt_flag
        || PHYS_LALT_DOWN.load(Ordering::Relaxed)
        || PHYS_RALT_DOWN.load(Ordering::Relaxed)
        || INJ_LALT_DOWN.load(Ordering::Relaxed)
        || INJ_RALT_DOWN.load(Ordering::Relaxed)
        || is_async_down(VK_MENU as u32)
        || is_async_down(VK_LMENU as u32)
        || is_async_down(VK_RMENU as u32)
}

fn make_kbd_input(vk: u16, down: bool, use_scancode: bool, extended: bool, magic: usize) -> INPUT {
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16;
        let mut flags: u32 = 0;
        if use_scancode && scan != 0 {
            flags |= KEYEVENTF_SCANCODE;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: if use_scancode && scan != 0 { 0 } else { vk },
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: magic,
                },
            },
        }
    }
}

/// Mutex-serialized atomic safe-Tab hardware SendInput envelope:
/// 1. Acquires `SEND_INPUT_LOCK` so concurrent Alt(0~1ms) and Tab(0~1ms) macros can NEVER interleave.
/// 2. ALWAYS sends `0xFF` tap + `LAlt UP` (and `RAlt UP` if needed) right before `Tab DOWN` in ONE
///    atomic `SendInput` batch, so Windows kernel `VK_MENU` is guaranteed 0 at the instant `Tab DOWN`
///    arrives -> ZERO window switching across all 4 macro/no-macro combos!
/// 3. ONLY restores `LAlt DOWN` / `RAlt DOWN` when `PHYS_*ALT_DOWN` or `INJ_*ALT_DOWN` is genuinely
///    held (NEVER based on stale `is_async_down`), so pressing Tab alone can NEVER stick Alt!
fn send_safe_tab_down(use_scancode: bool) {
    let _guard = SEND_INPUT_LOCK.lock().ok();
    // Verify physical Alt flags against live OS state so stale flags from window switches
    // can NEVER cause Tab(0~1ms) alone to press or hold Alt!
    let phys_lalt = PHYS_LALT_DOWN.load(Ordering::Relaxed) && is_async_down(VK_LMENU as u32);
    let phys_ralt = PHYS_RALT_DOWN.load(Ordering::Relaxed) && is_async_down(VK_RMENU as u32);
    if !phys_lalt {
        PHYS_LALT_DOWN.store(false, Ordering::Relaxed);
    }
    if !phys_ralt {
        PHYS_RALT_DOWN.store(false, Ordering::Relaxed);
    }
    let restore_lalt = phys_lalt || INJ_LALT_DOWN.load(Ordering::Relaxed);
    let restore_ralt = phys_ralt || INJ_RALT_DOWN.load(Ordering::Relaxed);
    let lift_ralt = restore_ralt || is_async_down(VK_RMENU as u32);

    let mut batch: Vec<INPUT> = Vec::with_capacity(7);
    // Always tap dummy 0xFF + lift LAlt right before Tab DOWN inside this atomic batch
    // so even a 0~1ms Tab->Alt race cannot let win32k see VK_MENU=1 during VK_TAB DOWN.
    batch.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0xFF,
                wScan: 0,
                dwFlags: 0,
                time: 0,
                dwExtraInfo: INJECTED_SAFE_TAB_MAGIC,
            },
        },
    });
    batch.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0xFF,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: INJECTED_SAFE_TAB_MAGIC,
            },
        },
    });
    batch.push(make_kbd_input(
        VK_LMENU,
        false,
        use_scancode,
        false,
        INJECTED_SAFE_TAB_MAGIC,
    ));
    if lift_ralt {
        batch.push(make_kbd_input(
            VK_RMENU,
            false,
            use_scancode,
            true,
            INJECTED_SAFE_TAB_MAGIC,
        ));
    }

    batch.push(make_kbd_input(
        VK_TAB,
        true,
        use_scancode,
        false,
        INJECTED_SAFE_TAB_MAGIC,
    ));

    if restore_lalt {
        batch.push(make_kbd_input(
            VK_LMENU,
            true,
            use_scancode,
            false,
            INJECTED_SAFE_TAB_MAGIC,
        ));
    }
    if restore_ralt {
        batch.push(make_kbd_input(
            VK_RMENU,
            true,
            use_scancode,
            true,
            INJECTED_SAFE_TAB_MAGIC,
        ));
    }

    dlog(|| format!(
        "SEND_KEY  Tab      (0x09) SAFE_DOWN restore_lalt={} restore_ralt={} sc={}",
        restore_lalt, restore_ralt, use_scancode
    ));
    unsafe {
        SendInput(
            batch.len() as u32,
            batch.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    thread::yield_now();
}

fn send_key(key: KeyCode, down: bool, use_scancode: bool) {
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) {
        return;
    }
    if key.is_mouse() {
        match key {
            KeyCode::MouseRight => send_mouse_button(MouseButton::Right, down),
            KeyCode::MouseMiddle => send_mouse_button(MouseButton::Middle, down),
            KeyCode::MouseX1 => send_mouse_xbutton(XBUTTON1 as u32, down),
            KeyCode::MouseX2 => send_mouse_xbutton(XBUTTON2 as u32, down),
            _ => send_mouse_button(MouseButton::Left, down),
        }
        return;
    }

    if key == KeyCode::Tab && down && GUARD_ALT_TAB_LOCK.load(Ordering::Relaxed) {
        send_safe_tab_down(use_scancode);
        return;
    }

    let _guard = SEND_INPUT_LOCK.lock().ok();
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Acquire) {
        return;
    }
    if matches!(key, KeyCode::LAlt | KeyCode::Alt) {
        INJ_LALT_DOWN.store(down, Ordering::Relaxed);
    } else if key == KeyCode::RAlt {
        INJ_RALT_DOWN.store(down, Ordering::Relaxed);
    }
    dlog(|| format!(
        "SEND_KEY  {:<8} (0x{:02X}) {} ext={} sc={}",
        key.display(),
        key.to_vk(),
        if down { "DOWN" } else { "UP  " },
        key.is_extended(),
        use_scancode
    ));
    if !down {
        LAST_MACRO_UP_MS[(key.to_vk() as usize) & 0xFF].store(engine_mono_ms(), Ordering::Release);
    }
    unsafe {
        let vk = key.to_vk() as u16;
        let input = make_kbd_input(vk, down, use_scancode, key.is_extended(), INJECTED_MAGIC);
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_mouse_button(button: MouseButton, down: bool) {
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) && down {
        return;
    }
    unsafe {
        let flag = match (button, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flag,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_mouse_click(button: MouseButton, double: bool) {
    let count = if double { 2 } else { 1 };
    for i in 0..count {
        send_mouse_button(button, true);
        thread::sleep(Duration::from_millis(6));
        send_mouse_button(button, false);
        if i + 1 < count {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn send_mouse_move_rel(dx: i32, dy: i32) {
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Foreground absolute cursor move: instant (`smooth_ms == 0`) or human-like quadratic Bézier trajectory.
fn move_mouse_smooth_abs(
    target_x: i32,
    target_y: i32,
    smooth_ms: u64,
    state_arc: &Arc<Mutex<EngineState>>,
) {
    if smooth_ms == 0 {
        unsafe {
            SetCursorPos(target_x, target_y);
        }
        return;
    }
    let (sx, sy) = get_cursor_pos();
    let dx = (target_x - sx) as f64;
    let dy = (target_y - sy) as f64;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 1.0 {
        unsafe {
            SetCursorPos(target_x, target_y);
        }
        return;
    }
    let mx = (sx as f64 + target_x as f64) * 0.5;
    let my = (sy as f64 + target_y as f64) * 0.5;
    let px = -dy / dist;
    let py = dx / dist;
    let arc = {
        use rand::Rng;
        rand::thread_rng().gen_range(-0.18..=0.18) * dist.min(350.0)
    };
    let cx = mx + px * arc;
    let cy = my + py * arc;

    let steps = (smooth_ms / 16).clamp(1, 60);
    let start = Instant::now();
    let total_dur = Duration::from_millis(smooth_ms);
    for s in 1..=steps {
        if !should_continue_loop(state_arc) {
            return;
        }
        let elapsed_now = start.elapsed();
        let is_final = s == steps || elapsed_now >= total_dur;
        let u = if is_final { 1.0 } else { s as f64 / steps as f64 };
        // Smoothstep ease-in-out
        let t = u * u * (3.0 - 2.0 * u);
        let inv = 1.0 - t;
        let nx = if is_final {
            target_x
        } else {
            (inv * inv * sx as f64 + 2.0 * inv * t * cx + t * t * target_x as f64).round() as i32
        };
        let ny = if is_final {
            target_y
        } else {
            (inv * inv * sy as f64 + 2.0 * inv * t * cy + t * t * target_y as f64).round() as i32
        };
        unsafe {
            SetCursorPos(nx, ny);
        }
        if is_final {
            break;
        }
        let target_elapsed = Duration::from_millis((smooth_ms.saturating_mul(s)) / steps);
        let elapsed = start.elapsed();
        if target_elapsed > elapsed {
            thread::sleep(target_elapsed - elapsed);
        }
    }
}

/// Foreground relative mouse move via SendInput(MOUSEEVENTF_MOVE): instant (`smooth_ms == 0`) or smooth curve with exact total delta.
fn move_mouse_smooth_rel(
    dx: i32,
    dy: i32,
    smooth_ms: u64,
    raw_delta: bool,
    state_arc: &Arc<Mutex<EngineState>>,
) {
    if dx == 0 && dy == 0 {
        return;
    }
    if !raw_delta {
        // Exact pixel relative move: immune to Windows Enhance Pointer Precision (mouse acceleration),
        // guaranteeing instant and smooth trajectory travel the exact same pixel distance!
        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            move_mouse_smooth_abs(pt.x + dx, pt.y + dy, smooth_ms, state_arc);
            return;
        }
    }
    if smooth_ms == 0 {
        send_mouse_move_rel(dx, dy);
        return;
    }
    let fdx = dx as f64;
    let fdy = dy as f64;
    let dist = (fdx * fdx + fdy * fdy).sqrt();
    let (cx, cy) = if dist >= 4.0 {
        let px = -fdy / dist;
        let py = fdx / dist;
        let arc = {
            use rand::Rng;
            rand::thread_rng().gen_range(-0.15..=0.15) * dist.min(300.0)
        };
        (fdx * 0.5 + px * arc, fdy * 0.5 + py * arc)
    } else {
        (fdx * 0.5, fdy * 0.5)
    };

    let steps = (smooth_ms / 16).clamp(1, 60);
    let start = Instant::now();
    let total_dur = Duration::from_millis(smooth_ms);
    let mut sent_x = 0i32;
    let mut sent_y = 0i32;
    for s in 1..=steps {
        if !should_continue_loop(state_arc) {
            return;
        }
        let elapsed_now = start.elapsed();
        let is_final = s == steps || elapsed_now >= total_dur;
        let u = if is_final { 1.0 } else { s as f64 / steps as f64 };
        let t = u * u * (3.0 - 2.0 * u);
        let inv = 1.0 - t;
        let cum_x = if is_final {
            dx
        } else {
            (2.0 * inv * t * cx + t * t * fdx).round() as i32
        };
        let cum_y = if is_final {
            dy
        } else {
            (2.0 * inv * t * cy + t * t * fdy).round() as i32
        };
        let step_dx = cum_x - sent_x;
        let step_dy = cum_y - sent_y;
        if step_dx != 0 || step_dy != 0 {
            send_mouse_move_rel(step_dx, step_dy);
            sent_x = cum_x;
            sent_y = cum_y;
        }
        if is_final {
            break;
        }
        let target_elapsed = Duration::from_millis((smooth_ms.saturating_mul(s)) / steps);
        let elapsed = start.elapsed();
        if target_elapsed > elapsed {
            thread::sleep(target_elapsed - elapsed);
        }
    }
}

fn send_mouse_xbutton(xbtn: u32, down: bool) {
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) && down {
        return;
    }
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: xbtn,
                    dwFlags: if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP },
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_mouse_scroll(delta: i32) {
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) {
        return;
    }
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: (delta * 120) as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_mouse_hscroll(delta: i32) {
    if BYPASS_ALT_TAB_SWITCH.load(Ordering::Relaxed) {
        return;
    }
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: (delta * 120) as u32,
                    dwFlags: MOUSEEVENTF_HWHEEL,
                    time: 0,
                    dwExtraInfo: INJECTED_MAGIC,
                },
            },
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_hotkey_priority_cycle() {
        let hotkeys = vec![
            ProfileHotkey {
                profile_file: "profile_a.json".into(),
                combo: KeyCombo::ctrl(KeyCode::F1),
                only_in_target_app: false,
            },
            ProfileHotkey {
                profile_file: "blank.json".into(),
                combo: KeyCombo::ctrl(KeyCode::F1),
                only_in_target_app: false,
            },
        ];
        let mut s = EngineState::new(
            MacroProfile::empty_blank(),
            AutoClickerConfig::default(),
            "profile_a.json".into(),
            hotkeys,
        );
        // Pressing Ctrl+F1 while on profile_a cycles to #2 (blank.json)
        assert!(check_profile_switch_hotkeys(&mut s, VK_F1 as u32, true, false, false));
        assert_eq!(s.pending_profile_switch.as_deref(), Some("blank.json"));
    }

    #[test]
    fn test_smart_recording_collapses_pure_taps_and_preserves_chords() {
        let raw = vec![
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::N),
                press_mode: PressMode::Down,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 50,
                release_ms: 0,
            }),
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::N),
                press_mode: PressMode::Up,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 0,
                release_ms: 150,
            }),
            // Overlapping chord: Left Down -> Space Down -> Space Up -> Left Up
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::Left),
                press_mode: PressMode::Down,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 20,
                release_ms: 0,
            }),
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::Space),
                press_mode: PressMode::Down,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 30,
                release_ms: 0,
            }),
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::Space),
                press_mode: PressMode::Up,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 0,
                release_ms: 40,
            }),
            MacroStep::new(MacroAction::KeyTap {
                combo: KeyCombo::single(KeyCode::Left),
                press_mode: PressMode::Up,
                repeat_mode: TapRepeatMode::Count,
                count: 1,
                hold_ms: 0,
                release_ms: 10,
            }),
        ];
        let opt = optimize_recorded_steps(raw);
        assert_eq!(opt.len(), 4);
        match &opt[0].action {
            MacroAction::KeyTap {
                press_mode,
                hold_ms,
                release_ms,
                ..
            } => {
                assert_eq!(*press_mode, PressMode::Tap);
                assert_eq!(*hold_ms, 50);
                assert_eq!(*release_ms, 150);
            }
            _ => panic!("expected collapsed Tap"),
        }
        // Total cycle duration: (50+150) + 20 + (30+40) + 10 = 300ms
        assert_eq!(compute_rule_duration_ms(&opt), 300);
    }

    #[test]
    fn test_guard_disabled_when_master_off() {
        let mut s = EngineState::new(
            MacroProfile::empty_blank(),
            AutoClickerConfig::default(),
            "blank.json".into(),
            Vec::new(),
        );
        s.target_matched = true;
        s.master_enabled = false;
        assert!(!s.is_guard_active());
        s.master_enabled = true;
        assert!(s.is_guard_active());
        s.master_enabled = false;
        assert!(!s.is_guard_active());
    }

    #[test]
    fn test_semver_update_comparison() {
        assert!(is_newer_version("v5.0.1", "5.0.0"));
        assert!(is_newer_version("v5.1.0", "5.0.9"));
        assert!(is_newer_version("6.0.0", "5.9.9"));
        assert!(!is_newer_version("v5.0.0", "5.0.0"));
        assert!(!is_newer_version("v4.9.9", "5.0.0"));
    }

    #[test]
    fn test_scope_multi_exe_and_regex() {
        let multi = ScopeMode::Process {
            process_name: "game.exe".into(),
            window_title: String::new(),
            extra_processes: vec!["notepad.exe".into(), "calc.exe".into()],
            use_regex: false,
        };
        assert!(scope_matches(&multi, "game.exe", ""));
        assert!(scope_matches(&multi, "NOTEPAD.EXE", ""));
        assert!(!scope_matches(&multi, "chrome.exe", ""));

        let re_scope = ScopeMode::Process {
            process_name: r"^(game|launcher)\.exe$".into(),
            window_title: String::new(),
            extra_processes: Vec::new(),
            use_regex: true,
        };
        assert!(scope_matches(&re_scope, "game.exe", ""));
        assert!(scope_matches(&re_scope, "Launcher.exe", ""));
        assert!(!scope_matches(&re_scope, "my_game.exe", ""));
    }

    #[test]
    fn test_typing_guard_behaviors_and_alt_tab_lock() {
        let mut prof = MacroProfile::empty_blank();
        prof.typing_guard_enabled = true;
        prof.typing_behavior = TypingBehavior::PauseMacros;
        prof.typing_unlock_alt_tab = true;

        let mut s = EngineState::new(
            prof,
            AutoClickerConfig::default(),
            "game.json".into(),
            Vec::new(),
        );
        s.target_matched = true;
        s.master_enabled = true;
        s.caret_typing = true;
        assert!(s.macros_paused_by_typing());
        assert!(!s.is_guard_active());

        // Global scope opt-out for typing guard
        s.profile.typing_guard_in_global = false;
        assert!(!s.macros_paused_by_typing());
        s.profile.typing_guard_in_global = true;

        // Keep Alt+Tab locked while typing when typing_unlock_alt_tab = false
        s.profile.typing_unlock_alt_tab = false;
        assert!(s.is_guard_active());

        // Global scope opt-in for Alt+Tab lock (off by default in Global)
        s.profile.game_guard.alt_tab = GuardMode::Block;
        assert!(!s.is_alt_tab_lock_active());
        s.profile.alt_tab_lock_in_global = true;
        assert!(s.is_alt_tab_lock_active());

        // KeepRunning mode does not pause macros while typing
        s.profile.typing_behavior = TypingBehavior::KeepRunning;
        assert!(!s.macros_paused_by_typing());
    }
}