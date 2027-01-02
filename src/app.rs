mod editor;
mod notes;
mod settings;

use crate::config::{
    self, AppSettings, AutoClickerConfig, ClickPoint, CustomTheme, DelayMode, GuardMode,
    KeyBinding, MacroAction, MacroProfile, MacroRule, MacroStep, MouseButton, PressMode,
    ScopeMode, ThemeMode, TriggerMode,
};
use crate::engine::{self, MacroEngine};
use crate::fonts;
use crate::i18n::{self, Strings};
use crate::keys::{KeyCode, KeyCombo};
use crate::theme::{
    compact_text_option, crosshair_button, draw_drop_slot_placeholder, paint_new_item_glow,
    red_delete_button, toggle_switch, Palette, TextRole,
};
use crate::tray::{TrayCommand, TrayController};
use egui::{Color32, Pos2, Rect, RichText, Rounding, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceTab {
    Macro,
    Clicker,
    Notes,
    Guard,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MacroSubTab {
    List,
    Keybinds,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsSubTab {
    ThemeZoom,
    SystemStartup,
    Hotkeys,
    Guide,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListTarget {
    MacroList,
    Keybinds,
    RuleList,
    Steps,
    ClickPoints,
    ProfileHotkeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NavZone {
    TopBar,
    Sidebar,
    Content,
}

/// Unified standard single/multi-selection state shared by ALL 6 lists (#2, #7, #10, #11):
/// - Click -> single select ONLY that row (sets cursor + anchor)
/// - Ctrl+Click -> toggle row
/// - Shift+Click -> range select anchor..=row
/// - Right-Click -> select row if outside current selection, keep multi-select if inside
/// - ↑/↓ -> move single selection up/down
/// - Shift+↑/↓ -> extend/shrink contiguous range from anchor
/// - Ctrl+A -> select all
#[derive(Debug, Default, Clone)]
pub(super) struct ListSel {
    pub items: HashSet<usize>,
    pub cursor: Option<usize>,
    pub anchor: Option<usize>,
}

impl ListSel {
    pub fn contains(&self, idx: usize) -> bool {
        self.items.contains(&idx)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.cursor = None;
        self.anchor = None;
    }

    pub fn select_only(&mut self, idx: usize) {
        self.items.clear();
        self.items.insert(idx);
        self.cursor = Some(idx);
        self.anchor = Some(idx);
    }

    pub fn click(&mut self, idx: usize, ctrl: bool, shift: bool) {
        if shift {
            let anc = self.anchor.or(self.cursor).unwrap_or(idx);
            let lo = anc.min(idx);
            let hi = anc.max(idx);
            self.items.clear();
            for i in lo..=hi {
                self.items.insert(i);
            }
            self.anchor = Some(anc);
            self.cursor = Some(idx);
        } else if ctrl {
            if !self.items.remove(&idx) {
                self.items.insert(idx);
            }
            self.cursor = Some(idx);
            self.anchor = Some(idx);
        } else {
            self.select_only(idx);
        }
    }

    pub fn right_click(&mut self, idx: usize) {
        if !self.items.contains(&idx) {
            self.select_only(idx);
        } else {
            self.cursor = Some(idx);
        }
    }

    pub fn move_arrow(&mut self, delta: isize, len: usize, shift: bool) -> Option<usize> {
        if len == 0 {
            self.clear();
            return None;
        }
        let next = match self.cursor {
            Some(c) => (c as isize + delta).clamp(0, (len - 1) as isize) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    len - 1
                }
            }
        };
        if shift {
            let anc = self.anchor.or(self.cursor).unwrap_or(next);
            let lo = anc.min(next);
            let hi = anc.max(next);
            self.items.clear();
            for i in lo..=hi {
                self.items.insert(i);
            }
            self.anchor = Some(anc);
            self.cursor = Some(next);
        } else {
            self.select_only(next);
        }
        Some(next)
    }

    pub fn select_all(&mut self, len: usize) {
        self.items.clear();
        for i in 0..len {
            self.items.insert(i);
        }
        if len > 0 {
            self.anchor = Some(0);
            self.cursor = Some(len - 1);
        }
    }

    pub fn sorted_indices(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.items.iter().copied().collect();
        v.sort_unstable();
        v
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CaptureTarget {
    ToggleHotkey,
    EnableHotkey,
    DisableHotkey,
    PauseHotkey,
    RecordHotkey,
    ClickerHotkey,
    ProfileHotkeyIdx(usize),
    BindingKey(usize),
    RuleTrigger(usize),
    StepCombo(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DragMode {
    None,
    ClickPointNew,
    ClickPointRepick(usize),
    TargetWindow,
    MacroStepPos(usize, usize),
}

#[derive(Debug, Clone)]
enum PendingMerge {
    Rename {
        target_file: String,
        target_name: String,
    },
    ImportCollision {
        incoming: MacroProfile,
        target_file: String,
        target_name: String,
    },
    ImportKeyOverlap {
        incoming: MacroProfile,
    },
    CreateNewCollision {
        incoming: MacroProfile,
        target_file: String,
        target_name: String,
    },
}

pub struct YumeKeyApp {
    pub(super) engine: MacroEngine,
    pub(super) settings: AppSettings,
    pub(super) pal: Palette,
    pub(super) profiles: Vec<(String, MacroProfile)>,
    pub(super) clicker_presets: Vec<String>,
    pub(super) active_file: String,
    pub(super) profile: MacroProfile,
    pub(super) clicker: AutoClickerConfig,
    pub(super) tab: SurfaceTab,
    pub(super) macro_sub: MacroSubTab,
    pub(super) settings_sub: SettingsSubTab,
    pub(super) selected_rule_idx: usize,
    pub(super) inspected_step_idx: Option<usize>,
    pub(super) capture_target: Option<CaptureTarget>,
    pub(super) drag_mode: DragMode,
    drag_started_at: Option<Instant>,
    drag_cooldown_until: Option<Instant>,
    drag_start_pos: (i32, i32),
    drag_preview: String,
    // Flicker-free fluid open-slot drag-to-reorder
    pub(super) macro_drag_src: Option<usize>,
    pub(super) bind_drag_src: Option<usize>,
    pub(super) rule_list_drag_src: Option<usize>,
    pub(super) step_drag_src: Option<usize>,
    pub(super) point_drag_src: Option<usize>,
    pub(super) hotkey_drag_src: Option<usize>,
    pub(super) drag_hover_idx: Option<usize>,
    pub(super) drag_measured_pitch: f32,
    pub(super) drag_ghost_label: String,
    pub(super) step_scroll_y: f32,
    main_hwnd: isize,
    // Unified Selection & Floating Full-Row Context Menu across ALL 6 lists (#2, #7, #10, #11)
    pub(super) sel_macros: ListSel,
    pub(super) sel_binds: ListSel,
    pub(super) sel_rule_items: ListSel,
    pub(super) sel_steps: ListSel,
    pub(super) sel_points: ListSel,
    pub(super) sel_hotkeys: ListSel,
    pub(super) focused_list: Option<ListTarget>,
    pub(super) nav_zone: NavZone,
    pub(super) ctx_menu: Option<(ListTarget, Pos2)>,
    pub(super) marquee_target: Option<ListTarget>,
    pub(super) marquee_start: Option<Pos2>,
    pub(super) marquee_active: bool,
    pub(super) marquee_base: std::collections::HashSet<usize>,
    pub(super) confirm_delete_macros: Option<(ListTarget, Vec<usize>)>,
    // Preview Playback Bar state (#9)
    pub(super) preview_playing: bool,
    pub(super) preview_pos_ms: f64,
    pub(super) preview_speed: f32,
    pub(super) preview_last_tick: Option<Instant>,
    // Clipboards & Undo/Redo stacks
    pub(super) rule_clipboard: Vec<MacroRule>,
    pub(super) rule_clipboard_binds: Vec<KeyBinding>,
    pub(super) bind_clipboard: Vec<KeyBinding>,
    pub(super) step_clipboard: Vec<MacroStep>,
    pub(super) point_clipboard: Vec<ClickPoint>,
    pub(super) undo_stack: Vec<MacroProfile>,
    pub(super) redo_stack: Vec<MacroProfile>,
    pub(super) clicker_undo: Vec<AutoClickerConfig>,
    pub(super) clicker_redo: Vec<AutoClickerConfig>,
    // Auto-scroll + subtle glow highlight on new/jumped items
    pub(super) flash_item: Option<(ListTarget, usize, Instant)>,
    pub(super) scroll_to_item: Option<(ListTarget, usize)>,
    // Notes state (#5, #12)
    pub(super) note_textures: HashMap<String, egui::TextureHandle>,
    pub(super) note_save_dirty_at: Option<Instant>,
    pub(super) note_last_cursor: Option<(usize, usize)>,
    pub(super) note_view_mode: u8,
    // Custom Theme Creator state
    pub(super) show_custom_theme_creator: bool,
    pub(super) custom_theme_draft: CustomTheme,
    // Step inline comment modal
    pub(super) step_comment_target: Option<(usize, usize)>,
    pub(super) step_comment_draft: String,
    // Update checker state (async startup check + top reminder banner)
    pub(super) update_rx: Arc<Mutex<Option<Result<Option<engine::UpdateInfo>, String>>>>,
    pub(super) available_update: Option<engine::UpdateInfo>,
    pub(super) update_banner_dismissed: bool,
    pub(super) update_check_manual: bool,
    pub(super) update_checking: bool,
    pub(super) update_downloading: bool,
    pub(super) update_auto_relaunch: bool,
    pub(super) update_progress: Arc<Mutex<(f32, String)>>,
    pub(super) update_cancel: Arc<std::sync::atomic::AtomicBool>,
    pub(super) update_downloaded_path: Option<std::path::PathBuf>,
    pub(super) update_apply_rx: Arc<Mutex<Option<Result<std::path::PathBuf, String>>>>,
    pub(super) show_update_modal: bool,
    pub(super) update_modal_version: String,
    pub(super) ui_zoom_draft: f32,
    pub(super) text_scale_draft: f32,
    // Modals & system states
    rename_draft: String,
    show_rename_modal: bool,
    show_delete_profile_modal: bool,
    pending_merge: Option<PendingMerge>,
    show_clicker_rename_modal: bool,
    clicker_rename_draft: String,
    show_new_clicker_modal: bool,
    new_clicker_name: String,
    show_delete_clicker_modal: bool,
    show_consolidate_modal: bool,
    consolidate_name: String,
    consolidate_combo: KeyCombo,
    hwnd_registered: bool,
    startup_window_applied: bool,
    last_auto_theme_check: Instant,
    last_win_light: bool,
    is_admin: bool,
    pub(super) perm_admin: bool,
    pub(super) autostart: bool,
    last_tray_master: Option<bool>,
    status_toast: Option<(String, Instant)>,
    new_profile_name: String,
    new_profile_exe: String,
    new_profile_extra_exes: Vec<String>,
    new_profile_scope_mode: u8,
    rename_scope_mode: u8,
    pub(super) show_typing_popup: bool,
    typing_popup_anchor: Pos2,
    pub(super) show_alttab_popup: bool,
    alttab_popup_anchor: Pos2,
    modal_focus_cancel: bool,
    crosshair_multi_mode: bool,
    new_profile_undo: Vec<(String, String, Vec<String>, u8)>,
    rename_profile_undo: Vec<(String, String, ScopeMode, u8)>,
    typing_dropdown_open: bool,
    pub(super) rename_rule_modal: Option<(usize, String)>,
    pub(super) guide_flash_section: Option<(&'static str, Instant)>,
    show_new_profile_modal: bool,
    show_regex_help_modal: bool,
    always_on_top: bool,
    mini_mode: bool,
    mini_saved_size: Option<Vec2>,
    mini_tab_clicker: bool,
    pub(super) show_keymap_modal: bool,
    keymap_show_numpad: bool,
    keymap_show_mouse: bool,
    keymap_last_nav: (SurfaceTab, MacroSubTab, String),
    extra_exe_draft: String,
    running_exes_cache: Vec<(String, String)>,
    show_running_exes_picker: bool,
    regex_cursor_range: Option<(usize, usize)>,
    regex_pending_cursor: Option<usize>,
    pub(super) logo_texture: Option<egui::TextureHandle>,
}


pub(super) trait AppMaybeHoverExt {
    fn on_hint_hover(self, show: bool, text: impl Into<egui::WidgetText>) -> Self;
}
impl AppMaybeHoverExt for egui::Response {
    fn on_hint_hover(self, show: bool, text: impl Into<egui::WidgetText>) -> Self {
        if show {
            self.on_hover_text(text)
        } else {
            self
        }
    }
}

impl YumeKeyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (settings, profiles) = config::ensure_dirs_and_defaults();
        let clicker_presets = config::list_clicker_presets();
        fonts::configure_fonts(&cc.egui_ctx, settings.language);
        let pal = Palette::from_mode_with_custom(
            &settings.theme,
            &settings.custom_themes,
            settings.monochrome_mode,
        );
        pal.apply(&cc.egui_ctx, 1.0, settings.ui_zoom);

        let (active_file, mut profile) = profiles
            .iter()
            .find(|(f, _)| *f == settings.active_profile_file)
            .cloned()
            .unwrap_or_else(|| profiles[0].clone());
        profile.game_guard.use_scancode = true;

        let clicker_path = config::clickers_dir().join(&settings.active_clicker_file);
        let clicker = config::load_clicker_preset(&clicker_path).unwrap_or_default();

        let rename_draft = profile.name.clone();
        let engine = MacroEngine::start(
            profile.clone(),
            clicker.clone(),
            active_file.clone(),
            settings.profile_hotkeys.clone(),
        );
        engine.update_record_options(
            settings.recorder_enabled,
            settings.record_keyboard,
            settings.record_mouse_click,
            settings.record_mouse_pos,
            settings.record_mouse_detailed,
        );
        engine::set_debug_log_enabled(settings.debug_log_enabled);
        TrayController::start();
        crate::osd::start();
        crate::osd::set_theme(
            (pal.bg_card.r(), pal.bg_card.g(), pal.bg_card.b()),
            (pal.accent.r(), pal.accent.g(), pal.accent.b()),
            (pal.text_main.r(), pal.text_main.g(), pal.text_main.b()),
        );

        let ui_zoom_draft = settings.ui_zoom;
        let text_scale_draft = settings.text_scale;
        let logo_texture = load_logo_texture(&cc.egui_ctx, &settings.branding.custom_logo_path);
        if !settings.branding.custom_window_title.trim().is_empty() {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                settings.branding.custom_window_title.trim().to_string(),
            ));
        }
        let scopes: Vec<(String, ScopeMode)> = profiles
            .iter()
            .map(|(f, p)| (f.clone(), p.scope.clone()))
            .collect();
        engine.update_auto_switch(settings.auto_switch_profile, scopes);
        engine.set_last_profile_map(settings.last_profile_for_proc.clone());
        let is_admin = engine::is_running_as_admin();
        let perm_admin = engine::is_permanent_admin_enabled();
        let autostart = engine::is_autostart_enabled();
        let last_win_light = engine::is_windows_light_theme();

        let mut sel_rule_items = ListSel::default();
        if !profile.rules.is_empty() {
            sel_rule_items.select_only(0);
        }

        engine::cleanup_old_update_files();
        let update_rx = Arc::new(Mutex::new(None));
        let update_apply_rx = Arc::new(Mutex::new(None));
        let mut update_checking = false;
        if settings.check_updates_on_startup {
            update_checking = true;
            let slot = Arc::clone(&update_rx);
            std::thread::spawn(move || {
                let res = engine::check_github_release_update_with_retry();
                if let Ok(mut g) = slot.lock() {
                    *g = Some(res);
                }
            });
        }
        if autostart {
            std::thread::spawn(engine::refresh_autostart_if_stale);
        }

        Self {
            engine,
            settings,
            pal,
            profiles,
            clicker_presets,
            active_file,
            profile,
            clicker,
            tab: SurfaceTab::Macro,
            macro_sub: MacroSubTab::List,
            settings_sub: SettingsSubTab::ThemeZoom,
            selected_rule_idx: 0,
            inspected_step_idx: None,
            capture_target: None,
            drag_mode: DragMode::None,
            drag_started_at: None,
            drag_cooldown_until: None,
            drag_start_pos: (0, 0),
            drag_preview: String::new(),
            macro_drag_src: None,
            bind_drag_src: None,
            rule_list_drag_src: None,
            step_drag_src: None,
            point_drag_src: None,
            hotkey_drag_src: None,
            drag_hover_idx: None,
            drag_measured_pitch: 0.0,
            drag_ghost_label: String::new(),
            step_scroll_y: 0.0,
            main_hwnd: 0,
            sel_macros: ListSel::default(),
            sel_binds: ListSel::default(),
            sel_rule_items,
            sel_steps: ListSel::default(),
            sel_points: ListSel::default(),
            sel_hotkeys: ListSel::default(),
            focused_list: None,
            nav_zone: NavZone::Content,
            ctx_menu: None,
            marquee_target: None,
            marquee_start: None,
            marquee_active: false,
            marquee_base: std::collections::HashSet::new(),
            confirm_delete_macros: None,
            preview_playing: false,
            preview_pos_ms: 0.0,
            preview_speed: 1.0,
            preview_last_tick: None,
            rule_clipboard: Vec::new(),
            rule_clipboard_binds: Vec::new(),
            bind_clipboard: Vec::new(),
            step_clipboard: Vec::new(),
            point_clipboard: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clicker_undo: Vec::new(),
            clicker_redo: Vec::new(),
            flash_item: None,
            scroll_to_item: None,
            note_textures: HashMap::new(),
            note_save_dirty_at: None,
            note_last_cursor: None,
            note_view_mode: 2,
            show_custom_theme_creator: false,
            custom_theme_draft: CustomTheme::default(),
            step_comment_target: None,
            step_comment_draft: String::new(),
            update_rx,
            available_update: None,
            update_banner_dismissed: false,
            update_check_manual: false,
            update_checking,
            update_downloading: false,
            update_auto_relaunch: true,
            update_progress: Arc::new(Mutex::new((0.0, String::new()))),
            update_cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            update_downloaded_path: None,
            update_apply_rx,
            show_update_modal: false,
            update_modal_version: String::new(),
            ui_zoom_draft,
            text_scale_draft,
            rename_draft,
            show_rename_modal: false,
            show_delete_profile_modal: false,
            pending_merge: None,
            show_clicker_rename_modal: false,
            clicker_rename_draft: String::new(),
            show_new_clicker_modal: false,
            new_clicker_name: String::new(),
            show_delete_clicker_modal: false,
            show_consolidate_modal: false,
            consolidate_name: String::new(),
            consolidate_combo: KeyCombo::single(KeyCode::Space),
            hwnd_registered: false,
            startup_window_applied: false,
            last_auto_theme_check: Instant::now(),
            last_win_light,
            is_admin,
            perm_admin,
            autostart,
            last_tray_master: None,
            status_toast: None,
            new_profile_name: String::new(),
            new_profile_exe: String::new(),
            new_profile_extra_exes: Vec::new(),
            new_profile_scope_mode: 0,
            rename_scope_mode: 0,
            show_typing_popup: false,
            typing_popup_anchor: Pos2::ZERO,
            show_alttab_popup: false,
            alttab_popup_anchor: Pos2::ZERO,
            modal_focus_cancel: false,
            crosshair_multi_mode: false,
            new_profile_undo: Vec::new(),
            rename_profile_undo: Vec::new(),
            typing_dropdown_open: false,
            rename_rule_modal: None,
            guide_flash_section: None,
            show_new_profile_modal: false,
            show_regex_help_modal: false,
            always_on_top: false,
            mini_mode: false,
            mini_saved_size: None,
            mini_tab_clicker: false,
            show_keymap_modal: false,
            keymap_show_numpad: false,
            keymap_show_mouse: true,
            keymap_last_nav: (SurfaceTab::Macro, MacroSubTab::List, String::new()),
            extra_exe_draft: String::new(),
            running_exes_cache: Vec::new(),
            show_running_exes_picker: false,
            regex_cursor_range: None,
            regex_pending_cursor: None,
            logo_texture,
        }
    }

    pub(super) fn t(&self) -> &'static Strings {
        i18n::tr(self.settings.language)
    }

    fn start_update_download(&mut self, version: String, exe_url: String) {
        if self.update_downloading {
            return;
        }
        self.update_downloading = true;
        self.show_update_modal = true;
        self.update_modal_version = version;
        self.update_downloaded_path = None;
        self.update_cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut p) = self.update_progress.lock() {
            *p = (0.05, "準備下載更新...".to_string());
        }
        let slot = Arc::clone(&self.update_apply_rx);
        let prog = Arc::clone(&self.update_progress);
        let cancel = Arc::clone(&self.update_cancel);
        std::thread::spawn(move || {
            let res = engine::download_update_binary(&exe_url, prog, cancel);
            if let Ok(mut g) = slot.lock() {
                *g = Some(res);
            }
        });
    }

    pub(super) fn trigger_update_check(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_check_manual = manual;
        let slot = Arc::clone(&self.update_rx);
        std::thread::spawn(move || {
            let res = engine::check_github_release_update();
            if let Ok(mut g) = slot.lock() {
                *g = Some(res);
            }
        });
    }

    pub(super) fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    pub(super) fn hint_icon(&self, ui: &mut egui::Ui, tip: &str) {
        if self.settings.show_hints {
            ui.add(
                egui::Label::new(RichText::new("ⓘ").size(12.0).color(self.pal.text_muted))
                    .selectable(false)
                    .sense(egui::Sense::hover()),
            )
            .on_hover_cursor(egui::CursorIcon::Default)
            .on_hover_text(tip);
        }
    }


    /// Hybrid split trigger control:
    /// - Left button: click to capture key; displays `🔗 <Keybind>` when linked (if sync enabled), else raw key.
    /// - Right `▼` button (only when `sync_trigger_with_keybinds` is ON & profile has key_bindings):
    ///   opens dropdown to link/unlink a Game Keybind or clear trigger.
    pub(super) fn ui_hybrid_rule_trigger(
        &mut self,
        ui: &mut egui::Ui,
        ridx: usize,
        id_prefix: &str,
        btn_h: f32,
    ) -> (bool, Option<CaptureTarget>) {
        let pal = self.pal;
        let t = self.t();
        let show_hints = self.settings.show_hints;
        let sync_on = self.settings.sync_trigger_with_keybinds;
        let is_cap = self.capture_target == Some(CaptureTarget::RuleTrigger(ridx));
        let mut changed = false;
        let mut cap_req: Option<CaptureTarget> = None;

        let trig_disp = self.profile.rules[ridx].trigger.display();
        let cur_tb = self.profile.rules[ridx].trigger_binding.clone();
        // Always show `🔗 <name>` when linked (even when the ▾ menu is hidden for shared profiles!)
        let show_linked = cur_tb.is_some();

        let btn_txt = if is_cap {
            t.btn_capturing.to_string()
        } else if let Some(ref bname) = cur_tb {
            format!("🔗 {}", bname)
        } else {
            trig_disp.clone()
        };

        let has_dropdown = sync_on && !self.profile.key_bindings.is_empty();
        // Force Left-to-Right layout so the `▾` arrow is ALWAYS on the right even inside right_to_left rows!
        ui.allocate_ui_with_layout(
            Vec2::new(if has_dropdown { 86.0 } else { 72.0 }, btn_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let left_rounding = if has_dropdown {
                Rounding { nw: 5.0, sw: 5.0, ne: 0.0, se: 0.0 }
            } else {
                Rounding::same(5.0)
            };
            let left_fg = if is_cap {
                pal.accent_fg()
            } else if show_linked {
                pal.accent
            } else {
                pal.text_main
            };

            let mut main_btn = egui::Button::new(RichText::new(btn_txt).size(12.0).color(left_fg))
                .rounding(left_rounding)
                .min_size(Vec2::new(if has_dropdown { 66.0 } else { 72.0 }, btn_h));
            if is_cap {
                main_btn = main_btn.fill(pal.accent).stroke(Stroke::new(1.0_f32, pal.accent));
            } else if show_linked {
                main_btn = main_btn
                    .fill(pal.accent.linear_multiply(0.14))
                    .stroke(Stroke::new(0.85_f32, pal.accent.linear_multiply(0.65)));
            }
            let mut main_resp = ui.add(main_btn);
            if show_linked {
                main_resp = main_resp.on_hint_hover(show_hints, format!("{} ({})", trig_disp, t.trig_follow_tip));
            }
            if main_resp.clicked() {
                if is_cap {
                    self.cancel_capture();
                } else {
                    cap_req = Some(CaptureTarget::RuleTrigger(ridx));
                }
            }

            if has_dropdown {
                let popup_id = ui.make_persistent_id((id_prefix, "kb_pop", ridx));
                let pop_open = ui.memory(|m| m.is_popup_open(popup_id));
                let arrow_resp = ui
                    .add(
                        egui::Button::new(
                            RichText::new("▾")
                                .size(11.0)
                                .color(if pop_open || show_linked { pal.accent } else { pal.text_muted }),
                        )
                        .rounding(Rounding { nw: 0.0, sw: 0.0, ne: 5.0, se: 5.0 })
                        .min_size(Vec2::new(20.0, btn_h)),
                    )
                    .on_hint_hover(show_hints, t.trig_follow_tip);

                if arrow_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }

                let bind_list: Vec<(String, KeyCombo)> = self
                    .profile
                    .key_bindings
                    .iter()
                    .map(|b| (b.name.clone(), b.combo.clone()))
                    .collect();

                egui::popup_below_widget(
                    ui,
                    popup_id,
                    &arrow_resp,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(140.0);
                        if ui
                            .selectable_label(cur_tb.is_none(), t.trig_follow_none)
                            .clicked()
                        {
                            self.push_undo_snapshot();
                            self.profile.rules[ridx].trigger_binding = None;
                            changed = true;
                        }
                        ui.separator();
                        for (bname, bcombo) in &bind_list {
                            let active = cur_tb.as_deref() == Some(bname.as_str());
                            let row_txt = format!("🔗 {}  ({})", bname, bcombo.display());
                            if ui.selectable_label(active, row_txt).clicked() {
                                self.push_undo_snapshot();
                                self.profile.rules[ridx].trigger_binding = Some(bname.clone());
                                self.profile.rules[ridx].trigger = bcombo.clone();
                                changed = true;
                            }
                        }
                    },
                );
            }
            },
        );

        (changed, cap_req)
    }

    pub(super) fn push_undo_snapshot(&mut self) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.profile.clone());
        self.redo_stack.clear();
    }

    pub(super) fn perform_undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            if self.redo_stack.len() >= 40 {
                self.redo_stack.remove(0);
            }
            self.redo_stack.push(self.profile.clone());
            self.profile = prev;
            if self.selected_rule_idx >= self.profile.rules.len() {
                self.selected_rule_idx = self.profile.rules.len().saturating_sub(1);
            }
            self.sel_steps.clear();
            self.sel_binds.clear();
            self.sel_macros.clear();
            self.sel_rule_items.clear();
            self.inspected_step_idx = None;
            self.sync_and_save();
            self.toast("已還原上一步");
        }
    }

    pub(super) fn perform_redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            if self.undo_stack.len() >= 40 {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(self.profile.clone());
            self.profile = next;
            if self.selected_rule_idx >= self.profile.rules.len() {
                self.selected_rule_idx = self.profile.rules.len().saturating_sub(1);
            }
            self.sel_steps.clear();
            self.sel_binds.clear();
            self.sel_macros.clear();
            self.sel_rule_items.clear();
            self.inspected_step_idx = None;
            self.sync_and_save();
            self.toast("已重做下一步");
        }
    }

    pub(super) fn push_clicker_undo(&mut self) {
        if self.clicker_undo.len() >= 40 {
            self.clicker_undo.remove(0);
        }
        self.clicker_undo.push(self.clicker.clone());
        self.clicker_redo.clear();
    }

    pub(super) fn perform_clicker_undo(&mut self) {
        if let Some(prev) = self.clicker_undo.pop() {
            self.clicker_redo.push(self.clicker.clone());
            self.clicker = prev;
            self.sel_points.clear();
            self.sync_clicker_and_save();
            self.toast("已還原連點設定");
        }
    }

    pub(super) fn perform_clicker_redo(&mut self) {
        if let Some(next) = self.clicker_redo.pop() {
            self.clicker_undo.push(self.clicker.clone());
            self.clicker = next;
            self.sel_points.clear();
            self.sync_clicker_and_save();
            self.toast("已重做連點設定");
        }
    }

    fn sel_mut(&mut self, target: ListTarget) -> &mut ListSel {
        match target {
            ListTarget::MacroList => &mut self.sel_macros,
            ListTarget::Keybinds => &mut self.sel_binds,
            ListTarget::RuleList => &mut self.sel_rule_items,
            ListTarget::Steps => &mut self.sel_steps,
            ListTarget::ClickPoints => &mut self.sel_points,
            ListTarget::ProfileHotkeys => &mut self.sel_hotkeys,
        }
    }

    /// Unified keyboard navigation for ALL 6 lists: ↑/↓ single-select, Shift+↑/↓ range-select, Ctrl+A (#10, #11)
    pub(super) fn handle_list_keyboard_nav(
        &mut self,
        ui: &egui::Ui,
        target: ListTarget,
        len: usize,
        default_active: bool,
    ) -> Option<usize> {
        let is_focused = self.nav_zone == NavZone::Content
            && (self.focused_list == Some(target)
                || (self.focused_list.is_none() && default_active));
        if !is_focused || ui.ctx().wants_keyboard_input() || self.capture_target.is_none().eq(&false) {
            return None;
        }
        let (up, down, shift, ctrl_a, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.modifiers.shift,
                i.modifiers.ctrl && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if esc {
            self.ctx_menu = None;
            return None;
        }
        if ctrl_a && len > 0 {
            self.sel_mut(target).select_all(len);
            return None;
        }
        if up {
            return self.sel_mut(target).move_arrow(-1, len, shift);
        }
        if down {
            return self.sel_mut(target).move_arrow(1, len, shift);
        }
        None
    }

    /// Unified full-row Left-Click (Single/Ctrl/Shift), Right-Click Context Menu, Clipped Marquee,
    /// and Empty-Space Clear shared by ALL 6 lists (#2, #3, #7, #10!).
    /// Returns `Some(clicked_idx)` when a row was left-clicked cleanly (not marquee/child button).
    pub(super) fn handle_list_pointer_interaction(
        &mut self,
        ui: &egui::Ui,
        target: ListTarget,
        scroll_id: egui::Id,
        scroll_rect: Rect,
        row_rects: &[(usize, Rect)],
        row_child_hit: &[bool],
        list_dragging: bool,
    ) -> Option<usize> {
        let mut left_clicked_row: Option<usize> = None;
        let (
            prim_pressed,
            prim_down,
            prim_released,
            sec_clicked,
            cur_pos,
            ctrl,
            shift,
        ) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.secondary_clicked(),
                i.pointer.interact_pos(),
                i.modifiers.ctrl,
                i.modifiers.shift,
            )
        });

        // Prevent click-through when a floating modal window or popup is on top of this list!
        let actively_dragging_this =
            list_dragging || (self.marquee_target == Some(target) && self.marquee_active);
        if !actively_dragging_this {
            if let Some(pos) = cur_pos {
                if ui.ctx().layer_id_at(pos) != Some(ui.layer_id()) {
                    return None;
                }
            }
        }

        // Auto-scroll list when row-dragging OR marquee-selecting near/past top or bottom edge
        if actively_dragging_this {
            if let Some(pos) = cur_pos {
                let edge = 32.0;
                let mut dy = 0.0_f32;
                if pos.y < scroll_rect.top() + edge {
                    dy = -((scroll_rect.top() + edge - pos.y).clamp(4.0, 48.0) * 0.45);
                } else if pos.y > scroll_rect.bottom() - edge {
                    dy = (pos.y - (scroll_rect.bottom() - edge)).clamp(4.0, 48.0) * 0.45;
                }
                if dy.abs() > 0.1 {
                    if let Some(mut st) = egui::scroll_area::State::load(ui.ctx(), scroll_id) {
                        let old_y = st.offset.y;
                        let new_y = (old_y + dy).max(0.0);
                        let actual_dy = new_y - old_y;
                        if actual_dy.abs() > 0.05 {
                            st.offset.y = new_y;
                            st.store(ui.ctx(), scroll_id);
                            if self.marquee_target == Some(target) {
                                if let Some(ref mut ms) = self.marquee_start {
                                    ms.y -= actual_dy;
                                }
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
        }

        // Right-click ANYWHERE on a row (or empty space in macro/step lists) opens the floating context menu (#2!)
        if sec_clicked && !list_dragging {
            if let Some(pos) = cur_pos {
                if scroll_rect.contains(pos) {
                    if let Some(&(idx, _)) = row_rects.iter().find(|(_, r)| r.contains(pos)) {
                        self.sel_mut(target).right_click(idx);
                        self.focused_list = Some(target);
                        self.ctx_menu = Some((target, pos));
                    } else if matches!(
                        target,
                        ListTarget::MacroList | ListTarget::RuleList | ListTarget::Steps
                    ) {
                        self.focused_list = Some(target);
                        self.ctx_menu = Some((target, pos));
                    }
                }
            }
        }

        // Ignore left-click if a floating context menu is currently open
        if self.ctx_menu.is_some() {
            return None;
        }

        if prim_pressed
            && !list_dragging
            && self.drag_mode == DragMode::None
            && ui.ctx().dragged_id().is_none()
        {
            if let Some(pos) = cur_pos {
                if scroll_rect.contains(pos) {
                    self.focused_list = Some(target);
                    self.marquee_target = Some(target);
                    self.marquee_start = Some(pos);
                    self.marquee_active = false;
                    self.marquee_base = if ctrl {
                        self.sel_mut(target).items.clone()
                    } else {
                        std::collections::HashSet::new()
                    };
                }
            }
        }

        if self.marquee_target == Some(target) {
            if prim_down && !list_dragging && ui.ctx().dragged_id().is_none() {
                if let (Some(start), Some(cur)) = (self.marquee_start, cur_pos) {
                    if start.distance(cur) > 6.0 {
                        self.marquee_active = true;
                        let clamped_start = scroll_rect.clamp(start);
                        let clamped_cur = scroll_rect.clamp(cur);
                        let mrect = Rect::from_two_pos(clamped_start, clamped_cur);
                        ui.painter_at(scroll_rect).rect(
                            mrect,
                            Rounding::same(3.0),
                            self.pal.accent.linear_multiply(0.18),
                            Stroke::new(1.3_f32, self.pal.accent),
                        );
                        let base = if ctrl {
                            self.marquee_base.clone()
                        } else {
                            std::collections::HashSet::new()
                        };
                        let sel = self.sel_mut(target);
                        sel.items = base;
                        let mut first = sel.anchor;
                        let mut last = sel.cursor;
                        for &(idx, rrect) in row_rects {
                            if mrect.intersects(rrect) {
                                sel.items.insert(idx);
                                if first.is_none() {
                                    first = Some(idx);
                                }
                                last = Some(idx);
                            }
                        }
                        sel.anchor = first;
                        sel.cursor = last;
                    }
                }
            }

            if prim_released {
                if !self.marquee_active && !list_dragging {
                    if let Some(pos) = cur_pos {
                        if scroll_rect.contains(pos) {
                            if let Some((vec_i, &(idx, _))) = row_rects
                                .iter()
                                .enumerate()
                                .find(|(_, (_, r))| r.contains(pos))
                            {
                                let child_used =
                                    row_child_hit.get(vec_i).copied().unwrap_or(false);
                                if !child_used {
                                    // Plain click ALWAYS single-selects ONLY this row (fixes #7!)
                                    self.sel_mut(target).click(idx, ctrl, shift);
                                    left_clicked_row = Some(idx);
                                }
                            } else if !ctrl {
                                // Clicked empty background space -> clear selection (#6, #10)
                                self.sel_mut(target).clear();
                            }
                        }
                    }
                }
                self.marquee_target = None;
                self.marquee_start = None;
                self.marquee_active = false;
                self.marquee_base.clear();
            }
        }

        left_clicked_row
    }

    /// Renders a clean floating right-click context menu for `target` without stealing row left-clicks (#2!)
    pub(super) fn render_floating_context_menu(
        &mut self,
        ctx: &egui::Context,
        target: ListTarget,
        build: impl FnOnce(&mut egui::Ui, &mut bool),
    ) {
        let Some((menu_target, pos)) = self.ctx_menu else {
            return;
        };
        if menu_target != target {
            return;
        }
        let pal = self.pal;
        let mut close = false;
        let screen = ctx.screen_rect();
        let clamped_pos = Pos2::new(
            pos.x.min((screen.right() - 185.0).max(screen.left() + 8.0)),
            pos.y.min((screen.bottom() - 210.0).max(screen.top() + 8.0)),
        );
        let area_resp = egui::Area::new(egui::Id::new(("floating_ctx_menu", target as u8)))
            .fixed_pos(clamped_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_card)
                    .stroke(Stroke::new(1.1_f32, pal.border))
                    .rounding(Rounding::same(6.0))
                    .shadow(egui::Shadow {
                        offset: Vec2::new(0.0, 4.0),
                        blur: 12.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(110),
                    })
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.set_min_width(146.0);
                        ui.style_mut().spacing.item_spacing.y = 3.0;
                        build(ui, &mut close);
                    });
            });

        // Close on click outside or Escape
        let clicked_outside = ctx.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .map_or(false, |p| !area_resp.response.rect.contains(p)))
        });
        if close || clicked_outside {
            self.ctx_menu = None;
        }
    }


    fn render_matching_help_drawer(&mut self, ui: &mut egui::Ui, is_regex_mode: bool, pal: &Palette) {
        let t = self.t();
        ui.add_space(6.0);
        egui::Frame::none()
            .fill(pal.bg_row)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .rounding(Rounding::same(6.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_max_width(360.0);
                ui.horizontal(|ui| {
                    let title = if is_regex_mode {
                        t.regex_help_title
                    } else {
                        t.std_help_title
                    };
                    ui.label(RichText::new(title).size(11.5).strong().color(pal.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            self.show_regex_help_modal = false;
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("inline_matching_help_scroll")
                    .max_height(175.0)
                    .show(ui, |ui| {
                        let row = |ui: &mut egui::Ui, code: &str, desc: &str| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(code)
                                        .size(11.0)
                                        .monospace()
                                        .strong()
                                        .color(pal.accent),
                                );
                                ui.label(RichText::new(desc).size(11.0).color(pal.text_main));
                            });
                        };
                        if is_regex_mode {
                            ui.label(RichText::new(t.regex_help_intro).size(11.0).color(pal.text_muted));
                            ui.add_space(4.0);
                            row(ui, ".", t.regex_desc_dot);
                            row(ui, "\\d / \\D", t.regex_desc_digit);
                            row(ui, "\\w / \\W", t.regex_desc_word);
                            row(ui, "[abc] / [^abc]", t.regex_desc_set);
                            row(ui, "* / + / ?", t.regex_desc_star);
                            row(ui, "^ / $", t.regex_desc_anchor);
                            row(ui, "(a|b)", t.regex_desc_alt);
                            ui.add_space(4.0);
                            for (pat, desc) in [
                                ("^(game|launcher)\\.exe$", t.regex_ex_exe),
                                ("^10000$", t.regex_ex_exact),
                            ] {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.small_button(RichText::new(pat).size(10.5).monospace()).clicked() {
                                        engine::clipboard_set_text(pat);
                                        self.toast(format!("{}{}", t.regex_copied_toast, pat));
                                    }
                                    ui.label(RichText::new(desc).size(10.5).color(pal.text_muted));
                                });
                            }
                        } else {
                            ui.label(RichText::new(t.std_help_intro).size(11.0).color(pal.text_main));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for pat in ["trgame*.exe", "!trgame_launcher.exe", "game_?.exe"] {
                                    if ui.small_button(RichText::new(pat).size(10.5).monospace()).clicked() {
                                        engine::clipboard_set_text(pat);
                                        self.toast(format!("{}{}", t.regex_copied_toast, pat));
                                    }
                                }
                            });
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(3.0);
                        ui.label(RichText::new(t.std_help_priority).size(10.5).color(pal.text_muted));
                    });
            });
    }

    fn current_target_exe_stem(&self) -> String {
        match &self.profile.scope {
            ScopeMode::Process {
                process_name,
                extra_processes,
                use_regex,
                ..
            } => {
                let p = process_name.trim();
                let is_single_exact = !*use_regex
                    && extra_processes.is_empty()
                    && !p.is_empty()
                    && !p.contains('*')
                    && !p.contains('?')
                    && !p.contains(',')
                    && !p.contains('!');
                if is_single_exact {
                    p.strip_suffix(".exe")
                        .or_else(|| p.strip_suffix(".EXE"))
                        .unwrap_or(p)
                        .to_string()
                } else {
                    self.profile.name.clone()
                }
            }
            ScopeMode::Global => {
                let raw = self.profile.saved_target_exe.trim();
                if raw.is_empty()
                    || raw.contains('*')
                    || raw.contains('?')
                    || raw.contains(',')
                    || raw.contains('!')
                    || raw.contains('\\')
                {
                    self.profile.name.clone()
                } else {
                    raw.strip_suffix(".exe")
                        .or_else(|| raw.strip_suffix(".EXE"))
                        .unwrap_or(raw)
                        .to_string()
                }
            }
        }
    }

    fn current_target_rule_tooltip(&self) -> String {
        match &self.profile.scope {
            ScopeMode::Global => self.t().status_global.to_string(),
            ScopeMode::Process {
                process_name,
                extra_processes,
                use_regex,
                ..
            } => {
                let p = process_name.trim();
                if p.is_empty() && extra_processes.is_empty() {
                    "—".to_string()
                } else if *use_regex {
                    format!("[Regex] {}", p)
                } else if extra_processes.is_empty() {
                    p.to_string()
                } else {
                    let mut all = Vec::with_capacity(1 + extra_processes.len());
                    if !p.is_empty() {
                        all.push(p.to_string());
                    }
                    for ex in extra_processes {
                        let t_ex = ex.trim();
                        if !t_ex.is_empty() {
                            all.push(t_ex.to_string());
                        }
                    }
                    all.join(", ")
                }
            }
        }
    }

    pub(super) fn sync_auto_switch_scopes(&self) {
        let scopes: Vec<(String, ScopeMode)> = self
            .profiles
            .iter()
            .map(|(f, p)| (f.clone(), p.scope.clone()))
            .collect();
        self.engine
            .update_auto_switch(self.settings.auto_switch_profile, scopes);
    }

    pub(super) fn reload_logo(&mut self, ctx: &egui::Context) {
        self.logo_texture =
            load_logo_texture(ctx, &self.settings.branding.custom_logo_path);
    }

    pub(super) fn sync_and_save(&mut self) {
        self.profile.game_guard.use_scancode = true;
        self.profile.sync_trigger_bindings();
        self.engine
            .update_profile(self.profile.clone(), self.active_file.clone());
        if let Some(entry) = self.profiles.iter_mut().find(|(f, _)| *f == self.active_file) {
            entry.1 = self.profile.clone();
        }
        self.sync_auto_switch_scopes();
        let _ = config::save_profile(&self.active_file, &self.profile);
    }

    pub(super) fn sync_clicker_and_save(&mut self) {
        self.engine.update_clicker(self.clicker.clone());
        let fname = if self.settings.active_clicker_file.is_empty() {
            "default.json".to_string()
        } else {
            self.settings.active_clicker_file.clone()
        };
        let path = config::clickers_dir().join(fname);
        let _ = config::save_clicker_preset(&path, &self.clicker);
    }

    fn switch_profile(&mut self, filename: &str) {
        if let Some((f, mut p)) = self.profiles.iter().find(|(f, _)| f == filename).cloned() {
            p.game_guard.use_scancode = true;
            p.sync_trigger_bindings();
            self.active_file = f.clone();
            self.profile = p;
            self.rename_draft = self.profile.name.clone();
            self.selected_rule_idx = 0;
            self.inspected_step_idx = None;
            self.sel_macros.clear();
            self.sel_binds.clear();
            self.sel_rule_items.clear();
            if !self.profile.rules.is_empty() {
                self.sel_rule_items.select_only(0);
            }
            self.sel_steps.clear();
            self.preview_playing = false;
            self.preview_pos_ms = 0.0;
            self.undo_stack.clear();
            self.redo_stack.clear();
            self.settings.active_profile_file = f.clone();
            config::save_settings(&self.settings);
            self.engine.update_profile(self.profile.clone(), f);
            crate::osd::show(format!("切換設定檔 → {}", self.profile.name), (178, 138, 252));
            self.toast(format!("→ {}", self.profile.name));
        }
    }

    fn open_profile_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(config::profiles_dir())
            .add_filter("YumeKey JSON", &["json"])
            .pick_file()
        {
            match config::read_profile_file(&path) {
                Ok(incoming) => {
                    let inc_exe = match &incoming.scope {
                        ScopeMode::Process { process_name, .. } if !process_name.is_empty() => {
                            process_name.as_str()
                        }
                        _ => incoming.saved_target_exe.as_str(),
                    };
                    if let Some((target_file, target_name)) =
                        self.find_duplicate_profile(&incoming.name, inc_exe, None)
                    {
                        self.pending_merge = Some(PendingMerge::ImportCollision {
                            incoming,
                            target_file,
                            target_name,
                        });
                    } else {
                        let has_overlap = !self.profile.key_bindings.is_empty()
                            && !incoming.key_bindings.is_empty()
                            && incoming.key_bindings.iter().any(|inc| {
                                self.profile.key_bindings.iter().any(|m| m.name == inc.name)
                            });
                        if has_overlap {
                            self.pending_merge = Some(PendingMerge::ImportKeyOverlap { incoming });
                        } else {
                            self.finalize_import(incoming, true);
                        }
                    }
                }
                Err(e) => self.toast(format!("匯入失敗: {}", e)),
            }
        }
    }

    fn finalize_import(&mut self, mut incoming: MacroProfile, keep_my_keybinds: bool) {
        if !self.profile.key_bindings.is_empty() && !incoming.key_bindings.is_empty() {
            incoming.key_bindings = config::merge_key_bindings(
                &self.profile.key_bindings,
                &incoming.key_bindings,
                keep_my_keybinds,
            );
        }
        if let Ok(fname) = config::save_imported_profile(&incoming) {
            self.profiles.push((fname.clone(), incoming));
            self.switch_profile(&fname);
            self.toast("已匯入並載入設定檔");
        }
    }

    pub(crate) fn export_macros_with_game_keys(&mut self, indices: &[usize]) {
        let mut selected_rules = Vec::new();
        let mut used_key_names = std::collections::BTreeSet::new();
        for &idx in indices {
            if let Some(rule) = self.profile.rules.get(idx) {
                selected_rules.push(rule.clone());
                for step in &rule.steps {
                    if let config::MacroAction::NamedTap { action_name, .. } = &step.action {
                        used_key_names.insert(action_name.clone());
                    }
                }
            }
        }
        if selected_rules.is_empty() {
            return;
        }
        let related_binds: Vec<config::KeyBinding> = self
            .profile
            .key_bindings
            .iter()
            .filter(|b| used_key_names.contains(&b.name))
            .cloned()
            .collect();
        let default_name = if selected_rules.len() == 1 {
            format!("{}.json", selected_rules[0].name)
        } else {
            format!("{}_{}macros.json", self.profile.name, selected_rules.len())
        };
        let export_profile = config::MacroProfile {
            name: if selected_rules.len() == 1 {
                selected_rules[0].name.clone()
            } else {
                format!("{} ({})", self.profile.name, selected_rules.len())
            },
            scope: self.profile.scope.clone(),
            saved_target_exe: self.profile.saved_target_exe.clone(),
            key_bindings: related_binds.clone(),
            rules: selected_rules.clone(),
            ..self.profile.clone()
        };
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("YumeKey JSON", &["json"])
            .save_file()
        {
            match serde_json::to_string_pretty(&export_profile) {
                Ok(json) => {
                    if let Err(e) = std::fs::write(&path, json) {
                        self.toast(format!("Export failed: {}", e));
                    } else {
                        self.toast(format!(
                            "Exported {} macro(s) + {} game key(s)",
                            selected_rules.len(),
                            related_binds.len()
                        ));
                    }
                }
                Err(e) => self.toast(format!("Export failed: {}", e)),
            }
        }
    }

    pub(crate) fn import_macros_with_game_keys(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(config::profiles_dir())
            .add_filter("YumeKey JSON", &["json"])
            .pick_file()
        {
            match config::read_profile_file(&path) {
                Ok(incoming) => {
                    let added_rules = incoming.rules.len();
                    if added_rules == 0 {
                        self.toast("No macros found in file");
                        return;
                    }
                    let mut added_keys = 0usize;
                    for kb in &incoming.key_bindings {
                        if !self.profile.key_bindings.iter().any(|m| m.name == kb.name) {
                            self.profile.key_bindings.push(kb.clone());
                            added_keys += 1;
                        }
                    }
                    for rule in incoming.rules {
                        self.profile.rules.push(rule);
                    }
                    self.sync_and_save();
                    self.toast(format!(
                        "Imported {} macro(s) + {} game key(s)",
                        added_rules, added_keys
                    ));
                }
                Err(e) => self.toast(format!("Import failed: {}", e)),
            }
        }
    }

    pub(super) fn copy_rules_to_clipboard(&mut self, idxs: &[usize]) {
        let mut rules = Vec::new();
        let mut used_keys = std::collections::BTreeSet::new();
        for &i in idxs {
            if let Some(r) = self.profile.rules.get(i) {
                rules.push(r.clone());
                for step in &r.steps {
                    if let config::MacroAction::NamedTap { action_name, .. } = &step.action {
                        used_keys.insert(action_name.clone());
                    }
                }
            }
        }
        self.rule_clipboard = rules;
        self.rule_clipboard_binds = self
            .profile
            .key_bindings
            .iter()
            .filter(|kb| used_keys.contains(&kb.name))
            .cloned()
            .collect();
    }

    pub(super) fn paste_rules_from_clipboard(&mut self, ins: usize) -> usize {
        if self.rule_clipboard.is_empty() {
            return 0;
        }
        let mut added_keys = 0usize;
        for kb in &self.rule_clipboard_binds {
            if !self.profile.key_bindings.iter().any(|m| m.name == kb.name) {
                self.profile.key_bindings.push(kb.clone());
                added_keys += 1;
            }
        }
        let count = self.rule_clipboard.len();
        let base_pos = ins.min(self.profile.rules.len());
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        for (off, mut c) in self.rule_clipboard.iter().cloned().enumerate() {
            c.id = format!("rule_p_{}_{}", ts, off);
            self.profile.rules.insert(base_pos + off, c);
        }
        if added_keys > 0 {
            self.toast(format!("Pasted {} macro(s) + {} game key(s)", count, added_keys));
        } else {
            self.toast(format!("Pasted {} macro(s)", count));
        }
        count
    }

    fn find_duplicate_profile(
        &self,
        name: &str,
        _exe: &str,
        exclude_file: Option<&str>,
    ) -> Option<(String, String)> {
        let name_t = name.trim();
        for (f, p) in &self.profiles {
            if exclude_file.map_or(false, |ex| ex == f) {
                continue;
            }
            if !name_t.is_empty() && p.name.eq_ignore_ascii_case(name_t) {
                return Some((f.clone(), p.name.clone()));
            }
        }
        None
    }

    fn attempt_rename_profile(&mut self) {
        let new_name = self.rename_draft.trim().to_string();
        if new_name.is_empty() {
            self.rename_draft = self.profile.name.clone();
            return;
        }
        let cur_exe = self.profile.saved_target_exe.clone();
        if let Some((target_file, target_name)) =
            self.find_duplicate_profile(&new_name, &cur_exe, Some(&self.active_file))
        {
            self.pending_merge = Some(PendingMerge::Rename {
                target_file,
                target_name,
            });
        } else {
            self.profile.name = new_name;
            self.sync_and_save();
            self.toast("已重新命名");
        }
    }

    pub(super) fn begin_capture(&mut self, target: CaptureTarget) {
        self.capture_target = Some(target);
        self.engine.start_capture();
    }

    pub(super) fn cancel_capture(&mut self) {
        self.capture_target = None;
        self.engine.cancel_capture();
    }

    pub(super) fn start_drag(&mut self, mode: DragMode) {
        let cooling = self
            .drag_cooldown_until
            .map_or(false, |until| Instant::now() < until);
        if self.drag_mode == DragMode::None && !cooling {
            let lmb_down = engine::is_left_mouse_down();
            if lmb_down {
                self.drag_mode = mode;
                self.drag_started_at = Some(Instant::now());
                self.drag_start_pos = engine::get_cursor_pos();
            }
        }
    }

    fn poll_async(&mut self, ctx: &egui::Context, master_on: bool) {
        if self.last_tray_master != Some(master_on) {
            TrayController::set_status(master_on);
            self.last_tray_master = Some(master_on);
        }

        if self.settings.theme == ThemeMode::Auto
            && self.last_auto_theme_check.elapsed() >= Duration::from_secs(3)
        {
            self.last_auto_theme_check = Instant::now();
            let now_light = engine::is_windows_light_theme();
            if now_light != self.last_win_light {
                self.last_win_light = now_light;
                self.apply_current_theme(ctx);
            }
        }

        if let Some((_, _, ts)) = self.flash_item {
            if ts.elapsed().as_secs_f32() > 1.6 {
                self.flash_item = None;
            }
        }

        // Poll async GitHub release update check result
        let upd_done = if let Ok(mut g) = self.update_rx.lock() {
            g.take()
        } else {
            None
        };
        if let Some(res) = upd_done {
            self.update_checking = false;
            let manual = self.update_check_manual;
            self.update_check_manual = false;
            match res {
                Ok(Some(info)) => {
                    // Prevent infinite silent-update restart loops (10-min cooldown OR same target tag already applied)
                    let update_log_path = config::app_data_dir().join("update.log");
                    let recently_updated = !manual
                        && (std::fs::metadata(&update_log_path)
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .map(|d| d < std::time::Duration::from_secs(600))
                            .unwrap_or(false)
                            || std::fs::read_to_string(&update_log_path)
                                .ok()
                                .and_then(|s| s.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.to_string()))
                                .map(|last| {
                                    last.contains("update applied")
                                        && last.contains(&format!("-> {})", info.version))
                                })
                                .unwrap_or(false));
                    if self.settings.auto_update_silent
                        && !self.update_downloading
                        && !recently_updated
                    {
                        self.available_update = Some(info.clone());
                        self.start_update_download(info.version, info.exe_url);
                    } else {
                        self.update_banner_dismissed = false;
                        self.available_update = Some(info);
                    }
                }
                Ok(None) => {
                    if manual {
                        self.toast(format!(
                            "{} (v{})",
                            self.t().update_up_to_date,
                            engine::CURRENT_VERSION
                        ));
                    }
                }
                Err(e) => {
                    if manual {
                        self.toast(e);
                    }
                }
            }
        }

        // Poll in-app background download result -> auto-relaunch or wait for user confirmation (#2)
        let apply_done = if let Ok(mut g) = self.update_apply_rx.lock() {
            g.take()
        } else {
            None
        };
        if let Some(res) = apply_done {
            self.update_downloading = false;
            match res {
                Ok(new_path) => {
                    if self.update_auto_relaunch {
                        config::save_settings(&self.settings);
                        let target_ver = self
                            .available_update
                            .as_ref()
                            .map(|u| u.version.as_str())
                            .unwrap_or("latest");
                        match engine::apply_downloaded_update(&new_path, true, target_ver) {
                            Ok(()) => std::process::exit(0),
                            Err(e) => {
                                self.show_update_modal = false;
                                self.toast(e);
                            }
                        }
                    } else {
                        self.update_downloaded_path = Some(new_path);
                    }
                }
                Err(e) => {
                    self.show_update_modal = false;
                    self.toast(e);
                }
            }
        }

        for cmd in TrayController::poll_commands() {
            match cmd {
                TrayCommand::Show => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::ToggleMaster => {
                    self.engine.set_master(!master_on);
                }
                TrayCommand::OpenSettings => {
                    self.tab = SurfaceTab::Settings;
                    self.settings_sub = SettingsSubTab::ThemeZoom;
                    if self.mini_mode {
                        self.mini_mode = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(480.0, 360.0)));
                        if let Some(sz) = self.mini_saved_size.take() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(sz));
                        }
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::Exit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    std::process::exit(0);
                }
            }
        }

        // Universal Space (toggle enabled on selected rows) & F2 (rename) keyboard shortcuts
        if !ctx.wants_keyboard_input() && self.capture_target.is_none() {
            let (space_pressed, f2_pressed) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::F2),
                )
            });
            if space_pressed {
                match self.focused_list {
                    Some(ListTarget::MacroList) | Some(ListTarget::RuleList) => {
                        let idxs = match self.focused_list {
                            Some(ListTarget::RuleList) => self.sel_mut(ListTarget::RuleList).sorted_indices(),
                            _ => self.sel_macros.sorted_indices(),
                        };
                        if !idxs.is_empty() {
                            self.push_undo_snapshot();
                            for idx in idxs {
                                if let Some(r) = self.profile.rules.get_mut(idx) {
                                    r.enabled = !r.enabled;
                                }
                            }
                            self.sync_and_save();
                        }
                    }
                    Some(ListTarget::ClickPoints) => {
                        let idxs = self.sel_points.sorted_indices();
                        if !idxs.is_empty() {
                            self.push_clicker_undo();
                            for idx in idxs {
                                if let Some(pt) = self.clicker.points.get_mut(idx) {
                                    pt.enabled = !pt.enabled;
                                }
                            }
                            self.sync_clicker_and_save();
                        }
                    }
                    _ => {}
                }
            }
            if f2_pressed {
                match self.focused_list {
                    Some(ListTarget::MacroList) => {
                        if let Some(i) = self.sel_macros.cursor {
                            if let Some(r) = self.profile.rules.get(i) {
                                self.rename_rule_modal = Some((i, r.name.clone()));
                            }
                        }
                    }
                    Some(ListTarget::RuleList) => {
                        if let Some(i) = self.sel_rule_items.cursor {
                            if let Some(r) = self.profile.rules.get(i) {
                                self.rename_rule_modal = Some((i, r.name.clone()));
                            }
                        }
                    }
                    _ => match self.tab {
                        SurfaceTab::Macro => {
                            self.rename_draft = self.profile.name.clone();
                            self.rename_scope_mode = match &self.profile.scope {
                                ScopeMode::Process { use_regex: true, .. } => 2,
                                ScopeMode::Process { extra_processes, .. }
                                    if !extra_processes.is_empty() =>
                                {
                                    1
                                }
                                _ => 0,
                            };
                            self.crosshair_multi_mode = self.rename_scope_mode == 1;
                            self.extra_exe_draft.clear();
                            self.rename_profile_undo.clear();
                            self.regex_cursor_range = None;
                            self.regex_pending_cursor = None;
                            self.show_running_exes_picker = false;
                            self.show_rename_modal = true;
                        }
                        SurfaceTab::Clicker => {
                            let stem = self
                                .settings
                                .active_clicker_file
                                .strip_suffix(".json")
                                .unwrap_or(&self.settings.active_clicker_file)
                                .to_string();
                            self.clicker_rename_draft = stem;
                            self.show_clicker_rename_modal = true;
                        }
                        _ => {}
                    },
                }
            }
        }

        {
            let m = self.engine.get_last_profile_map();
            if m != self.settings.last_profile_for_proc {
                self.settings.last_profile_for_proc = m;
                config::save_settings(&self.settings);
            }
        }
        if let Some((target_file, is_auto)) = self.engine.take_profile_switch_with_source() {
            let prev = self.active_file.clone();
            self.switch_profile(&target_file);
            if is_auto && target_file != prev {
                crate::osd::show(&format!("Auto → {}", self.profile.name), (168, 128, 255));
            }
        }

        if let Some(rec_steps) = self.engine.take_completed_recording() {
            self.push_undo_snapshot();
            let mut n = 1usize;
            while self
                .profile
                .rules
                .iter()
                .any(|r| r.name == format!("錄影巨集 {}", n))
            {
                n += 1;
            }
            let count = rec_steps.len();
            self.profile.rules.push(MacroRule {
                id: format!("rec_{}_{}", n, self.profile.rules.len() + 1),
                name: format!("錄影巨集 {}", n),
                note: format!("錄製 {} 步", count),
                enabled: true,
                trigger: KeyCombo::unbound(),
                trigger_binding: None,
                trigger_mode: TriggerMode::Once,
                passthrough_trigger: false,
                interval: DelayMode::Fixed { ms: 0 },
                steps: rec_steps,
            });
            let idx = self.profile.rules.len() - 1;
            self.selected_rule_idx = idx;
            self.sel_rule_items.select_only(idx);
            self.inspected_step_idx = None;
            self.sel_steps.clear();
            self.tab = SurfaceTab::Macro;
            self.macro_sub = MacroSubTab::Editor;
            self.trigger_item_highlight(ListTarget::RuleList, idx);
            self.sync_and_save();
            self.toast(format!("已建立 錄影巨集 {}（{} 步）", n, count));
        }

        if let Some(combo) = self.engine.take_captured() {
            if let Some(target) = self.capture_target.take() {
                self.apply_captured_combo(target, combo);
            }
        }

        if self.drag_mode != DragMode::None {
            let (x, y) = engine::get_cursor_pos();
            let (proc_name, title, cx, cy) = engine::window_and_client_at_point(x, y);
            let moved_dist = (x - self.drag_start_pos.0).abs() + (y - self.drag_start_pos.1).abs();
            let held_ms = self
                .drag_started_at
                .map(|t| t.elapsed().as_millis())
                .unwrap_or(0);

            self.drag_preview = match self.drag_mode {
                DragMode::ClickPointNew
                | DragMode::ClickPointRepick(_)
                | DragMode::MacroStepPos(_, _) => {
                    if proc_name.is_empty() {
                        format!("螢幕 ({}, {})", x, y)
                    } else {
                        format!("程式 ({}, {}) [{}]", cx, cy, proc_name)
                    }
                }
                DragMode::TargetWindow => {
                    if proc_name.is_empty() {
                        "拖到目標視窗上鬆開...".to_string()
                    } else {
                        format!("目標: {}", proc_name)
                    }
                }
                DragMode::None => String::new(),
            };

            let lmb_still_down = engine::is_left_mouse_down();

            if !lmb_still_down && held_ms >= 80 {
                if moved_dist >= 6 {
                    match self.drag_mode {
                        DragMode::ClickPointNew => {
                            self.push_clicker_undo();
                            let ins = insert_index_for(
                                &self.sel_points.items,
                                self.sel_points.cursor,
                                self.clicker.points.len(),
                            );
                            let idx_lbl = self.clicker.points.len() + 1;
                            let def_win = self.clicker.default_window_coord;
                            self.clicker.points.insert(
                                ins,
                                ClickPoint {
                                    enabled: true,
                                    x,
                                    y,
                                    client_x: cx,
                                    client_y: cy,
                                    use_window_coord: def_win,
                                    button: MouseButton::Left,
                                    double_click: false,
                                    note: format!("P{}", idx_lbl),
                                    delay_ms: 50,
                                    target_exe: proc_name.clone(),
                                    target_title: title.clone(),
                                },
                            );
                            self.sel_points.select_only(ins);
                            self.trigger_item_highlight(ListTarget::ClickPoints, ins);
                            self.sync_clicker_and_save();
                            self.toast(format!("已新增 P{} ({}, {}) {}", idx_lbl, cx, cy, proc_name));
                        }
                        DragMode::ClickPointRepick(i) => {
                            self.push_clicker_undo();
                            if let Some(pt) = self.clicker.points.get_mut(i) {
                                pt.x = x;
                                pt.y = y;
                                pt.client_x = cx;
                                pt.client_y = cy;
                                pt.target_exe = proc_name.clone();
                                pt.target_title = title.clone();
                                self.sync_clicker_and_save();
                                self.toast(format!("已更新 #{} → {}", i + 1, proc_name));
                            }
                        }
                        DragMode::TargetWindow => {
                            if !proc_name.is_empty() {
                                let stem = proc_name
                                    .strip_suffix(".exe")
                                    .or_else(|| proc_name.strip_suffix(".EXE"))
                                    .unwrap_or(&proc_name)
                                    .to_string();
                                if self.show_new_profile_modal {
                                    self.new_profile_undo.push((
                                        self.new_profile_name.clone(),
                                        self.new_profile_exe.clone(),
                                        self.new_profile_extra_exes.clone(),
                                        self.new_profile_scope_mode,
                                    ));
                                    if self.new_profile_scope_mode == 2 {
                                        // Regex: insert escaped .exe name at current cursor position (never window title)
                                        let new_pos = insert_regex_exe_at_cursor(
                                            &mut self.new_profile_exe,
                                            self.regex_cursor_range,
                                            &proc_name,
                                        );
                                        self.regex_cursor_range = Some((new_pos, new_pos));
                                        self.regex_pending_cursor = Some(new_pos);
                                        if self.new_profile_name.trim().is_empty() {
                                            self.new_profile_name = stem.clone();
                                        }
                                        self.toast(format!("Regex + {}", proc_name));
                                    } else {
                                        // Standard: unified selected list (Single replaces with latest, Multi appends)
                                        self.new_profile_scope_mode =
                                            if self.crosshair_multi_mode { 1 } else { 0 };
                                        add_exe_to_list(
                                            &mut self.new_profile_extra_exes,
                                            &proc_name,
                                            self.crosshair_multi_mode,
                                        );
                                        if self.new_profile_name.trim().is_empty() {
                                            self.new_profile_name = stem.clone();
                                        }
                                        self.toast(if self.crosshair_multi_mode {
                                            format!("+ {}", proc_name)
                                        } else {
                                            format!("→ {}", proc_name)
                                        });
                                    }
                                } else if self.show_rename_modal {
                                    self.rename_profile_undo.push((
                                        self.rename_draft.clone(),
                                        self.profile.saved_target_exe.clone(),
                                        self.profile.scope.clone(),
                                        self.rename_scope_mode,
                                    ));
                                    if self.rename_scope_mode == 2 {
                                        // Regex: insert escaped .exe name at current cursor position (never window title)
                                        let new_pos = insert_regex_exe_at_cursor(
                                            &mut self.profile.saved_target_exe,
                                            self.regex_cursor_range,
                                            &proc_name,
                                        );
                                        self.regex_cursor_range = Some((new_pos, new_pos));
                                        self.regex_pending_cursor = Some(new_pos);
                                        self.profile.scope = ScopeMode::Process {
                                            process_name: self.profile.saved_target_exe.clone(),
                                            window_title: String::new(),
                                            extra_processes: Vec::new(),
                                            use_regex: true,
                                        };
                                        self.sync_and_save();
                                        self.toast(format!("Regex + {}", proc_name));
                                    } else {
                                        // Standard: unified selected list (Single replaces with latest, Multi appends)
                                        self.rename_scope_mode =
                                            if self.crosshair_multi_mode { 1 } else { 0 };
                                        let mut list = scope_to_exe_list(
                                            &self.profile.scope,
                                            &self.profile.saved_target_exe,
                                        );
                                        add_exe_to_list(
                                            &mut list,
                                            &proc_name,
                                            self.crosshair_multi_mode,
                                        );
                                        apply_exe_list_to_profile(&mut self.profile, &list);
                                        if self.rename_draft.trim().is_empty() {
                                            self.rename_draft = stem.clone();
                                        }
                                        self.sync_and_save();
                                        self.toast(if self.crosshair_multi_mode {
                                            format!("+ {}", proc_name)
                                        } else {
                                            format!("→ {}", proc_name)
                                        });
                                    }
                                } else {
                                    self.profile.saved_target_exe = proc_name.clone();
                                    let (prev_extra, prev_re) = match &self.profile.scope {
                                        ScopeMode::Process {
                                            extra_processes,
                                            use_regex,
                                            ..
                                        } => (extra_processes.clone(), *use_regex),
                                        ScopeMode::Global => (Vec::new(), false),
                                    };
                                    self.profile.scope = ScopeMode::Process {
                                        process_name: proc_name.clone(),
                                        window_title: title.clone(),
                                        extra_processes: prev_extra,
                                        use_regex: prev_re,
                                    };
                                    self.sync_and_save();
                                    self.toast(format!("→ {}", stem));
                                }
                            }
                        }
                        DragMode::MacroStepPos(ridx, sidx) => {
                            self.push_undo_snapshot();
                            if let Some(rule) = self.profile.rules.get_mut(ridx) {
                                if let Some(step) = rule.steps.get_mut(sidx) {
                                    if let MacroAction::MouseMoveAbs {
                                        x: sx,
                                        y: sy,
                                        client_x: scx,
                                        client_y: scy,
                                        target_exe,
                                        ..
                                    } = &mut step.action
                                    {
                                        *sx = x;
                                        *sy = y;
                                        *scx = cx;
                                        *scy = cy;
                                        *target_exe = proc_name.clone();
                                        self.sync_and_save();
                                        self.toast(format!(
                                            "步驟座標 → ({}, {}) {}",
                                            x, y, proc_name
                                        ));
                                    }
                                }
                            }
                        }
                        DragMode::None => {}
                    }
                }
                self.drag_mode = DragMode::None;
                self.drag_started_at = None;
                self.drag_cooldown_until = Some(Instant::now() + Duration::from_millis(300));
                self.drag_preview.clear();
                ctx.set_cursor_icon(egui::CursorIcon::Default);
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }
    }

    fn apply_captured_combo(&mut self, target: CaptureTarget, combo: KeyCombo) {
        match target {
            CaptureTarget::ToggleHotkey => self.profile.toggle_hotkey = combo,
            CaptureTarget::EnableHotkey => self.profile.enable_hotkey = combo,
            CaptureTarget::DisableHotkey => self.profile.disable_hotkey = combo,
            CaptureTarget::PauseHotkey => self.profile.pause_hotkey = combo,
            CaptureTarget::RecordHotkey => self.profile.record_hotkey = combo,
            CaptureTarget::ClickerHotkey => {
                self.clicker.hotkey = combo;
                self.sync_clicker_and_save();
                return;
            }
            CaptureTarget::ProfileHotkeyIdx(i) => {
                if let Some(ph) = self.settings.profile_hotkeys.get_mut(i) {
                    ph.combo = combo;
                    config::save_settings(&self.settings);
                    self.engine
                        .update_profile_hotkeys(self.settings.profile_hotkeys.clone());
                }
                return;
            }
            CaptureTarget::BindingKey(idx) => {
                self.push_undo_snapshot();
                if let Some(b) = self.profile.key_bindings.get_mut(idx) {
                    b.combo = combo;
                }
            }
            CaptureTarget::RuleTrigger(idx) => {
                self.push_undo_snapshot();
                let matched_bind = if self.settings.sync_trigger_with_keybinds {
                    self.profile
                        .key_bindings
                        .iter()
                        .find(|b| b.combo == combo)
                        .map(|b| b.name.clone())
                } else {
                    None
                };
                if let Some(rule) = self.profile.rules.get_mut(idx) {
                    rule.trigger = combo;
                    rule.trigger_binding = matched_bind;
                }
            }
            CaptureTarget::StepCombo(ridx, sidx) => {
                self.push_undo_snapshot();
                if let Some(rule) = self.profile.rules.get_mut(ridx) {
                    if let Some(step) = rule.steps.get_mut(sidx) {
                        match &mut step.action {
                            MacroAction::KeyTap {
                                combo: c,
                                press_mode,
                                ..
                            } => {
                                if combo.key.is_scroll() {
                                    *press_mode = PressMode::Tap;
                                }
                                *c = combo;
                            }
                            MacroAction::KeyDown { combo: c }
                            | MacroAction::KeyUp { combo: c } => *c = combo,
                            _ => {}
                        }
                    }
                }
            }
        }
        self.sync_and_save();
    }

    /// Returns `true` if clicked (so parent row click handler knows an inner button handled it).
    pub(super) fn capture_button(
        &mut self,
        ui: &mut egui::Ui,
        target: CaptureTarget,
        display_text: String,
    ) -> bool {
        let t = self.t();
        let active = self.capture_target.as_ref() == Some(&target);
        let mut clicked = false;
        if active {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Button::new(RichText::new(t.btn_capturing).color(self.pal.accent_fg()))
                        .fill(self.pal.accent)
                        .rounding(Rounding::same(6.0)),
                );
                let cancel_resp = ui.small_button(t.btn_cancel);
                self.engine.set_capture_cancel_hovered(cancel_resp.hovered());
                if cancel_resp.clicked() {
                    self.cancel_capture();
                    clicked = true;
                }
            });
        } else if ui
            .add(
                egui::Button::new(RichText::new(display_text).color(self.pal.text_main))
                    .fill(self.pal.bg_row)
                    .stroke(Stroke::new(1.0_f32, self.pal.border))
                    .rounding(Rounding::same(6.0)),
            )
            .clicked()
        {
            self.begin_capture(target);
            clicked = true;
        }
        clicked
    }

    fn any_list_dragging(&self) -> bool {
        self.macro_drag_src.is_some()
            || self.bind_drag_src.is_some()
            || self.rule_list_drag_src.is_some()
            || self.step_drag_src.is_some()
            || self.point_drag_src.is_some()
            || self.hotkey_drag_src.is_some()
    }
}

