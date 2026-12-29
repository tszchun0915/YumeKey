use super::{
    apply_visual_reorder, compute_drag_slot, insert_index_for, CaptureTarget, ListTarget,
    YumeKeyApp, SettingsSubTab,
};
use crate::config::{
    self, DefaultDelayMode, Language, MasterHotkeyMode, ProfileHotkey, ThemeMode,
};
use crate::engine;
use crate::fonts;
use crate::keys::{KeyCode, KeyCombo};
use crate::theme::{
    draw_auto_theme_preview_card, draw_drop_slot_placeholder, draw_theme_preview_card,
    paint_new_item_glow, preset_theme_list, red_delete_button, Palette, TextRole,
};
use egui::{Rect, RichText, Rounding, Stroke, Vec2};
use std::time::Instant;

impl YumeKeyApp {
    /// Lightweight popup menu on top-right of Editor tab bar (#36): 巨集開關 + 巨集錄影
    pub(super) fn ui_editor_quick_popup(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;

        ui.set_min_width(330.0);
        ui.set_max_width(360.0);

        // Section 1: 巨集開關 (with master hotkey enable/disable checkbox!)
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.set_macro_switch, TextRole::Heading2, false));
            self.hint_icon(ui, "設定總開關、暫停與錄製快捷鍵；取消勾選可停用開關快捷鍵避免誤觸");
        });
        ui.add_space(4.0);
        changed |= ui
            .checkbox(
                &mut self.profile.master_hotkey_enabled,
                t.set_macro_switch_enable,
            )
            .changed();
        ui.add_enabled_ui(self.profile.master_hotkey_enabled, |ui| {
            ui.horizontal(|ui| {
                changed |= ui
                    .radio_value(
                        &mut self.profile.master_hotkey_mode,
                        MasterHotkeyMode::Toggle,
                        t.set_toggle_mode,
                    )
                    .changed();
                changed |= ui
                    .radio_value(
                        &mut self.profile.master_hotkey_mode,
                        MasterHotkeyMode::SeparateOnOff,
                        t.set_separate_mode,
                    )
                    .changed();
            });
            ui.add_space(3.0);
            match self.profile.master_hotkey_mode {
                MasterHotkeyMode::Toggle => {
                    ui.horizontal(|ui| {
                        ui.label("切換鍵:");
                        let d = self.profile.toggle_hotkey.display();
                        self.capture_button(ui, CaptureTarget::ToggleHotkey, d);
                    });
                }
                MasterHotkeyMode::SeparateOnOff => {
                    let en_d = self.profile.enable_hotkey.display();
                    let dis_d = self.profile.disable_hotkey.display();
                    ui.horizontal(|ui| {
                        ui.label(t.set_enable_key);
                        self.capture_button(ui, CaptureTarget::EnableHotkey, en_d);
                        ui.add_space(6.0);
                        ui.label(t.set_disable_key);
                        self.capture_button(ui, CaptureTarget::DisableHotkey, dis_d);
                    });
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut self.profile.pause_hotkey_enabled, t.set_pause_key)
                .changed();
            let pd = self.profile.pause_hotkey.display();
            self.capture_button(ui, CaptureTarget::PauseHotkey, pd);
        });
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut self.profile.record_hotkey_enabled, t.set_record_key)
                .changed();
            let rd = self.profile.record_hotkey.display();
            self.capture_button(ui, CaptureTarget::RecordHotkey, rd);
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 2: 巨集錄影
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.set_recorder_title, TextRole::Heading2, false));
            self.hint_icon(ui, "純單鍵按放會自動優化為點擊步驟，同時按住組合則保留完整按下/鬆開");
        });
        ui.add_space(4.0);
        let mut rec_changed = false;
        rec_changed |= ui
            .checkbox(&mut self.settings.recorder_enabled, t.set_recorder_enable)
            .changed();
        if self.settings.recorder_enabled {
            ui.horizontal_wrapped(|ui| {
                rec_changed |= ui
                    .checkbox(&mut self.settings.record_keyboard, t.set_rec_kb)
                    .changed();
                rec_changed |= ui
                    .checkbox(&mut self.settings.record_mouse_click, t.set_rec_mouse_click)
                    .changed();
                rec_changed |= ui
                    .checkbox(&mut self.settings.record_mouse_pos, t.set_rec_mouse_pos)
                    .changed();
            });
        }
        if rec_changed {
            config::save_settings(&self.settings);
            self.engine.update_record_options(
                self.settings.recorder_enabled,
                self.settings.record_keyboard,
                self.settings.record_mouse_click,
                self.settings.record_mouse_pos,
            );
        }

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 3: 預覽模式（簡單 / 詳細）
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.preview_mode_title, TextRole::Heading2, false));
            self.hint_icon(ui, "簡單模式僅顯示已按下與未按；詳細模式區分按住、按下、鬆開與點擊 4 色");
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mut pv_changed = false;
            pv_changed |= ui
                .radio_value(
                    &mut self.settings.preview_detailed,
                    false,
                    t.preview_mode_simple,
                )
                .changed();
            pv_changed |= ui
                .radio_value(
                    &mut self.settings.preview_detailed,
                    true,
                    t.preview_mode_detailed,
                )
                .changed();
            if pv_changed {
                config::save_settings(&self.settings);
            }
        });

        if changed {
            self.sync_and_save();
        }
    }

    /// Settings page restructured into 4 distinct categories (#10, #14, #22-#25, #30-#35):
    /// 1. 主題與縮放 (FIRST tab #30)
    /// 2. 系統與語言 (#10, #14)
    /// 3. 系統工具與啟動 (#10, #22, #24, #25)
    /// 4. 全局快捷鍵 (#10, #4, #6, #7, #18)
    pub(super) fn ui_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.t();
        let pal = self.pal;

        match self.settings_sub {
            SettingsSubTab::ThemeZoom => {
                // 1. Theme Palette Gallery (Diagonal White/Black Auto + 9 themed Mac cards!)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_theme_title, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            "自動會隨 Windows 深/淺色切換「純黑 / 純白」，所有主題文字皆鎖定高對比不受系統干擾",
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.hint_icon(ui, "將目前主題轉為該色系的純單色漸層風格");
                            if ui
                                .checkbox(&mut self.settings.monochrome_mode, t.set_monochrome)
                                .changed()
                            {
                                self.apply_current_theme(ctx);
                                config::save_settings(&self.settings);
                            }
                        });
                    });
                    ui.add_space(8.0);

                    let mono = self.settings.monochrome_mode;
                    let presets = preset_theme_list(t);
                    let mut picked_theme: Option<ThemeMode> = None;
                    let mut delete_custom: Option<usize> = None;

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for (mode, name) in &presets {
                            let selected = self.settings.theme == *mode;
                            let resp = if *mode == ThemeMode::Auto {
                                draw_auto_theme_preview_card(ui, name, selected, &pal)
                            } else {
                                let preview_pal = Palette::from_mode_with_custom(
                                    mode,
                                    &self.settings.custom_themes,
                                    mono,
                                );
                                draw_theme_preview_card(ui, name, &preview_pal, selected, &pal)
                            };
                            if resp.clicked() {
                                picked_theme = Some(mode.clone());
                            }
                        }

                        // User Custom Themes (#35)
                        for (ci, ct) in self.settings.custom_themes.iter().enumerate() {
                            let mode = ThemeMode::Custom(ct.name.clone());
                            let preview_pal = Palette::from_mode_with_custom(
                                &mode,
                                &self.settings.custom_themes,
                                mono,
                            );
                            let selected = self.settings.theme == mode;
                            let resp = draw_theme_preview_card(
                                ui,
                                &ct.name,
                                &preview_pal,
                                selected,
                                &pal,
                            );
                            if resp.clicked() {
                                picked_theme = Some(mode);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("編輯此主題").clicked() {
                                    self.custom_theme_draft = ct.clone();
                                    self.show_custom_theme_creator = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .button(RichText::new("刪除此主題").color(pal.danger))
                                    .clicked()
                                {
                                    delete_custom = Some(ci);
                                    ui.close_menu();
                                }
                            });
                        }
                    });

                    if let Some(m) = picked_theme {
                        self.settings.theme = m;
                        self.apply_current_theme(ctx);
                        config::save_settings(&self.settings);
                    }
                    if let Some(ci) = delete_custom {
                        let removed = self.settings.custom_themes.remove(ci);
                        if self.settings.theme == ThemeMode::Custom(removed.name) {
                            self.settings.theme = ThemeMode::Auto;
                        }
                        self.apply_current_theme(ctx);
                        config::save_settings(&self.settings);
                        self.toast("已刪除自訂主題");
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let lbl = if self.show_custom_theme_creator {
                            t.set_hide_create_theme
                        } else {
                            t.set_create_theme
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lbl).size(12.0).color(pal.accent_fg()),
                                )
                                .fill(pal.accent)
                                .rounding(Rounding::same(5.0))
                                .min_size(Vec2::new(0.0, 24.0)),
                            )
                            .clicked()
                        {
                            self.show_custom_theme_creator = !self.show_custom_theme_creator;
                        }
                        if !self.settings.custom_themes.is_empty() {
                            ui.label(
                                RichText::new("（右鍵自訂主題卡片可編輯或刪除）")
                                    .size(11.0)
                                    .color(pal.text_muted),
                            );
                        }
                    });

                    // Custom Theme Creator (#35)
                    if self.show_custom_theme_creator {
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(pal.bg_row)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label("主題名稱:");
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.custom_theme_draft.name,
                                                )
                                                .desired_width(140.0),
                                            );
                                            ui.checkbox(
                                                &mut self.custom_theme_draft.is_light,
                                                "淺色底模式",
                                            );
                                        });
                                        ui.add_space(6.0);
                                        egui::Grid::new("custom_theme_colors")
                                            .num_columns(4)
                                            .spacing(Vec2::new(12.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.label("主背景");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.bg_root,
                                                );
                                                ui.label("標題列");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.bg_bar,
                                                );
                                                ui.end_row();

                                                ui.label("卡片底");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.bg_card,
                                                );
                                                ui.label("項目列");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.bg_row,
                                                );
                                                ui.end_row();

                                                ui.label("邊框線");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.border,
                                                );
                                                ui.label("強調色");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.accent,
                                                );
                                                ui.end_row();

                                                ui.label("主文字");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.text_main,
                                                );
                                                ui.label("副文字");
                                                ui.color_edit_button_srgb(
                                                    &mut self.custom_theme_draft.text_muted,
                                                );
                                                ui.end_row();
                                            });
                                    });

                                    ui.add_space(16.0);

                                    // Live Mac Preview Card
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("即時預覽")
                                                .size(11.5)
                                                .color(pal.text_muted),
                                        );
                                        let draft_name = if self.custom_theme_draft.name.trim().is_empty() {
                                            "我的主題".to_string()
                                        } else {
                                            self.custom_theme_draft.name.trim().to_string()
                                        };
                                        let tmp_list = vec![self.custom_theme_draft.clone()];
                                        let tmp_pal = Palette::from_mode_with_custom(
                                            &ThemeMode::Custom(self.custom_theme_draft.name.clone()),
                                            &tmp_list,
                                            self.settings.monochrome_mode,
                                        );
                                        let _ = draw_theme_preview_card(
                                            ui,
                                            &draft_name,
                                            &tmp_pal,
                                            true,
                                            &pal,
                                        );
                                        ui.add_space(6.0);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("建立並套用")
                                                        .size(12.0)
                                                        .color(pal.accent_fg()),
                                                )
                                                .fill(pal.accent)
                                                .rounding(Rounding::same(5.0)),
                                            )
                                            .clicked()
                                        {
                                            let mut item = self.custom_theme_draft.clone();
                                            item.name = draft_name.clone();
                                            if let Some(ex) = self
                                                .settings
                                                .custom_themes
                                                .iter_mut()
                                                .find(|c| c.name == item.name)
                                            {
                                                *ex = item;
                                            } else {
                                                self.settings.custom_themes.push(item);
                                            }
                                            self.settings.theme =
                                                ThemeMode::Custom(draft_name.clone());
                                            self.apply_current_theme(ctx);
                                            config::save_settings(&self.settings);
                                            self.toast(format!("已套用自訂主題「{}」", draft_name));
                                        }
                                    });
                                });
                            });
                    }
                });

                ui.add_space(8.0);

                // 2. Text Scale & Program Scale (#30) + Visual feedback toggles (#7)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_scale_title, TextRole::Heading1, false));
                        self.hint_icon(ui, "調整文字大小、整體視窗比例與新增項目的微光提示");
                    });
                    ui.add_space(6.0);

                    let mut scale_changed = false;
                    ui.horizontal(|ui| {
                        ui.label(t.set_text_scale);
                        scale_changed |= ui
                            .add(
                                egui::Slider::new(&mut self.settings.text_scale, 0.85..=1.40)
                                    .step_by(0.05)
                                    .custom_formatter(|v, _| format!("{}%", (v * 100.0).round())),
                            )
                            .changed();
                        if ui.small_button(t.btn_reset).clicked() {
                            self.settings.text_scale = 1.0;
                            scale_changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t.set_app_scale);
                        scale_changed |= ui
                            .add(
                                egui::Slider::new(&mut self.settings.ui_zoom, 0.85..=1.50)
                                    .step_by(0.05)
                                    .custom_formatter(|v, _| {
                                        // 1.10 is baseline 100%
                                        format!("{}%", ((v / 1.10) * 100.0).round())
                                    }),
                            )
                            .changed();
                        if ui.small_button(t.btn_reset).clicked() {
                            self.settings.ui_zoom = 1.10;
                            scale_changed = true;
                        }
                    });
                    if scale_changed {
                        self.apply_current_theme(ctx);
                        config::save_settings(&self.settings);
                    }

                    ui.add_space(8.0);
                    if ui
                        .checkbox(&mut self.settings.highlight_new_item, t.set_new_item_glow)
                        .changed()
                    {
                        config::save_settings(&self.settings);
                    }
                    if ui
                        .checkbox(&mut self.settings.show_hints, t.set_show_hints)
                        .changed()
                    {
                        config::save_settings(&self.settings);
                    }
                });
            }

            SettingsSubTab::SystemLang => {
                // Language + Editor Default Delay Mode (#10, #14)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_tab_sys_lang, TextRole::Heading1, false));
                        self.hint_icon(ui, "支援 5 種 Unicode 語系；非正體語系均標註 AI 翻譯");
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(t.set_language);
                        egui::ComboBox::from_id_salt("settings_lang")
                            .selected_text(self.settings.language.native_name())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for lang in Language::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.language,
                                            lang,
                                            lang.native_name(),
                                        )
                                        .clicked()
                                    {
                                        config::save_settings(&self.settings);
                                        fonts::configure_fonts(ctx, lang);
                                    }
                                }
                            });
                    });
                    ui.add_space(6.0);
                    if ui
                        .checkbox(&mut self.settings.minimize_to_tray, t.set_min_to_tray)
                        .changed()
                    {
                        config::save_settings(&self.settings);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut self.settings.check_updates_on_startup,
                                t.set_check_updates,
                            )
                            .changed()
                        {
                            config::save_settings(&self.settings);
                        }
                        if ui
                            .add_enabled(
                                !self.update_checking,
                                egui::Button::new(RichText::new(t.btn_check_update_now).size(11.5))
                                    .small(),
                            )
                            .clicked()
                        {
                            self.trigger_update_check(true);
                        }
                        ui.label(
                            RichText::new(format!("v{}", engine::CURRENT_VERSION))
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                    });
                });

                ui.add_space(8.0);

                // Default Step Delay Mode (#14)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_def_delay_title, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            "新增步驟時的預設毫秒數（預設 0ms），或自動沿用上一次輸入的毫秒值",
                        );
                    });
                    ui.add_space(6.0);

                    let is_fixed = matches!(self.settings.default_delay_mode, DefaultDelayMode::Fixed(_));
                    let mut fixed_val = match self.settings.default_delay_mode {
                        DefaultDelayMode::Fixed(ms) => ms,
                        DefaultDelayMode::RememberLast => self.settings.last_input_delay_ms,
                    };
                    let mut delay_changed = false;

                    ui.horizontal(|ui| {
                        if ui.radio(is_fixed, t.set_def_delay_fixed).clicked() && !is_fixed {
                            self.settings.default_delay_mode = DefaultDelayMode::Fixed(fixed_val);
                            delay_changed = true;
                        }
                        if is_fixed {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut fixed_val)
                                        .range(0..=10000)
                                        .suffix("ms"),
                                )
                                .changed()
                            {
                                self.settings.default_delay_mode = DefaultDelayMode::Fixed(fixed_val);
                                delay_changed = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .radio(
                                !is_fixed,
                                format!(
                                    "{} ({}ms)",
                                    t.set_def_delay_last, self.settings.last_input_delay_ms
                                ),
                            )
                            .clicked()
                            && is_fixed
                        {
                            self.settings.default_delay_mode = DefaultDelayMode::RememberLast;
                            delay_changed = true;
                        }
                    });

                    if delay_changed {
                        config::save_settings(&self.settings);
                    }
                });
            }

            SettingsSubTab::ToolsStartup => {
                // System Tools & Startup (#10, #22, #24, #25)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_kb_shortcuts, TextRole::Heading1, false));
                        self.hint_icon(ui, "快速開啟 Windows 鍵盤重複速度與協助工具篩選鍵設定");
                    });
                    ui.add_space(6.0);
                    if ui.button("⌨ control keyboard").clicked() {
                        engine::open_keyboard_speed_settings();
                    }
                    ui.add_space(4.0);
                    if ui.button("⚙ ms-settings:easeofaccess-keyboard").clicked() {
                        engine::open_accessibility_keyboard();
                    }
                });

                ui.add_space(8.0);

                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_perm_startup, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            "開機自動開啟支援管理員工作排程器；輕量化模式會在啟動時直接隱藏於系統列並保持管理員引擎運作",
                        );
                    });
                    ui.add_space(6.0);

                    if ui.checkbox(&mut self.perm_admin, t.set_perm_admin).changed() {
                        if engine::set_permanent_admin(self.perm_admin) {
                            self.toast(t.set_perm_admin);
                        }
                    }
                    if ui.checkbox(&mut self.autostart, t.set_autostart).changed() {
                        if engine::set_autostart(self.autostart) {
                            self.toast(t.set_autostart);
                        } else {
                            self.autostart = engine::is_autostart_enabled();
                        }
                    }
                    if ui
                        .checkbox(&mut self.settings.start_minimized, t.set_start_minimized)
                        .changed()
                    {
                        config::save_settings(&self.settings);
                    }
                    if ui
                        .checkbox(&mut self.settings.lightweight_mode, t.set_lightweight_mode)
                        .changed()
                    {
                        config::save_settings(&self.settings);
                    }

                    ui.add_space(8.0);
                    let prof_list: Vec<(String, String)> = self
                        .profiles
                        .iter()
                        .map(|(f, p)| (f.clone(), p.name.clone()))
                        .collect();
                    let cur_start = self.settings.startup_profile_file.clone();
                    let start_label = prof_list
                        .iter()
                        .find(|(f, _)| *f == cur_start)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| "Auto".to_string());
                    ui.horizontal(|ui| {
                        ui.label(t.set_startup_profile);
                        egui::ComboBox::from_id_salt("startup_prof_sel")
                            .selected_text(start_label)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for (f, n) in &prof_list {
                                    if ui
                                        .selectable_value(
                                            &mut self.settings.startup_profile_file,
                                            f.clone(),
                                            n,
                                        )
                                        .clicked()
                                    {
                                        config::save_settings(&self.settings);
                                        self.toast(format!("開機預設 → {}", n));
                                    }
                                }
                            });
                    });
                });
            }

            SettingsSubTab::Hotkeys => {
                // Global Profile Switch Hotkeys with unified ListSel, marquee, ↑↓/Shift+↑↓, full-row right-click (#4, #6, #7, #10, #11)
                let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_profile_hotkeys, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            "同組合鍵可綁多個設定檔，按 #1 → 尾 優先輪巡；支援單/多選、框選、↑↓ / Shift+↑↓ 與右鍵選單",
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("＋").clicked() {
                                let ins = insert_index_for(
                                    &self.sel_hotkeys.items,
                                    self.sel_hotkeys.cursor,
                                    self.settings.profile_hotkeys.len(),
                                );
                                self.settings.profile_hotkeys.insert(
                                    ins,
                                    ProfileHotkey {
                                        profile_file: self.active_file.clone(),
                                        combo: KeyCombo::ctrl(KeyCode::F1),
                                    },
                                );
                                self.sel_hotkeys.select_only(ins);
                                self.focused_list = Some(ListTarget::ProfileHotkeys);
                                self.trigger_item_highlight(ListTarget::ProfileHotkeys, ins);
                                config::save_settings(&self.settings);
                                self.engine
                                    .update_profile_hotkeys(self.settings.profile_hotkeys.clone());
                            }
                        });
                    });
                    ui.add_space(6.0);

                    // Unified ↑/↓, Shift+↑/↓, Ctrl+A navigation (#10, #11)
                    let hk_count = self.settings.profile_hotkeys.len();
                    if let Some(nav_idx) = self.handle_list_keyboard_nav(
                        ui,
                        ListTarget::ProfileHotkeys,
                        hk_count,
                        true,
                    ) {
                        self.scroll_to_item = Some((ListTarget::ProfileHotkeys, nav_idx));
                    }

                    let prof_list: Vec<(String, String)> = self
                        .profiles
                        .iter()
                        .map(|(f, p)| (f.clone(), p.name.clone()))
                        .collect();
                    let mut rm_hk: Option<usize> = None;
                    let mut move_hk: Option<(usize, usize)> = None;
                    let mut ctx_dup = false;
                    let mut ctx_del_sel = false;
                    let mut hk_changed = false;
                    let mut row_rects: Vec<(usize, Rect)> = Vec::new();
                    let mut row_clicked_child: Vec<bool> = Vec::new();

                    let list_h = (ui.available_height() - 16.0).max(200.0);
                    let scroll_out = egui::ScrollArea::vertical()
                        .id_salt("scroll_profile_hotkeys")
                        .drag_to_scroll(false)
                        .max_height(list_h)
                        .show(ui, |ui| {
                            ui.set_min_height(list_h - 6.0);
                            let hk_len = self.settings.profile_hotkeys.len();
                            let hk_top_y = ui.cursor().top();
                            let hk_pitch = if self.drag_measured_pitch > 10.0
                                && self.hotkey_drag_src.is_some()
                            {
                                self.drag_measured_pitch
                            } else {
                                38.0
                            };
                            if let (Some(_), Some(p)) = (self.hotkey_drag_src, pointer_pos) {
                                let max_slot = hk_len.saturating_sub(1);
                                self.drag_hover_idx = Some(compute_drag_slot(
                                    p.y,
                                    hk_top_y,
                                    hk_pitch,
                                    max_slot,
                                    self.drag_hover_idx,
                                ));
                            }
                            let mut visual_h = 0usize;
                            for i in 0..hk_len {
                                if let Some(src) = self.hotkey_drag_src {
                                    if src == i {
                                        continue;
                                    }
                                    if self.drag_hover_idx == Some(visual_h) {
                                        let _ = draw_drop_slot_placeholder(
                                            ui,
                                            ("hk_slot", visual_h),
                                            32.0,
                                            &pal,
                                        );
                                    }
                                }
                                let is_sel = self.sel_hotkeys.contains(i);
                                let mut child_hit = false;
                                let frame_resp = pal.row(is_sel).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let h = ui.add(
                                            egui::Label::new(
                                                RichText::new("⠿")
                                                    .color(pal.text_muted)
                                                    .size(15.0),
                                            )
                                            .sense(egui::Sense::click_and_drag()),
                                        );
                                        if self.hotkey_drag_src.is_none()
                                            && (h.is_pointer_button_down_on() || h.drag_started())
                                        {
                                            self.hotkey_drag_src = Some(i);
                                            self.drag_hover_idx = Some(i);
                                            self.drag_ghost_label = format!("#{}", i + 1);
                                            child_hit = true;
                                        }
                                        ui.label(
                                            RichText::new(format!("#{}", i + 1))
                                                .color(pal.text_muted),
                                        );
                                        let cur_f =
                                            self.settings.profile_hotkeys[i].profile_file.clone();
                                        let cur_label = prof_list
                                            .iter()
                                            .find(|(f, _)| *f == cur_f)
                                            .map(|(_, n)| n.clone())
                                            .unwrap_or(cur_f.clone());
                                        let cb = egui::ComboBox::from_id_salt(format!("ph_prof_{}", i))
                                            .selected_text(cur_label)
                                            .width(120.0)
                                            .show_ui(ui, |ui| {
                                                for (f, n) in &prof_list {
                                                    if ui
                                                        .selectable_value(
                                                            &mut self.settings.profile_hotkeys[i]
                                                                .profile_file,
                                                            f.clone(),
                                                            n,
                                                        )
                                                        .changed()
                                                    {
                                                        hk_changed = true;
                                                    }
                                                }
                                            });
                                        if cb.response.clicked() || cb.response.hovered() && ui.input(|inp| inp.pointer.primary_clicked()) {
                                            child_hit = true;
                                        }
                                        ui.label("←");
                                        let disp =
                                            self.settings.profile_hotkeys[i].combo.display();
                                        if self.capture_button(
                                            ui,
                                            CaptureTarget::ProfileHotkeyIdx(i),
                                            disp,
                                        ) {
                                            child_hit = true;
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if red_delete_button(ui, "✕", &pal).clicked() {
                                                    rm_hk = Some(i);
                                                    child_hit = true;
                                                }
                                            },
                                        );
                                    });
                                });

                                let rr = frame_resp.response.rect;
                                row_rects.push((i, rr));
                                row_clicked_child.push(child_hit);
                                if self.scroll_to_item == Some((ListTarget::ProfileHotkeys, i)) {
                                    frame_resp.response.scroll_to_me(Some(egui::Align::Center));
                                    self.scroll_to_item = None;
                                }
                                if self.settings.highlight_new_item {
                                    if let Some((ListTarget::ProfileHotkeys, fi, ts)) =
                                        self.flash_item
                                    {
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

                                visual_h += 1;
                                ui.add_space(4.0);
                            }
                            if self.hotkey_drag_src.is_some()
                                && self.drag_hover_idx == Some(visual_h)
                            {
                                let _ = draw_drop_slot_placeholder(
                                    ui,
                                    ("hk_slot", visual_h),
                                    32.0,
                                    &pal,
                                );
                            }
                            if hk_len > 0 && self.hotkey_drag_src.is_some() {
                                let measured = (ui.cursor().top() - hk_top_y) / (hk_len as f32);
                                if measured > 15.0 && measured < 120.0 {
                                    self.drag_measured_pitch = measured;
                                }
                            }
                        });

                    self.handle_list_pointer_interaction(
                        ui,
                        ListTarget::ProfileHotkeys,
                        scroll_out.inner_rect,
                        &row_rects,
                        &row_clicked_child,
                        self.hotkey_drag_src.is_some(),
                    );

                    // Floating full-row context menu for ProfileHotkeys
                    self.render_floating_context_menu(ui.ctx(), ListTarget::ProfileHotkeys, |ui, close| {
                        if ui.button("複製選定").clicked() {
                            ctx_dup = true;
                            *close = true;
                        }
                        ui.separator();
                        if ui.button(RichText::new("刪除選定").color(pal.danger)).clicked() {
                            ctx_del_sel = true;
                            *close = true;
                        }
                    });

                    if ui.input(|inp| inp.pointer.any_released()) {
                        if let (Some(src), Some(slot)) = (self.hotkey_drag_src, self.drag_hover_idx)
                        {
                            move_hk = Some((src, slot));
                        }
                        self.hotkey_drag_src = None;
                        self.drag_hover_idx = None;
                        self.drag_ghost_label.clear();
                    }
                    if let Some((from, slot)) = move_hk {
                        if apply_visual_reorder(&mut self.settings.profile_hotkeys, from, slot)
                            .is_some()
                        {
                            self.sel_hotkeys.clear();
                            hk_changed = true;
                        }
                    }
                    if ctx_dup {
                        let idxs: Vec<usize> = self.sel_hotkeys.sorted_indices();
                        let copies: Vec<ProfileHotkey> = idxs
                            .iter()
                            .filter_map(|&idx| self.settings.profile_hotkeys.get(idx).cloned())
                            .collect();
                        let ins = idxs
                            .last()
                            .map(|m| (m + 1).min(self.settings.profile_hotkeys.len()))
                            .unwrap_or(self.settings.profile_hotkeys.len());
                        for (off, item) in copies.into_iter().enumerate() {
                            self.settings.profile_hotkeys.insert(ins + off, item);
                        }
                        self.sel_hotkeys.select_only(ins);
                        self.trigger_item_highlight(ListTarget::ProfileHotkeys, ins);
                        hk_changed = true;
                    }
                    if ctx_del_sel {
                        for idx in self.sel_hotkeys.sorted_indices().into_iter().rev() {
                            if idx < self.settings.profile_hotkeys.len() {
                                self.settings.profile_hotkeys.remove(idx);
                            }
                        }
                        self.sel_hotkeys.clear();
                        hk_changed = true;
                    }
                    if let Some(rm) = rm_hk {
                        self.settings.profile_hotkeys.remove(rm);
                        self.sel_hotkeys.clear();
                        hk_changed = true;
                    }
                    if hk_changed {
                        config::save_settings(&self.settings);
                        self.engine
                            .update_profile_hotkeys(self.settings.profile_hotkeys.clone());
                    }
                });
            }
        }
    }

    pub(super) fn trigger_item_highlight(&mut self, target: ListTarget, idx: usize) {
        self.scroll_to_item = Some((target, idx));
        self.flash_item = Some((target, idx, Instant::now()));
    }

    pub(super) fn apply_current_theme(&mut self, ctx: &egui::Context) {
        self.pal = Palette::from_mode_with_custom(
            &self.settings.theme,
            &self.settings.custom_themes,
            self.settings.monochrome_mode,
        );
        self.pal
            .apply(ctx, self.settings.text_scale, self.settings.ui_zoom);
    }
}
