use super::{
    apply_visual_reorder, compute_drag_slot, insert_index_for, CaptureTarget, AppMaybeHoverExt,
    ListTarget, SettingsSubTab, YumeKeyApp,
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
    /// Lightweight popup menu on top-right of Editor tab bar (圖三): 巨集錄影（含暫停/錄製快捷鍵）+ 預覽顯示模式
    pub(super) fn ui_editor_quick_popup(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;

        ui.set_min_width(330.0);
        ui.set_max_width(360.0);

        // Section 1: 巨集錄影（含暫停鍵 & 錄製開關鍵，依圖三設計！）
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.set_recorder_title, TextRole::Heading2, false));
            self.hint_icon(ui, t.tip_recorder_opt);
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
            if self.settings.record_mouse_pos {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    let detailed = self.settings.record_mouse_detailed;
                    if ui.selectable_label(!detailed, t.set_rec_mouse_simple).clicked() && detailed {
                        self.settings.record_mouse_detailed = false;
                        rec_changed = true;
                    }
                    if ui.selectable_label(detailed, t.set_rec_mouse_detailed).clicked() && !detailed {
                        self.settings.record_mouse_detailed = true;
                        rec_changed = true;
                    }
                });
            }
        }
        if rec_changed {
            config::save_settings(&self.settings);
            self.engine.update_record_options(
                self.settings.recorder_enabled,
                self.settings.record_keyboard,
                self.settings.record_mouse_click,
                self.settings.record_mouse_pos,
                self.settings.record_mouse_detailed,
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut self.profile.pause_hotkey_enabled, t.set_pause_key)
                .changed();
            let pd = self.profile.pause_hotkey.display();
            self.capture_button(ui, CaptureTarget::PauseHotkey, pd);
            ui.add_space(8.0);
            changed |= ui
                .checkbox(&mut self.profile.record_hotkey_enabled, t.set_record_key)
                .changed();
            let rd = self.profile.record_hotkey.display();
            self.capture_button(ui, CaptureTarget::RecordHotkey, rd);
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 2: 預覽顯示模式（簡單 / 詳細）
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.preview_mode_title, TextRole::Heading2, false));
            self.hint_icon(ui, t.tip_preview_mode);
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

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 2.5: 單輪耗時顯示（平均 / 最小~最大）
        ui.label(pal.styled(t.editor_cycle_mode_title, TextRole::Heading2, false));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mut dur_changed = false;
            dur_changed |= ui
                .radio_value(
                    &mut self.settings.cycle_duration_show_range,
                    false,
                    t.editor_cycle_mode_avg,
                )
                .changed();
            dur_changed |= ui
                .radio_value(
                    &mut self.settings.cycle_duration_show_range,
                    true,
                    t.editor_cycle_mode_range,
                )
                .changed();
            if dur_changed {
                config::save_settings(&self.settings);
            }
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 2.8: Trigger <-> Game Keybind Sync (Opt-in, default OFF)
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut self.settings.sync_trigger_with_keybinds,
                    t.editor_sync_trig_keybind,
                )
                .changed()
            {
                config::save_settings(&self.settings);
            }
            self.hint_icon(ui, t.editor_sync_trig_keybind_tip);
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut self.settings.show_passthrough_option,
                    t.editor_show_passthrough,
                )
                .changed()
            {
                config::save_settings(&self.settings);
            }
            self.hint_icon(ui, t.editor_show_passthrough_tip);
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Section 3: Default Editor Delay
        ui.horizontal(|ui| {
            ui.label(pal.styled(t.set_def_delay_title, TextRole::Heading2, false));
            self.hint_icon(ui, t.tip_default_delay);
        });
        ui.add_space(4.0);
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
                // 1. Theme Palette Gallery (4 separated horizontal strips + guide flash highlight!)
                let theme_card_resp = pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_theme_title, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            t.tip_theme_palette,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.hint_icon(ui, t.tip_theme_monochrome);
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

                    let is_base = |m: &ThemeMode| {
                        matches!(m, ThemeMode::Auto | ThemeMode::PureBlack | ThemeMode::PureWhite)
                    };

                    // Group 1: Auto / PureBlack / PureWhite
                    egui::ScrollArea::horizontal()
                        .id_salt("themes_row_base")
                        .show(ui, |ui| {
                            if ui.rect_contains_pointer(ui.clip_rect()) {
                                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                                if dy.abs() > 0.1 {
                                    ui.scroll_with_delta(Vec2::new(dy, 0.0));
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                for (mode, name) in presets.iter().filter(|(m, _)| is_base(m)) {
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
                            });
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Group 2: Light Themes (horizontal strip + vertical wheel scrolls horizontally)
                    egui::ScrollArea::horizontal()
                        .id_salt("themes_row_light")
                        .show(ui, |ui| {
                            if ui.rect_contains_pointer(ui.clip_rect()) {
                                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                                if dy.abs() > 0.1 {
                                    ui.scroll_with_delta(Vec2::new(dy, 0.0));
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                for (mode, name) in presets.iter().filter(|(m, _)| !is_base(m)) {
                                    let preview_pal = Palette::from_mode_with_custom(
                                        mode,
                                        &self.settings.custom_themes,
                                        mono,
                                    );
                                    if !preview_pal.is_light {
                                        continue;
                                    }
                                    let selected = self.settings.theme == *mode;
                                    let resp = draw_theme_preview_card(
                                        ui,
                                        name,
                                        &preview_pal,
                                        selected,
                                        &pal,
                                    );
                                    if resp.clicked() {
                                        picked_theme = Some(mode.clone());
                                    }
                                }
                            });
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    // Group 3: Dark Themes (horizontal strip + vertical wheel scrolls horizontally)
                    egui::ScrollArea::horizontal()
                        .id_salt("themes_row_dark")
                        .show(ui, |ui| {
                            if ui.rect_contains_pointer(ui.clip_rect()) {
                                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                                if dy.abs() > 0.1 {
                                    ui.scroll_with_delta(Vec2::new(dy, 0.0));
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                for (mode, name) in presets.iter().filter(|(m, _)| !is_base(m)) {
                                    let preview_pal = Palette::from_mode_with_custom(
                                        mode,
                                        &self.settings.custom_themes,
                                        mono,
                                    );
                                    if preview_pal.is_light {
                                        continue;
                                    }
                                    let selected = self.settings.theme == *mode;
                                    let resp = draw_theme_preview_card(
                                        ui,
                                        name,
                                        &preview_pal,
                                        selected,
                                        &pal,
                                    );
                                    if resp.clicked() {
                                        picked_theme = Some(mode.clone());
                                    }
                                }
                            });
                        });

                    // Group 4: User Custom Themes (own horizontal strip + vertical wheel scrolls horizontally)
                    if !self.settings.custom_themes.is_empty() {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        egui::ScrollArea::horizontal()
                            .id_salt("themes_row_custom")
                            .show(ui, |ui| {
                                if ui.rect_contains_pointer(ui.clip_rect()) {
                                    let dy = ui.input(|i| i.smooth_scroll_delta.y);
                                    if dy.abs() > 0.1 {
                                        ui.scroll_with_delta(Vec2::new(dy, 0.0));
                                    }
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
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
                            });
                    }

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
                if let Some(("theme", ts)) = self.guide_flash_section {
                    let el = ts.elapsed().as_secs_f32();
                    if el < 1.5 {
                        paint_new_item_glow(ui, theme_card_resp.response.rect, el, &pal);
                        ctx.request_repaint();
                    } else {
                        self.guide_flash_section = None;
                    }
                }

                ui.add_space(8.0);

                // 2. Text Scale & Program Scale (#30) + Visual feedback toggles (#7)
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_scale_title, TextRole::Heading1, false));
                        self.hint_icon(ui, t.tip_scaling_visuals);
                    });
                    ui.add_space(6.0);

                    let mut scale_changed = false;
                    ui.horizontal(|ui| {
                        ui.label(t.set_ui_scale);
                        let zr = ui.add(
                            egui::Slider::new(&mut self.ui_zoom_draft, 0.85..=1.50)
                                .step_by(0.05)
                                .custom_formatter(|v, _| {
                                    // 1.10 is baseline 100%
                                    format!("{}%", ((v / 1.10) * 100.0).round())
                                }),
                        );
                        if zr.drag_stopped()
                            || (zr.lost_focus()
                                && (self.ui_zoom_draft - self.settings.ui_zoom).abs() > 0.001)
                        {
                            self.settings.ui_zoom = self.ui_zoom_draft;
                            self.settings.text_scale = 1.0;
                            self.text_scale_draft = 1.0;
                            scale_changed = true;
                        }
                        if ui.small_button(t.btn_reset).clicked() {
                            self.ui_zoom_draft = 1.10;
                            self.settings.ui_zoom = 1.10;
                            self.settings.text_scale = 1.0;
                            self.text_scale_draft = 1.0;
                            scale_changed = true;
                        }
                    });
                    ui.label(
                        RichText::new(t.tip_app_zoom_note)
                            .size(10.5)
                            .color(pal.text_muted),
                    );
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
                    if ui
                        .checkbox(&mut self.settings.show_guard_tab, t.set_show_guard_tab)
                        .changed()
                    {
                        if !self.settings.show_guard_tab && self.tab == super::SurfaceTab::Guard {
                            self.tab = super::SurfaceTab::Macro;
                        }
                        config::save_settings(&self.settings);
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut self.settings.debug_log_enabled, t.set_debug_log)
                            .changed()
                        {
                            engine::set_debug_log_enabled(self.settings.debug_log_enabled);
                            config::save_settings(&self.settings);
                        }
                        if ui.small_button(t.btn_open_debug_log).clicked() {
                            engine::open_debug_log();
                        }
                        if ui.small_button(t.btn_clear_debug_log).clicked() {
                            engine::clear_debug_log();
                        }
                    });
                });
            }

            SettingsSubTab::SystemStartup => {
                let card_w = (ui.available_width() - 12.0).clamp(420.0, 680.0);
                // Language + Editor Default Delay Mode (#10, #14)
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_tab_sys_lang, TextRole::Heading1, false));
                        self.hint_icon(ui, t.tip_system_lang);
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
                    if self.settings.check_updates_on_startup {
                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(
                                    &mut self.settings.auto_update_silent,
                                    t.set_auto_update_silent,
                                )
                                .changed()
                            {
                                config::save_settings(&self.settings);
                            }
                            self.hint_icon(
                                ui,
                                t.tip_auto_update_silent,
                            );
                        });
                    }
                });

                ui.add_space(8.0);

                // System Tools & Startup (#10, #22, #24, #25)
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_kb_shortcuts, TextRole::Heading1, false));
                        self.hint_icon(ui, t.tip_win_kb_tools);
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
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_perm_startup, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            t.tip_permissions_startup,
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

                    ui.add_space(8.0);
                    let prof_list: Vec<(String, String)> = self
                        .profiles
                        .iter()
                        .map(|(f, p)| (f.clone(), p.name.clone()))
                        .collect();
                    let cur_start = self.settings.startup_profile_file.clone();
                    let start_label = if cur_start.is_empty() {
                        t.set_startup_last_used.to_string()
                    } else {
                        prof_list
                            .iter()
                            .find(|(f, _)| *f == cur_start)
                            .map(|(_, n)| n.clone())
                            .unwrap_or_else(|| t.set_startup_last_used.to_string())
                    };
                    ui.horizontal(|ui| {
                        ui.label(t.set_startup_profile);
                        egui::ComboBox::from_id_salt("startup_prof_sel")
                            .selected_text(start_label)
                            .width(165.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(
                                        &mut self.settings.startup_profile_file,
                                        String::new(),
                                        t.set_startup_last_used,
                                    )
                                    .clicked()
                                {
                                    config::save_settings(&self.settings);
                                    self.toast(format!("{} {}", t.set_startup_profile, t.set_startup_last_used));
                                }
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
                                        self.toast(format!("{} {}", t.set_startup_profile, n));
                                    }
                                }
                            });
                    });
                });

                ui.add_space(8.0);

                // Fixed Emergency Panic Hotkeys Card (#4) — 2 clean rows
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.label(pal.styled(t.set_panic_title, TextRole::Heading2, false));
                    ui.add_space(6.0);
                    draw_emergency_shortcuts_rows(ui, t, &pal);
                });

                ui.add_space(8.0);

                // Collapsed Advanced Branding Customization (#10) — consistent card width & harmonious collapsing header
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    style_clean_collapsing(ui, &pal);
                    egui::CollapsingHeader::new(
                        RichText::new(t.set_adv_branding_header)
                            .size(12.5)
                            .strong()
                            .color(pal.text_main),
                    )
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let mut brand_changed = false;

                        ui.horizontal(|ui| {
                            ui.label(t.brand_win_title_lbl);
                            let te = ui.add(
                                egui::TextEdit::singleline(
                                    &mut self.settings.branding.custom_window_title,
                                )
                                .desired_width(170.0)
                                .hint_text(t.brand_win_title_hint),
                            );
                            if te.changed() {
                                brand_changed = true;
                                let title = if self
                                    .settings
                                    .branding
                                    .custom_window_title
                                    .trim()
                                    .is_empty()
                                {
                                    "YumeKey".to_string()
                                } else {
                                    self.settings
                                        .branding
                                        .custom_window_title
                                        .trim()
                                        .to_string()
                                };
                                ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(t.brand_logo_lbl);
                            if ui.small_button(t.brand_pick_img_btn).clicked() {
                                if let Some(p) = rfd::FileDialog::new()
                                    .add_filter("Image", &["png", "jpg", "jpeg", "ico", "webp"])
                                    .pick_file()
                                {
                                    self.settings.branding.custom_logo_path =
                                        p.display().to_string();
                                    self.reload_logo(ctx);
                                    brand_changed = true;
                                }
                            }
                            if !self.settings.branding.custom_logo_path.is_empty() {
                                let fname = std::path::Path::new(
                                    &self.settings.branding.custom_logo_path,
                                )
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                                ui.label(
                                    RichText::new(fname).size(11.0).color(pal.text_muted),
                                );
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(t.brand_exe_lbl);
                            let ee = ui.add(
                                egui::TextEdit::singleline(
                                    &mut self.settings.branding.custom_exe_name,
                                )
                                .desired_width(140.0)
                                .hint_text(t.brand_exe_hint),
                            );
                            if ee.changed() {
                                brand_changed = true;
                            }
                            if ui.small_button(t.brand_apply_restart_btn).clicked() {
                                config::save_settings(&self.settings);
                                match engine::rename_current_exe_and_restart(
                                    &self.settings.branding.custom_exe_name,
                                ) {
                                    Ok(()) => std::process::exit(0),
                                    Err(e) => self.toast(e),
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button(t.brand_restore_default_btn).clicked() {
                                self.settings.branding = crate::config::AdvancedBranding::default();
                                config::save_settings(&self.settings);
                                ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                                    "YumeKey".to_string(),
                                ));
                                self.reload_logo(ctx);
                                self.toast(t.brand_restored_toast);
                            }
                            if ui
                                .small_button(t.brand_restore_exe_btn)
                                .clicked()
                            {
                                self.settings.branding.custom_exe_name.clear();
                                config::save_settings(&self.settings);
                                match engine::rename_current_exe_and_restart("YumeKey.exe") {
                                    Ok(()) => std::process::exit(0),
                                    Err(e) => self.toast(e),
                                }
                            }
                        });

                        if brand_changed {
                            config::save_settings(&self.settings);
                        }
                    });
                });
            }

            SettingsSubTab::Hotkeys => {
                // 1. Macro Switch Shortcuts Card — single clean horizontal row (圖五!)
                let sw_card = pal.card().show(ui, |ui| {
                    let mut sw_changed = false;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(pal.styled(t.set_macro_switch, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            t.tip_macro_switch,
                        );
                        ui.add_space(4.0);
                        sw_changed |= ui
                            .checkbox(
                                &mut self.profile.master_hotkey_enabled,
                                t.set_macro_switch_enable,
                            )
                            .changed();
                        if self.profile.master_hotkey_enabled {
                            ui.separator();
                            sw_changed |= ui
                                .radio_value(
                                    &mut self.profile.master_hotkey_mode,
                                    MasterHotkeyMode::Toggle,
                                    t.set_toggle_mode,
                                )
                                .changed();
                            sw_changed |= ui
                                .radio_value(
                                    &mut self.profile.master_hotkey_mode,
                                    MasterHotkeyMode::SeparateOnOff,
                                    t.set_separate_mode,
                                )
                                .changed();
                            ui.separator();
                            match self.profile.master_hotkey_mode {
                                MasterHotkeyMode::Toggle => {
                                    ui.label(t.set_toggle_key_label);
                                    let d = self.profile.toggle_hotkey.display();
                                    self.capture_button(ui, CaptureTarget::ToggleHotkey, d);
                                }
                                MasterHotkeyMode::SeparateOnOff => {
                                    ui.label(t.set_enable_key);
                                    let d1 = self.profile.enable_hotkey.display();
                                    self.capture_button(ui, CaptureTarget::EnableHotkey, d1);
                                    ui.label(t.set_disable_key);
                                    let d2 = self.profile.disable_hotkey.display();
                                    self.capture_button(ui, CaptureTarget::DisableHotkey, d2);
                                }
                            }
                        }
                    });
                    if sw_changed {
                        self.sync_and_save();
                    }
                });
                if let Some(("hotkeys", ts)) = self.guide_flash_section {
                    let el = ts.elapsed().as_secs_f32();
                    if el < 1.5 {
                        paint_new_item_glow(ui, sw_card.response.rect, el, &pal);
                        ctx.request_repaint();
                    } else {
                        self.guide_flash_section = None;
                    }
                }

                ui.add_space(8.0);

                // 2. Global Profile Switch Shortcuts with unified ListSel, marquee, ↑↓/Shift+↑↓, full-row right-click (#4, #6, #7, #10, #11)
                let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());
                pal.card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(pal.styled(t.set_profile_hotkeys, TextRole::Heading1, false));
                        self.hint_icon(
                            ui,
                            t.tip_profile_switch_hotkeys,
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
                                        only_in_target_app: false,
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
                                        let only = self.settings.profile_hotkeys[i].only_in_target_app;
                                        let lbl = if only { t.ph_scope_local } else { t.ph_scope_global };
                                        if ui.small_button(lbl).on_hint_hover(self.settings.show_hints, t.ph_scope_hint).clicked() {
                                            self.settings.profile_hotkeys[i].only_in_target_app = !only;
                                            hk_changed = true;
                                            child_hit = true;
                                        }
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
                        scroll_out.id,
                        scroll_out.inner_rect,
                        &row_rects,
                        &row_clicked_child,
                        self.hotkey_drag_src.is_some(),
                    );

                    // Floating full-row context menu for ProfileHotkeys
                    self.render_floating_context_menu(ui.ctx(), ListTarget::ProfileHotkeys, |ui, close| {
                        if ui.button(t.ctx_dup_selected).clicked() {
                            ctx_dup = true;
                            *close = true;
                        }
                        ui.separator();
                        if ui.button(RichText::new(t.ctx_del_selected).color(pal.danger)).clicked() {
                            ctx_del_sel = true;
                            *close = true;
                        }
                    });
                    if !ui.ctx().wants_keyboard_input()
                        && self.capture_target.is_none()
                        && self.focused_list == Some(ListTarget::ProfileHotkeys)
                        && !self.sel_hotkeys.is_empty()
                        && ui.input(|i| i.key_pressed(egui::Key::Delete))
                    {
                        ctx_del_sel = true;
                    }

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

            SettingsSubTab::Guide => {
                // Uniform card width so collapsing/expanding sections never causes uneven/jumping box widths!
                let card_w = (ui.available_width() - 12.0).clamp(420.0, 680.0);
                let h1 = |txt: &str| RichText::new(txt).size(15.0).strong().color(pal.accent);
                let h2 = |txt: &str| RichText::new(txt).size(13.0).strong().color(pal.text_main);
                let body = |txt: &str| RichText::new(txt).size(12.0).color(pal.text_main);
                let ex = |txt: &str| RichText::new(txt).size(11.0).color(pal.text_muted);

                // Section 1: Eye-catching 3-Step Quick Start Card with Accent Number Badges
                egui::Frame::none()
                    .fill(crate::theme::mix_color(pal.bg_card, pal.accent, if pal.is_light { 0.06 } else { 0.12 }))
                    .stroke(Stroke::new(1.0_f32, pal.accent.linear_multiply(0.45)))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                    .show(ui, |ui| {
                        ui.set_min_width(card_w - 8.0);
                        ui.set_max_width(card_w - 8.0);
                        ui.label(RichText::new(t.guide_quickstart_title).size(15.0).strong().color(pal.accent));
                        ui.add_space(8.0);
                        for (idx, step_txt) in [t.guide_qs_step1, t.guide_qs_step2, t.guide_qs_step3].iter().enumerate() {
                            let clean_txt = step_txt
                                .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ');
                            ui.horizontal_wrapped(|ui| {
                                egui::Frame::none()
                                    .fill(pal.accent)
                                    .rounding(Rounding::same(10.0))
                                    .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{}", idx + 1))
                                                .size(11.0)
                                                .strong()
                                                .color(pal.accent_fg()),
                                        );
                                    });
                                ui.add_space(2.0);
                                ui.label(RichText::new(clean_txt).size(12.5).color(pal.text_main));
                            });
                            ui.add_space(4.0);
                        }
                    });

                ui.add_space(8.0);

                // Section 2: Interactive Feature Chapters
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    style_clean_collapsing(ui, &pal);
                    egui::CollapsingHeader::new(h1(t.guide_core_title))
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.add_space(4.0);

                            // Chapter 1: Macro System (default OPEN)
                            egui::CollapsingHeader::new(h2(t.guide_ch1_title))
                                .default_open(true)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(body(t.guide_ch1_desc));
                                        if ui.link(RichText::new(format!("{} ↗", t.nav_editor)).size(11.5).color(pal.accent)).clicked() {
                                            self.tab = super::SurfaceTab::Macro;
                                            self.macro_sub = super::MacroSubTab::Editor;
                                        }
                                    });
                                });

                            ui.add_space(3.0);

                            // Chapter 2: Auto-Detect & Regex (default OPEN)
                            egui::CollapsingHeader::new(h2(t.guide_ch2_title))
                                .default_open(true)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(body(t.guide_ch2_desc));
                                        if ui.link(RichText::new("Regex ↗").size(11.5).color(pal.accent)).clicked() {
                                            self.show_regex_help_modal = true;
                                        }
                                    });
                                });

                            ui.add_space(3.0);

                            // Chapter 3: Typing Detection (default CLOSED)
                            egui::CollapsingHeader::new(h2(t.guide_ch3_title))
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(body(t.guide_ch3_desc));
                                        if ui.link(RichText::new(format!("{} ↗", t.nav_macro)).size(11.5).color(pal.accent)).clicked() {
                                            self.tab = super::SurfaceTab::Macro;
                                            self.macro_sub = super::MacroSubTab::List;
                                        }
                                    });
                                });

                            ui.add_space(3.0);

                            // Chapter 4: Background Auto-Clicker (default CLOSED)
                            egui::CollapsingHeader::new(h2(t.guide_ch4_title))
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(body(t.guide_ch4_desc));
                                        if ui.link(RichText::new(format!("{} ↗", t.nav_clicker)).size(11.5).color(pal.accent)).clicked() {
                                            self.tab = super::SurfaceTab::Clicker;
                                        }
                                    });
                                });

                            ui.add_space(3.0);

                            // Chapter 5: Themes & Shortcuts (default CLOSED)
                            egui::CollapsingHeader::new(h2(t.guide_ch5_title))
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(body(t.guide_ch5_desc));
                                        if ui.link(RichText::new(format!("{} ↗", t.set_tab_theme)).size(11.5).color(pal.accent)).clicked() {
                                            self.settings_sub = SettingsSubTab::ThemeZoom;
                                            self.guide_flash_section = Some(("theme", Instant::now()));
                                        }
                                        if ui.link(RichText::new(format!("{} ↗", t.set_tab_hotkeys)).size(11.5).color(pal.accent)).clicked() {
                                            self.settings_sub = SettingsSubTab::Hotkeys;
                                            self.guide_flash_section = Some(("hotkeys", Instant::now()));
                                        }
                                    });
                                });

                            ui.add_space(3.0);

                            // Chapter 6: Matching Priority, Anti-Stuck & Engine Guarantees (default OPEN)
                            egui::CollapsingHeader::new(h2(t.guide_ch6_title))
                                .default_open(true)
                                .show(ui, |ui| {
                                    ui.label(body(t.guide_ch6_desc));
                                });
                        });
                });

                ui.add_space(6.0);

                // Section 3: Local Data Structure (default CLOSED + Open Folder link!)
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    style_clean_collapsing(ui, &pal);
                    egui::CollapsingHeader::new(h1(t.guide_data_title))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.link(RichText::new(t.guide_open_folder).size(11.5).color(pal.accent)).clicked() {
                                    let _ = std::process::Command::new("explorer")
                                        .arg(config::app_data_dir())
                                        .spawn();
                                }
                            });
                            for (path, desc) in [
                                ("settings.json", t.guide_data_settings),
                                ("profiles/*.json", t.guide_data_profiles),
                                ("clickers/*.json", t.guide_data_clickers),
                                ("notes_assets/", t.guide_data_notes_assets),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(path).monospace().size(11.0).color(pal.accent));
                                    ui.label(ex(desc));
                                });
                            }
                        });
                });

            }

            SettingsSubTab::About => {
                let card_w = (ui.available_width() - 12.0).clamp(420.0, 680.0);
                let h1 = |txt: &str| RichText::new(txt).size(14.5).strong().color(pal.text_main);
                let body = |txt: &str| RichText::new(txt).size(11.5).color(pal.text_main);
                let ex = |txt: &str| RichText::new(txt).size(11.0).color(pal.text_muted);

                // Card 1: App Identity & Version
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.horizontal(|ui| {
                        if let Some(tex) = &self.logo_texture {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(Vec2::splat(52.0))
                                    .rounding(Rounding::same(12.0)),
                            );
                            ui.add_space(12.0);
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("✨ YumeKey v{}", engine::CURRENT_VERSION))
                                    .size(18.0)
                                    .strong()
                                    .color(pal.accent),
                            );
                            ui.add_space(2.0);
                            ui.label(ex(t.guide_subtitle));
                        });
                    });
                });

                ui.add_space(8.0);

                // Card 2: GitHub Open-Source Project & Releases
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.label(h1(t.guide_about_title));
                    ui.add_space(4.0);
                    ui.label(body(t.guide_about_desc));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(
                            RichText::new(t.guide_github_repo).size(12.5).color(pal.accent),
                            "https://github.com/tszchun0915/YumeKey",
                        );
                        ui.add_space(16.0);
                        ui.hyperlink_to(
                            RichText::new(t.guide_github_releases).size(12.5).color(pal.accent),
                            "https://github.com/tszchun0915/YumeKey/releases",
                        );
                    });
                });

                ui.add_space(8.0);

                // Card 3: Support / Buy Me a Coffee
                const BUY_ME_A_COFFEE_URL: &str = "https://buymeacoffee.com/tszchun091x";
                pal.card().show(ui, |ui| {
                    ui.set_min_width(card_w);
                    ui.set_max_width(card_w);
                    ui.label(h1(t.about_coffee_title));
                    ui.add_space(4.0);
                    ui.label(body(t.about_coffee_desc));
                    if !BUY_ME_A_COFFEE_URL.is_empty() {
                        ui.add_space(6.0);
                        ui.hyperlink_to(
                            RichText::new(t.about_coffee_btn).size(12.5).strong().color(pal.accent),
                            BUY_ME_A_COFFEE_URL,
                        );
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
            .apply(ctx, 1.0, self.settings.ui_zoom);
        crate::osd::set_theme(
            (self.pal.bg_card.r(), self.pal.bg_card.g(), self.pal.bg_card.b()),
            (self.pal.accent.r(), self.pal.accent.g(), self.pal.accent.b()),
            (self.pal.text_main.r(), self.pal.text_main.g(), self.pal.text_main.b()),
        );
    }
}

/// Harmonious collapsing header visuals inside `pal.card()` — removes jarring outline boxes & muddy hover fills.
fn style_clean_collapsing(ui: &mut egui::Ui, pal: &Palette) {
    let v = ui.visuals_mut();
    v.collapsing_header_frame = false;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.hovered.bg_fill = crate::theme::mix_color(
        pal.bg_card,
        pal.accent,
        if pal.is_light { 0.08 } else { 0.14 },
    );
    v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.open.bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.open.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.open.bg_stroke = Stroke::NONE;
}

/// Unified 2-row emergency shortcut display with clean theme-matched key badges.
fn draw_emergency_shortcuts_rows(
    ui: &mut egui::Ui,
    t: &crate::i18n::Strings,
    pal: &Palette,
) {
    let badge_bg_q = crate::theme::mix_color(
        pal.bg_row,
        pal.dot_off,
        if pal.is_light { 0.12 } else { 0.18 },
    );
    let badge_bg_x = crate::theme::mix_color(
        pal.bg_row,
        pal.accent,
        if pal.is_light { 0.12 } else { 0.18 },
    );
    for (combo, col, bg, desc) in [
        ("Ctrl + Alt + Shift + Q", pal.dot_off, badge_bg_q, t.set_panic_quit),
        ("Ctrl + Alt + Shift + X", pal.accent, badge_bg_x, t.set_panic_stop),
    ] {
        ui.horizontal(|ui| {
            egui::Frame::none()
                .fill(bg)
                .rounding(Rounding::same(5.0))
                .stroke(Stroke::new(0.7_f32, pal.soft_border()))
                .inner_margin(egui::Margin::symmetric(8.0, 2.5))
                .show(ui, |ui| {
                    ui.label(RichText::new(combo).monospace().size(11.5).strong().color(col));
                });
            ui.add_space(4.0);
            ui.label(RichText::new(desc).size(11.5).color(pal.text_main));
        });
        ui.add_space(3.0);
    }
}