impl eframe::App for YumeKeyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Minimize on the very FIRST frame, while eframe's window is still hidden, so it is
        // shown directly in the taskbar instead of flashing on screen and then minimizing.
        static STARTUP_MIN_SENT: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if self.settings.start_minimized
            && !STARTUP_MIN_SENT.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if !self.hwnd_registered {
            let hwnd = engine::find_own_main_hwnd();
            if hwnd != 0 {
                engine::apply_rounded_corners(hwnd);
                TrayController::register_main_hwnd(hwnd);
                self.main_hwnd = hwnd;
                self.hwnd_registered = true;
            }
        }

        if self.hwnd_registered && !self.startup_window_applied && !self.settings.start_minimized {
            self.startup_window_applied = true;
            // Apply the EXACT same optimal window size as clicking [最佳視窗]
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(optimal_inner_size()));
        }

        handle_frameless_resize(ctx);

        // Flush debounced note edits after 300ms of inactivity so typing long notes stays silky smooth
        if let Some(dirty_at) = self.note_save_dirty_at {
            if dirty_at.elapsed() >= Duration::from_millis(300) {
                self.note_save_dirty_at = None;
                self.sync_and_save();
            }
        }

        // Global Undo / Redo shortcuts (Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z)
        if !ctx.wants_keyboard_input() && self.capture_target.is_none() {
            let (do_undo, do_redo) = ctx.input(|i| {
                let z = i.modifiers.ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
                let y = (i.modifiers.ctrl && i.key_pressed(egui::Key::Y))
                    || (i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z));
                (z, y)
            });
            if do_undo {
                if self.tab == SurfaceTab::Clicker {
                    self.perform_clicker_undo();
                } else {
                    self.perform_undo();
                }
            } else if do_redo {
                if self.tab == SurfaceTab::Clicker {
                    self.perform_clicker_redo();
                } else {
                    self.perform_redo();
                }
            }
        }

        let (master_on, paused, typing, recording, rec_len, clicker_on, target_ok) =
            if let Ok(s) = self.engine.state.lock() {
                (
                    s.master_enabled,
                    s.paused,
                    s.is_typing_now(),
                    s.recording,
                    s.record_buffer.len(),
                    s.clicker_running,
                    s.target_matched,
                )
            } else {
                (true, false, false, false, 0, false, true)
            };

        self.poll_async(ctx, master_on);
        let repaint_ms = if self.capture_target.is_some() { 12 } else { 40 };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));

        // Basic Window Keyboard Navigation (Tab / Shift+Tab / Left / Right / Enter / Esc)
        // Active only when not typing in a text box, not capturing a key, and no modal is open.
        let any_modal = self.show_update_modal
            || self.show_rename_modal
            || self.show_delete_profile_modal
            || self.pending_merge.is_some()
            || self.show_clicker_rename_modal
            || self.show_new_clicker_modal
            || self.show_delete_clicker_modal
            || self.show_consolidate_modal
            || self.rename_rule_modal.is_some()
            || self.show_new_profile_modal
            || self.show_regex_help_modal
            || self.confirm_delete_macros.is_some()
            || self.step_comment_target.is_some();
        if !any_modal && self.capture_target.is_none() && !ctx.wants_keyboard_input() && !ctx.memory(|m| m.any_popup_open()) {
            let (tab_next, tab_prev, nav_up, nav_down, nav_left, nav_right, nav_enter, nav_esc) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Tab) && !i.modifiers.shift && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::Tab) && i.modifiers.shift && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::ArrowUp) && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::ArrowDown) && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::ArrowLeft) && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::ArrowRight) && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::Enter) && !i.modifiers.ctrl && !i.modifiers.alt,
                    i.key_pressed(egui::Key::Escape),
                )
            });

            if tab_next || tab_prev {
                let dir: isize = if tab_next { 1 } else { -1 };
                match self.tab {
                    SurfaceTab::Macro => {
                        let subs = [
                            MacroSubTab::List,
                            MacroSubTab::Keybinds,
                            MacroSubTab::Editor,
                        ];
                        let cur = subs.iter().position(|s| *s == self.macro_sub).unwrap_or(0) as isize;
                        let nxt = (cur + dir).rem_euclid(subs.len() as isize) as usize;
                        self.macro_sub = subs[nxt];
                        self.nav_zone = NavZone::Sidebar;
                    }
                    SurfaceTab::Settings => {
                        let subs = [
                            SettingsSubTab::ThemeZoom,
                            SettingsSubTab::SystemStartup,
                            SettingsSubTab::Hotkeys,
                            SettingsSubTab::Guide,
                            SettingsSubTab::About,
                        ];
                        let cur = subs.iter().position(|s| *s == self.settings_sub).unwrap_or(0) as isize;
                        let nxt = (cur + dir).rem_euclid(subs.len() as isize) as usize;
                        self.settings_sub = subs[nxt];
                        self.nav_zone = NavZone::Sidebar;
                    }
                    _ => {}
                }
            } else {
                match self.nav_zone {
                    NavZone::TopBar => {
                        if nav_left || nav_right {
                            let mut top_tabs = vec![SurfaceTab::Macro, SurfaceTab::Clicker, SurfaceTab::Notes];
                            if self.settings.show_guard_tab {
                                top_tabs.push(SurfaceTab::Guard);
                            }
                            if let Some(cur) = top_tabs.iter().position(|t| *t == self.tab) {
                                let dir: isize = if nav_right { 1 } else { -1 };
                                let nxt = (cur as isize + dir).rem_euclid(top_tabs.len() as isize) as usize;
                                self.tab = top_tabs[nxt];
                            }
                        } else if nav_down || nav_enter {
                            if self.tab == SurfaceTab::Macro || self.tab == SurfaceTab::Settings {
                                self.nav_zone = NavZone::Sidebar;
                            } else {
                                self.nav_zone = NavZone::Content;
                            }
                        }
                    }
                    NavZone::Sidebar => {
                        if nav_up || nav_down {
                            let dir: isize = if nav_down { 1 } else { -1 };
                            match self.tab {
                                SurfaceTab::Macro => {
                                    let subs = [
                                        MacroSubTab::List,
                                        MacroSubTab::Keybinds,
                                        MacroSubTab::Editor,
                                    ];
                                    let cur = subs.iter().position(|s| *s == self.macro_sub).unwrap_or(0) as isize;
                                    if nav_up && cur == 0 {
                                        self.nav_zone = NavZone::TopBar;
                                    } else {
                                        let nxt = (cur + dir).clamp(0, subs.len() as isize - 1) as usize;
                                        self.macro_sub = subs[nxt];
                                    }
                                }
                                SurfaceTab::Settings => {
                                    let subs = [
                                        SettingsSubTab::ThemeZoom,
                                        SettingsSubTab::SystemStartup,
                                        SettingsSubTab::Hotkeys,
                                        SettingsSubTab::Guide,
                                        SettingsSubTab::About,
                                    ];
                                    let cur = subs.iter().position(|s| *s == self.settings_sub).unwrap_or(0) as isize;
                                    if nav_up && cur == 0 {
                                        self.nav_zone = NavZone::TopBar;
                                    } else {
                                        let nxt = (cur + dir).clamp(0, subs.len() as isize - 1) as usize;
                                        self.settings_sub = subs[nxt];
                                    }
                                }
                                _ => {
                                    self.nav_zone = NavZone::Content;
                                }
                            }
                        } else if nav_left {
                            self.nav_zone = NavZone::TopBar;
                        } else if nav_right || nav_enter {
                            self.nav_zone = NavZone::Content;
                            if self.tab == SurfaceTab::Macro {
                                match self.macro_sub {
                                    MacroSubTab::List => self.focused_list = Some(ListTarget::MacroList),
                                    MacroSubTab::Keybinds => self.focused_list = Some(ListTarget::Keybinds),
                                    MacroSubTab::Editor => {
                                        self.focused_list = Some(ListTarget::RuleList);
                                        if self.sel_rule_items.is_empty() && !self.profile.rules.is_empty() {
                                            let idx = self.selected_rule_idx.min(self.profile.rules.len() - 1);
                                            self.sel_rule_items.select_only(idx);
                                        }
                                    }
                                }
                            }
                        } else if nav_esc {
                            if self.tab == SurfaceTab::Settings {
                                self.tab = SurfaceTab::Macro;
                            } else {
                                self.nav_zone = NavZone::TopBar;
                            }
                        }
                    }
                    NavZone::Content => {
                        if self.tab == SurfaceTab::Macro && self.macro_sub == MacroSubTab::Editor {
                            let in_steps = self.focused_list == Some(ListTarget::Steps);
                            if nav_left {
                                if in_steps {
                                    self.focused_list = Some(ListTarget::RuleList);
                                    if self.sel_rule_items.is_empty() && !self.profile.rules.is_empty() {
                                        let idx = self.selected_rule_idx.min(self.profile.rules.len() - 1);
                                        self.sel_rule_items.select_only(idx);
                                    }
                                } else {
                                    self.nav_zone = NavZone::Sidebar;
                                }
                            } else if nav_right || (nav_enter && !in_steps) {
                                if !in_steps {
                                    let step_len = self
                                        .profile
                                        .rules
                                        .get(self.selected_rule_idx)
                                        .map(|r| r.steps.len())
                                        .unwrap_or(0);
                                    if step_len > 0 {
                                        self.focused_list = Some(ListTarget::Steps);
                                        if self.sel_steps.is_empty() {
                                            self.sel_steps.select_only(0);
                                        }
                                    }
                                }
                            } else if nav_esc {
                                if in_steps && self.sel_steps.len() <= 1 {
                                    self.focused_list = Some(ListTarget::RuleList);
                                } else if !in_steps {
                                    self.nav_zone = NavZone::Sidebar;
                                }
                            }
                        } else if nav_left {
                            if self.tab == SurfaceTab::Macro || self.tab == SurfaceTab::Settings {
                                self.nav_zone = NavZone::Sidebar;
                            } else {
                                self.nav_zone = NavZone::TopBar;
                            }
                        } else if nav_enter {
                            if self.tab == SurfaceTab::Macro
                                && self.macro_sub == MacroSubTab::List
                                && !self.profile.rules.is_empty()
                            {
                                let idx = self.sel_macros.cursor.unwrap_or(self.selected_rule_idx).min(self.profile.rules.len() - 1);
                                self.selected_rule_idx = idx;
                                self.sel_rule_items.select_only(idx);
                                self.macro_sub = MacroSubTab::Editor;
                                self.focused_list = Some(ListTarget::Steps);
                            }
                        } else if nav_esc {
                            if self.tab == SurfaceTab::Settings {
                                self.tab = SurfaceTab::Macro;
                                self.nav_zone = NavZone::Sidebar;
                            } else if self.tab == SurfaceTab::Macro && self.macro_sub != MacroSubTab::List {
                                self.nav_zone = NavZone::Sidebar;
                            }
                        }
                    }
                }
            }
        }

        let t = self.t();
        let pal = self.pal;
        let settings_anim = ctx.animate_bool(
            egui::Id::new("settings_open_anim"),
            self.tab == SurfaceTab::Settings,
        );

        // Integrated Frameless Custom Title Bar
        egui::TopBottomPanel::top("custom_titlebar")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_bar)
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                    .stroke(Stroke::new(1.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                let tb_bg = ui.interact(
                    ui.max_rect(),
                    ui.id().with("tb_bg_drag"),
                    egui::Sense::click_and_drag(),
                );
                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if tb_bg.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                } else if tb_bg.drag_started() {
                    if self.main_hwnd != 0 {
                        engine::begin_native_titlebar_drag(self.main_hwnd);
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }

                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_texture {
                        let is_set = self.tab == SurfaceTab::Settings;
                        let popup_id = ui.make_persistent_id("logo_dropdown_menu");
                        let (slot_rect, logo_resp) =
                            ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                        let hover_t = ui
                            .ctx()
                            .animate_bool(egui::Id::new("logo_hover_zoom"), logo_resp.hovered());
                        let icon_sz = 23.0 + 3.5 * hover_t;
                        let icon_rect =
                            Rect::from_center_size(slot_rect.center(), Vec2::splat(icon_sz));
                        if is_set || hover_t > 0.01 {
                            ui.painter().rect(
                                slot_rect,
                                Rounding::same(8.0),
                                pal.accent.linear_multiply(if is_set {
                                    0.24
                                } else {
                                    0.12 * hover_t
                                }),
                                Stroke::new(
                                    if is_set { 1.6_f32 } else { 1.0_f32 },
                                    pal.accent
                                        .linear_multiply(if is_set { 1.0 } else { hover_t }),
                                ),
                            );
                        }
                        egui::Image::new((tex.id(), Vec2::splat(icon_sz))).paint_at(ui, icon_rect);

                        if logo_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(popup_id));
                        }

                        egui::popup_below_widget(
                            ui,
                            popup_id,
                            &logo_resp,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(148.0);
                                let menu_item = |ui: &mut egui::Ui, lbl: &str| {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(150.0, 26.0),
                                        egui::Sense::click(),
                                    );
                                    if ui.is_rect_visible(rect) {
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                Rounding::same(5.0),
                                                pal.accent.linear_multiply(0.24),
                                            );
                                        }
                                        ui.painter().text(
                                            Pos2::new(rect.left() + 8.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            lbl,
                                            egui::FontId::proportional(12.0),
                                            if resp.hovered() {
                                                pal.accent
                                            } else {
                                                pal.text_main
                                            },
                                        );
                                    }
                                    resp
                                };
                                let set_lbl = if is_set {
                                    t.menu_back_home
                                } else {
                                    t.nav_settings
                                };
                                if menu_item(ui, set_lbl).clicked() {
                                    self.tab = if is_set {
                                        SurfaceTab::Macro
                                    } else {
                                        SurfaceTab::Settings
                                    };
                                }
                                ui.separator();
                                if menu_item(ui, t.menu_open_folder).clicked() {
                                    let _ = std::process::Command::new("explorer")
                                        .arg(config::profiles_dir())
                                        .spawn();
                                }
                                if menu_item(ui, t.menu_save_profile).clicked() {
                                    self.sync_and_save();
                                    self.toast(format!("{} {}", t.btn_save, self.profile.name));
                                }
                                if menu_item(ui, t.menu_import_profile).clicked() {
                                    self.open_profile_dialog();
                                }
                            },
                        );
                    }

                    if self.mini_mode {
                        // Dedicated ultra-clean Mini Title Bar (never overlaps at 320px!)
                        let cur_name = self.profile.name.clone();
                        let list: Vec<(String, String)> = self
                            .profiles
                            .iter()
                            .map(|(f, p)| (f.clone(), p.name.clone()))
                            .collect();
                        let mut sw_to: Option<String> = None;
                        egui::ComboBox::from_id_salt("mini_profile_combo")
                            .selected_text(RichText::new(&cur_name).size(12.0).strong())
                            .width(108.0)
                            .show_ui(ui, |ui| {
                                for (f, n) in &list {
                                    if ui.selectable_label(*f == self.active_file, n).clicked() {
                                        sw_to = Some(f.clone());
                                    }
                                }
                            });
                        if let Some(f) = sw_to {
                            self.switch_profile(&f);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("✕").size(13.0))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(24.0, 22.0)),
                                )
                                .clicked()
                            {
                                if self.settings.minimize_to_tray {
                                    TrayController::hide_main_window();
                                } else {
                                    TrayController::remove_icon();
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            let pin_fill = if self.always_on_top {
                                pal.accent.linear_multiply(0.22)
                            } else {
                                Color32::TRANSPARENT
                            };
                            let pin_col = if self.always_on_top {
                                pal.accent
                            } else {
                                pal.text_muted
                            };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("📌").size(11.5).color(pin_col))
                                        .fill(pin_fill)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(5.0))
                                        .min_size(Vec2::new(24.0, 22.0)),
                                )
                                .on_hint_hover(self.settings.show_hints, t.tip_pin_top)
                                .clicked()
                            {
                                self.always_on_top = !self.always_on_top;
                                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                    if self.always_on_top {
                                        egui::WindowLevel::AlwaysOnTop
                                    } else {
                                        egui::WindowLevel::Normal
                                    },
                                ));
                            }
                            if mini_window_icon_button(ui, true, &pal)
                                .on_hint_hover(self.settings.show_hints, t.mini_mode_expand)
                                .clicked()
                            {
                                self.mini_mode = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(480.0, 360.0)));
                                let restore = self.mini_saved_size.take().unwrap_or_else(optimal_inner_size);
                                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(restore));
                            }
                            let mut sw = master_on;
                            if toggle_switch(ui, &mut sw, &pal).clicked() {
                                self.engine.set_master(sw);
                            }
                        });
                    } else {
                    let app_title = if self.settings.branding.custom_window_title.trim().is_empty()
                    {
                        "YumeKey"
                    } else {
                        self.settings.branding.custom_window_title.trim()
                    };
                    // Non-selectable title so dragging/double-clicking title bar never highlights "YumeKey" (#6)
                    ui.add(
                        egui::Label::new(pal.styled(app_title, TextRole::Title, true))
                            .selectable(false),
                    );

                    let cur_name = self.profile.name.clone();
                    let list: Vec<(String, String, String, String)> = self
                        .profiles
                        .iter()
                        .map(|(f, p)| {
                            let (badge, tip) = match &p.scope {
                                ScopeMode::Global => (
                                    format!("[{}]", t.status_global),
                                    t.status_global.to_string(),
                                ),
                                ScopeMode::Process {
                                    process_name,
                                    extra_processes,
                                    use_regex,
                                    ..
                                } => {
                                    let p_trim = process_name.trim();
                                    if p_trim.is_empty() && extra_processes.is_empty() {
                                        ("—".to_string(), "—".to_string())
                                    } else if *use_regex {
                                        ("Regex".to_string(), p_trim.to_string())
                                    } else if extra_processes.is_empty() {
                                        (String::new(), p_trim.to_string())
                                    } else {
                                        let mut all = Vec::with_capacity(1 + extra_processes.len());
                                        if !p_trim.is_empty() {
                                            all.push(p_trim.to_string());
                                        }
                                        for ex in extra_processes {
                                            let t_ex = ex.trim();
                                            if !t_ex.is_empty() {
                                                all.push(t_ex.to_string());
                                            }
                                        }
                                        let extra_cnt = all.len().saturating_sub(1);
                                        let badge = if extra_cnt > 0 {
                                            format!("+{}", extra_cnt)
                                        } else {
                                            String::new()
                                        };
                                        (badge, all.join(", "))
                                    }
                                }
                            };
                            (f.clone(), p.name.clone(), badge, tip)
                        })
                        .collect();
                    let mut pick_file: Option<String> = None;
                    egui::ComboBox::from_id_salt("header_profile")
                        .selected_text(RichText::new(cur_name).size(12.0))
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            for (f, n, badge, tip) in &list {
                                let mut job = egui::text::LayoutJob::default();
                                job.append(
                                    n,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: egui::FontId::proportional(12.0),
                                        color: pal.text_main,
                                        ..Default::default()
                                    },
                                );
                                if !badge.is_empty() {
                                    job.append(
                                        &format!("  {}", badge),
                                        0.0,
                                        egui::TextFormat {
                                            font_id: egui::FontId::proportional(10.5),
                                            color: pal.text_muted,
                                            ..Default::default()
                                        },
                                    );
                                }
                                let resp = ui
                                    .selectable_label(*f == self.active_file, job)
                                    .on_hint_hover(self.settings.show_hints, tip);
                                if resp.clicked() {
                                    pick_file = Some(f.clone());
                                }
                            }
                        });
                    if let Some(f) = pick_file {
                        self.switch_profile(&f);
                    }

                    if ui
                        .add(
                            egui::Button::new(RichText::new("＋").size(12.0))
                                .min_size(Vec2::new(24.0, 22.0))
                                .rounding(Rounding::same(5.0)),
                        )
                        .clicked()
                    {
                        self.new_profile_name.clear();
                        self.new_profile_exe.clear();
                        self.new_profile_extra_exes.clear();
                        self.extra_exe_draft.clear();
                        self.new_profile_scope_mode = if self.crosshair_multi_mode { 1 } else { 0 };
                        self.new_profile_undo.clear();
                        self.regex_cursor_range = None;
                        self.regex_pending_cursor = None;
                        self.show_running_exes_picker = false;
                        self.show_new_profile_modal = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new(t.btn_rename).size(12.0))
                                .min_size(Vec2::new(0.0, 22.0))
                                .rounding(Rounding::same(5.0)),
                        )
                        .clicked()
                    {
                        self.rename_draft = self.profile.name.clone();
                        self.rename_scope_mode = match &self.profile.scope {
                            ScopeMode::Process { use_regex: true, .. } => 2,
                            ScopeMode::Process { extra_processes, .. }
                                if !extra_processes.is_empty() =>
                            {
                                1
                            }
                            _ => 0,
                        };
                        self.crosshair_multi_mode = self.rename_scope_mode == 1;
                        self.extra_exe_draft.clear();
                        self.rename_profile_undo.clear();
                        self.regex_cursor_range = None;
                        self.regex_pending_cursor = None;
                        self.show_running_exes_picker = false;
                        self.show_rename_modal = true;
                    }
                    if self.profiles.len() > 1 && red_delete_button(ui, t.btn_del, &pal).clicked() {
                        self.show_delete_profile_modal = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("✕").size(13.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(26.0, 22.0)),
                            )
                            .clicked()
                        {
                            if self.settings.minimize_to_tray {
                                TrayController::hide_main_window();
                            } else {
                                TrayController::remove_icon();
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(if is_max { "❐" } else { "☐" }).size(12.0),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(26.0, 22.0)),
                            )
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("─").size(12.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(26.0, 22.0)),
                            )
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        let pin_fill = if self.always_on_top {
                            pal.accent.linear_multiply(0.22)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let pin_col = if self.always_on_top {
                            pal.accent
                        } else {
                            pal.text_muted
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new("📌").size(11.5).color(pin_col))
                                    .fill(pin_fill)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(24.0, 22.0)),
                            )
                            .on_hint_hover(self.settings.show_hints, t.tip_pin_top)
                            .clicked()
                        {
                            self.always_on_top = !self.always_on_top;
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                if self.always_on_top {
                                    egui::WindowLevel::AlwaysOnTop
                                } else {
                                    egui::WindowLevel::Normal
                                },
                            ));
                        }
                        if mini_window_icon_button(ui, self.mini_mode, &pal)
                            .on_hint_hover(
                                self.settings.show_hints,
                                if self.mini_mode {
                                    t.mini_mode_expand
                                } else {
                                    t.tip_mini_mode
                                },
                            )
                            .clicked()
                        {
                            if !self.mini_mode {
                                self.mini_saved_size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
                                self.mini_mode = true;
                                self.show_keymap_modal = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(280.0, 340.0)));
                                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(320.0, 440.0)));
                            } else {
                                self.mini_mode = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(480.0, 360.0)));
                                let restore = self.mini_saved_size.take().unwrap_or_else(optimal_inner_size);
                                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(restore));
                            }
                        }

                        ui.separator();

                        let mut sw = master_on;
                        if toggle_switch(ui, &mut sw, &pal).clicked() {
                            self.engine.set_master(sw);
                        }
                        let (status_txt, status_col) = if recording {
                            (format!("{}({})", t.status_recording, rec_len), pal.dot_off)
                        } else if typing {
                            (t.status_typing.to_string(), Color32::from_rgb(240, 184, 72))
                        } else if paused {
                            (t.status_paused.to_string(), Color32::from_rgb(240, 184, 72))
                        } else if master_on {
                            (t.status_on.to_string(), pal.dot_on)
                        } else {
                            (t.status_off.to_string(), pal.text_muted)
                        };
                        ui.label(RichText::new(status_txt).size(12.0).color(status_col));

                        ui.separator();

                        let is_proc = matches!(self.profile.scope, ScopeMode::Process { .. });
                        let stem = self.current_target_exe_stem();
                        if !stem.is_empty() {
                            let dot = if is_proc && target_ok { "●" } else { "○" };
                            let col = if is_proc && target_ok {
                                pal.dot_on
                            } else {
                                pal.text_muted
                            };
                            let rule_tip = self.current_target_rule_tooltip();
                            ui.label(
                                RichText::new(format!("{} {}", dot, stem))
                                    .size(12.0)
                                    .color(col),
                            )
                            .on_hint_hover(self.settings.show_hints, rule_tip);
                        }

                        ui.spacing_mut().item_spacing.x = 3.0;
                        if compact_text_option(ui, t.status_global, !is_proc, &pal).clicked()
                            && is_proc
                        {
                            if let ScopeMode::Process { process_name, .. } = &self.profile.scope {
                                if !process_name.is_empty() {
                                    self.profile.saved_target_exe = process_name.clone();
                                }
                            }
                            self.profile.scope = ScopeMode::Global;
                            self.sync_and_save();
                        }
                        ui.label(RichText::new("|").size(12.0).color(pal.border));
                        if compact_text_option(ui, t.status_local, is_proc, &pal).clicked()
                            && !is_proc
                        {
                            let exe = if !self.profile.saved_target_exe.is_empty() {
                                self.profile.saved_target_exe.clone()
                            } else if !self.profile.name.is_empty() && self.profile.name != "空白"
                            {
                                format!("{}.exe", self.profile.name)
                            } else {
                                String::new()
                            };
                            self.profile.saved_target_exe = exe.clone();
                            self.profile.scope = ScopeMode::Process {
                                process_name: exe,
                                window_title: String::new(),
                                extra_processes: Vec::new(),
                                use_regex: false,
                            };
                            self.sync_and_save();
                        }

                        ui.add_space(4.0);
                        let auto_col = if self.settings.auto_switch_profile {
                            pal.accent
                        } else {
                            pal.text_muted
                        };
                        if ui
                            .checkbox(
                                &mut self.settings.auto_switch_profile,
                                RichText::new("Auto").size(11.5).color(auto_col),
                            )
                            .changed()
                        {
                            config::save_settings(&self.settings);
                            self.sync_auto_switch_scopes();
                        }
                        self.hint_icon(ui, t.tip_auto_switch);
                    });
                    } // end !self.mini_mode title bar
                });
            });

        // Admin Warning Banner — follows active theme palette cleanly in both light & dark modes!
        if !self.is_admin {
            let admin_bg = crate::theme::mix_color(
                pal.bg_bar,
                pal.accent,
                if pal.is_light { 0.11 } else { 0.16 },
            );
            egui::TopBottomPanel::top("admin_warn")
                .frame(
                    egui::Frame::none()
                        .fill(admin_bg)
                        .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                        .inner_margin(egui::Margin::symmetric(12.0, 4.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t.warn_not_admin)
                                .size(11.5)
                                .strong()
                                .color(pal.text_main),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(t.btn_relaunch_admin)
                                            .size(11.5)
                                            .color(pal.accent_fg()),
                                    )
                                    .fill(pal.accent)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(5.0))
                                    .small(),
                                )
                                .clicked()
                            {
                                engine::relaunch_as_admin();
                            }
                        });
                    });
                });
        }

        // Update Available Top Banner — follows active theme palette cleanly!
        if let Some(upd) = self.available_update.clone() {
            if !self.update_banner_dismissed {
                let upd_bg = crate::theme::mix_color(
                    pal.bg_bar,
                    pal.dot_on,
                    if pal.is_light { 0.11 } else { 0.15 },
                );
                egui::TopBottomPanel::top("update_banner")
                    .frame(
                        egui::Frame::none()
                            .fill(upd_bg)
                            .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                            .inner_margin(egui::Margin::symmetric(12.0, 4.0)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}（{} v{} → {} {}）",
                                    t.update_banner_prefix,
                                    t.update_current_prefix,
                                    engine::CURRENT_VERSION,
                                    t.update_latest_prefix,
                                    upd.version,
                                ))
                                .size(11.5)
                                .strong()
                                .color(pal.text_main),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("✕")
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .small(),
                                        )
                                        .clicked()
                                    {
                                        self.update_banner_dismissed = true;
                                    }
                                    let btn_lbl = if self.update_downloading {
                                        t.btn_updating_now
                                    } else {
                                        t.btn_download_update
                                    };
                                    if ui
                                        .add_enabled(
                                            !self.update_downloading,
                                            egui::Button::new(
                                                RichText::new(btn_lbl)
                                                    .size(11.5)
                                                    .color(pal.accent_fg()),
                                            )
                                            .fill(pal.accent)
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(5.0))
                                            .small(),
                                        )
                                        .clicked()
                                    {
                                        self.start_update_download(
                                            upd.version.clone(),
                                            upd.exe_url.clone(),
                                        );
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("🔗")
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .small(),
                                        )
                                        .on_hint_hover(self.settings.show_hints, &upd.url)
                                        .clicked()
                                    {
                                        engine::open_url_in_browser(&upd.url);
                                    }
                                },
                            );
                        });
                    });
            }
        }

        // Top Navigation Bar: 巨集 | 滑鼠連點 | 備註  +  Editor Quick-Setting Popup Button
        // Secondary Navigation Bar: Macro / Auto-Clicker / Notes (hidden in Compact Mini Mode)
        if !self.mini_mode {
        egui::TopBottomPanel::top("tabs")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_root)
                    .inner_margin(egui::Margin::symmetric(14.0, 6.0))
                    .stroke(Stroke::new(0.75_f32, pal.soft_border())),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if !self.settings.show_guard_tab && self.tab == SurfaceTab::Guard {
                        self.tab = SurfaceTab::Macro;
                    }
                    let mut top_tabs = vec![
                        (SurfaceTab::Macro, t.nav_macro),
                        (SurfaceTab::Clicker, t.nav_clicker),
                        (SurfaceTab::Notes, t.nav_notes),
                    ];
                    if self.settings.show_guard_tab {
                        top_tabs.push((SurfaceTab::Guard, t.nav_system_guard));
                    }
                    for (id, label) in top_tabs {
                        let active = self.tab == id;
                        let resp = ui.add(
                            egui::Button::new(RichText::new(label).size(13.5).color(
                                if active {
                                    pal.accent_fg()
                                } else {
                                    pal.text_muted
                                },
                            ))
                            .fill(if active { pal.accent } else { Color32::TRANSPARENT })
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(82.0, 26.0)),
                        );
                        if active && self.nav_zone == NavZone::TopBar {
                            ui.painter().rect_stroke(
                                resp.rect.expand(2.0),
                                Rounding::same(7.0),
                                Stroke::new(1.5_f32, pal.text_main),
                            );
                        }
                        if resp.clicked() {
                            self.tab = id;
                            self.ctx_menu = None;
                            self.nav_zone = NavZone::Content;
                        }
                    }

                    // Always-visible Top-Right Optimal Window Size Button (#18, #20) + Editor Quick Popup Button
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let opt_btn = ui.add(
                            egui::Button::new(
                                RichText::new(t.btn_best_window)
                                    .size(12.0)
                                    .color(pal.text_main),
                            )
                            .fill(pal.bg_card)
                            .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(82.0, 26.0)),
                        );
                        if opt_btn.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                                optimal_inner_size(),
                            ));
                            self.toast(t.btn_best_window);
                        }

                        if self.tab == SurfaceTab::Macro && self.macro_sub == MacroSubTab::Editor {
                            let popup_id = ui.make_persistent_id("editor_quick_settings_popup");
                            if !ctx.input(|i| i.focused) && self.capture_target.is_none() {
                                ui.memory_mut(|m| {
                                    if m.is_popup_open(popup_id) {
                                        m.close_popup();
                                    }
                                });
                            }
                            let is_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let btn = ui.add(
                                egui::Button::new(
                                    RichText::new(t.btn_editor_quick_menu).size(12.0).color(
                                        if is_open {
                                            pal.accent_fg()
                                        } else {
                                            pal.text_main
                                        },
                                    ),
                                )
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(124.0, 26.0)),
                            );
                            if btn.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }

                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    self.ui_editor_quick_popup(ui);
                                },
                            );
                            ui.add_space(6.0);
                            if ui
                                .checkbox(
                                    &mut self.settings.show_step_preview,
                                    RichText::new(t.editor_preview_panel).size(12.0),
                                )
                                .changed()
                            {
                                config::save_settings(&self.settings);
                            }
                        }
                    });
                });
            });

        } // end !self.mini_mode surface_tabs

        // Left Vertical Sidebar for 巨集 (hidden in Compact Mini Mode)
        if !self.mini_mode && self.tab == SurfaceTab::Macro {
            egui::SidePanel::left("macro_left_nav")
                .resizable(false)
                .exact_width(164.0)
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_bar)
                        .inner_margin(egui::Margin::symmetric(8.0, 10.0))
                        .stroke(Stroke::new(0.75_f32, pal.soft_border())),
                )
                .show(ctx, |ui| {
                    ui.set_max_width(148.0);
                    let btn_w = ui.available_width().max(132.0);
                    for (sub, lbl) in [
                        (MacroSubTab::List, t.nav_macro),
                        (MacroSubTab::Keybinds, t.nav_keybinds),
                        (MacroSubTab::Editor, t.nav_editor),
                    ] {
                        let sel = self.macro_sub == sub;
                        let resp = ui.add(
                            egui::Button::new(RichText::new(lbl).size(13.0).color(if sel {
                                pal.accent_fg()
                            } else {
                                pal.text_muted
                            }))
                            .fill(if sel {
                                pal.accent
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(btn_w, 30.0)),
                        );
                        if sel && self.nav_zone == NavZone::Sidebar {
                            ui.painter().rect_stroke(
                                resp.rect.expand(2.0),
                                Rounding::same(7.0),
                                Stroke::new(1.5_f32, pal.text_main),
                            );
                        }
                        if resp.clicked() {
                            self.macro_sub = sub;
                            self.ctx_menu = None;
                            self.focused_list = None;
                            self.nav_zone = NavZone::Content;
                        }
                        ui.add_space(4.0);
                    }

                    // Bottom section: Direct ⚙ 設定 + ⌨ 設定檔快捷鍵 + compact 打字暫停 / 鎖 Alt+Tab toggles
                    let mut guard_changed = false;
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        let b_w = ui.available_width().max(132.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("⚙ {}", t.nav_settings))
                                        .size(12.0)
                                        .color(pal.text_main),
                                )
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(b_w, 28.0)),
                            )
                            .clicked()
                        {
                            self.tab = SurfaceTab::Settings;
                            self.settings_sub = SettingsSubTab::ThemeZoom;
                            self.ctx_menu = None;
                        }

                        ui.add_space(6.0);

                        // Direct shortcut to Global Profile Shortcuts right above Settings (#1, #16)
                        // Full-width button matching Settings with centered text + inline ⓘ inside the frame.
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(Vec2::new(b_w, 28.0), egui::Sense::click());
                        let is_hovered =
                            btn_resp.hovered() || ui.rect_contains_pointer(btn_rect);
                        let btn_fill = if is_hovered {
                            ui.visuals().widgets.hovered.bg_fill
                        } else {
                            pal.bg_row
                        };
                        let btn_stroke = if is_hovered {
                            ui.visuals().widgets.hovered.bg_stroke
                        } else {
                            Stroke::new(0.75_f32, pal.soft_border())
                        };
                        ui.painter()
                            .rect(btn_rect, Rounding::same(6.0), btn_fill, btn_stroke);

                        let text_w = ui.fonts(|f| {
                            f.layout_no_wrap(
                                t.btn_profile_shortcuts.to_string(),
                                egui::FontId::proportional(12.0),
                                pal.text_main,
                            )
                            .size()
                            .x
                        });
                        let content_w = text_w + 5.0 + 15.0;
                        let left_pad = ((btn_rect.width() - content_w) * 0.5).max(6.0);
                        let inner_rect = egui::Rect::from_min_max(
                            egui::pos2(btn_rect.left() + left_pad, btn_rect.top()),
                            egui::pos2(btn_rect.right() - 4.0, btn_rect.bottom()),
                        );
                        ui.allocate_new_ui(
                            egui::UiBuilder::new()
                                .max_rect(inner_rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.btn_profile_shortcuts)
                                            .size(12.0)
                                            .color(pal.text_main),
                                    )
                                    .truncate()
                                    .selectable(false),
                                );
                                self.hint_icon(ui, t.tip_profile_shortcuts);
                            },
                        );
                        if btn_resp.clicked() {
                            self.tab = SurfaceTab::Settings;
                            self.settings_sub = SettingsSubTab::Hotkeys;
                            self.ctx_menu = None;
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Compact Alt+Tab toggle + ⚙ popup + ⓘ (dimmed while Master Switch is OFF so user sees blocking is suspended!)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            let mut block_at =
                                self.profile.game_guard.alt_tab == GuardMode::Block;
                            let at_col = if block_at && !master_on {
                                pal.text_muted
                            } else {
                                pal.text_main
                            };
                            if ui
                                .checkbox(
                                    &mut block_at,
                                    RichText::new(t.sidebar_lock_alttab)
                                        .size(11.5)
                                        .color(at_col),
                                )
                                .changed()
                            {
                                self.profile.game_guard.alt_tab = if block_at {
                                    GuardMode::Block
                                } else {
                                    GuardMode::Default
                                };
                                guard_changed = true;
                            }
                            let at_cfg_btn = ui.add(
                                egui::Button::new(RichText::new("⚙").size(11.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .small(),
                            );
                            if at_cfg_btn.clicked() {
                                if self.show_alttab_popup {
                                    self.show_alttab_popup = false;
                                } else {
                                    self.show_alttab_popup = true;
                                    self.show_typing_popup = false;
                                    self.typing_dropdown_open = false;
                                    self.alttab_popup_anchor = Pos2::new(
                                        at_cfg_btn.rect.right() + 6.0,
                                        (at_cfg_btn.rect.bottom() - 80.0).max(40.0),
                                    );
                                }
                            }
                            self.hint_icon(ui, t.tip_lock_alttab);
                        });

                        ui.add_space(2.0);

                        // Compact Typing Guard toggle + ⚙ 2-layer floating popup (#3, #4, #5)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            guard_changed |= ui
                                .checkbox(
                                    &mut self.profile.typing_guard_enabled,
                                    RichText::new(t.sidebar_typing_pause).size(11.5),
                                )
                                .changed();
                            let cfg_btn = ui
                                .add(
                                    egui::Button::new(RichText::new("⚙").size(11.0))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE)
                                        .small(),
                                )
                                .on_hint_hover(self.settings.show_hints, t.tip_typing_pause);
                            if cfg_btn.clicked() {
                                if self.show_typing_popup {
                                    self.show_typing_popup = false;
                                    self.typing_dropdown_open = false;
                                    guard_changed = true;
                                } else {
                                    self.show_typing_popup = true;
                                    self.typing_dropdown_open = false;
                                    self.typing_popup_anchor = Pos2::new(
                                        cfg_btn.rect.right() + 6.0,
                                        (cfg_btn.rect.bottom() - 185.0).max(40.0),
                                    );
                                }
                            }
                            self.hint_icon(ui, t.tip_typing_pause);
                        });
                    });

                    if guard_changed {
                        self.sync_and_save();
                    }
                });
        } else if !self.mini_mode && self.tab == SurfaceTab::Settings {
            let nav_w = (164.0 * settings_anim).max(16.0);
            egui::SidePanel::left("settings_left_nav")
                .resizable(false)
                .exact_width(nav_w)
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_bar)
                        .inner_margin(egui::Margin::symmetric(8.0, 10.0))
                        .stroke(Stroke::new(0.75_f32, pal.soft_border())),
                )
                .show(ctx, |ui| {
                    ui.set_max_width((nav_w - 16.0).max(16.0));
                    ui.multiply_opacity(settings_anim.clamp(0.15, 1.0));
                    let sbtn_w = ui.available_width().max(120.0);
                    for (sub, lbl) in [
                        (SettingsSubTab::ThemeZoom, t.set_tab_theme),
                        (SettingsSubTab::SystemStartup, t.set_tab_system),
                        (SettingsSubTab::Hotkeys, t.set_tab_hotkeys),
                        (SettingsSubTab::Guide, t.set_tab_guide),
                        (SettingsSubTab::About, t.set_tab_about),
                    ] {
                        let sel = self.settings_sub == sub;
                        let resp = ui.add(
                            egui::Button::new(RichText::new(lbl).size(12.5).color(if sel {
                                pal.accent_fg()
                            } else {
                                pal.text_muted
                            }))
                            .fill(if sel {
                                pal.accent
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(sbtn_w, 30.0)),
                        );
                        if sel && self.nav_zone == NavZone::Sidebar {
                            ui.painter().rect_stroke(
                                resp.rect.expand(2.0),
                                Rounding::same(7.0),
                                Stroke::new(1.5_f32, pal.text_main),
                            );
                        }
                        if resp.clicked() {
                            self.settings_sub = sub;
                            self.ctx_menu = None;
                            self.nav_zone = NavZone::Content;
                        }
                        ui.add_space(4.0);
                    }
                });
        }

        // Main Content: Compact Mini Floating Mode vs Full Workspace
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_root)
                    .inner_margin(egui::Margin::symmetric(
                        if self.mini_mode { 8.0 } else { 14.0 },
                        8.0,
                    )),
            )
            .show(ctx, |ui| {
                if self.mini_mode {
                    // Compact Mini Mode: 2-tab pill (Macros | Clicker) + ultra-clean list + bottom quick guards
                    ui.horizontal(|ui| {
                        let tab_w = ((ui.available_width() - 6.0) * 0.5).max(80.0);
                        for (is_ck, lbl) in [(false, t.mini_tab_macros), (true, t.mini_tab_clicker)] {
                            let active = self.mini_tab_clicker == is_ck;
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(lbl).size(12.0).color(
                                        if active { pal.accent_fg() } else { pal.text_muted },
                                    ))
                                    .fill(if active { pal.accent } else { pal.bg_card })
                                    .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(tab_w, 24.0)),
                                )
                                .clicked()
                            {
                                self.mini_tab_clicker = is_ck;
                            }
                        }
                    });
                    ui.add_space(6.0);

                    // Bottom quick guard bar inside Mini Mode
                    let mut mini_guard_changed = false;
                    egui::TopBottomPanel::bottom("mini_bottom_guards")
                        .frame(
                            egui::Frame::none()
                                .fill(pal.bg_bar)
                                .inner_margin(egui::Margin::symmetric(6.0, 5.0))
                                .stroke(Stroke::new(0.75_f32, pal.soft_border())),
                        )
                        .show_inside(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                mini_guard_changed |= ui
                                    .checkbox(
                                        &mut self.profile.typing_guard_enabled,
                                        RichText::new(t.sidebar_typing_pause).size(11.0),
                                    )
                                    .changed();
                                let mut block_at = self.profile.game_guard.alt_tab == GuardMode::Block;
                                if ui
                                    .checkbox(
                                        &mut block_at,
                                        RichText::new(t.sidebar_lock_alttab).size(11.0),
                                    )
                                    .changed()
                                {
                                    self.profile.game_guard.alt_tab = if block_at {
                                        GuardMode::Block
                                    } else {
                                        GuardMode::Default
                                    };
                                    mini_guard_changed = true;
                                }
                            });
                        });
                    if mini_guard_changed {
                        self.sync_and_save();
                    }

                    if !self.mini_tab_clicker {
                        let mut rule_changed = false;
                        egui::ScrollArea::vertical()
                            .id_salt("mini_macro_scroll")
                            .show(ui, |ui| {
                                for r in &mut self.profile.rules {
                                    let row_fill = if r.enabled { pal.bg_card } else { pal.bg_disabled };
                                    egui::Frame::none()
                                        .fill(row_fill)
                                        .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                rule_changed |= ui.checkbox(&mut r.enabled, "").changed();
                                                let name_col = if r.enabled { pal.text_main } else { pal.text_muted };
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&r.name).size(12.0).color(name_col),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        let m = match r.trigger_mode {
                                                            TriggerMode::Hold => t.mode_hold,
                                                            TriggerMode::Toggle => t.mode_toggle,
                                                            TriggerMode::Once => t.mode_once,
                                                        };
                                                        ui.label(
                                                            RichText::new(m)
                                                                .size(10.5)
                                                                .color(pal.text_muted),
                                                        );
                                                        let trig_lbl = if let Some(ref bname) = r.trigger_binding {
                                                            format!("🔗 {}", bname)
                                                        } else {
                                                            r.trigger.display()
                                                        };
                                                        let trig_tip = if r.trigger_binding.is_some() {
                                                            Some(r.trigger.display())
                                                        } else {
                                                            None
                                                        };
                                                        let pill_resp = egui::Frame::none()
                                                            .fill(if r.trigger_binding.is_some() && r.enabled {
                                                                pal.accent.linear_multiply(0.14)
                                                            } else {
                                                                pal.bg_row
                                                            })
                                                            .stroke(Stroke::new(
                                                                0.75_f32,
                                                                if r.trigger_binding.is_some() && r.enabled {
                                                                    pal.accent.linear_multiply(0.55)
                                                                } else {
                                                                    pal.soft_border()
                                                                },
                                                            ))
                                                            .rounding(Rounding::same(4.0))
                                                            .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(trig_lbl)
                                                                        .size(11.0)
                                                                        .color(if r.enabled {
                                                                            if r.trigger_binding.is_some() {
                                                                                pal.accent
                                                                            } else {
                                                                                pal.text_main
                                                                            }
                                                                        } else {
                                                                            pal.text_muted
                                                                        }),
                                                                )
                                                            })
                                                            .response;
                                                        if let Some(tip) = trig_tip {
                                                            pill_resp.on_hint_hover(self.settings.show_hints, tip);
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(3.0);
                                }
                            });
                        if rule_changed {
                            self.sync_and_save();
                        }
                    } else {
                        // Compact Auto-Clicker quick control (with Crosshair picker + point list!)
                        let mut ck_changed = false;
                        pal.card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let drag_resp = crosshair_button(ui, 26.0, pal.accent, pal.accent_fg())
                                    .on_hint_hover(self.settings.show_hints, t.tip_clicker_points);
                                if drag_resp.is_pointer_button_down_on() {
                                    self.start_drag(DragMode::ClickPointNew);
                                }
                                let is_win = self.clicker.default_window_coord;
                                if compact_text_option(ui, t.clicker_screen, !is_win, &pal).clicked() && is_win {
                                    self.clicker.default_window_coord = false;
                                    ck_changed = true;
                                }
                                if compact_text_option(ui, t.clicker_window, is_win, &pal).clicked() && !is_win {
                                    self.clicker.default_window_coord = true;
                                    ck_changed = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ck_changed |= ui
                                        .checkbox(
                                            &mut self.clicker.enabled,
                                            RichText::new(t.clicker_enable_func)
                                                .size(10.5)
                                                .color(pal.text_muted),
                                        )
                                        .on_hint_hover(self.settings.show_hints, t.clicker_enable_func)
                                        .changed();
                                });
                            });
                            ui.add_space(6.0);
                            let btn_fill = if clicker_on { pal.dot_on } else { pal.bg_row };
                            let btn_fg = if clicker_on { pal.accent_fg() } else { pal.text_main };
                            let btn_stroke = if clicker_on {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0_f32, pal.accent.linear_multiply(0.55))
                            };
                            let run_btn = ui.add_sized(
                                Vec2::new(ui.available_width(), 28.0),
                                egui::Button::new(
                                    RichText::new(if clicker_on { t.status_on } else { t.status_off })
                                        .size(12.5)
                                        .strong()
                                        .color(btn_fg),
                                )
                                .fill(btn_fill)
                                .stroke(btn_stroke)
                                .rounding(Rounding::same(6.0)),
                            );
                            if run_btn.clicked() {
                                if !self.clicker.enabled {
                                    self.clicker.enabled = true;
                                    ck_changed = true;
                                }
                                self.sync_clicker_and_save();
                                self.engine.toggle_clicker();
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} : {}  |  {}ms",
                                    t.clicker_hotkey,
                                    self.clicker.hotkey.display(),
                                    self.clicker.default_delay_ms
                                ))
                                .size(11.0)
                                .color(pal.text_muted),
                            );
                        });
                        ui.add_space(4.0);
                        let mut del_pt: Option<usize> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("mini_clicker_pts")
                            .show(ui, |ui| {
                                if self.clicker.points.is_empty() {
                                    ui.label(
                                        RichText::new(t.clicker_empty_hint)
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    for (i, pt) in self.clicker.points.iter_mut().enumerate() {
                                        egui::Frame::none()
                                            .fill(pal.bg_card)
                                            .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                                            .rounding(Rounding::same(5.0))
                                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ck_changed |= ui.checkbox(&mut pt.enabled, "").changed();
                                                    let coord_txt = if pt.use_window_coord {
                                                        format!("#{} ({},{})", i + 1, pt.client_x, pt.client_y)
                                                    } else {
                                                        format!("#{} ({},{})", i + 1, pt.x, pt.y)
                                                    };
                                                    ui.label(RichText::new(coord_txt).size(11.0).color(pal.text_main));
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui.small_button("✕").clicked() {
                                                            del_pt = Some(i);
                                                        }
                                                        ui.label(
                                                            RichText::new(format!("{}ms", pt.delay_ms))
                                                                .size(10.5)
                                                                .color(pal.text_muted),
                                                        );
                                                    });
                                                });
                                            });
                                        ui.add_space(2.0);
                                    }
                                }
                            });
                        if let Some(i) = del_pt {
                            self.clicker.points.remove(i);
                            ck_changed = true;
                        }
                        if ck_changed {
                            self.sync_clicker_and_save();
                        }
                    }
                } else {
                    match self.tab {
                        SurfaceTab::Macro => match self.macro_sub {
                            MacroSubTab::List => self.ui_macro_simple(ui),
                            MacroSubTab::Keybinds => self.ui_keybinds(ui),
                            MacroSubTab::Editor => self.ui_editor_razer(ui, recording),
                        },
                        SurfaceTab::Clicker => self.ui_clicker(ui, clicker_on),
                        SurfaceTab::Notes => self.ui_notes(ui, ctx),
                        SurfaceTab::Guard => self.ui_system_guard(ui),
                        SurfaceTab::Settings => {
                            ui.multiply_opacity(settings_anim.clamp(0.15, 1.0));
                            let slide = (1.0 - settings_anim) * 16.0;
                            if slide > 0.2 {
                                ui.add_space(slide);
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("scroll_settings")
                                .show(ui, |ui| self.ui_settings(ui, ctx));
                        }
                    }
                }
            });

        // Floating toast pill
        let floating_msg: Option<(String, Color32)> = if self.drag_mode != DragMode::None {
            Some((self.drag_preview.clone(), pal.accent))
        } else if let Some((msg, ts)) = &self.status_toast {
            if ts.elapsed() < Duration::from_millis(2200) {
                Some((msg.clone(), pal.dot_on))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((msg, col)) = floating_msg {
            if !msg.is_empty() {
                let rect = ctx.screen_rect();
                egui::Area::new(egui::Id::new("floating_toast_pill"))
                    .fixed_pos(Pos2::new(rect.left() + 14.0, rect.bottom() - 34.0))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        egui::Frame::none()
                            .fill(pal.bg_card)
                            .stroke(Stroke::new(1.0_f32, col))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(11.5).color(col));
                            });
                    });
            }
        }

        // Floating Drag Ghost
        if self.any_list_dragging() && !self.drag_ghost_label.is_empty() {
            if let Some(pos) = ctx.pointer_interact_pos() {
                egui::Area::new(egui::Id::new("drag_ghost_overlay"))
                    .fixed_pos(pos + Vec2::new(14.0, -14.0))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        egui::Frame::none()
                            .fill(pal.bg_card)
                            .stroke(Stroke::new(1.6_f32, pal.accent))
                            .rounding(Rounding::same(7.0))
                            .shadow(egui::Shadow {
                                offset: Vec2::new(0.0, 4.0),
                                blur: 12.0,
                                spread: 0.0,
                                color: Color32::from_black_alpha(110),
                            })
                            .inner_margin(egui::Margin::symmetric(12.0, 6.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("⠿  {}", self.drag_ghost_label))
                                        .color(pal.text_main)
                                        .strong(),
                                );
                            });
                    });
            }
        }

        self.render_modals(ctx);
    }
}

impl YumeKeyApp {
    /// Macro Main List with FULL-ROW Single/Ctrl/Shift click (#7, #10), FULL-ROW Right-Click menu (#2),
    /// Clipped Marquee, and ↑↓ / Shift+↑↓ keyboard selection (#11)!
    fn ui_macro_simple(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;
        let mut cap_req: Option<CaptureTarget> = None;
        let mut move_rule: Option<(usize, usize)> = None;
        let mut ctx_toggle = false;
        let mut ctx_dup = false;
        let mut ctx_cut = false;
        let mut ctx_copy = false;
        let mut ctx_paste = false;
        let mut ctx_del = false;
        let mut ctx_edit: Option<usize> = None;
        let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());

        let rlen = self.profile.rules.len();
        if let Some(nav_idx) = self.handle_list_keyboard_nav(ui, ListTarget::MacroList, rlen, true)
        {
            self.scroll_to_item = Some((ListTarget::MacroList, nav_idx));
        }

        if !ui.ctx().wants_keyboard_input() && self.capture_target.is_none() {
            let (do_cut, do_copy, do_paste) = ui.input(|i| {
                (
                    i.modifiers.ctrl && i.key_pressed(egui::Key::X),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::C),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::V),
                )
            });
            if do_cut && !self.sel_macros.is_empty() {
                ctx_cut = true;
            }
            if do_copy && !self.sel_macros.is_empty() {
                ctx_copy = true;
            }
            if do_paste && !self.rule_clipboard.is_empty() {
                ctx_paste = true;
            }
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new(t.nav_macro).strong());
            self.hint_icon(
                ui,
                t.tip_macros_list,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.redo_stack.is_empty(),
                        egui::Button::new(RichText::new("↷").size(12.0))
                            .min_size(Vec2::new(22.0, 22.0)),
                    )
                    .clicked()
                {
                    self.perform_redo();
                }
                if ui
                    .add_enabled(
                        !self.undo_stack.is_empty(),
                        egui::Button::new(RichText::new("↶").size(12.0))
                            .min_size(Vec2::new(22.0, 22.0)),
                    )
                    .clicked()
                {
                    self.perform_undo();
                }
                if !self.sel_macros.is_empty()
                    && ui
                        .add_enabled(
                            !self.profile.rules.is_empty(),
                            egui::Button::new(RichText::new(t.btn_export_all).size(11.5)),
                        )
                        .clicked()
                {
                    let all: Vec<usize> = (0..self.profile.rules.len()).collect();
                    self.export_macros_with_game_keys(&all);
                }
                let export_lbl = if self.sel_macros.is_empty() {
                    t.btn_export_all
                } else {
                    t.btn_export_selected
                };
                if ui
                    .add_enabled(
                        !self.profile.rules.is_empty(),
                        egui::Button::new(RichText::new(export_lbl).size(11.5)),
                    )
                    .clicked()
                {
                    let indices: Vec<usize> = if self.sel_macros.is_empty() {
                        (0..self.profile.rules.len()).collect()
                    } else {
                        self.sel_macros.items.iter().copied().collect()
                    };
                    self.export_macros_with_game_keys(&indices);
                }
                if ui
                    .button(RichText::new(t.btn_import).size(11.5))
                    .clicked()
                {
                    self.import_macros_with_game_keys();
                }
                if ui
                    .button(RichText::new(t.btn_keymap_view).size(11.5))
                    .on_hint_hover(self.settings.show_hints, t.keymap_title)
                    .clicked()
                {
                    self.show_keymap_modal = !self.show_keymap_modal;
                }
            });
        });
        ui.add_space(4.0);

        if self.profile.rules.is_empty() {
            if ctx_paste && !self.rule_clipboard.is_empty() {
                self.push_undo_snapshot();
                let pasted = self.paste_rules_from_clipboard(0);
                if pasted > 0 {
                    self.sel_macros.select_only(0);
                    self.trigger_item_highlight(ListTarget::MacroList, 0);
                    self.sync_and_save();
                }
                return;
            }
            ui.label(RichText::new("此設定檔目前為空白。").color(pal.text_muted));
            let empty_avail = ui.available_size().max(Vec2::new(120.0, 120.0));
            let (_, empty_resp) = ui.allocate_exact_size(empty_avail, egui::Sense::click());
            let mut empty_paste = false;
            if !self.rule_clipboard.is_empty() {
                empty_resp.context_menu(|ui| {
                    if ui.button(t.ctx_paste).clicked() {
                        empty_paste = true;
                        ui.close_menu();
                    }
                });
            }
            if empty_paste {
                self.push_undo_snapshot();
                if self.paste_rules_from_clipboard(0) > 0 {
                    self.sel_macros.select_only(0);
                    self.trigger_item_highlight(ListTarget::MacroList, 0);
                    self.sync_and_save();
                }
            }
            return;
        }

        let mut row_rects: Vec<(usize, Rect)> = Vec::new();
        let mut row_child_hit: Vec<bool> = Vec::new();
        let avail_h = ui.available_height().max(120.0);
        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("scroll_macro_list")
            .drag_to_scroll(false)
            .max_height(avail_h)
            .show(ui, |ui| {
                ui.set_min_height((avail_h - 6.0).max(80.0));
                let rule_len = self.profile.rules.len();
                let list_top_y = ui.cursor().top();
                let row_pitch = if self.drag_measured_pitch > 10.0 && self.macro_drag_src.is_some()
                {
                    self.drag_measured_pitch
                } else {
                    48.0
                };
                if let (Some(_), Some(p)) = (self.macro_drag_src, pointer_pos) {
                    let max_slot = rule_len.saturating_sub(1);
                    self.drag_hover_idx = Some(compute_drag_slot(
                        p.y,
                        list_top_y,
                        row_pitch,
                        max_slot,
                        self.drag_hover_idx,
                    ));
                }

                let mut visual_idx = 0usize;
                for idx in 0..rule_len {
                    if let Some(src) = self.macro_drag_src {
                        if src == idx {
                            continue;
                        }
                        if self.drag_hover_idx == Some(visual_idx) {
                            let _ = draw_drop_slot_placeholder(
                                ui,
                                ("macro_slot", visual_idx),
                                40.0,
                                &pal,
                            );
                        }
                    }
                    let (enabled, name, note, trigger_disp, mode) = {
                        let r = &self.profile.rules[idx];
                        (
                            r.enabled,
                            r.name.clone(),
                            r.note.clone(),
                            r.trigger.display(),
                            r.trigger_mode,
                        )
                    };
                    let is_sel = self.sel_macros.contains(idx);
                    let row_id = ui.make_persistent_id(("macro_card_hov", idx));
                    let was_hovered = ui
                        .ctx()
                        .data(|d| d.get_temp::<bool>(row_id))
                        .unwrap_or(false);
                    let (card_fill, card_stroke) =
                        pal.item_surface(pal.bg_card, enabled, is_sel, was_hovered);
                    let mut child_hit = false;

                    let card_resp = egui::Frame::none()
                        .fill(card_fill)
                        .rounding(Rounding::same(8.0))
                        .stroke(card_stroke)
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            if !enabled {
                                ui.multiply_opacity(0.76);
                            }
                            ui.horizontal(|ui| {
                                let handle = ui.add(
                                    egui::Label::new(
                                        RichText::new("⠿").color(pal.text_muted).size(15.0),
                                    )
                                    .sense(egui::Sense::click_and_drag()),
                                );
                                if self.macro_drag_src.is_none()
                                    && (handle.is_pointer_button_down_on() || handle.drag_started())
                                {
                                    self.macro_drag_src = Some(idx);
                                    self.drag_hover_idx = Some(idx);
                                    self.drag_ghost_label = name.clone();
                                    child_hit = true;
                                }

                                let mut en = enabled;
                                let cb = ui.checkbox(&mut en, "");
                                if cb.clicked() || cb.changed() {
                                    child_hit = true;
                                }
                                if cb.changed() {
                                    self.push_undo_snapshot();
                                    self.profile.rules[idx].enabled = en;
                                    changed = true;
                                }

                                ui.label(RichText::new(&name).size(14.5).strong().color(if en {
                                    pal.text_main
                                } else {
                                    pal.text_muted
                                }));
                                if !en {
                                    ui.label(
                                        RichText::new(t.status_disabled_tag)
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                }
                                if !note.is_empty() {
                                    ui.label(RichText::new(note).size(12.0).color(pal.text_muted));
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mode_lbl = match mode {
                                            TriggerMode::Hold => t.mode_hold,
                                            TriggerMode::Toggle => t.mode_toggle,
                                            TriggerMode::Once => t.mode_once,
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(mode_lbl)
                                                        .size(12.0)
                                                        .color(pal.text_muted),
                                                )
                                                .fill(pal.bg_row)
                                                .stroke(Stroke::new(0.7_f32, pal.soft_border()))
                                                .rounding(Rounding::same(5.0))
                                                .min_size(Vec2::new(46.0, 24.0)),
                                            )
                                            .clicked()
                                        {
                                            self.push_undo_snapshot();
                                            self.profile.rules[idx].trigger_mode = match mode {
                                                TriggerMode::Hold => TriggerMode::Toggle,
                                                TriggerMode::Toggle => TriggerMode::Once,
                                                TriggerMode::Once => TriggerMode::Hold,
                                            };
                                            changed = true;
                                            child_hit = true;
                                        }

                                        let _ = trigger_disp;
                                        let (trig_ch, trig_cap) =
                                            self.ui_hybrid_rule_trigger(ui, idx, "list_trig", 24.0);
                                        if trig_ch {
                                            changed = true;
                                            child_hit = true;
                                        }
                                        if let Some(ct) = trig_cap {
                                            cap_req = Some(ct);
                                            child_hit = true;
                                        }
                                    },
                                );
                            });
                        });

                    let rr = card_resp.response.rect;
                    let now_hov = ui.rect_contains_pointer(rr);
                    if now_hov != was_hovered {
                        ui.ctx().data_mut(|d| d.insert_temp(row_id, now_hov));
                        ui.ctx().request_repaint();
                    }
                    row_rects.push((idx, rr));
                    row_child_hit.push(child_hit);
                    if self.scroll_to_item == Some((ListTarget::MacroList, idx)) {
                        card_resp.response.scroll_to_me(Some(egui::Align::Center));
                        self.scroll_to_item = None;
                    }
                    if self.settings.highlight_new_item {
                        if let Some((ListTarget::MacroList, fi, ts)) = self.flash_item {
                            if fi == idx {
                                paint_new_item_glow(ui, rr, ts.elapsed().as_secs_f32(), &pal);
                            }
                        }
                    }

                    visual_idx += 1;
                    ui.add_space(5.0);
                }
                if self.macro_drag_src.is_some() && self.drag_hover_idx == Some(visual_idx) {
                    let _ = draw_drop_slot_placeholder(ui, ("macro_slot", visual_idx), 40.0, &pal);
                }
                if rule_len > 0 && self.macro_drag_src.is_some() {
                    let measured = (ui.cursor().top() - list_top_y) / (rule_len as f32);
                    if measured > 15.0 && measured < 120.0 {
                        self.drag_measured_pitch = measured;
                    }
                }
            });

        self.handle_list_pointer_interaction(
            ui,
            ListTarget::MacroList,
            scroll_out.id,
            scroll_out.inner_rect,
            &row_rects,
            &row_child_hit,
            self.macro_drag_src.is_some(),
        );

        let cur_idx = self.sel_macros.cursor;
        let cur_en = cur_idx
            .and_then(|i| self.profile.rules.get(i))
            .map(|r| r.enabled)
            .unwrap_or(true);
        let has_rc = !self.rule_clipboard.is_empty();
        let mut ctx_rename: Option<usize> = None;
        self.render_floating_context_menu(ui.ctx(), ListTarget::MacroList, |ui, close| {
            if ui
                .button(if cur_en { t.ctx_disable_sel } else { t.ctx_enable_sel })
                .clicked()
            {
                ctx_toggle = true;
                *close = true;
            }
            if let Some(i) = cur_idx {
                if ui.button(t.ctx_rename_f2).clicked() {
                    ctx_rename = Some(i);
                    *close = true;
                }
                if ui.button(t.ctx_open_editor).clicked() {
                    ctx_edit = Some(i);
                    *close = true;
                }
            }
            if ui.button(t.ctx_duplicate).clicked() {
                ctx_dup = true;
                *close = true;
            }
            if ui.button(t.ctx_cut).clicked() {
                ctx_cut = true;
                *close = true;
            }
            if ui.button(t.ctx_copy).clicked() {
                ctx_copy = true;
                *close = true;
            }
            if has_rc && ui.button(t.ctx_paste).clicked() {
                ctx_paste = true;
                *close = true;
            }
            ui.separator();
            if ui
                .button(RichText::new(t.ctx_delete_sel).color(pal.danger))
                .clicked()
            {
                ctx_del = true;
                *close = true;
            }
        });

        if ui.input(|i| i.pointer.any_released()) {
            if let (Some(src), Some(slot)) = (self.macro_drag_src, self.drag_hover_idx) {
                move_rule = Some((src, slot));
            }
            self.macro_drag_src = None;
            self.drag_hover_idx = None;
            self.drag_ghost_label.clear();
        }
        if let Some((from, slot)) = move_rule {
            self.push_undo_snapshot();
            if apply_visual_reorder(&mut self.profile.rules, from, slot).is_some() {
                self.sel_macros.clear();
                changed = true;
            }
        }
        if let Some(i) = ctx_rename {
            if let Some(r) = self.profile.rules.get(i) {
                self.rename_rule_modal = Some((i, r.name.clone()));
            }
        }
        if let Some(i) = ctx_edit {
            self.selected_rule_idx = i;
            self.sel_rule_items.select_only(i);
            self.macro_sub = MacroSubTab::Editor;
        }
        if !ui.ctx().wants_keyboard_input()
            && self.capture_target.is_none()
            && self.focused_list == Some(ListTarget::MacroList)
            && !self.sel_macros.is_empty()
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
        {
            self.confirm_delete_macros =
                Some((ListTarget::MacroList, self.sel_macros.sorted_indices()));
        }
        if ctx_toggle {
            self.push_undo_snapshot();
            for i in self.sel_macros.sorted_indices() {
                if let Some(r) = self.profile.rules.get_mut(i) {
                    r.enabled = !r.enabled;
                }
            }
            changed = true;
        }
        if ctx_copy || ctx_cut {
            let idxs = self.sel_macros.sorted_indices();
            self.copy_rules_to_clipboard(&idxs);
            if ctx_cut {
                self.push_undo_snapshot();
                for i in idxs.into_iter().rev() {
                    if i < self.profile.rules.len() {
                        self.profile.rules.remove(i);
                    }
                }
                self.sel_macros.clear();
                changed = true;
                self.toast(format!("Cut {} macro(s)", self.rule_clipboard.len()));
            } else {
                self.toast(format!("Copied {} macro(s)", self.rule_clipboard.len()));
            }
        }
        if ctx_dup {
            self.push_undo_snapshot();
            let idxs = self.sel_macros.sorted_indices();
            let ins = idxs
                .last()
                .map(|m| (m + 1).min(self.profile.rules.len()))
                .unwrap_or(self.profile.rules.len());
            let mut copies = Vec::new();
            for &i in &idxs {
                if let Some(mut c) = self.profile.rules.get(i).cloned() {
                    c.id = format!("rule_d_{}_{}", self.profile.rules.len() + copies.len() + 1, i);
                    c.name = format!("{} 複製", c.name);
                    copies.push(c);
                }
            }
            for (off, c) in copies.into_iter().enumerate() {
                self.profile.rules.insert(ins + off, c);
            }
            self.sel_macros.select_only(ins);
            self.trigger_item_highlight(ListTarget::MacroList, ins);
            changed = true;
        }
        if ctx_paste && !self.rule_clipboard.is_empty() {
            self.push_undo_snapshot();
            let ins = insert_index_for(
                &self.sel_macros.items,
                self.sel_macros.cursor,
                self.profile.rules.len(),
            );
            if self.paste_rules_from_clipboard(ins) > 0 {
                self.sel_macros.select_only(ins);
                self.trigger_item_highlight(ListTarget::MacroList, ins);
                changed = true;
            }
        }
        if ctx_del {
            self.push_undo_snapshot();
            for i in self.sel_macros.sorted_indices().into_iter().rev() {
                if i < self.profile.rules.len() {
                    self.profile.rules.remove(i);
                }
            }
            self.sel_macros.clear();
            changed = true;
        }
        if let Some(target) = cap_req {
            self.begin_capture(target);
        }
        if changed {
            self.sync_and_save();
        }
    }

    fn ui_system_guard(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;
        let mut did_reset = false;

        egui::ScrollArea::vertical()
            .id_salt("system_guard_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                pal.card().show(ui, |ui| {
                    let mut reset_guard = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.guard_page_title).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(t.guard_btn_reset_default)
                                            .size(12.0)
                                            .color(pal.text_main),
                                    )
                                    .fill(pal.bg_row)
                                    .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(84.0, 26.0)),
                                )
                                .clicked()
                            {
                                reset_guard = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(pal.bg_row)
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                        .stroke(Stroke::new(0.75_f32, pal.accent.linear_multiply(0.45)))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t.guard_default_notice)
                                    .size(12.0)
                                    .color(pal.text_main),
                            );
                        });
                    ui.add_space(6.0);
                    ui.label(RichText::new(t.guard_page_desc).size(12.0).color(pal.text_muted));
                    ui.add_space(10.0);
                    if reset_guard {
                        self.profile.game_guard = crate::config::GameGuardConfig::default();
                        changed = true;
                        did_reset = true;
                    }

                    let g = &mut self.profile.game_guard;

                    // 1. Alt+Tab (synced with sidebar Lock Alt+Tab)
                    let mut allow_alt_tab = g.alt_tab != GuardMode::Block;
                    if ui.checkbox(&mut allow_alt_tab, RichText::new(t.guard_allow_alt_tab).strong()).changed() {
                        g.alt_tab = if allow_alt_tab { GuardMode::Allow } else { GuardMode::Block };
                        changed = true;
                    }
                    ui.indent("guard_ind_at", |ui| {
                        ui.label(RichText::new(t.guard_allow_alt_tab_desc).size(11.5).color(pal.text_muted));
                    });
                    ui.add_space(8.0);

                    // 2. Alt+F4 (default true)
                    if ui.checkbox(&mut g.allow_alt_f4, RichText::new(t.guard_allow_alt_f4).strong()).changed() {
                        changed = true;
                    }
                    ui.indent("guard_ind_f4", |ui| {
                        ui.label(RichText::new(t.guard_allow_alt_f4_desc).size(11.5).color(pal.text_muted));
                    });
                    ui.add_space(8.0);

                    // 3. Ctrl+Shift+Esc (Task Manager, default true)
                    if ui.checkbox(&mut g.allow_ctrl_shift_esc, RichText::new(t.guard_allow_ctrl_shift_esc).strong()).changed() {
                        changed = true;
                    }
                    ui.indent("guard_ind_cse", |ui| {
                        ui.label(RichText::new(t.guard_allow_ctrl_shift_esc_desc).size(11.5).color(pal.text_muted));
                    });
                    ui.add_space(8.0);

                    // 4. Alt+Esc / Ctrl+Esc
                    let mut allow_alt_esc = g.alt_esc != GuardMode::Block;
                    if ui.checkbox(&mut allow_alt_esc, RichText::new(t.guard_allow_alt_esc).strong()).changed() {
                        g.alt_esc = if allow_alt_esc { GuardMode::Allow } else { GuardMode::Block };
                        changed = true;
                    }
                    ui.indent("guard_ind_ae", |ui| {
                        ui.label(RichText::new(t.guard_allow_alt_esc_desc).size(11.5).color(pal.text_muted));
                    });
                    ui.add_space(8.0);

                    // 5. Single Win key
                    let mut allow_win_key = g.win_key != GuardMode::Block;
                    if ui.checkbox(&mut allow_win_key, RichText::new(t.guard_allow_win_key).strong()).changed() {
                        g.win_key = if allow_win_key { GuardMode::Allow } else { GuardMode::Block };
                        changed = true;
                    }
                    ui.indent("guard_ind_win", |ui| {
                        ui.label(RichText::new(t.guard_allow_win_key_desc).size(11.5).color(pal.text_muted));
                    });
                    ui.add_space(8.0);

                    // 6. Win combos (active when single Win key is blocked)
                    ui.add_enabled_ui(g.win_key == GuardMode::Block, |ui| {
                        if ui.checkbox(&mut g.allow_win_combos, RichText::new(t.guard_allow_win_combos).strong()).changed() {
                            changed = true;
                        }
                        ui.indent("guard_ind_winc", |ui| {
                            ui.label(RichText::new(t.guard_allow_win_combos_desc).size(11.5).color(pal.text_muted));
                        });
                    });

                    ui.add_space(12.0);
                    egui::Frame::none()
                        .fill(pal.bg_row)
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                        .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                        .show(ui, |ui| {
                            ui.label(RichText::new(t.guard_priority_note).size(11.5).color(pal.text_muted));
                        });
                });
            });

        if changed {
            self.sync_and_save();
            if did_reset {
                self.toast(t.guard_reset_toast);
            }
        }
    }

    fn ui_keybinds(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;
        let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());
        let mut ctx_cut = false;
        let mut ctx_copy = false;
        let mut ctx_paste = false;
        let mut ctx_del_sel = false;
        let mut ctx_consolidate = false;

        let blen = self.profile.key_bindings.len();
        if let Some(nav_idx) = self.handle_list_keyboard_nav(ui, ListTarget::Keybinds, blen, true) {
            self.scroll_to_item = Some((ListTarget::Keybinds, nav_idx));
        }

        if !ui.ctx().wants_keyboard_input() && self.capture_target.is_none() {
            let (do_cut, do_copy, do_paste) = ui.input(|i| {
                (
                    i.modifiers.ctrl && i.key_pressed(egui::Key::X),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::C),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::V),
                )
            });
            if do_cut && !self.sel_binds.is_empty() {
                ctx_cut = true;
            }
            if do_copy && !self.sel_binds.is_empty() {
                ctx_copy = true;
            }
            if do_paste && !self.bind_clipboard.is_empty() {
                ctx_paste = true;
            }
        }

        pal.card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t.nav_keybinds).strong());
                self.hint_icon(
                    ui,
                    t.tip_keybinds_list,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("＋").clicked() {
                        self.push_undo_snapshot();
                        let ins = insert_index_for(
                            &self.sel_binds.items,
                            self.sel_binds.cursor,
                            self.profile.key_bindings.len(),
                        );
                        self.profile.key_bindings.insert(
                            ins,
                            KeyBinding {
                                name: format!("操作{}", self.profile.key_bindings.len() + 1),
                                combo: KeyCombo::single(KeyCode::Space),
                            },
                        );
                        self.sel_binds.select_only(ins);
                        self.focused_list = Some(ListTarget::Keybinds);
                        self.trigger_item_highlight(ListTarget::Keybinds, ins);
                        changed = true;
                    }
                    if self.sel_binds.len() >= 2 && ui.button("合併選定").clicked() {
                        ctx_consolidate = true;
                    }
                    if ui.button(t.btn_export).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name("keybinds.json")
                            .add_filter("Keybinds JSON", &["json"])
                            .save_file()
                        {
                            if let Ok(json) = serde_json::to_string_pretty(&self.profile.key_bindings)
                            {
                                if std::fs::write(path, json).is_ok() {
                                    self.toast("已匯出鍵位");
                                }
                            }
                        }
                    }
                    if ui.button(t.btn_import).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Keybinds JSON", &["json"])
                            .pick_file()
                        {
                            if let Ok(text) = std::fs::read_to_string(path) {
                                if let Ok(list) = serde_json::from_str::<Vec<KeyBinding>>(&text) {
                                    self.push_undo_snapshot();
                                    self.profile.key_bindings = config::merge_key_bindings(
                                        &self.profile.key_bindings,
                                        &list,
                                        true,
                                    );
                                    changed = true;
                                    self.toast("已合併匯入鍵位（保留原有同名鍵位）");
                                }
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.redo_stack.is_empty(),
                            egui::Button::new(RichText::new("↷").size(12.0))
                                .min_size(Vec2::new(22.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.perform_redo();
                    }
                    if ui
                        .add_enabled(
                            !self.undo_stack.is_empty(),
                            egui::Button::new(RichText::new("↶").size(12.0))
                                .min_size(Vec2::new(22.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.perform_undo();
                    }
                });
            });

            ui.add_space(6.0);

            let mut rm_idx: Option<usize> = None;
            let mut cap_req: Option<CaptureTarget> = None;
            let mut move_bind: Option<(usize, usize)> = None;
            let mut row_rects: Vec<(usize, Rect)> = Vec::new();
            let mut row_child_hit: Vec<bool> = Vec::new();

            let list_h = (ui.available_height() - 10.0).max(160.0);
            let scroll_out = egui::ScrollArea::vertical()
                .id_salt("scroll_keybinds")
                .drag_to_scroll(false)
                .max_height(list_h)
                .show(ui, |ui| {
                    ui.set_min_height((list_h - 6.0).max(80.0));
                    let bind_len = self.profile.key_bindings.len();
                    let bind_top_y = ui.cursor().top();
                    let bind_pitch =
                        if self.drag_measured_pitch > 10.0 && self.bind_drag_src.is_some() {
                            self.drag_measured_pitch
                        } else {
                            39.0
                        };
                    if let (Some(_), Some(p)) = (self.bind_drag_src, pointer_pos) {
                        let max_slot = bind_len.saturating_sub(1);
                        self.drag_hover_idx = Some(compute_drag_slot(
                            p.y,
                            bind_top_y,
                            bind_pitch,
                            max_slot,
                            self.drag_hover_idx,
                        ));
                    }
                    let mut visual_b = 0usize;
                    for idx in 0..bind_len {
                        if let Some(src) = self.bind_drag_src {
                            if src == idx {
                                continue;
                            }
                            if self.drag_hover_idx == Some(visual_b) {
                                let _ = draw_drop_slot_placeholder(
                                    ui,
                                    ("bind_slot", visual_b),
                                    34.0,
                                    &pal,
                                );
                            }
                        }

                        let is_sel = self.sel_binds.contains(idx);
                        let mut child_hit = false;
                        let row_resp = pal.row(is_sel).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let handle = ui.add(
                                    egui::Label::new(
                                        RichText::new("⠿").color(pal.text_muted).size(15.0),
                                    )
                                    .sense(egui::Sense::click_and_drag()),
                                );
                                if self.bind_drag_src.is_none()
                                    && (handle.is_pointer_button_down_on() || handle.drag_started())
                                {
                                    self.bind_drag_src = Some(idx);
                                    self.drag_hover_idx = Some(idx);
                                    self.drag_ghost_label =
                                        self.profile.key_bindings[idx].name.clone();
                                    child_hit = true;
                                }

                                let mut sel = is_sel;
                                let cb = ui.checkbox(&mut sel, "");
                                if cb.clicked() || cb.changed() {
                                    child_hit = true;
                                }
                                if cb.changed() {
                                    if sel {
                                        self.sel_binds.items.insert(idx);
                                        self.sel_binds.cursor = Some(idx);
                                    } else {
                                        self.sel_binds.items.remove(&idx);
                                    }
                                }

                                ui.label(
                                    RichText::new(format!("{:02}.", idx + 1)).color(pal.text_muted),
                                );
                                let old_bind_name = self.profile.key_bindings[idx].name.clone();
                                let te = ui.add(
                                    egui::TextEdit::singleline(
                                        &mut self.profile.key_bindings[idx].name,
                                    )
                                    .desired_width(135.0),
                                );
                                if te.hovered() || te.has_focus() {
                                    child_hit = true;
                                }
                                if te.changed() {
                                    let new_bind_name = self.profile.key_bindings[idx].name.clone();
                                    if !old_bind_name.is_empty() && new_bind_name != old_bind_name {
                                        for rule in &mut self.profile.rules {
                                            for st in &mut rule.steps {
                                                if let MacroAction::NamedTap { ref mut action_name, .. } = st.action {
                                                    if *action_name == old_bind_name {
                                                        *action_name = new_bind_name.clone();
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    changed = true;
                                }

                                ui.label(RichText::new("→").color(pal.text_muted));

                                let disp = self.profile.key_bindings[idx].combo.display();
                                let is_cap =
                                    self.capture_target == Some(CaptureTarget::BindingKey(idx));
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(if is_cap {
                                                t.btn_capturing.to_string()
                                            } else {
                                                disp
                                            })
                                            .color(if is_cap {
                                                pal.accent_fg()
                                            } else {
                                                pal.text_main
                                            }),
                                        )
                                        .fill(if is_cap { pal.accent } else { pal.bg_card })
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(105.0, 25.0)),
                                    )
                                    .clicked()
                                {
                                    if is_cap {
                                        self.cancel_capture();
                                    } else {
                                        cap_req = Some(CaptureTarget::BindingKey(idx));
                                    }
                                    child_hit = true;
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if red_delete_button(ui, "✕", &pal).clicked() {
                                            rm_idx = Some(idx);
                                            child_hit = true;
                                        }
                                    },
                                );
                            });
                        });

                        let rr = row_resp.response.rect;
                        row_rects.push((idx, rr));
                        row_child_hit.push(child_hit);
                        if self.scroll_to_item == Some((ListTarget::Keybinds, idx)) {
                            row_resp.response.scroll_to_me(Some(egui::Align::Center));
                            self.scroll_to_item = None;
                        }
                        if self.settings.highlight_new_item {
                            if let Some((ListTarget::Keybinds, fi, ts)) = self.flash_item {
                                if fi == idx {
                                    paint_new_item_glow(ui, rr, ts.elapsed().as_secs_f32(), &pal);
                                }
                            }
                        }

                        visual_b += 1;
                        ui.add_space(4.0);
                    }
                    if self.bind_drag_src.is_some() && self.drag_hover_idx == Some(visual_b) {
                        let _ =
                            draw_drop_slot_placeholder(ui, ("bind_slot", visual_b), 34.0, &pal);
                    }
                    if bind_len > 0 && self.bind_drag_src.is_some() {
                        let measured = (ui.cursor().top() - bind_top_y) / (bind_len as f32);
                        if measured > 15.0 && measured < 120.0 {
                            self.drag_measured_pitch = measured;
                        }
                    }
                });

            self.handle_list_pointer_interaction(
                ui,
                ListTarget::Keybinds,
                scroll_out.id,
                scroll_out.inner_rect,
                &row_rects,
                &row_child_hit,
                self.bind_drag_src.is_some(),
            );

            let can_cons = self.sel_binds.len() >= 2;
            let has_bc = !self.bind_clipboard.is_empty();
            self.render_floating_context_menu(ui.ctx(), ListTarget::Keybinds, |ui, close| {
                if can_cons && ui.button("🔗 合併選定鍵位並同步巨集").clicked() {
                    ctx_consolidate = true;
                    *close = true;
                }
                if ui.button(t.ctx_cut).clicked() {
                    ctx_cut = true;
                    *close = true;
                }
                if ui.button(t.ctx_copy).clicked() {
                    ctx_copy = true;
                    *close = true;
                }
                if has_bc && ui.button(t.ctx_paste).clicked() {
                    ctx_paste = true;
                    *close = true;
                }
                ui.separator();
                if ui
                    .button(RichText::new(t.ctx_delete_sel).color(pal.danger))
                    .clicked()
                {
                    ctx_del_sel = true;
                    *close = true;
                }
            });

            if ui.input(|i| i.pointer.any_released()) {
                if let (Some(src), Some(slot)) = (self.bind_drag_src, self.drag_hover_idx) {
                    move_bind = Some((src, slot));
                }
                self.bind_drag_src = None;
                self.drag_hover_idx = None;
                self.drag_ghost_label.clear();
            }
            if let Some((from, slot)) = move_bind {
                self.push_undo_snapshot();
                if apply_visual_reorder(&mut self.profile.key_bindings, from, slot).is_some() {
                    self.sel_binds.clear();
                    changed = true;
                }
            }
            if ctx_consolidate {
                if let Some(&first) = self.sel_binds.items.iter().min() {
                    if let Some(b) = self.profile.key_bindings.get(first) {
                        self.consolidate_name = b.name.clone();
                        self.consolidate_combo = b.combo.clone();
                    }
                }
                self.show_consolidate_modal = true;
            }
            if ctx_copy || ctx_cut {
                let idxs = self.sel_binds.sorted_indices();
                self.bind_clipboard = idxs
                    .iter()
                    .filter_map(|&i| self.profile.key_bindings.get(i).cloned())
                    .collect();
                if ctx_cut {
                    self.push_undo_snapshot();
                    for i in idxs.into_iter().rev() {
                        if i < self.profile.key_bindings.len() {
                            self.profile.key_bindings.remove(i);
                        }
                    }
                    self.sel_binds.clear();
                    changed = true;
                }
            }
            if ctx_paste && !self.bind_clipboard.is_empty() {
                self.push_undo_snapshot();
                let ins = insert_index_for(
                    &self.sel_binds.items,
                    self.sel_binds.cursor,
                    self.profile.key_bindings.len(),
                );
                let mut off = 0usize;
                let mut skipped = 0usize;
                for b in self.bind_clipboard.clone() {
                    if self.profile.key_bindings.iter().any(|x| x.name == b.name) {
                        skipped += 1;
                        continue;
                    }
                    self.profile.key_bindings.insert(ins + off, b);
                    off += 1;
                }
                if skipped > 0 {
                    let m = t.bind_paste_skipped.replace("{}", &skipped.to_string());
                    self.toast(m);
                }
                self.sel_binds.select_only(ins);
                self.trigger_item_highlight(ListTarget::Keybinds, ins);
                changed = true;
            }
            if ctx_del_sel {
                self.push_undo_snapshot();
                for i in self.sel_binds.sorted_indices().into_iter().rev() {
                    if i < self.profile.key_bindings.len() {
                        self.profile.key_bindings.remove(i);
                    }
                }
                self.sel_binds.clear();
                changed = true;
            }
            if let Some(target) = cap_req {
                self.begin_capture(target);
            }
            if let Some(i) = rm_idx {
                self.push_undo_snapshot();
                self.profile.key_bindings.remove(i);
                self.sel_binds.clear();
                changed = true;
            }
        });

        if changed {
            self.sync_and_save();
        }
    }

    /// Independent Mouse Auto Clicker with unified selection, ↑↓/Shift+↑↓ & full-row right-click
    fn ui_clicker(&mut self, ui: &mut egui::Ui, running: bool) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;
        let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());
        let mut ctx_toggle = false;
        let mut ctx_cut = false;
        let mut ctx_copy = false;
        let mut ctx_paste = false;
        let mut ctx_del_sel = false;

        let plen = self.clicker.points.len();
        if let Some(nav_idx) = self.handle_list_keyboard_nav(ui, ListTarget::ClickPoints, plen, true)
        {
            self.scroll_to_item = Some((ListTarget::ClickPoints, nav_idx));
        }

        if !ui.ctx().wants_keyboard_input() && self.capture_target.is_none() {
            let (do_cut, do_copy, do_paste) = ui.input(|i| {
                (
                    i.modifiers.ctrl && i.key_pressed(egui::Key::X),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::C),
                    i.modifiers.ctrl && i.key_pressed(egui::Key::V),
                )
            });
            if do_cut && !self.sel_points.is_empty() {
                ctx_cut = true;
            }
            if do_copy && !self.sel_points.is_empty() {
                ctx_copy = true;
            }
            if do_paste && !self.point_clipboard.is_empty() {
                ctx_paste = true;
            }
        }

        pal.card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let drag_resp = crosshair_button(ui, 28.0, pal.accent, pal.accent_fg());
                if drag_resp.is_pointer_button_down_on() {
                    self.start_drag(DragMode::ClickPointNew);
                }

                let is_win = self.clicker.default_window_coord;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if compact_text_option(ui, t.clicker_screen, !is_win, &pal).clicked() && is_win
                    {
                        self.clicker.default_window_coord = false;
                        changed = true;
                    }
                    ui.label(RichText::new("|").size(12.0).color(pal.border));
                    if compact_text_option(ui, t.clicker_window, is_win, &pal).clicked() && !is_win
                    {
                        self.clicker.default_window_coord = true;
                        changed = true;
                    }
                });

                let hk = self.clicker.hotkey.display();
                self.capture_button(
                    ui,
                    CaptureTarget::ClickerHotkey,
                    format!("{} {}", t.clicker_hotkey, hk),
                );
                self.hint_icon(
                    ui,
                    t.tip_clicker_hotkey,
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_active = running && self.clicker.enabled;
                    ui.add_enabled_ui(self.clicker.enabled, |ui| {
                        let mut sw = is_active;
                        if toggle_switch(ui, &mut sw, &pal).clicked() {
                            self.engine.toggle_clicker();
                        }
                        ui.label(
                            RichText::new(if is_active { t.status_on } else { t.status_off })
                                .size(12.0)
                                .strong()
                                .color(if is_active { pal.dot_on } else { pal.text_muted }),
                        );
                    });
                    ui.separator();
                    if ui.checkbox(&mut self.clicker.enabled, t.clicker_enable_func).changed() {
                        changed = true;
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut picked_clicker: Option<String> = None;
                let cur_click_display = self
                    .settings
                    .active_clicker_file
                    .strip_suffix(".json")
                    .unwrap_or(&self.settings.active_clicker_file)
                    .to_string();
                let cur_click = if cur_click_display.is_empty() {
                    "選擇檔案".to_string()
                } else {
                    cur_click_display.clone()
                };
                egui::ComboBox::from_id_salt("clicker_preset_sel")
                    .selected_text(RichText::new(cur_click).size(12.0))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for fname in &self.clicker_presets {
                            let label = fname.strip_suffix(".json").unwrap_or(fname);
                            if ui
                                .selectable_label(*fname == self.settings.active_clicker_file, label)
                                .clicked()
                            {
                                picked_clicker = Some(fname.clone());
                            }
                        }
                    });
                if let Some(fname) = picked_clicker {
                    let path = config::clickers_dir().join(&fname);
                    if let Ok(cfg) = config::load_clicker_preset(&path) {
                        self.clicker = cfg;
                        self.sel_points.clear();
                        self.settings.active_clicker_file = fname.clone();
                        config::save_settings(&self.settings);
                        self.sync_clicker_and_save();
                        self.toast(format!(
                            "已載入 {}",
                            fname.strip_suffix(".json").unwrap_or(&fname)
                        ));
                    }
                }

                if ui.small_button("📂").clicked() {
                    let dir = config::clickers_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
                if ui.small_button("＋").clicked() {
                    self.new_clicker_name.clear();
                    self.show_new_clicker_modal = true;
                }
                if ui.small_button(t.btn_save).clicked() {
                    self.sync_clicker_and_save();
                    self.toast(t.btn_save);
                }
                if ui.small_button(t.btn_import).clicked() {
                    let _ = std::fs::create_dir_all(config::clickers_dir());
                    if let Some(path) = rfd::FileDialog::new()
                        .set_directory(config::clickers_dir())
                        .add_filter("Mouse Clicker JSON", &["json"])
                        .pick_file()
                    {
                        if let Ok(cfg) = config::load_clicker_preset(&path) {
                            self.push_clicker_undo();
                            self.clicker = cfg;
                            self.sync_clicker_and_save();
                            self.toast(t.btn_import);
                        }
                    }
                }
                if !self.settings.active_clicker_file.is_empty()
                    && ui.small_button(t.btn_rename).clicked()
                {
                    self.clicker_rename_draft = cur_click_display;
                    self.show_clicker_rename_modal = true;
                }
                if red_delete_button(ui, t.btn_del, &pal).clicked() {
                    if self.clicker_presets.len() > 1 {
                        self.show_delete_clicker_modal = true;
                    } else {
                        self.toast("至少需保留 1 個滑鼠設定檔");
                    }
                }
            });
        });

        ui.add_space(8.0);

        pal.card().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        t.clicker_points_title,
                        self.clicker.points.len()
                    ))
                    .strong(),
                );
                self.hint_icon(
                    ui,
                    t.tip_clicker_points,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if red_delete_button(ui, t.btn_clear, &pal).clicked() {
                        self.push_clicker_undo();
                        self.clicker.points.clear();
                        self.sel_points.clear();
                        changed = true;
                    }
                    if ui.button(t.btn_save).clicked() {
                        self.sync_clicker_and_save();
                        self.toast("已儲存");
                    }
                    if ui
                        .add_enabled(
                            !self.clicker_redo.is_empty(),
                            egui::Button::new(RichText::new("↷").size(12.0))
                                .min_size(Vec2::new(22.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.perform_clicker_redo();
                    }
                    if ui
                        .add_enabled(
                            !self.clicker_undo.is_empty(),
                            egui::Button::new(RichText::new("↶").size(12.0))
                                .min_size(Vec2::new(22.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.perform_clicker_undo();
                    }
                });
            });
            ui.add_space(6.0);

            if self.clicker.points.is_empty() {
                ui.label(
                    RichText::new(t.clicker_empty_hint)
                        .size(12.0)
                        .color(pal.text_muted),
                );
            } else {
                let mut remove_idx: Option<usize> = None;
                let mut move_pt: Option<(usize, usize)> = None;
                let mut repick_idx: Option<usize> = None;
                let mut row_rects: Vec<(usize, Rect)> = Vec::new();
                let mut row_child_hit: Vec<bool> = Vec::new();

                let list_h = (ui.available_height() - 10.0).max(160.0);
                let scroll_out = egui::ScrollArea::vertical()
                    .id_salt("scroll_clicker_points")
                    .drag_to_scroll(false)
                    .max_height(list_h)
                    .show(ui, |ui| {
                        ui.set_min_height((list_h - 6.0).max(80.0));
                        let pt_len = self.clicker.points.len();
                        let pt_top_y = ui.cursor().top();
                        let pt_pitch =
                            if self.drag_measured_pitch > 10.0 && self.point_drag_src.is_some() {
                                self.drag_measured_pitch
                            } else {
                                37.0
                            };
                        if let (Some(_), Some(p)) = (self.point_drag_src, pointer_pos) {
                            let max_slot = pt_len.saturating_sub(1);
                            self.drag_hover_idx = Some(compute_drag_slot(
                                p.y,
                                pt_top_y,
                                pt_pitch,
                                max_slot,
                                self.drag_hover_idx,
                            ));
                        }

                        let mut visual_p = 0usize;
                        for i in 0..pt_len {
                            if let Some(src) = self.point_drag_src {
                                if src == i {
                                    continue;
                                }
                                if self.drag_hover_idx == Some(visual_p) {
                                    let _ = draw_drop_slot_placeholder(
                                        ui,
                                        ("pt_slot", visual_p),
                                        32.0,
                                        &pal,
                                    );
                                }
                            }

                            let is_sel = self.sel_points.contains(i);
                            let pt = &mut self.clicker.points[i];
                            let is_en = pt.enabled;
                            let pt_hov_id = ui.make_persistent_id(("pt_row_hov", i));
                            let pt_was_hov = ui
                                .ctx()
                                .data(|d| d.get_temp::<bool>(pt_hov_id))
                                .unwrap_or(false);
                            let (row_fill, row_stroke) =
                                pal.item_surface(pal.bg_row, is_en, is_sel, pt_was_hov);
                            let mut child_hit = false;
                            let row_resp = egui::Frame::none()
                                .fill(row_fill)
                                .rounding(Rounding::same(6.0))
                                .stroke(row_stroke)
                                .inner_margin(egui::Margin::symmetric(9.0, 5.0))
                                .show(ui, |ui| {
                                    if !is_en {
                                        ui.multiply_opacity(0.72);
                                    }
                                    ui.horizontal(|ui| {
                                        let handle = ui.add(
                                            egui::Label::new(
                                                RichText::new("⠿")
                                                    .color(pal.text_muted)
                                                    .size(15.0),
                                            )
                                            .sense(egui::Sense::click_and_drag()),
                                        );
                                        if self.point_drag_src.is_none()
                                            && (handle.is_pointer_button_down_on()
                                                || handle.drag_started())
                                        {
                                            self.point_drag_src = Some(i);
                                            self.drag_hover_idx = Some(i);
                                            self.drag_ghost_label = pt.note.clone();
                                            child_hit = true;
                                        }

                                        let cb = ui.checkbox(&mut pt.enabled, "");
                                        if cb.clicked() || cb.changed() {
                                            child_hit = true;
                                        }
                                        changed |= cb.changed();
                                        ui.label(
                                            RichText::new(format!("{}.", i + 1))
                                                .color(pal.text_muted),
                                        );
                                        let te = ui.add(
                                            egui::TextEdit::singleline(&mut pt.note)
                                                .desired_width(68.0)
                                                .hint_text("備註"),
                                        );
                                        if te.hovered() || te.has_focus() {
                                            child_hit = true;
                                        }
                                        changed |= te.changed();

                                        if ui
                                            .small_button(if pt.use_window_coord {
                                                t.clicker_window
                                            } else {
                                                t.clicker_screen
                                            })
                                            .clicked()
                                        {
                                            pt.use_window_coord = !pt.use_window_coord;
                                            changed = true;
                                            child_hit = true;
                                        }

                                        let (rx, ry) = if pt.use_window_coord {
                                            (
                                                ui.add(
                                                    egui::DragValue::new(&mut pt.client_x)
                                                        .prefix("X:"),
                                                ),
                                                ui.add(
                                                    egui::DragValue::new(&mut pt.client_y)
                                                        .prefix("Y:"),
                                                ),
                                            )
                                        } else {
                                            (
                                                ui.add(
                                                    egui::DragValue::new(&mut pt.x).prefix("X:"),
                                                ),
                                                ui.add(
                                                    egui::DragValue::new(&mut pt.y).prefix("Y:"),
                                                ),
                                            )
                                        };
                                        if rx.hovered() || ry.hovered() {
                                            child_hit = true;
                                        }
                                        changed |= rx.changed() || ry.changed();

                                        let cur_label = match (pt.button, pt.double_click) {
                                            (MouseButton::Left, false) => t.clicker_left,
                                            (MouseButton::Left, true) => t.clicker_left_dbl,
                                            (MouseButton::Right, false) => t.clicker_right,
                                            (MouseButton::Right, true) => t.clicker_right_dbl,
                                            (MouseButton::Middle, _) => t.clicker_middle,
                                        };
                                        let cb_act =
                                            egui::ComboBox::from_id_salt(format!("pt_act_{}", i))
                                                .selected_text(cur_label)
                                                .width(72.0)
                                                .show_ui(ui, |ui| {
                                                    for (lbl, b, dbl) in [
                                                        (t.clicker_left, MouseButton::Left, false),
                                                        (t.clicker_left_dbl, MouseButton::Left, true),
                                                        (t.clicker_right, MouseButton::Right, false),
                                                        (t.clicker_right_dbl, MouseButton::Right, true),
                                                        (t.clicker_middle, MouseButton::Middle, false),
                                                    ] {
                                                        if ui
                                                            .selectable_label(
                                                                pt.button == b
                                                                    && pt.double_click == dbl,
                                                                lbl,
                                                            )
                                                            .clicked()
                                                        {
                                                            pt.button = b;
                                                            pt.double_click = dbl;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        if cb_act.response.hovered() {
                                            child_hit = true;
                                        }

                                        let dd = ui.add(
                                            egui::DragValue::new(&mut pt.delay_ms)
                                                .range(1..=60000)
                                                .suffix("ms"),
                                        );
                                        if dd.hovered() {
                                            child_hit = true;
                                        }
                                        changed |= dd.changed();

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if red_delete_button(ui, "✕", &pal).clicked() {
                                                    remove_idx = Some(i);
                                                    child_hit = true;
                                                }
                                                let rep = crosshair_button(
                                                    ui,
                                                    20.0,
                                                    pal.bg_card,
                                                    pal.accent,
                                                );
                                                if rep.is_pointer_button_down_on() {
                                                    repick_idx = Some(i);
                                                    child_hit = true;
                                                }
                                                if !pt.target_exe.is_empty() {
                                                    ui.label(
                                                        RichText::new(&pt.target_exe)
                                                            .size(11.0)
                                                            .color(pal.dot_on),
                                                    );
                                                }
                                                if !is_en {
                                                    ui.label(
                                                        RichText::new(t.status_disabled_tag)
                                                            .size(11.0)
                                                            .color(pal.text_muted),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });

                            let rr = row_resp.response.rect;
                            let pt_now_hov = ui.rect_contains_pointer(rr);
                            if pt_now_hov != pt_was_hov {
                                ui.ctx().data_mut(|d| d.insert_temp(pt_hov_id, pt_now_hov));
                                ui.ctx().request_repaint();
                            }
                            row_rects.push((i, rr));
                            row_child_hit.push(child_hit);
                            if self.scroll_to_item == Some((ListTarget::ClickPoints, i)) {
                                row_resp.response.scroll_to_me(Some(egui::Align::Center));
                                self.scroll_to_item = None;
                            }
                            if self.settings.highlight_new_item {
                                if let Some((ListTarget::ClickPoints, fi, ts)) = self.flash_item {
                                    if fi == i {
                                        paint_new_item_glow(
                                            ui,
                                            rr,
                                            ts.elapsed().as_secs_f32(),
                                            &pal,
                                        );
                                    }
                                }
                            }

                            visual_p += 1;
                            ui.add_space(3.0);
                        }
                        if self.point_drag_src.is_some() && self.drag_hover_idx == Some(visual_p) {
                            let _ =
                                draw_drop_slot_placeholder(ui, ("pt_slot", visual_p), 32.0, &pal);
                        }
                        if pt_len > 0 && self.point_drag_src.is_some() {
                            let measured = (ui.cursor().top() - pt_top_y) / (pt_len as f32);
                            if measured > 15.0 && measured < 120.0 {
                                self.drag_measured_pitch = measured;
                            }
                        }
                    });

                self.handle_list_pointer_interaction(
                    ui,
                    ListTarget::ClickPoints,
                    scroll_out.id,
                    scroll_out.inner_rect,
                    &row_rects,
                    &row_child_hit,
                    self.point_drag_src.is_some(),
                );

                let cur_en = self
                    .sel_points
                    .cursor
                    .and_then(|i| self.clicker.points.get(i))
                    .map(|p| p.enabled)
                    .unwrap_or(true);
                let has_pc = !self.point_clipboard.is_empty();
                self.render_floating_context_menu(
                    ui.ctx(),
                    ListTarget::ClickPoints,
                    |ui, close| {
                        if ui
                            .button(if cur_en { t.ctx_disable_sel } else { t.ctx_enable_sel })
                            .clicked()
                        {
                            ctx_toggle = true;
                            *close = true;
                        }
                        if ui.button(t.ctx_cut).clicked() {
                            ctx_cut = true;
                            *close = true;
                        }
                        if ui.button(t.ctx_copy).clicked() {
                            ctx_copy = true;
                            *close = true;
                        }
                        if has_pc && ui.button(t.ctx_paste).clicked() {
                            ctx_paste = true;
                            *close = true;
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new(t.ctx_delete_sel).color(pal.danger))
                            .clicked()
                        {
                            ctx_del_sel = true;
                            *close = true;
                        }
                    },
                );
                if !ui.ctx().wants_keyboard_input()
                    && self.capture_target.is_none()
                    && self.focused_list == Some(ListTarget::ClickPoints)
                    && !self.sel_points.is_empty()
                    && ui.input(|i| i.key_pressed(egui::Key::Delete))
                {
                    ctx_del_sel = true;
                }

                if ui.input(|inp| inp.pointer.any_released()) {
                    if let (Some(src), Some(slot)) = (self.point_drag_src, self.drag_hover_idx) {
                        move_pt = Some((src, slot));
                    }
                    self.point_drag_src = None;
                    self.drag_hover_idx = None;
                    self.drag_ghost_label.clear();
                }
                if let Some(idx) = repick_idx {
                    self.start_drag(DragMode::ClickPointRepick(idx));
                }
                if let Some((from, slot)) = move_pt {
                    self.push_clicker_undo();
                    if apply_visual_reorder(&mut self.clicker.points, from, slot).is_some() {
                        self.sel_points.clear();
                        changed = true;
                    }
                }
                if ctx_toggle {
                    self.push_clicker_undo();
                    for i in self.sel_points.sorted_indices() {
                        if let Some(pt) = self.clicker.points.get_mut(i) {
                            pt.enabled = !pt.enabled;
                        }
                    }
                    changed = true;
                }
                if ctx_copy || ctx_cut {
                    let idxs = self.sel_points.sorted_indices();
                    self.point_clipboard = idxs
                        .iter()
                        .filter_map(|&i| self.clicker.points.get(i).cloned())
                        .collect();
                    if ctx_cut {
                        self.push_clicker_undo();
                        for i in idxs.into_iter().rev() {
                            if i < self.clicker.points.len() {
                                self.clicker.points.remove(i);
                            }
                        }
                        self.sel_points.clear();
                        changed = true;
                    }
                }
                if ctx_paste && !self.point_clipboard.is_empty() {
                    self.push_clicker_undo();
                    let ins = insert_index_for(
                        &self.sel_points.items,
                        self.sel_points.cursor,
                        self.clicker.points.len(),
                    );
                    for (off, pt) in self.point_clipboard.iter().cloned().enumerate() {
                        self.clicker.points.insert(ins + off, pt);
                    }
                    self.sel_points.select_only(ins);
                    self.trigger_item_highlight(ListTarget::ClickPoints, ins);
                    changed = true;
                }
                if ctx_del_sel {
                    self.push_clicker_undo();
                    for i in self.sel_points.sorted_indices().into_iter().rev() {
                        if i < self.clicker.points.len() {
                            self.clicker.points.remove(i);
                        }
                    }
                    self.sel_points.clear();
                    changed = true;
                }
                if let Some(rm) = remove_idx {
                    self.push_clicker_undo();
                    self.clicker.points.remove(rm);
                    self.sel_points.clear();
                    changed = true;
                }
            }
        });

        if changed {
            self.sync_clicker_and_save();
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        let pal = self.pal;
        let t = self.t();

        // Update Progress Modal with Auto-Relaunch checkbox + Cancel / Finish & Close (#2)
        if self.show_update_modal {
            let (prog, status_msg) = self
                .update_progress
                .lock()
                .map(|g| g.clone())
                .unwrap_or((0.0, String::new()));
            let is_ready = self.update_downloaded_path.is_some();
            let mut open = self.show_update_modal;
            let mut cancel_clicked = false;
            let mut finish_close_clicked = false;
            let mut finish_relaunch_clicked = false;

            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                open = false;
            }
            egui::Window::new(format!("⬇ YumeKey {} Update", self.update_modal_version))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(320.0);
                    ui.label(RichText::new(&status_msg).size(12.0).color(pal.text_main));
                    ui.add_space(6.0);
                    ui.add(
                        egui::ProgressBar::new(prog.clamp(0.0, 1.0))
                            .show_percentage()
                            .animate(self.update_downloading),
                    );
                    ui.add_space(6.0);
                    let auto_lbl = self.t().update_auto_relaunch_chk;
                    ui.checkbox(&mut self.update_auto_relaunch, auto_lbl);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if is_ready {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(self.t().update_finish_relaunch)
                                            .color(pal.accent_fg()),
                                    )
                                    .fill(pal.accent),
                                )
                                .clicked()
                            {
                                finish_relaunch_clicked = true;
                            }
                            if ui.button(self.t().update_finish_close).clicked() {
                                finish_close_clicked = true;
                            }
                        } else {
                            if ui.button(self.t().update_cancel).clicked() {
                                cancel_clicked = true;
                            }
                        }
                    });
                });

            if !open {
                if is_ready {
                    finish_close_clicked = true;
                } else {
                    cancel_clicked = true;
                }
            }
            if cancel_clicked {
                self.update_cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                self.update_downloading = false;
                self.show_update_modal = false;
                if let Some(p) = self.update_downloaded_path.take() {
                    let _ = std::fs::remove_file(p);
                }
            } else if finish_relaunch_clicked || finish_close_clicked {
                if let Some(new_path) = self.update_downloaded_path.take() {
                    config::save_settings(&self.settings);
                    let target_ver = self
                        .available_update
                        .as_ref()
                        .map(|u| u.version.as_str())
                        .unwrap_or("latest");
                    match engine::apply_downloaded_update(
                        &new_path,
                        finish_relaunch_clicked,
                        target_ver,
                    ) {
                        Ok(()) => std::process::exit(0),
                        Err(e) => {
                            self.show_update_modal = false;
                            self.toast(e);
                        }
                    }
                }
            }
            if self.update_downloading {
                ctx.request_repaint();
            }
        }

        // 2-Layer Floating Typing Behavior Popup + Right-Side Flyout Dropdown (#3, #4, #5)
        if self.show_typing_popup {
            let mut close_typing = !ctx.input(|i| i.focused);
            let mut typing_changed = false;
            let mut flyout_rect = Rect::NOTHING;

            let area_resp = egui::Area::new(egui::Id::new("typing_behavior_floating_panel"))
                .order(egui::Order::Foreground)
                .fixed_pos(self.typing_popup_anchor)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(pal.bg_card)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_min_width(240.0);
                            ui.set_max_width(255.0);
                            ui.horizontal(|ui| {
                                ui.label(pal.styled(t.typing_popup_title, TextRole::Heading2, false));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✕").clicked() {
                                        close_typing = true;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let is_pause = matches!(
                                self.profile.typing_behavior,
                                crate::config::TypingBehavior::PauseMacros
                            );
                            let is_keep = matches!(
                                self.profile.typing_behavior,
                                crate::config::TypingBehavior::KeepRunning
                            );
                            let is_switch = matches!(
                                self.profile.typing_behavior,
                                crate::config::TypingBehavior::SwitchProfile(_)
                            );
                            if ui.radio(is_pause, t.typing_opt_pause).clicked() && !is_pause {
                                self.profile.typing_behavior =
                                    crate::config::TypingBehavior::PauseMacros;
                                typing_changed = true;
                            }
                            if ui.radio(is_keep, t.typing_opt_keep).clicked() && !is_keep {
                                self.profile.typing_behavior =
                                    crate::config::TypingBehavior::KeepRunning;
                                typing_changed = true;
                            }
                            if ui.radio(is_switch, t.typing_opt_switch).clicked() && !is_switch {
                                let chosen = if !self.profile.typing_switch_target.is_empty()
                                    && self.profile.typing_switch_target != self.active_file
                                {
                                    self.profile.typing_switch_target.clone()
                                } else {
                                    self.profiles
                                        .iter()
                                        .find(|(f, _)| *f != self.active_file)
                                        .map(|(f, _)| f.clone())
                                        .unwrap_or_default()
                                };
                                self.profile.typing_switch_target = chosen.clone();
                                self.profile.typing_behavior =
                                    crate::config::TypingBehavior::SwitchProfile(chosen);
                                typing_changed = true;
                            }

                            let cur_tf = match &self.profile.typing_behavior {
                                crate::config::TypingBehavior::SwitchProfile(f) if !f.is_empty() => {
                                    f.clone()
                                }
                                _ => self.profile.typing_switch_target.clone(),
                            };
                            let cur_lbl = self
                                .profiles
                                .iter()
                                .find(|(f, _)| *f == cur_tf)
                                .map(|(_, p)| p.name.clone())
                                .unwrap_or_else(|| t.typing_select_profile.to_string());
                            ui.add_space(2.0);
                            let dd_btn = ui.add(
                                egui::Button::new(
                                    RichText::new(format!(
                                        "{}  {}",
                                        cur_lbl,
                                        if self.typing_dropdown_open { "▸" } else { "▾" }
                                    ))
                                    .size(11.5)
                                    .color(if is_switch { pal.text_main } else { pal.text_muted }),
                                )
                                .fill(pal.bg_row)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if self.typing_dropdown_open { pal.accent } else { pal.soft_border() },
                                ))
                                .rounding(Rounding::same(5.0))
                                .min_size(Vec2::new(220.0, 24.0)),
                            );
                            if dd_btn.clicked() {
                                self.typing_dropdown_open = !self.typing_dropdown_open;
                            }

                            ui.label(
                                RichText::new(t.typing_safe_note)
                                    .size(10.5)
                                    .color(pal.text_muted),
                            );
                            ui.separator();
                            typing_changed |= ui
                                .checkbox(
                                    &mut self.profile.typing_unlock_alt_tab,
                                    t.typing_unlock_alttab,
                                )
                                .changed();
                            typing_changed |= ui
                                .checkbox(
                                    &mut self.profile.typing_guard_in_global,
                                    t.typing_in_global,
                                )
                                .changed();
                        });
                });
            let main_rect = area_resp.response.rect;

            // Layer 2: Separate floating flyout dropdown to the RIGHT of the popup (never stretches parent!)
            if self.typing_dropdown_open {
                let cur_tf = match &self.profile.typing_behavior {
                    crate::config::TypingBehavior::SwitchProfile(f) if !f.is_empty() => f.clone(),
                    _ => self.profile.typing_switch_target.clone(),
                };
                let fly_pos = Pos2::new(main_rect.right() + 6.0, main_rect.top());
                let fly_resp = egui::Area::new(egui::Id::new("typing_dropdown_flyout_panel"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(fly_pos)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(pal.bg_card)
                            .stroke(Stroke::new(1.0_f32, pal.accent))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(6.0))
                            .show(ui, |ui| {
                                ui.set_min_width(155.0);
                                ui.set_max_width(185.0);
                                egui::ScrollArea::vertical()
                                    .max_height(210.0)
                                    .id_salt("typing_flyout_scroll")
                                    .show(ui, |ui| {
                                        let mut has_any = false;
                                        for (f, p) in &self.profiles {
                                            if *f == self.active_file {
                                                continue;
                                            }
                                            has_any = true;
                                            if ui.selectable_label(cur_tf == *f, &p.name).clicked() {
                                                self.profile.typing_switch_target = f.clone();
                                                self.profile.typing_behavior =
                                                    crate::config::TypingBehavior::SwitchProfile(
                                                        f.clone(),
                                                    );
                                                self.typing_dropdown_open = false;
                                                typing_changed = true;
                                            }
                                        }
                                        if !has_any {
                                            ui.label(
                                                RichText::new(t.typing_no_other_profile)
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            );
                                        }
                                    });
                            });
                    });
                flyout_rect = fly_resp.response.rect;
            }

            // Close when clicking outside BOTH the main popup and the flyout dropdown (#3, #5)
            if ctx.input(|i| i.pointer.primary_pressed()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    let in_main = main_rect.contains(pos);
                    let in_fly = self.typing_dropdown_open && flyout_rect.contains(pos);
                    if !in_main && !in_fly {
                        close_typing = true;
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                close_typing = true;
            }

            if typing_changed {
                self.sync_and_save();
            }
            if close_typing {
                self.show_typing_popup = false;
                self.typing_dropdown_open = false;
                self.sync_and_save();
            }
        }

        if self.show_alttab_popup {
            let mut at_changed = false;
            let mut close_at = false;
            let area_resp = egui::Area::new(egui::Id::new("alttab_guard_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(self.alttab_popup_anchor)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(pal.bg_card)
                        .stroke(Stroke::new(1.0_f32, pal.accent))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_min_width(220.0);
                            ui.set_max_width(260.0);
                            ui.label(
                                RichText::new(t.alttab_popup_title)
                                    .size(12.5)
                                    .strong()
                                    .color(pal.text_main),
                            );
                            ui.add_space(4.0);
                            at_changed |= ui
                                .checkbox(
                                    &mut self.profile.alt_tab_lock_in_global,
                                    t.alttab_in_global,
                                )
                                .changed();
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(t.alttab_default_off_note)
                                    .size(10.5)
                                    .color(pal.text_muted),
                            );
                        });
                });
            let main_rect = area_resp.response.rect;
            if ctx.input(|i| i.pointer.primary_pressed()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    if !main_rect.contains(pos) {
                        close_at = true;
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                close_at = true;
            }
            if at_changed {
                self.sync_and_save();
            }
            if close_at {
                self.show_alttab_popup = false;
                self.sync_and_save();
            }
        }

        // Rename Single Macro Modal (triggered by double-click, right-click, or F2 #2)
        if let Some((ridx, mut draft)) = self.rename_rule_modal.take() {
            let mut keep = true;
            let mut commit = false;
            egui::Window::new(t.btn_rename)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t.modal_profile_name);
                        let te = ui.add(
                            egui::TextEdit::singleline(&mut draft).desired_width(200.0),
                        );
                        te.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            commit = true;
                            keep = false;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            keep = false;
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(t.modal_btn_ok).clicked() {
                            commit = true;
                            keep = false;
                        }
                        if ui.button(t.modal_btn_cancel).clicked() {
                            keep = false;
                        }
                    });
                });
            if commit {
                let trimmed = draft.trim().to_string();
                if !trimmed.is_empty() && ridx < self.profile.rules.len() {
                    self.push_undo_snapshot();
                    self.profile.rules[ridx].name = trimmed.clone();
                    self.sync_and_save();
                    self.toast(format!("已重新命名 → {}", trimmed));
                }
            } else if keep {
                self.rename_rule_modal = Some((ridx, draft));
            }
        }

        if let Some((ridx, sidx)) = self.step_comment_target {
            egui::Window::new(format!("步驟 {:02} 留言", sidx + 1))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("輸入此步驟的簡短留言（不影響巨集執行，可在「📌 備註」快速跳轉）：");
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.step_comment_draft)
                            .desired_width(260.0),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("確定").clicked() {
                            self.push_undo_snapshot();
                            if let Some(rule) = self.profile.rules.get_mut(ridx) {
                                if let Some(st) = rule.steps.get_mut(sidx) {
                                    st.comment = self.step_comment_draft.trim().to_string();
                                }
                            }
                            self.step_comment_target = None;
                            self.sync_and_save();
                        }
                        if ui.button("清除留言").clicked() {
                            self.push_undo_snapshot();
                            if let Some(rule) = self.profile.rules.get_mut(ridx) {
                                if let Some(st) = rule.steps.get_mut(sidx) {
                                    st.comment.clear();
                                }
                            }
                            self.step_comment_target = None;
                            self.sync_and_save();
                        }
                        if ui.button(t.modal_btn_cancel).clicked() {
                            self.step_comment_target = None;
                        }
                    });
                });
        }

        if self.show_new_profile_modal {
            let top_y = (ctx.screen_rect().height() * 0.24).clamp(50.0, 220.0);
            egui::Window::new(t.modal_new_profile)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, top_y))
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    let ctrl_z = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z));
                    if ctrl_z {
                        if let Some((n, e, ex, m)) = self.new_profile_undo.pop() {
                            self.new_profile_name = n;
                            self.new_profile_exe = e;
                            self.new_profile_extra_exes = ex;
                            self.new_profile_scope_mode = m;
                            if m != 2 {
                                self.crosshair_multi_mode = m == 1;
                            }
                        }
                    }

                    // Row 1: Simplified 2-mode selector: Standard | Regex + Undo button
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.modal_match_mode).size(11.5).color(pal.text_muted));
                        let is_re = self.new_profile_scope_mode == 2;
                        if ui.selectable_label(!is_re, t.modal_mode_standard).clicked() && is_re {
                            self.new_profile_undo.push((
                                self.new_profile_name.clone(),
                                self.new_profile_exe.clone(),
                                self.new_profile_extra_exes.clone(),
                                self.new_profile_scope_mode,
                            ));
                            self.new_profile_scope_mode =
                                if self.crosshair_multi_mode { 1 } else { 0 };
                            self.regex_cursor_range = None;
                            self.regex_pending_cursor = None;
                        }
                        if ui.selectable_label(is_re, t.modal_mode_regex).clicked() && !is_re {
                            self.new_profile_undo.push((
                                self.new_profile_name.clone(),
                                self.new_profile_exe.clone(),
                                self.new_profile_extra_exes.clone(),
                                self.new_profile_scope_mode,
                            ));
                            self.new_profile_scope_mode = 2;
                            self.regex_cursor_range = None;
                            self.regex_pending_cursor = None;
                        }
                        if self.new_profile_scope_mode == 2 {
                            match engine::validate_regex(&self.new_profile_exe) {
                                Ok(()) => {
                                    ui.label(
                                        RichText::new(t.modal_regex_valid)
                                            .size(11.0)
                                            .color(pal.dot_on),
                                    );
                                }
                                Err(_) => {
                                    ui.label(
                                        RichText::new(t.modal_regex_invalid)
                                            .size(11.0)
                                            .color(pal.dot_off),
                                    );
                                }
                            }
                        }
                        if ui.small_button(t.modal_regex_help_btn).clicked() {
                            self.show_regex_help_modal = !self.show_regex_help_modal;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.new_profile_undo.is_empty(),
                                    egui::Button::new("↩").small(),
                                )
                                .on_hint_hover(self.settings.show_hints, t.modal_undo_tip)
                                .clicked()
                            {
                                if let Some((n, e, ex, m)) = self.new_profile_undo.pop() {
                                    self.new_profile_name = n;
                                    self.new_profile_exe = e;
                                    self.new_profile_extra_exes = ex;
                                    self.new_profile_scope_mode = m;
                                    if m != 2 {
                                        self.crosshair_multi_mode = m == 1;
                                    }
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if self.new_profile_scope_mode == 2 {
                        // Regex Mode: cursor-aware .exe helper (crosshair + running windows popup, no Single/Multi)
                        ui.horizontal(|ui| {
                            ui.label(t.modal_regex_rule);
                            let regex_id = ui.make_persistent_id("new_profile_regex_input");
                            if let Some(pending) = self.regex_pending_cursor.take() {
                                if let Some(mut state) =
                                    egui::text_edit::TextEditState::load(ctx, regex_id)
                                {
                                    state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::one(egui::text::CCursor::new(
                                            pending,
                                        )),
                                    ));
                                    state.store(ctx, regex_id);
                                }
                            }
                            let out = egui::TextEdit::singleline(&mut self.new_profile_exe)
                                .id(regex_id)
                                .desired_width(215.0)
                                .hint_text(t.modal_hint_regex_ex)
                                .show(ui);
                            if let Some(cr) = out.cursor_range {
                                self.regex_cursor_range =
                                    Some((cr.primary.ccursor.index, cr.secondary.ccursor.index));
                            }
                            let drag_w = crosshair_button(ui, 22.0, pal.accent, pal.accent_fg())
                                .on_hint_hover(self.settings.show_hints, t.modal_regex_pick_tip);
                            if drag_w.is_pointer_button_down_on() {
                                self.start_drag(DragMode::TargetWindow);
                            }
                            let popup_id = ui.make_persistent_id("new_prof_regex_win_popup");
                            let popup_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let win_btn = window_picker_button(ui, 22.0, &pal, popup_open)
                                .on_hint_hover(self.settings.show_hints, t.modal_running_windows_tip);
                            if win_btn.clicked() {
                                if !popup_open {
                                    self.running_exes_cache = engine::list_running_window_exes();
                                }
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &win_btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(260.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(180.0)
                                        .id_salt("new_prof_regex_win_scroll")
                                        .show(ui, |ui| {
                                            if self.running_exes_cache.is_empty() {
                                                ui.label(
                                                    RichText::new(t.modal_running_windows_empty)
                                                        .size(11.0)
                                                        .color(pal.text_muted),
                                                );
                                            } else {
                                                let mut picked: Option<String> = None;
                                                for (exe, title) in &self.running_exes_cache {
                                                    let short_t: String =
                                                        title.chars().take(24).collect();
                                                    if ui
                                                        .selectable_label(
                                                            false,
                                                            format!("{} ({})", exe, short_t),
                                                        )
                                                        .clicked()
                                                    {
                                                        picked = Some(exe.clone());
                                                    }
                                                }
                                                if let Some(exe) = picked {
                                                    self.new_profile_undo.push((
                                                        self.new_profile_name.clone(),
                                                        self.new_profile_exe.clone(),
                                                        self.new_profile_extra_exes.clone(),
                                                        self.new_profile_scope_mode,
                                                    ));
                                                    let new_pos = insert_regex_exe_at_cursor(
                                                        &mut self.new_profile_exe,
                                                        self.regex_cursor_range,
                                                        &exe,
                                                    );
                                                    self.regex_cursor_range =
                                                        Some((new_pos, new_pos));
                                                    self.regex_pending_cursor = Some(new_pos);
                                                    if self.new_profile_name.trim().is_empty() {
                                                        let stem = exe
                                                            .strip_suffix(".exe")
                                                            .or_else(|| exe.strip_suffix(".EXE"))
                                                            .unwrap_or(&exe)
                                                            .to_string();
                                                        if !stem.is_empty() {
                                                            self.new_profile_name = stem;
                                                        }
                                                    }
                                                    ui.memory_mut(|m| m.close_popup());
                                                }
                                            }
                                        });
                                },
                            );
                        });
                    } else {
                        // Standard Mode: unified input + Enter button + Crosshair + Single/Multi text dropdown + Running Windows popup
                        ui.horizontal(|ui| {
                            ui.label(t.modal_target_exe);
                            let exe_edit = ui.add(
                                egui::TextEdit::singleline(&mut self.extra_exe_draft)
                                    .desired_width(145.0)
                                    .hint_text(t.modal_hint_exe_opt),
                            );
                            let enter_pressed = exe_edit.lost_focus()
                                && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                            if enter_pressed {
                                if enter_pressed {
                                    ctx.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                                    });
                                }
                                let v = self.extra_exe_draft.trim().to_string();
                                if !v.is_empty() {
                                    self.new_profile_undo.push((
                                        self.new_profile_name.clone(),
                                        self.new_profile_exe.clone(),
                                        self.new_profile_extra_exes.clone(),
                                        self.new_profile_scope_mode,
                                    ));
                                    self.new_profile_scope_mode =
                                        if self.crosshair_multi_mode { 1 } else { 0 };
                                    add_exe_to_list(
                                        &mut self.new_profile_extra_exes,
                                        &v,
                                        self.crosshair_multi_mode,
                                    );
                                    if self.new_profile_name.trim().is_empty() {
                                        let stem = v
                                            .strip_suffix(".exe")
                                            .or_else(|| v.strip_suffix(".EXE"))
                                            .unwrap_or(&v)
                                            .to_string();
                                        if !stem.is_empty() {
                                            self.new_profile_name = stem;
                                        }
                                    }
                                    self.extra_exe_draft.clear();
                                    exe_edit.request_focus();
                                }
                            }
                            let drag_w = crosshair_button(ui, 22.0, pal.accent, pal.accent_fg());
                            if drag_w.is_pointer_button_down_on() {
                                self.start_drag(DragMode::TargetWindow);
                            }
                            let mode_lbl = format!(
                                "{} ▾",
                                if self.crosshair_multi_mode {
                                    t.crosshair_mode_multi_short
                                } else {
                                    t.crosshair_mode_single_short
                                }
                            );
                            ui.menu_button(mode_lbl, |ui| {
                                if ui
                                    .selectable_label(
                                        !self.crosshair_multi_mode,
                                        t.crosshair_mode_single,
                                    )
                                    .clicked()
                                {
                                    if self.crosshair_multi_mode
                                        || self.new_profile_extra_exes.len() > 1
                                    {
                                        self.new_profile_undo.push((
                                            self.new_profile_name.clone(),
                                            self.new_profile_exe.clone(),
                                            self.new_profile_extra_exes.clone(),
                                            self.new_profile_scope_mode,
                                        ));
                                        trim_exes_to_latest(&mut self.new_profile_extra_exes);
                                    }
                                    self.crosshair_multi_mode = false;
                                    self.new_profile_scope_mode = 0;
                                    ui.close_menu();
                                }
                                if ui
                                    .selectable_label(
                                        self.crosshair_multi_mode,
                                        t.crosshair_mode_multi,
                                    )
                                    .clicked()
                                {
                                    self.crosshair_multi_mode = true;
                                    self.new_profile_scope_mode = 1;
                                    ui.close_menu();
                                }
                            })
                            .response
                            .on_hint_hover(self.settings.show_hints, t.crosshair_mode_hint);

                            let popup_id = ui.make_persistent_id("new_prof_running_popup");
                            let popup_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let win_btn = window_picker_button(ui, 22.0, &pal, popup_open)
                                .on_hint_hover(self.settings.show_hints, t.modal_running_windows_tip);
                            if win_btn.clicked() {
                                if !popup_open {
                                    self.running_exes_cache = engine::list_running_window_exes();
                                }
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &win_btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(270.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(180.0)
                                        .id_salt("new_prof_running_exes")
                                        .show(ui, |ui| {
                                            if self.running_exes_cache.is_empty() {
                                                ui.label(
                                                    RichText::new(t.modal_running_windows_empty)
                                                        .size(11.0)
                                                        .color(pal.text_muted),
                                                );
                                            } else {
                                                for (exe, title) in &self.running_exes_cache {
                                                    let selected = self
                                                        .new_profile_extra_exes
                                                        .iter()
                                                        .any(|e| e.eq_ignore_ascii_case(exe));
                                                    let short_t: String =
                                                        title.chars().take(24).collect();
                                                    let row_lbl = format!("{} ({})", exe, short_t);
                                                    if self.crosshair_multi_mode {
                                                        let mut chk = selected;
                                                        if ui.checkbox(&mut chk, row_lbl).changed()
                                                        {
                                                            self.new_profile_undo.push((
                                                                self.new_profile_name.clone(),
                                                                self.new_profile_exe.clone(),
                                                                self.new_profile_extra_exes.clone(),
                                                                self.new_profile_scope_mode,
                                                            ));
                                                            if chk {
                                                                self.new_profile_scope_mode = 1;
                                                                add_exe_to_list(
                                                                    &mut self
                                                                        .new_profile_extra_exes,
                                                                    exe,
                                                                    true,
                                                                );
                                                                if self
                                                                    .new_profile_name
                                                                    .trim()
                                                                    .is_empty()
                                                                {
                                                                    let stem = exe
                                                                        .strip_suffix(".exe")
                                                                        .or_else(|| {
                                                                            exe.strip_suffix(".EXE")
                                                                        })
                                                                        .unwrap_or(exe)
                                                                        .to_string();
                                                                    if !stem.is_empty() {
                                                                        self.new_profile_name =
                                                                            stem;
                                                                    }
                                                                }
                                                            } else {
                                                                self.new_profile_extra_exes.retain(
                                                                    |e| {
                                                                        !e.eq_ignore_ascii_case(exe)
                                                                    },
                                                                );
                                                            }
                                                        }
                                                    } else if ui
                                                        .selectable_label(selected, row_lbl)
                                                        .clicked()
                                                    {
                                                        self.new_profile_undo.push((
                                                            self.new_profile_name.clone(),
                                                            self.new_profile_exe.clone(),
                                                            self.new_profile_extra_exes.clone(),
                                                            self.new_profile_scope_mode,
                                                        ));
                                                        self.new_profile_scope_mode = 0;
                                                        add_exe_to_list(
                                                            &mut self.new_profile_extra_exes,
                                                            exe,
                                                            false,
                                                        );
                                                        if self.new_profile_name.trim().is_empty() {
                                                            let stem = exe
                                                                .strip_suffix(".exe")
                                                                .or_else(|| {
                                                                    exe.strip_suffix(".EXE")
                                                                })
                                                                .unwrap_or(exe)
                                                                .to_string();
                                                            if !stem.is_empty() {
                                                                self.new_profile_name = stem;
                                                            }
                                                        }
                                                        ui.memory_mut(|m| m.close_popup());
                                                    }
                                                }
                                            }
                                        });
                                },
                            );
                        });

                        // Unified selected apps area (1 reserved row by default, expands downward on row 2+)
                        ui.add_space(4.0);
                        let mut rm_idx = None;
                        egui::Frame::none()
                            .fill(pal.bg_row)
                            .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                            .show(ui, |ui| {
                                let box_w = ui.available_width().max(386.0);
                                ui.set_min_width(box_w);
                                ui.set_min_height(22.0);
                                if self.new_profile_extra_exes.is_empty() {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(box_w, 22.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(t.modal_selected_empty)
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            );
                                        },
                                    );
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                        for (idx, ep) in
                                            self.new_profile_extra_exes.iter().enumerate()
                                        {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                ui.label(
                                                    RichText::new(ep).size(11.0).color(pal.accent),
                                                );
                                                if ui.small_button("✕").clicked() {
                                                    rm_idx = Some(idx);
                                                }
                                            });
                                        }
                                    });
                                }
                            });
                        if let Some(i) = rm_idx {
                            self.new_profile_undo.push((
                                self.new_profile_name.clone(),
                                self.new_profile_exe.clone(),
                                self.new_profile_extra_exes.clone(),
                                self.new_profile_scope_mode,
                            ));
                            self.new_profile_extra_exes.remove(i);
                        }
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t.modal_profile_name);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_profile_name)
                                .desired_width(180.0),
                        );
                    });
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.modal_btn_create,
                        t.modal_btn_cancel,
                        false,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            let (exe, extra_list, use_re) = if self.new_profile_scope_mode == 2 {
                                (self.new_profile_exe.trim().to_string(), Vec::new(), true)
                            } else {
                                let mut list = self.new_profile_extra_exes.clone();
                                let draft = self.extra_exe_draft.trim().to_string();
                                if !draft.is_empty() {
                                    add_exe_to_list(&mut list, &draft, self.crosshair_multi_mode);
                                }
                                let first = list.first().cloned().unwrap_or_default();
                                let rest = if list.len() > 1 {
                                    list[1..].to_vec()
                                } else {
                                    Vec::new()
                                };
                                (first, rest, false)
                            };
                            let name = if self.new_profile_name.trim().is_empty() {
                                if !exe.is_empty() && !use_re {
                                    exe.strip_suffix(".exe")
                                        .or_else(|| exe.strip_suffix(".EXE"))
                                        .unwrap_or(&exe)
                                        .to_string()
                                } else {
                                    format!(
                                        "{} {}",
                                        t.default_profile_prefix,
                                        self.profiles.len() + 1
                                    )
                                }
                            } else {
                                self.new_profile_name.trim().to_string()
                            };

                            let mut prof = MacroProfile::blank(&name);
                            if !exe.is_empty() || !extra_list.is_empty() {
                                prof.saved_target_exe = exe.clone();
                                prof.scope = ScopeMode::Process {
                                    process_name: exe.clone(),
                                    window_title: String::new(),
                                    extra_processes: extra_list,
                                    use_regex: use_re,
                                };
                            }

                            if let Some((target_file, target_name)) =
                                self.find_duplicate_profile(&name, &exe, None)
                            {
                                self.pending_merge = Some(PendingMerge::CreateNewCollision {
                                    incoming: prof,
                                    target_file,
                                    target_name,
                                });
                                self.show_new_profile_modal = false;
                            } else if let Ok(fname) = config::save_imported_profile(&prof) {
                                self.profiles.push((fname.clone(), prof));
                                self.switch_profile(&fname);
                                self.new_profile_name.clear();
                                self.new_profile_exe.clear();
                                self.new_profile_extra_exes.clear();
                                self.extra_exe_draft.clear();
                                self.show_new_profile_modal = false;
                            }
                            self.show_running_exes_picker = false;
                        }
                        ModalChoice::Cancel => {
                            self.extra_exe_draft.clear();
                            self.show_new_profile_modal = false;
                            self.show_running_exes_picker = false;
                        }
                        ModalChoice::None => {}
                    }
                    if self.show_regex_help_modal {
                        let is_re = self.new_profile_scope_mode == 2;
                        self.render_matching_help_drawer(ui, is_re, &pal);
                    }
                });
        }

        if self.show_new_clicker_modal {
            egui::Window::new(t.modal_new_clicker_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t.modal_file_name);
                        ui.text_edit_singleline(&mut self.new_clicker_name);
                    });
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.modal_btn_create,
                        t.modal_btn_cancel,
                        false,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            let stem = MacroProfile::sanitize_filename(
                                if self.new_clicker_name.trim().is_empty() {
                                    "mouse_preset"
                                } else {
                                    self.new_clicker_name.trim()
                                },
                            );
                            let fname = format!("{}.json", stem);
                            let cfg = AutoClickerConfig::default();
                            if config::save_clicker_preset(&config::clickers_dir().join(&fname), &cfg)
                                .is_ok()
                            {
                                self.clicker = cfg;
                                self.settings.active_clicker_file = fname.clone();
                                config::save_settings(&self.settings);
                                self.clicker_presets = config::list_clicker_presets();
                                self.sync_clicker_and_save();
                                self.toast(format!("{} {}", t.modal_btn_create, stem));
                            }
                            self.show_new_clicker_modal = false;
                        }
                        ModalChoice::Cancel => {
                            self.show_new_clicker_modal = false;
                        }
                        ModalChoice::None => {}
                    }
                });
        }

        if self.show_delete_clicker_modal {
            let cur_stem = self
                .settings
                .active_clicker_file
                .strip_suffix(".json")
                .unwrap_or(&self.settings.active_clicker_file)
                .to_string();
            egui::Window::new(t.modal_del_clicker_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(t.modal_del_clicker_msg.replace("{}", &cur_stem));
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.btn_confirm_delete,
                        t.modal_btn_cancel,
                        true,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            let old =
                                config::clickers_dir().join(&self.settings.active_clicker_file);
                            let _ = std::fs::remove_file(old);
                            self.clicker_presets = config::list_clicker_presets();
                            if let Some(first) = self.clicker_presets.first().cloned() {
                                self.settings.active_clicker_file = first.clone();
                                self.clicker = config::load_clicker_preset(
                                    &config::clickers_dir().join(&first),
                                )
                                .unwrap_or_default();
                                config::save_settings(&self.settings);
                                self.sync_clicker_and_save();
                            }
                            self.show_delete_clicker_modal = false;
                            self.toast(format!("{} {}", t.btn_confirm_delete, cur_stem));
                        }
                        ModalChoice::Cancel => {
                            self.show_delete_clicker_modal = false;
                        }
                        ModalChoice::None => {}
                    }
                });
        }

        if self.show_rename_modal {
            let top_y = (ctx.screen_rect().height() * 0.24).clamp(50.0, 220.0);
            egui::Window::new(t.modal_rename_profile)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, top_y))
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    let mut scope_changed = false;

                    let ctrl_z = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z));
                    if ctrl_z {
                        if let Some((n, e, sc, m)) = self.rename_profile_undo.pop() {
                            self.rename_draft = n;
                            self.profile.saved_target_exe = e;
                            self.profile.scope = sc;
                            self.rename_scope_mode = m;
                            if m != 2 {
                                self.crosshair_multi_mode = m == 1;
                            }
                            scope_changed = true;
                        }
                    }

                    // Row 1: Simplified 2-mode selector: Standard | Regex + Undo button
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.modal_match_mode).size(11.5).color(pal.text_muted));
                        let is_re = self.rename_scope_mode == 2;
                        if ui.selectable_label(!is_re, t.modal_mode_standard).clicked() && is_re {
                            self.rename_profile_undo.push((
                                self.rename_draft.clone(),
                                self.profile.saved_target_exe.clone(),
                                self.profile.scope.clone(),
                                self.rename_scope_mode,
                            ));
                            self.rename_scope_mode =
                                if self.crosshair_multi_mode { 1 } else { 0 };
                            if let ScopeMode::Process { use_regex, .. } = &mut self.profile.scope {
                                *use_regex = false;
                                scope_changed = true;
                            }
                            self.regex_cursor_range = None;
                            self.regex_pending_cursor = None;
                        }
                        if ui.selectable_label(is_re, t.modal_mode_regex).clicked() && !is_re {
                            self.rename_profile_undo.push((
                                self.rename_draft.clone(),
                                self.profile.saved_target_exe.clone(),
                                self.profile.scope.clone(),
                                self.rename_scope_mode,
                            ));
                            self.rename_scope_mode = 2;
                            match &mut self.profile.scope {
                                ScopeMode::Process { use_regex, .. } => {
                                    *use_regex = true;
                                }
                                ScopeMode::Global => {
                                    self.profile.scope = ScopeMode::Process {
                                        process_name: self.profile.saved_target_exe.clone(),
                                        window_title: String::new(),
                                        extra_processes: Vec::new(),
                                        use_regex: true,
                                    };
                                }
                            }
                            scope_changed = true;
                            self.regex_cursor_range = None;
                            self.regex_pending_cursor = None;
                        }
                        if self.rename_scope_mode == 2 {
                            match engine::validate_regex(&self.profile.saved_target_exe) {
                                Ok(()) => {
                                    ui.label(
                                        RichText::new(t.modal_regex_valid)
                                            .size(11.0)
                                            .color(pal.dot_on),
                                    );
                                }
                                Err(_) => {
                                    ui.label(
                                        RichText::new(t.modal_regex_invalid)
                                            .size(11.0)
                                            .color(pal.dot_off),
                                    );
                                }
                            }
                        }
                        if ui.small_button(t.modal_regex_help_btn).clicked() {
                            self.show_regex_help_modal = !self.show_regex_help_modal;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.rename_profile_undo.is_empty(),
                                    egui::Button::new("↩").small(),
                                )
                                .on_hint_hover(self.settings.show_hints, t.modal_undo_tip)
                                .clicked()
                            {
                                if let Some((n, e, sc, m)) = self.rename_profile_undo.pop() {
                                    self.rename_draft = n;
                                    self.profile.saved_target_exe = e;
                                    self.profile.scope = sc;
                                    self.rename_scope_mode = m;
                                    if m != 2 {
                                        self.crosshair_multi_mode = m == 1;
                                    }
                                    scope_changed = true;
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if self.rename_scope_mode == 2 {
                        // Regex Mode: cursor-aware .exe helper (crosshair + running windows popup, no Single/Multi)
                        if self.profile.saved_target_exe.is_empty() {
                            if let ScopeMode::Process { process_name, .. } = &self.profile.scope {
                                self.profile.saved_target_exe = process_name.clone();
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.label(t.modal_regex_rule);
                            let regex_id = ui.make_persistent_id("rename_profile_regex_input");
                            if let Some(pending) = self.regex_pending_cursor.take() {
                                if let Some(mut state) =
                                    egui::text_edit::TextEditState::load(ctx, regex_id)
                                {
                                    state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::one(egui::text::CCursor::new(
                                            pending,
                                        )),
                                    ));
                                    state.store(ctx, regex_id);
                                }
                            }
                            let out = egui::TextEdit::singleline(&mut self.profile.saved_target_exe)
                                .id(regex_id)
                                .desired_width(215.0)
                                .hint_text(t.modal_hint_regex_ex)
                                .show(ui);
                            if let Some(cr) = out.cursor_range {
                                self.regex_cursor_range =
                                    Some((cr.primary.ccursor.index, cr.secondary.ccursor.index));
                            }
                            if out.response.changed() {
                                self.profile.scope = ScopeMode::Process {
                                    process_name: self.profile.saved_target_exe.clone(),
                                    window_title: String::new(),
                                    extra_processes: Vec::new(),
                                    use_regex: true,
                                };
                                scope_changed = true;
                            }
                            let drag_w = crosshair_button(ui, 22.0, pal.accent, pal.accent_fg())
                                .on_hint_hover(self.settings.show_hints, t.modal_regex_pick_tip);
                            if drag_w.is_pointer_button_down_on() {
                                self.start_drag(DragMode::TargetWindow);
                            }
                            let popup_id = ui.make_persistent_id("rename_prof_regex_win_popup");
                            let popup_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let win_btn = window_picker_button(ui, 22.0, &pal, popup_open)
                                .on_hint_hover(self.settings.show_hints, t.modal_running_windows_tip);
                            if win_btn.clicked() {
                                if !popup_open {
                                    self.running_exes_cache = engine::list_running_window_exes();
                                }
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &win_btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(260.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(180.0)
                                        .id_salt("rename_prof_regex_win_scroll")
                                        .show(ui, |ui| {
                                            if self.running_exes_cache.is_empty() {
                                                ui.label(
                                                    RichText::new(t.modal_running_windows_empty)
                                                        .size(11.0)
                                                        .color(pal.text_muted),
                                                );
                                            } else {
                                                let mut picked: Option<String> = None;
                                                for (exe, title) in &self.running_exes_cache {
                                                    let short_t: String =
                                                        title.chars().take(24).collect();
                                                    if ui
                                                        .selectable_label(
                                                            false,
                                                            format!("{} ({})", exe, short_t),
                                                        )
                                                        .clicked()
                                                    {
                                                        picked = Some(exe.clone());
                                                    }
                                                }
                                                if let Some(exe) = picked {
                                                    self.rename_profile_undo.push((
                                                        self.rename_draft.clone(),
                                                        self.profile.saved_target_exe.clone(),
                                                        self.profile.scope.clone(),
                                                        self.rename_scope_mode,
                                                    ));
                                                    let new_pos = insert_regex_exe_at_cursor(
                                                        &mut self.profile.saved_target_exe,
                                                        self.regex_cursor_range,
                                                        &exe,
                                                    );
                                                    self.regex_cursor_range =
                                                        Some((new_pos, new_pos));
                                                    self.regex_pending_cursor = Some(new_pos);
                                                    self.profile.scope = ScopeMode::Process {
                                                        process_name: self
                                                            .profile
                                                            .saved_target_exe
                                                            .clone(),
                                                        window_title: String::new(),
                                                        extra_processes: Vec::new(),
                                                        use_regex: true,
                                                    };
                                                    scope_changed = true;
                                                    ui.memory_mut(|m| m.close_popup());
                                                }
                                            }
                                        });
                                },
                            );
                        });
                    } else {
                        // Standard Mode: unified list + Enter button + Crosshair + Single/Multi text dropdown + Running Windows popup
                        let mut selected_exes = scope_to_exe_list(
                            &self.profile.scope,
                            &self.profile.saved_target_exe,
                        );
                        let mut list_modified = false;

                        ui.horizontal(|ui| {
                            ui.label(t.modal_target_exe);
                            let exe_edit = ui.add(
                                egui::TextEdit::singleline(&mut self.extra_exe_draft)
                                    .desired_width(145.0)
                                    .hint_text(t.modal_hint_exe_ex),
                            );
                            let enter_pressed = exe_edit.lost_focus()
                                && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                            if enter_pressed {
                                if enter_pressed {
                                    ctx.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                                    });
                                }
                                let v = self.extra_exe_draft.trim().to_string();
                                if !v.is_empty() {
                                    self.rename_profile_undo.push((
                                        self.rename_draft.clone(),
                                        self.profile.saved_target_exe.clone(),
                                        self.profile.scope.clone(),
                                        self.rename_scope_mode,
                                    ));
                                    self.rename_scope_mode =
                                        if self.crosshair_multi_mode { 1 } else { 0 };
                                    if add_exe_to_list(
                                        &mut selected_exes,
                                        &v,
                                        self.crosshair_multi_mode,
                                    ) {
                                        list_modified = true;
                                    }
                                    self.extra_exe_draft.clear();
                                    exe_edit.request_focus();
                                }
                            }
                            let drag_w = crosshair_button(ui, 22.0, pal.accent, pal.accent_fg());
                            if drag_w.is_pointer_button_down_on() {
                                self.start_drag(DragMode::TargetWindow);
                            }
                            let mode_lbl = format!(
                                "{} ▾",
                                if self.crosshair_multi_mode {
                                    t.crosshair_mode_multi_short
                                } else {
                                    t.crosshair_mode_single_short
                                }
                            );
                            ui.menu_button(mode_lbl, |ui| {
                                if ui
                                    .selectable_label(
                                        !self.crosshair_multi_mode,
                                        t.crosshair_mode_single,
                                    )
                                    .clicked()
                                {
                                    if self.crosshair_multi_mode || selected_exes.len() > 1 {
                                        self.rename_profile_undo.push((
                                            self.rename_draft.clone(),
                                            self.profile.saved_target_exe.clone(),
                                            self.profile.scope.clone(),
                                            self.rename_scope_mode,
                                        ));
                                        if trim_exes_to_latest(&mut selected_exes) {
                                            list_modified = true;
                                        }
                                    }
                                    self.crosshair_multi_mode = false;
                                    self.rename_scope_mode = 0;
                                    ui.close_menu();
                                }
                                if ui
                                    .selectable_label(
                                        self.crosshair_multi_mode,
                                        t.crosshair_mode_multi,
                                    )
                                    .clicked()
                                {
                                    self.crosshair_multi_mode = true;
                                    self.rename_scope_mode = 1;
                                    ui.close_menu();
                                }
                            })
                            .response
                            .on_hint_hover(self.settings.show_hints, t.crosshair_mode_hint);

                            let popup_id = ui.make_persistent_id("rename_prof_running_popup");
                            let popup_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let win_btn = window_picker_button(ui, 22.0, &pal, popup_open)
                                .on_hint_hover(self.settings.show_hints, t.modal_running_windows_tip);
                            if win_btn.clicked() {
                                if !popup_open {
                                    self.running_exes_cache = engine::list_running_window_exes();
                                }
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &win_btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(270.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(180.0)
                                        .id_salt("running_exes_scroll")
                                        .show(ui, |ui| {
                                            if self.running_exes_cache.is_empty() {
                                                ui.label(
                                                    RichText::new(t.modal_running_windows_empty)
                                                        .size(11.0)
                                                        .color(pal.text_muted),
                                                );
                                            } else {
                                                for (exe, title) in &self.running_exes_cache {
                                                    let selected = selected_exes
                                                        .iter()
                                                        .any(|e| e.eq_ignore_ascii_case(exe));
                                                    let short_t: String =
                                                        title.chars().take(24).collect();
                                                    let row_lbl = format!("{} ({})", exe, short_t);
                                                    if self.crosshair_multi_mode {
                                                        let mut chk = selected;
                                                        if ui.checkbox(&mut chk, row_lbl).changed()
                                                        {
                                                            self.rename_profile_undo.push((
                                                                self.rename_draft.clone(),
                                                                self.profile
                                                                    .saved_target_exe
                                                                    .clone(),
                                                                self.profile.scope.clone(),
                                                                self.rename_scope_mode,
                                                            ));
                                                            if chk {
                                                                self.rename_scope_mode = 1;
                                                                add_exe_to_list(
                                                                    &mut selected_exes,
                                                                    exe,
                                                                    true,
                                                                );
                                                            } else {
                                                                selected_exes.retain(|e| {
                                                                    !e.eq_ignore_ascii_case(exe)
                                                                });
                                                            }
                                                            list_modified = true;
                                                        }
                                                    } else if ui
                                                        .selectable_label(selected, row_lbl)
                                                        .clicked()
                                                    {
                                                        self.rename_profile_undo.push((
                                                            self.rename_draft.clone(),
                                                            self.profile.saved_target_exe.clone(),
                                                            self.profile.scope.clone(),
                                                            self.rename_scope_mode,
                                                        ));
                                                        self.rename_scope_mode = 0;
                                                        add_exe_to_list(
                                                            &mut selected_exes,
                                                            exe,
                                                            false,
                                                        );
                                                        list_modified = true;
                                                        ui.memory_mut(|m| m.close_popup());
                                                    }
                                                }
                                            }
                                        });
                                },
                            );
                        });

                        // Unified selected apps area (1 reserved row by default, expands downward on row 2+)
                        ui.add_space(4.0);
                        let mut rm_idx = None;
                        egui::Frame::none()
                            .fill(pal.bg_row)
                            .stroke(Stroke::new(0.75_f32, pal.soft_border()))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                            .show(ui, |ui| {
                                let box_w = ui.available_width().max(386.0);
                                ui.set_min_width(box_w);
                                ui.set_min_height(22.0);
                                if selected_exes.is_empty() {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(box_w, 22.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(t.modal_selected_empty)
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            );
                                        },
                                    );
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                        for (idx, ep) in selected_exes.iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 2.0;
                                                ui.label(
                                                    RichText::new(ep).size(11.0).color(pal.accent),
                                                );
                                                if ui.small_button("✕").clicked() {
                                                    rm_idx = Some(idx);
                                                }
                                            });
                                        }
                                    });
                                }
                            });
                        if let Some(i) = rm_idx {
                            self.rename_profile_undo.push((
                                self.rename_draft.clone(),
                                self.profile.saved_target_exe.clone(),
                                self.profile.scope.clone(),
                                self.rename_scope_mode,
                            ));
                            selected_exes.remove(i);
                            list_modified = true;
                        }
                        if list_modified {
                            apply_exe_list_to_profile(&mut self.profile, &selected_exes);
                            scope_changed = true;
                        }
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t.modal_profile_name);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rename_draft).desired_width(180.0),
                        );
                    });
                    if scope_changed {
                        self.sync_and_save();
                    }
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.modal_btn_ok,
                        t.modal_btn_cancel,
                        false,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            if self.rename_scope_mode != 2 {
                                let draft = self.extra_exe_draft.trim().to_string();
                                if !draft.is_empty() {
                                    let mut list = scope_to_exe_list(
                                        &self.profile.scope,
                                        &self.profile.saved_target_exe,
                                    );
                                    if add_exe_to_list(&mut list, &draft, self.crosshair_multi_mode)
                                    {
                                        apply_exe_list_to_profile(&mut self.profile, &list);
                                        self.sync_and_save();
                                    }
                                    self.extra_exe_draft.clear();
                                }
                            }
                            self.show_rename_modal = false;
                            self.show_running_exes_picker = false;
                            self.attempt_rename_profile();
                        }
                        ModalChoice::Cancel => {
                            self.extra_exe_draft.clear();
                            self.rename_draft = self.profile.name.clone();
                            self.show_rename_modal = false;
                            self.show_running_exes_picker = false;
                        }
                        ModalChoice::None => {}
                    }
                    if self.show_regex_help_modal {
                        let is_re = self.rename_scope_mode == 2;
                        self.render_matching_help_drawer(ui, is_re, &pal);
                    }
                });
        }

        // Auto-close inline profile matching help drawer whenever both New & Rename modals are closed
        if !self.show_new_profile_modal && !self.show_rename_modal {
            self.show_regex_help_modal = false;
        }

        // Auto-close Keymap Overview whenever user navigates to another tab/subtab or switches profile
        let cur_nav = (self.tab, self.macro_sub, self.active_file.clone());
        if cur_nav != self.keymap_last_nav {
            self.keymap_last_nav = cur_nav;
            self.show_keymap_modal = false;
        }

        // Lightweight Visual Keymap Overview Floating Window (v6.0.12)
        if self.show_keymap_modal {
            let mut open = self.show_keymap_modal;
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                open = false;
            }
            let mut jump_rule: Option<usize> = None;
            let mut bind_empty_key: Option<KeyCode> = None;

            let mut key_map: std::collections::HashMap<KeyCode, Vec<(usize, String, String, TriggerMode, bool)>> =
                std::collections::HashMap::new();
            let mut unbound_rules: Vec<(usize, String, bool)> = Vec::new();
            for (idx, r) in self.profile.rules.iter().enumerate() {
                if r.trigger.is_unbound() {
                    unbound_rules.push((idx, r.name.clone(), r.enabled));
                } else {
                    key_map.entry(r.trigger.key).or_default().push((
                        idx,
                        r.name.clone(),
                        r.trigger.display(),
                        r.trigger_mode,
                        r.enabled,
                    ));
                }
            }

            // Precision 1U coordinate layout (matching Editor Preview Keyboard!) + auto-resizing window
            let u: f32 = 34.0;
            let h: f32 = 26.0;
            let gap: f32 = 3.0;
            let blk_gap: f32 = 10.0;
            let main_w: f32 = 15.0 * u; // 510px exact flush width on every row!
            let nav_x0: f32 = main_w + blk_gap;
            let nav_w: f32 = 3.0 * u; // 102px
            let num_x0: f32 = nav_x0 + nav_w + blk_gap;
            let num_w: f32 = 4.0 * u; // 136px
            let mouse_x0: f32 = if self.keymap_show_numpad {
                num_x0 + num_w + blk_gap
            } else {
                nav_x0 + nav_w + blk_gap
            };
            let mouse_w: f32 = 112.0;

            let mut canvas_w = nav_x0 + nav_w;
            if self.keymap_show_numpad {
                canvas_w = num_x0 + num_w;
            }
            if self.keymap_show_mouse {
                canvas_w = mouse_x0 + mouse_w;
            }
            let canvas_h: f32 = 6.0 * (h + gap) + 4.0;
            let win_w = (canvas_w + 26.0).max(650.0);
            let win_h = canvas_h + if unbound_rules.is_empty() { 82.0 } else { 114.0 };
            let show_hints = self.settings.show_hints;

            egui::Window::new(t.keymap_title)
                .id(egui::Id::new("yumekey_keymap_overview"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(win_w, win_h))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.checkbox(&mut self.keymap_show_mouse, t.keymap_mouse_label);
                            ui.checkbox(&mut self.keymap_show_numpad, "Numpad");
                            ui.add_space(8.0);
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.keymap_hint).size(11.0).color(pal.text_muted),
                                    )
                                    .truncate(),
                                )
                                .on_hint_hover(show_hints, t.keymap_hint);
                            });
                        });
                    });
                    ui.add_space(6.0);

                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), egui::Sense::hover());
                    let ox = canvas_rect.min.x;
                    let oy = canvas_rect.min.y;

                    let draw_key_rect = |ui: &mut egui::Ui,
                                             rect: Rect,
                                             code: KeyCode,
                                             label: &str,
                                             jump_rule: &mut Option<usize>,
                                             bind_empty_key: &mut Option<KeyCode>| {
                        let bound = key_map.get(&code);
                        let resp = ui.interact(
                            rect,
                            ui.id().with(("km_k", code, rect.min.x as i32, rect.min.y as i32)),
                            egui::Sense::click(),
                        );
                        let hovered = resp.hovered();
                        let (fill, fg, stroke_col, txt) = if let Some(list) = bound {
                            let any_on = list.iter().any(|x| x.4);
                            let lbl = if list.len() > 1 {
                                format!("{} +{}", label, list.len() - 1)
                            } else {
                                label.to_string()
                            };
                            if any_on {
                                (
                                    if hovered { pal.accent.linear_multiply(1.1) } else { pal.accent },
                                    pal.accent_fg(),
                                    pal.accent,
                                    lbl,
                                )
                            } else {
                                (
                                    pal.accent.linear_multiply(if hovered { 0.34 } else { 0.22 }),
                                    pal.text_main,
                                    pal.accent,
                                    lbl,
                                )
                            }
                        } else {
                            (
                                if hovered { pal.bg_card } else { pal.bg_row },
                                pal.text_main,
                                if hovered { pal.accent } else { pal.border },
                                label.to_string(),
                            )
                        };
                        ui.painter().rect(
                            rect,
                            Rounding::same(4.0),
                            fill,
                            Stroke::new(1.0_f32, stroke_col),
                        );
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            txt,
                            egui::FontId::proportional(10.0),
                            fg,
                        );
                        if hovered {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if let Some(list) = bound {
                            let tip = list
                                .iter()
                                .map(|(_, name, trig, mode, en)| {
                                    let m = match mode {
                                        TriggerMode::Hold => t.mode_hold,
                                        TriggerMode::Toggle => t.mode_toggle,
                                        TriggerMode::Once => t.mode_once,
                                    };
                                    let st = if *en { "ON" } else { "OFF" };
                                    format!("• {} [{}] ({}, {})", name, trig, m, st)
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            if resp.on_hint_hover(show_hints, tip).clicked() {
                                *jump_rule = Some(list[0].0);
                            }
                        } else if resp.on_hint_hover(show_hints, code.display()).clicked() {
                            *bind_empty_key = Some(code);
                        }
                    };

                    // Helper to place a row of keys using exact 1U unit widths (every main row sums to 15.0U!)
                    let draw_row = |ui: &mut egui::Ui,
                                        row: usize,
                                        x_start: f32,
                                        keys: &[(Option<KeyCode>, &str, f32)],
                                        jump_rule: &mut Option<usize>,
                                        bind_empty_key: &mut Option<KeyCode>| {
                        let y = oy + (row as f32) * (h + gap);
                        let mut cx = x_start;
                        for &(kc_opt, lbl, units) in keys {
                            let kw = units * u - gap;
                            if let Some(kc) = kc_opt {
                                let r = Rect::from_min_size(egui::Pos2::new(cx, y), Vec2::new(kw.max(10.0), h));
                                draw_key_rect(ui, r, kc, lbl, jump_rule, bind_empty_key);
                            }
                            cx += units * u;
                        }
                    };

                    // Row 0: Esc + F1..F12 (total = 15.0U exact!)
                    draw_row(ui, 0, ox, &[
                        (Some(KeyCode::Escape), "Esc", 1.0), (None, "", 1.0),
                        (Some(KeyCode::F1), "F1", 1.0), (Some(KeyCode::F2), "F2", 1.0),
                        (Some(KeyCode::F3), "F3", 1.0), (Some(KeyCode::F4), "F4", 1.0),
                        (None, "", 0.5),
                        (Some(KeyCode::F5), "F5", 1.0), (Some(KeyCode::F6), "F6", 1.0),
                        (Some(KeyCode::F7), "F7", 1.0), (Some(KeyCode::F8), "F8", 1.0),
                        (None, "", 0.5),
                        (Some(KeyCode::F9), "F9", 1.0), (Some(KeyCode::F10), "F10", 1.0),
                        (Some(KeyCode::F11), "F11", 1.0), (Some(KeyCode::F12), "F12", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Row 1: ` 1..0 - = Bksp (13*1 + 2 = 15.0U exact!)
                    draw_row(ui, 1, ox, &[
                        (Some(KeyCode::Grave), "`", 1.0), (Some(KeyCode::Num1), "1", 1.0),
                        (Some(KeyCode::Num2), "2", 1.0), (Some(KeyCode::Num3), "3", 1.0),
                        (Some(KeyCode::Num4), "4", 1.0), (Some(KeyCode::Num5), "5", 1.0),
                        (Some(KeyCode::Num6), "6", 1.0), (Some(KeyCode::Num7), "7", 1.0),
                        (Some(KeyCode::Num8), "8", 1.0), (Some(KeyCode::Num9), "9", 1.0),
                        (Some(KeyCode::Num0), "0", 1.0), (Some(KeyCode::Minus), "-", 1.0),
                        (Some(KeyCode::Equal), "=", 1.0), (Some(KeyCode::Backspace), "Bksp", 2.0),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Row 2: Tab Q..P [ ] \ (1.5 + 12*1 + 1.5 = 15.0U exact!)
                    draw_row(ui, 2, ox, &[
                        (Some(KeyCode::Tab), "Tab", 1.5), (Some(KeyCode::Q), "Q", 1.0),
                        (Some(KeyCode::W), "W", 1.0), (Some(KeyCode::E), "E", 1.0),
                        (Some(KeyCode::R), "R", 1.0), (Some(KeyCode::T), "T", 1.0),
                        (Some(KeyCode::Y), "Y", 1.0), (Some(KeyCode::U), "U", 1.0),
                        (Some(KeyCode::I), "I", 1.0), (Some(KeyCode::O), "O", 1.0),
                        (Some(KeyCode::P), "P", 1.0), (Some(KeyCode::BracketLeft), "[", 1.0),
                        (Some(KeyCode::BracketRight), "]", 1.0), (Some(KeyCode::Backslash), "\\", 1.5),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Row 3: Caps A..L ; ' Enter (1.75 + 11*1 + 2.25 = 15.0U exact!)
                    draw_row(ui, 3, ox, &[
                        (Some(KeyCode::CapsLock), "Caps", 1.75), (Some(KeyCode::A), "A", 1.0),
                        (Some(KeyCode::S), "S", 1.0), (Some(KeyCode::D), "D", 1.0),
                        (Some(KeyCode::F), "F", 1.0), (Some(KeyCode::G), "G", 1.0),
                        (Some(KeyCode::H), "H", 1.0), (Some(KeyCode::J), "J", 1.0),
                        (Some(KeyCode::K), "K", 1.0), (Some(KeyCode::L), "L", 1.0),
                        (Some(KeyCode::Semicolon), ";", 1.0), (Some(KeyCode::Quote), "'", 1.0),
                        (Some(KeyCode::Enter), "Enter", 2.25),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Row 4: LShift Z..M , . / RShift (2.25 + 10*1 + 2.75 = 15.0U exact!)
                    draw_row(ui, 4, ox, &[
                        (Some(KeyCode::LShift), "LShift", 2.25), (Some(KeyCode::Z), "Z", 1.0),
                        (Some(KeyCode::X), "X", 1.0), (Some(KeyCode::C), "C", 1.0),
                        (Some(KeyCode::V), "V", 1.0), (Some(KeyCode::B), "B", 1.0),
                        (Some(KeyCode::N), "N", 1.0), (Some(KeyCode::M), "M", 1.0),
                        (Some(KeyCode::Comma), ",", 1.0), (Some(KeyCode::Period), ".", 1.0),
                        (Some(KeyCode::Slash), "/", 1.0), (Some(KeyCode::RShift), "RShift", 2.75),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Row 5: LCtrl LWin LAlt Space RAlt RWin Menu RCtrl (1.25*3 + 6.25 + 1.25*4 = 15.0U exact!)
                    draw_row(ui, 5, ox, &[
                        (Some(KeyCode::LCtrl), "LCtrl", 1.25), (Some(KeyCode::Win), "LWin", 1.25),
                        (Some(KeyCode::LAlt), "LAlt", 1.25), (Some(KeyCode::Space), "Space", 6.25),
                        (Some(KeyCode::RAlt), "RAlt", 1.25), (Some(KeyCode::RWin), "RWin", 1.25),
                        (Some(KeyCode::Apps), "Menu", 1.25), (Some(KeyCode::RCtrl), "RCtrl", 1.25),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Nav & Arrow Block (exact 3.0U wide, aligned flush on every row!)
                    draw_row(ui, 0, ox + nav_x0, &[
                        (Some(KeyCode::PrintScreen), "Prt", 1.0),
                        (Some(KeyCode::ScrollLock), "Scr", 1.0),
                        (Some(KeyCode::Pause), "Pau", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);
                    draw_row(ui, 1, ox + nav_x0, &[
                        (Some(KeyCode::Insert), "Ins", 1.0),
                        (Some(KeyCode::Home), "Hom", 1.0),
                        (Some(KeyCode::PageUp), "PgU", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);
                    draw_row(ui, 2, ox + nav_x0, &[
                        (Some(KeyCode::Delete), "Del", 1.0),
                        (Some(KeyCode::End), "End", 1.0),
                        (Some(KeyCode::PageDown), "PgD", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);
                    draw_row(ui, 4, ox + nav_x0, &[
                        (None, "", 1.0),
                        (Some(KeyCode::Up), "↑", 1.0),
                        (None, "", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);
                    draw_row(ui, 5, ox + nav_x0, &[
                        (Some(KeyCode::Left), "←", 1.0),
                        (Some(KeyCode::Down), "↓", 1.0),
                        (Some(KeyCode::Right), "→", 1.0),
                    ], &mut jump_rule, &mut bind_empty_key);

                    // Optional Full Numpad Block (exact 4.0U wide, with 2-row tall + and Ent, and VK_DECIMAL Num.!)
                    if self.keymap_show_numpad {
                        draw_row(ui, 1, ox + num_x0, &[
                            (Some(KeyCode::NumLock), "Num", 1.0),
                            (Some(KeyCode::NumpadDiv), "/", 1.0),
                            (Some(KeyCode::NumpadMul), "*", 1.0),
                            (Some(KeyCode::NumpadSub), "-", 1.0),
                        ], &mut jump_rule, &mut bind_empty_key);
                        draw_row(ui, 2, ox + num_x0, &[
                            (Some(KeyCode::Numpad7), "7", 1.0),
                            (Some(KeyCode::Numpad8), "8", 1.0),
                            (Some(KeyCode::Numpad9), "9", 1.0),
                        ], &mut jump_rule, &mut bind_empty_key);
                        draw_row(ui, 3, ox + num_x0, &[
                            (Some(KeyCode::Numpad4), "4", 1.0),
                            (Some(KeyCode::Numpad5), "5", 1.0),
                            (Some(KeyCode::Numpad6), "6", 1.0),
                        ], &mut jump_rule, &mut bind_empty_key);
                        draw_row(ui, 4, ox + num_x0, &[
                            (Some(KeyCode::Numpad1), "1", 1.0),
                            (Some(KeyCode::Numpad2), "2", 1.0),
                            (Some(KeyCode::Numpad3), "3", 1.0),
                        ], &mut jump_rule, &mut bind_empty_key);
                        draw_row(ui, 5, ox + num_x0, &[
                            (Some(KeyCode::Numpad0), "0", 2.0),
                            (Some(KeyCode::NumpadDecimal), ".", 1.0),
                        ], &mut jump_rule, &mut bind_empty_key);
                        // Right vertical 2-row tall + and Ent keys
                        let rcol_x = ox + num_x0 + 3.0 * u;
                        let rcol_w = u - gap;
                        let tall_h = 2.0 * h + gap;
                        draw_key_rect(
                            ui,
                            Rect::from_min_size(egui::Pos2::new(rcol_x, oy + 2.0 * (h + gap)), Vec2::new(rcol_w, tall_h)),
                            KeyCode::NumpadAdd,
                            "+",
                            &mut jump_rule,
                            &mut bind_empty_key,
                        );
                        draw_key_rect(
                            ui,
                            Rect::from_min_size(egui::Pos2::new(rcol_x, oy + 4.0 * (h + gap)), Vec2::new(rcol_w, tall_h)),
                            KeyCode::Enter,
                            "Ent",
                            &mut jump_rule,
                            &mut bind_empty_key,
                        );
                    }

                    // Optional Clean Minimal Mouse Diagram (matching Editor Preview Mouse proportions!)
                    if self.keymap_show_mouse {
                        let mx = ox + mouse_x0;
                        let my = oy + (h + gap); // align top with Row 1 (`1..0`)
                        let body_rect = Rect::from_min_size(egui::Pos2::new(mx + 22.0, my), Vec2::new(82.0, 140.0));
                        ui.painter().rect(
                            body_rect,
                            Rounding::same(32.0),
                            pal.bg_row,
                            Stroke::new(1.0_f32, pal.border),
                        );
                        // Clean L / R top halves (inset nicely inside rounded shell)
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 28.0, my + 12.0), Vec2::new(24.0, 44.0)), KeyCode::MouseLeft, "L", &mut jump_rule, &mut bind_empty_key);
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 74.0, my + 12.0), Vec2::new(24.0, 44.0)), KeyCode::MouseRight, "R", &mut jump_rule, &mut bind_empty_key);
                        // Center scroll wheel (↑ / • / ↓)
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 54.0, my + 12.0), Vec2::new(18.0, 13.0)), KeyCode::ScrollUp, "↑", &mut jump_rule, &mut bind_empty_key);
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 54.0, my + 27.0), Vec2::new(18.0, 14.0)), KeyCode::MouseMiddle, "•", &mut jump_rule, &mut bind_empty_key);
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 54.0, my + 43.0), Vec2::new(18.0, 13.0)), KeyCode::ScrollDown, "↓", &mut jump_rule, &mut bind_empty_key);
                        // Side buttons 5 (X2) / 4 (X1) tucked on left edge
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 2.0, my + 44.0), Vec2::new(18.0, 24.0)), KeyCode::MouseX2, "5", &mut jump_rule, &mut bind_empty_key);
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 2.0, my + 72.0), Vec2::new(18.0, 24.0)), KeyCode::MouseX1, "4", &mut jump_rule, &mut bind_empty_key);
                        // Clean tilt wheel ← / → neatly centered in lower palm area
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 34.0, my + 82.0), Vec2::new(26.0, 20.0)), KeyCode::ScrollLeft, "←", &mut jump_rule, &mut bind_empty_key);
                        draw_key_rect(ui, Rect::from_min_size(egui::Pos2::new(mx + 66.0, my + 82.0), Vec2::new(26.0, 20.0)), KeyCode::ScrollRight, "→", &mut jump_rule, &mut bind_empty_key);
                    }

                    if !unbound_rules.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(t.keymap_unbound_list).size(11.0).color(pal.text_muted));
                                for (idx, name, _en) in &unbound_rules {
                                    if ui
                                        .small_button(RichText::new(name).size(11.0))
                                        .clicked()
                                    {
                                        jump_rule = Some(*idx);
                                    }
                                }
                            });
                        }
                });

            self.show_keymap_modal = open;

            if let Some(idx) = jump_rule {
                if idx < self.profile.rules.len() {
                    self.selected_rule_idx = idx;
                    self.sel_rule_items.select_only(idx);
                    self.tab = SurfaceTab::Macro;
                    self.macro_sub = MacroSubTab::Editor;
                    self.inspected_step_idx = None;
                    self.sel_steps.clear();
                    self.trigger_item_highlight(ListTarget::RuleList, idx);
                }
            } else if let Some(kc) = bind_empty_key {
                self.push_undo_snapshot();
                if let Some(cur) = self.profile.rules.get_mut(self.selected_rule_idx) {
                    if cur.trigger.is_unbound() {
                        cur.trigger = KeyCombo::single(kc);
                        let rname = cur.name.clone();
                        self.sync_and_save();
                        self.toast(format!("{} → {}", rname, kc.display()));
                    } else {
                        let mut n = 1usize;
                        while self
                            .profile
                            .rules
                            .iter()
                            .any(|r| r.name == format!("{} {}", t.default_macro_prefix, n))
                        {
                            n += 1;
                        }
                        self.profile.rules.push(MacroRule {
                            id: format!("rule_{}_{}", n, self.profile.rules.len() + 1),
                            name: format!("{} {}", t.default_macro_prefix, n),
                            note: String::new(),
                            enabled: true,
                            trigger: KeyCombo::single(kc),
                            trigger_binding: None,
                            trigger_mode: TriggerMode::Once,
                            passthrough_trigger: false,
                            interval: DelayMode::Fixed { ms: 0 },
                            steps: Vec::new(),
                        });
                        let idx = self.profile.rules.len() - 1;
                        self.selected_rule_idx = idx;
                        self.sel_rule_items.select_only(idx);
                        self.tab = SurfaceTab::Macro;
                        self.macro_sub = MacroSubTab::Editor;
                        self.trigger_item_highlight(ListTarget::RuleList, idx);
                        self.sync_and_save();
                        self.toast(format!("+ {} [{}]", self.profile.rules[idx].name, kc.display()));
                    }
                } else {
                    self.profile.rules.push(MacroRule {
                        id: "rule_1_1".to_string(),
                        name: format!("{} 1", t.default_macro_prefix),
                        note: String::new(),
                        enabled: true,
                        trigger: KeyCombo::single(kc),
                        trigger_binding: None,
                        trigger_mode: TriggerMode::Once,
                        passthrough_trigger: false,
                        interval: DelayMode::Fixed { ms: 0 },
                        steps: Vec::new(),
                    });
                    self.selected_rule_idx = 0;
                    self.sel_rule_items.select_only(0);
                    self.tab = SurfaceTab::Macro;
                    self.macro_sub = MacroSubTab::Editor;
                    self.sync_and_save();
                }
            }
        }

        if self.show_clicker_rename_modal {
            egui::Window::new(t.modal_rename_profile)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t.modal_file_name);
                        ui.text_edit_singleline(&mut self.clicker_rename_draft);
                    });
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.modal_btn_ok,
                        t.modal_btn_cancel,
                        false,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            let stem = MacroProfile::sanitize_filename(&self.clicker_rename_draft);
                            let new_file = format!("{}.json", stem);
                            let old_path =
                                config::clickers_dir().join(&self.settings.active_clicker_file);
                            let new_path = config::clickers_dir().join(&new_file);
                            if old_path.exists() && std::fs::rename(&old_path, &new_path).is_ok() {
                                self.settings.active_clicker_file = new_file;
                                config::save_settings(&self.settings);
                                self.clicker_presets = config::list_clicker_presets();
                                self.toast(format!("{} {}", t.modal_btn_ok, stem));
                            }
                            self.show_clicker_rename_modal = false;
                        }
                        ModalChoice::Cancel => {
                            self.show_clicker_rename_modal = false;
                        }
                        ModalChoice::None => {}
                    }
                });
        }

        if self.show_delete_profile_modal {
            egui::Window::new(t.modal_del_profile_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(t.modal_del_profile_msg.replace("{}", &self.profile.name));
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.btn_confirm_delete,
                        t.modal_btn_cancel,
                        true,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            let old = self.active_file.clone();
                            let old_name = self.profile.name.clone();
                            let _ = config::delete_profile(&old);
                            self.profiles = config::load_all_profiles();
                            let next = self.profiles[0].0.clone();
                            self.switch_profile(&next);
                            self.show_delete_profile_modal = false;
                            self.toast(format!("{} {}", t.btn_confirm_delete, old_name));
                        }
                        ModalChoice::Cancel => {
                            self.show_delete_profile_modal = false;
                        }
                        ModalChoice::None => {}
                    }
                });
        }

        if let Some((target, idxs)) = self.confirm_delete_macros.clone() {
            let msg = if idxs.len() == 1 {
                let name = self
                    .profile
                    .rules
                    .get(idxs[0])
                    .map(|r| r.name.as_str())
                    .unwrap_or("");
                t.modal_del_macros_msg_one.replace("{}", name)
            } else {
                t.modal_del_macros_msg_many
                    .replace("{}", &idxs.len().to_string())
            };
            egui::Window::new(t.modal_del_macros_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(msg);
                    ui.add_space(8.0);
                    match modal_action_buttons(
                        ui,
                        t.btn_confirm_delete,
                        t.modal_btn_cancel,
                        true,
                        &mut self.modal_focus_cancel,
                        &pal,
                    ) {
                        ModalChoice::Confirm => {
                            self.push_undo_snapshot();
                            for i in idxs.iter().copied().rev() {
                                if i < self.profile.rules.len() {
                                    self.profile.rules.remove(i);
                                }
                            }
                            match target {
                                ListTarget::MacroList => self.sel_macros.clear(),
                                ListTarget::RuleList => self.sel_rule_items.clear(),
                                _ => {}
                            }
                            if self.selected_rule_idx >= self.profile.rules.len() {
                                self.selected_rule_idx =
                                    self.profile.rules.len().saturating_sub(1);
                            }
                            self.sync_and_save();
                            self.confirm_delete_macros = None;
                        }
                        ModalChoice::Cancel => {
                            self.confirm_delete_macros = None;
                        }
                        ModalChoice::None => {}
                    }
                });
        }

        if let Some(merge) = self.pending_merge.clone() {
            match merge {
                PendingMerge::Rename {
                    target_file,
                    target_name,
                } => {
                    egui::Window::new("偵測到相同程式或名稱 — 是否合併？")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label(format!(
                                "已存在「{}」，確定合併並取代舊檔？（同名鍵位將保留原設定）",
                                target_name
                            ));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("確定合併").clicked() {
                                    let old_file = self.active_file.clone();
                                    let src = self.profile.clone();
                                    if let Some((_, tgt)) =
                                        self.profiles.iter_mut().find(|(f, _)| *f == target_file)
                                    {
                                        config::merge_profiles(tgt, &src);
                                        let _ = config::save_profile(&target_file, tgt);
                                    }
                                    let _ = config::delete_profile(&old_file);
                                    self.profiles = config::load_all_profiles();
                                    self.switch_profile(&target_file);
                                    self.pending_merge = None;
                                    self.toast(format!("已合併至 {} 並移除重複檔", target_name));
                                }
                                if ui.button(t.modal_btn_cancel).clicked() {
                                    self.rename_draft = self.profile.name.clone();
                                    self.pending_merge = None;
                                }
                            });
                        });
                }
                PendingMerge::ImportCollision {
                    incoming,
                    target_file,
                    target_name,
                } => {
                    egui::Window::new("匯入檔與現有設定檔相同 — 是否合併？")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label(format!(
                                "匯入「{}」與現有「{}」名稱或程式相同，是否合併？\n（衝突鍵位保留現有設定，不會產生重複檔案）",
                                incoming.name, target_name
                            ));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("確定合併（保留我的鍵位）").clicked() {
                                    if let Some((_, tgt)) =
                                        self.profiles.iter_mut().find(|(f, _)| *f == target_file)
                                    {
                                        config::merge_profiles(tgt, &incoming);
                                        let _ = config::save_profile(&target_file, tgt);
                                    }
                                    self.profiles = config::load_all_profiles();
                                    self.switch_profile(&target_file);
                                    self.pending_merge = None;
                                    self.toast(format!("已合併匯入至 {}", target_name));
                                }
                                if ui.button(t.modal_btn_cancel).clicked() {
                                    self.pending_merge = None;
                                }
                            });
                        });
                }
                PendingMerge::ImportKeyOverlap { incoming } => {
                    egui::Window::new("偵測到相同鍵位 — 是否合併？")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label(format!("匯入設定檔：「{}」", incoming.name));
                            ui.add_space(6.0);
                            if ui.button("保留我的鍵位，補入新鍵位（推薦）").clicked() {
                                self.pending_merge = None;
                                self.finalize_import(incoming.clone(), true);
                            }
                            ui.add_space(4.0);
                            if ui.button("改用匯入檔的鍵位").clicked() {
                                self.pending_merge = None;
                                self.finalize_import(incoming, false);
                            }
                            ui.add_space(4.0);
                            if ui.button(t.modal_btn_cancel).clicked() {
                                self.pending_merge = None;
                            }
                        });
                }
                PendingMerge::CreateNewCollision {
                    incoming,
                    target_file,
                    target_name,
                } => {
                    egui::Window::new("已存在相同程式或名稱 — 是否合併？")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label(format!(
                                "已存在設定檔「{}」，是否直接合併並切換至該設定檔？",
                                target_name
                            ));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("確定合併並切換").clicked() {
                                    if let Some((_, tgt)) =
                                        self.profiles.iter_mut().find(|(f, _)| *f == target_file)
                                    {
                                        config::merge_profiles(tgt, &incoming);
                                        let _ = config::save_profile(&target_file, tgt);
                                    }
                                    self.profiles = config::load_all_profiles();
                                    self.switch_profile(&target_file);
                                    self.pending_merge = None;
                                    self.toast(format!("已合併並切換至 {}", target_name));
                                }
                                if ui.button(t.modal_btn_cancel).clicked() {
                                    self.pending_merge = None;
                                }
                            });
                        });
                }
            }
        }

        if self.show_consolidate_modal {
            egui::Window::new("合併選定鍵位")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("保留名稱:");
                        ui.text_edit_singleline(&mut self.consolidate_name);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("保留按鍵:");
                        for idx in self.sel_binds.sorted_indices() {
                            if let Some(b) = self.profile.key_bindings.get(idx) {
                                if ui
                                    .small_button(format!("{} ({})", b.name, b.combo.display()))
                                    .clicked()
                                {
                                    self.consolidate_name = b.name.clone();
                                    self.consolidate_combo = b.combo.clone();
                                }
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("確定合併並同步").clicked() {
                            self.push_undo_snapshot();
                            let indices = self.sel_binds.sorted_indices();
                            config::consolidate_key_bindings(
                                &mut self.profile,
                                &indices,
                                self.consolidate_name.trim().to_string(),
                                self.consolidate_combo.clone(),
                            );
                            self.sel_binds.clear();
                            self.show_consolidate_modal = false;
                            self.sync_and_save();
                            self.toast("已合併並同步全部巨集");
                        }
                        if ui.button(t.modal_btn_cancel).clicked() {
                            self.show_consolidate_modal = false;
                        }
                    });
                });
        }
    }
}

pub(super) fn insert_index_for(
    sel: &HashSet<usize>,
    fallback: Option<usize>,
    len: usize,
) -> usize {
    if let Some(&m) = sel.iter().max() {
        (m + 1).min(len)
    } else if let Some(f) = fallback {
        (f + 1).min(len)
    } else {
        len
    }
}

/// Returns true if hovered/interacted so parent row click doesn't conflict.
pub(super) fn press_mode_selector(
    ui: &mut egui::Ui,
    id: String,
    mode: &mut PressMode,
    t: &'static crate::i18n::Strings,
    changed: &mut bool,
) -> bool {
    let lbl = match mode {
        PressMode::Tap => t.step_press_tap,
        PressMode::Down => t.step_press_down,
        PressMode::Up => t.step_press_up,
    };
    let cb = egui::ComboBox::from_id_salt(id)
        .selected_text(lbl)
        .width(56.0)
        .show_ui(ui, |ui| {
            *changed |= ui
                .selectable_value(mode, PressMode::Tap, t.step_press_tap)
                .changed();
            *changed |= ui
                .selectable_value(mode, PressMode::Down, t.step_press_down)
                .changed();
            *changed |= ui
                .selectable_value(mode, PressMode::Up, t.step_press_up)
                .changed();
        });
    cb.response.hovered() || cb.response.clicked()
}

pub(super) fn toggle_steps_game_keybinds(
    steps: &mut [MacroStep],
    targets: &[usize],
    bindings: &[KeyBinding],
) -> (usize, usize) {
    let mut to_game = 0usize;
    for &si in targets {
        if let Some(st) = steps.get_mut(si) {
            if let MacroAction::KeyTap {
                combo,
                press_mode,
                repeat_mode,
                count,
                hold_ms,
                release_ms,
            } = &st.action
            {
                if let Some(b) = bindings.iter().find(|b| b.combo == *combo) {
                    st.action = MacroAction::NamedTap {
                        action_name: b.name.clone(),
                        press_mode: *press_mode,
                        repeat_mode: *repeat_mode,
                        count: *count,
                        hold_ms: *hold_ms,
                        release_ms: *release_ms,
                    };
                    to_game += 1;
                }
            }
        }
    }
    if to_game > 0 {
        return (to_game, 0);
    }

    let mut to_raw = 0usize;
    for &si in targets {
        if let Some(st) = steps.get_mut(si) {
            if let MacroAction::NamedTap {
                action_name,
                press_mode,
                repeat_mode,
                count,
                hold_ms,
                release_ms,
            } = &st.action
            {
                if let Some(b) = bindings.iter().find(|b| b.name == *action_name) {
                    st.action = MacroAction::KeyTap {
                        combo: b.combo.clone(),
                        press_mode: *press_mode,
                        repeat_mode: *repeat_mode,
                        count: *count,
                        hold_ms: *hold_ms,
                        release_ms: *release_ms,
                    };
                    to_raw += 1;
                }
            }
        }
    }
    (0, to_raw)
}

pub(super) fn compute_drag_slot(
    pointer_y: f32,
    list_top_y: f32,
    row_pitch: f32,
    max_slot: usize,
    prev_slot: Option<usize>,
) -> usize {
    if max_slot == 0 || row_pitch <= 1.0 {
        return 0;
    }
    let rel = (pointer_y - list_top_y) / row_pitch;
    let raw = rel.floor().clamp(0.0, max_slot as f32) as usize;
    if let Some(prev) = prev_slot {
        let prev_clamped = prev.min(max_slot);
        if raw != prev_clamped {
            let boundary = if raw > prev_clamped {
                (prev_clamped as f32) + 1.12
            } else {
                (prev_clamped as f32) - 0.12
            };
            if (raw > prev_clamped && rel < boundary) || (raw < prev_clamped && rel > boundary) {
                return prev_clamped;
            }
        }
    }
    raw
}

pub(super) fn apply_visual_reorder<T>(list: &mut Vec<T>, from: usize, slot: usize) -> Option<usize> {
    if from >= list.len() {
        return None;
    }
    let dest = slot.min(list.len() - 1);
    if dest == from {
        return None;
    }
    let item = list.remove(from);
    list.insert(dest, item);
    Some(dest)
}

#[cfg(test)]
mod drag_tests {
    use super::*;

    #[test]
    fn test_drag_slot_monotonic_and_zero_flicker() {
        let top = 100.0;
        let pitch = 38.0;
        let mut slot = Some(0);
        let mut prev_val = 0usize;
        for y in 80..=320 {
            let next = compute_drag_slot(y as f32, top, pitch, 4, slot);
            assert!(next >= prev_val, "oscillated downward at y={}", y);
            prev_val = next;
            slot = Some(next);
        }
        assert_eq!(prev_val, 4);

        for y in (80..=320).rev() {
            let next = compute_drag_slot(y as f32, top, pitch, 4, slot);
            assert!(next <= prev_val, "oscillated upward at y={}", y);
            prev_val = next;
            slot = Some(next);
        }
        assert_eq!(prev_val, 0);
    }

    #[test]
    fn test_visual_reorder_exact_positions() {
        let mut v = vec!["A", "B", "C", "D"];
        apply_visual_reorder(&mut v, 0, 1);
        assert_eq!(v, vec!["B", "A", "C", "D"]);
        apply_visual_reorder(&mut v, 3, 0);
        assert_eq!(v, vec!["D", "B", "A", "C"]);
        apply_visual_reorder(&mut v, 1, 3);
        assert_eq!(v, vec!["D", "A", "C", "B"]);
    }

    #[test]
    fn test_insert_index_selected_vs_blank() {
        let mut s = HashSet::new();
        assert_eq!(insert_index_for(&s, None, 5), 5);
        assert_eq!(insert_index_for(&s, Some(2), 5), 3);
        s.insert(1);
        s.insert(3);
        assert_eq!(insert_index_for(&s, Some(0), 5), 4);
    }

    #[test]
    fn test_unified_list_selection_click_shift_arrows() {
        let mut sel = ListSel::default();
        // Multi-select via Ctrl+Click
        sel.click(1, false, false);
        sel.click(3, true, false);
        assert_eq!(sel.sorted_indices(), vec![1, 3]);
        // Plain click collapses back to single selection (#7!)
        sel.click(2, false, false);
        assert_eq!(sel.sorted_indices(), vec![2]);
        // Shift+Down extends contiguous selection (#11!)
        sel.move_arrow(1, 6, true);
        sel.move_arrow(1, 6, true);
        assert_eq!(sel.sorted_indices(), vec![2, 3, 4]);
        // Shift+Up shrinks back
        sel.move_arrow(-1, 6, true);
        assert_eq!(sel.sorted_indices(), vec![2, 3]);
        // Plain Down collapses to single next item
        sel.move_arrow(1, 6, false);
        assert_eq!(sel.sorted_indices(), vec![4]);
        // Right-click outside selects only target; inside keeps selection
        sel.click(1, false, false);
        sel.click(3, false, true);
        assert_eq!(sel.sorted_indices(), vec![1, 2, 3]);
        sel.right_click(2);
        assert_eq!(sel.sorted_indices(), vec![1, 2, 3]);
        sel.right_click(5);
        assert_eq!(sel.sorted_indices(), vec![5]);
    }
}

fn handle_frameless_resize(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let rect = ctx.screen_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let margin = 6.0;
    let left = pos.x <= rect.left() + margin;
    let right = pos.x >= rect.right() - margin;
    let top = pos.y <= rect.top() + margin;
    let bottom = pos.y >= rect.bottom() - margin;

    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
        (_, true, true, _) => Some(egui::ResizeDirection::NorthEast),
        (true, _, _, true) => Some(egui::ResizeDirection::SouthWest),
        (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
        (true, _, _, _) => Some(egui::ResizeDirection::West),
        (_, true, _, _) => Some(egui::ResizeDirection::East),
        (_, _, true, _) => Some(egui::ResizeDirection::North),
        (_, _, _, true) => Some(egui::ResizeDirection::South),
        _ => None,
    };

    if let Some(d) = dir {
        let icon = match d {
            egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                egui::CursorIcon::ResizeNwSe
            }
            egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                egui::CursorIcon::ResizeNeSw
            }
            egui::ResizeDirection::East | egui::ResizeDirection::West => {
                egui::CursorIcon::ResizeHorizontal
            }
            egui::ResizeDirection::North | egui::ResizeDirection::South => {
                egui::CursorIcon::ResizeVertical
            }
        };
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

/// Optimal Fit Size in egui points (after `ctx.set_zoom_factor(ui_zoom)` is active,
/// egui multiplies this by `ui_zoom`, yielding `1180x790` OS logical px at 100% baseline `1.10`).
pub(crate) fn optimal_inner_size() -> Vec2 {
    Vec2::new(1073.0, 718.0)
}

/// Exact same Fit Size in OS logical pixels for `ViewportBuilder::with_inner_size`
/// BEFORE `ctx.set_zoom_factor(ui_zoom)` runs, so the window opens at exact Fit Size with zero jump!
pub(crate) fn optimal_startup_os_size(ui_zoom: f32) -> [f32; 2] {
    let z = ui_zoom.clamp(0.85, 1.50);
    [(1073.0 * z).round(), (718.0 * z).round()]
}

fn load_logo_texture(ctx: &egui::Context, custom_path: &str) -> Option<egui::TextureHandle> {
    let img = if !custom_path.trim().is_empty() {
        image::open(custom_path.trim())
            .ok()
            .map(|i| i.to_rgba8())
    } else {
        None
    }
    .or_else(|| {
        let bytes = include_bytes!("../assets/icon.png");
        image::load_from_memory(bytes).ok().map(|i| i.to_rgba8())
    })?;
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    Some(ctx.load_texture(
        "yumekey_logo",
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalChoice {
    None,
    Confirm,
    Cancel,
}

/// Renders [Confirm] and [Cancel] buttons with full keyboard navigation:
/// - `Esc`: always Cancel
/// - When no text box has focus: `Left`/`Right`/`Tab` switches between Confirm and Cancel (with focus ring),
///   and `Enter`/`Space` activates the focused button.
/// - When a text box has focus: `Enter` confirms directly (while Left/Right keep moving the text caret).
fn modal_action_buttons(
    ui: &mut egui::Ui,
    confirm_label: &str,
    cancel_label: &str,
    destructive: bool,
    focus_cancel: &mut bool,
    pal: &Palette,
) -> ModalChoice {
    let ctx = ui.ctx().clone();
    let typing_text = ctx.wants_keyboard_input();

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *focus_cancel = false;
        return ModalChoice::Cancel;
    }

    if !typing_text {
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            *focus_cancel = false;
        } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            *focus_cancel = true;
        } else if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
            *focus_cancel = !*focus_cancel;
        }
    }

    let mut choice = ModalChoice::None;
    ui.horizontal(|ui| {
        let confirm_resp = if destructive {
            red_delete_button(ui, confirm_label, pal)
        } else {
            ui.button(confirm_label)
        };
        let cancel_resp = ui.button(cancel_label);

        if !typing_text {
            let focused_rect = if *focus_cancel {
                cancel_resp.rect
            } else {
                confirm_resp.rect
            };
            ui.painter().rect_stroke(
                focused_rect.expand(2.0),
                Rounding::same(5.0),
                Stroke::new(1.5_f32, pal.accent),
            );
        }

        if confirm_resp.clicked() {
            choice = ModalChoice::Confirm;
        } else if cancel_resp.clicked() {
            choice = ModalChoice::Cancel;
        }
    });

    if choice == ModalChoice::None {
        let activate = ctx.input(|i| i.key_pressed(egui::Key::Enter))
            || (!typing_text && ctx.input(|i| i.key_pressed(egui::Key::Space)));
        if activate {
            choice = if !typing_text && *focus_cancel {
                ModalChoice::Cancel
            } else {
                ModalChoice::Confirm
            };
        }
    }

    if choice != ModalChoice::None {
        *focus_cancel = false;
    }
    choice
}

/// Inserts a regex-escaped `.exe` filename at the tracked character cursor/selection range
/// inside a regex pattern string, returning the new cursor character index right after insertion.
fn insert_regex_exe_at_cursor(
    pattern: &mut String,
    range: Option<(usize, usize)>,
    proc_name: &str,
) -> usize {
    let escaped = regex::escape(proc_name);
    let char_count = pattern.chars().count();
    let (start_c, end_c) = match range {
        Some((a, b)) => (a.min(b).min(char_count), a.max(b).min(char_count)),
        None => (char_count, char_count),
    };
    let byte_at = |s: &str, char_idx: usize| -> usize {
        s.char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(s.len())
    };
    let start_b = byte_at(pattern, start_c);
    let end_b = byte_at(pattern, end_c);
    pattern.replace_range(start_b..end_b, &escaped);
    start_c + escaped.chars().count()
}

/// Adds an `.exe` name into a unified selected list (Single replaces with latest, Multi appends uniquely).
fn add_exe_to_list(list: &mut Vec<String>, exe: &str, multi: bool) -> bool {
    let exe = exe.trim();
    if exe.is_empty() {
        return false;
    }
    if multi {
        if list.iter().any(|e| e.eq_ignore_ascii_case(exe)) {
            return false;
        }
        list.push(exe.to_string());
        true
    } else {
        if list.len() == 1 && list[0].eq_ignore_ascii_case(exe) {
            return false;
        }
        list.clear();
        list.push(exe.to_string());
        true
    }
}

/// When switching from Multi to Single mode, retains only the most recently added item.
fn trim_exes_to_latest(list: &mut Vec<String>) -> bool {
    if list.len() > 1 {
        if let Some(latest) = list.pop() {
            list.clear();
            list.push(latest);
        }
        true
    } else {
        false
    }
}

/// Flattens a Standard-mode `ScopeMode::Process` into a unified ordered list of selected `.exe` names.
fn scope_to_exe_list(scope: &ScopeMode, saved_target_exe: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let ScopeMode::Process {
        process_name,
        extra_processes,
        use_regex: false,
        ..
    } = scope
    {
        let main = if !process_name.trim().is_empty() {
            process_name.trim()
        } else {
            saved_target_exe.trim()
        };
        if !main.is_empty() {
            out.push(main.to_string());
        }
        for ep in extra_processes {
            let ep = ep.trim();
            if !ep.is_empty() && !out.iter().any(|e| e.eq_ignore_ascii_case(ep)) {
                out.push(ep.to_string());
            }
        }
    }
    out
}

/// Writes a unified selected `.exe` list back into a profile's `saved_target_exe` and `scope`.
fn apply_exe_list_to_profile(profile: &mut MacroProfile, list: &[String]) {
    if let Some(first) = list.first() {
        profile.saved_target_exe = first.clone();
        profile.scope = ScopeMode::Process {
            process_name: first.clone(),
            window_title: String::new(),
            extra_processes: if list.len() > 1 {
                list[1..].to_vec()
            } else {
                Vec::new()
            },
            use_regex: false,
        };
    } else {
        profile.saved_target_exe.clear();
        profile.scope = ScopeMode::Global;
    }
}

/// Compact vector-drawn window-list icon button for opening the running-windows popup.
fn window_picker_button(
    ui: &mut egui::Ui,
    size: f32,
    pal: &Palette,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if active {
            pal.accent.linear_multiply(0.22)
        } else if resp.hovered() {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            pal.bg_row
        };
        let stroke = if active || resp.hovered() {
            Stroke::new(1.0_f32, pal.accent)
        } else {
            Stroke::new(0.75_f32, pal.soft_border())
        };
        p.rect(rect, Rounding::same(5.0), fill, stroke);

        let icon = rect.shrink(4.5);
        let fg = if active || resp.hovered() {
            pal.accent
        } else {
            pal.text_main
        };
        let st = Stroke::new(1.3_f32, fg);
        p.rect_stroke(icon, Rounding::same(2.0), st);
        let bar_y = icon.top() + icon.height() * 0.30;
        p.line_segment(
            [Pos2::new(icon.left(), bar_y), Pos2::new(icon.right(), bar_y)],
            st,
        );
    }
    resp
}

fn mini_window_icon_button(ui: &mut egui::Ui, is_mini: bool, pal: &Palette) -> egui::Response {
    let size = Vec2::new(26.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if is_mini {
            pal.accent.linear_multiply(if resp.hovered() { 0.30 } else { 0.22 })
        } else if resp.hovered() {
            pal.accent.linear_multiply(0.14)
        } else {
            Color32::TRANSPARENT
        };
        let border = if is_mini {
            Stroke::new(0.8_f32, pal.accent.linear_multiply(0.55))
        } else if resp.hovered() {
            Stroke::new(0.75_f32, pal.accent.linear_multiply(0.45))
        } else {
            Stroke::NONE
        };
        p.rect(rect, Rounding::same(5.0), fill, border);

        let fg = if is_mini || resp.hovered() {
            pal.accent
        } else {
            pal.text_muted
        };
        let outer = Rect::from_center_size(rect.center(), Vec2::new(13.0, 10.0));
        let st = Stroke::new(1.25_f32, fg);
        p.rect_stroke(outer, Rounding::same(2.0), st);
        if is_mini {
            // Expand to full window icon: top titlebar line + full frame
            let bar_y = outer.top() + 3.0;
            p.line_segment([Pos2::new(outer.left(), bar_y), Pos2::new(outer.right(), bar_y)], st);
        } else {
            // Picture-in-Picture / Compact Mini Mode icon: small solid mini window in bottom-right corner
            let inset = Rect::from_min_max(
                Pos2::new(outer.right() - 6.2, outer.bottom() - 4.8),
                Pos2::new(outer.right() - 1.6, outer.bottom() - 1.5),
            );
            p.rect_filled(inset, Rounding::same(1.0), fg);
        }
    }
    resp
}
