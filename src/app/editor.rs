use super::{
    apply_visual_reorder, compute_drag_slot, insert_index_for, press_mode_selector,
    toggle_steps_game_keybinds, CaptureTarget, DragMode, ListTarget, YumeKeyApp,
};
use crate::config::{ImeMode, 
    self, DelayMode, LoopMode, MacroAction, MacroRule, MacroStep, MouseActionKind, MouseButton,
    PressMode, TapRepeatMode, TriggerMode,
};
use crate::engine;
use crate::keys::{KeyCode, KeyCombo};
use crate::theme::{
    compact_text_option, crosshair_button, draw_drop_slot_placeholder, draw_step_preview_bottom,
    paint_new_item_glow, red_delete_button, PlaybackTimeline,
};
use egui::{Color32, Rect, RichText, Rounding, Stroke, Vec2};
use std::time::Instant;


trait MaybeHoverExt {
    fn on_hint_hover(self, show: bool, text: impl Into<egui::WidgetText>) -> Self;
}
impl MaybeHoverExt for egui::Response {
    fn on_hint_hover(self, show: bool, text: impl Into<egui::WidgetText>) -> Self {
        if show {
            self.on_hover_text(text)
        } else {
            self
        }
    }
}

impl YumeKeyApp {
    /// Records the most recently edited delay value so `RememberLast` mode can reuse it (#14).
    fn record_input_delay(&mut self, ms: u64) {
        if self.settings.last_input_delay_ms != ms {
            self.settings.last_input_delay_ms = ms;
            config::save_settings(&self.settings);
        }
    }

    /// Macro Editor with fixed list layout (#6), unified selection & ↑↓/Shift+↑↓ (#7, #10, #11),
    /// full-row context menus (#2), and interactive Playback Bar in Preview Panel (#9).
    pub(super) fn ui_editor_razer(&mut self, ui: &mut egui::Ui, recording: bool) {
        let t = self.t();
        let pal = self.pal;
        let show_hints = self.settings.show_hints;
        let mut changed = false;
        let full_h = ui.available_height();
        let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());

        ui.horizontal_top(|ui| {
            // Left Macro List (`巨集清單`) — fixed header separator & dynamic height (#6!)
            ui.allocate_ui_with_layout(
                Vec2::new(154.0, full_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    pal.card().show(ui, |ui| {
                        ui.set_min_height((full_h - 22.0).max(160.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t.editor_rule_list)
                                    .size(12.5)
                                    .strong()
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("＋").clicked() {
                                    self.push_undo_snapshot();
                                    let mut n = 1usize;
                                    while self
                                        .profile
                                        .rules
                                        .iter()
                                        .any(|r| r.name == format!("{} {}", t.default_macro_prefix, n))
                                    {
                                        n += 1;
                                    }
                                    let ins = insert_index_for(
                                        &self.sel_rule_items.items,
                                        self.sel_rule_items.cursor,
                                        self.profile.rules.len(),
                                    );
                                    self.profile.rules.insert(
                                        ins,
                                        MacroRule {
                                            id: format!(
                                                "rule_{}_{}",
                                                n,
                                                self.profile.rules.len() + 1
                                            ),
                                            name: format!("{} {}", t.default_macro_prefix, n),
                                            note: String::new(),
                                            enabled: true,
                                            trigger: KeyCombo::unbound(),
                                            trigger_binding: None,
                                            trigger_mode: TriggerMode::Once,
                                            passthrough_trigger: false,
                                            interval: DelayMode::Fixed { ms: 0 },
                                            steps: Vec::new(),
                                        },
                                    );
                                    self.selected_rule_idx = ins;
                                    self.sel_rule_items.select_only(ins);
                                    self.focused_list = Some(ListTarget::RuleList);
                                        self.nav_zone = super::NavZone::Content;
                                    self.inspected_step_idx = None;
                                    self.sel_steps.clear();
                                    self.preview_playing = false;
                                    self.preview_pos_ms = 0.0;
                                    self.trigger_item_highlight(ListTarget::RuleList, ins);
                                    changed = true;
                                }
                                if ui
                                    .small_button(RichText::new(t.btn_keymap_view).size(11.0))
                                    .on_hint_hover(show_hints, t.keymap_title)
                                    .clicked()
                                {
                                    self.show_keymap_modal = !self.show_keymap_modal;
                                }
                            });
                        });
                        // Clean visual separator so first row ("跳躍") NEVER collides with header (#6!)
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Unified ↑/↓, Shift+↑/↓, Ctrl+A on RuleList when focused (#10, #11)
                        let rlen = self.profile.rules.len();
                        if let Some(nav_idx) = self.handle_list_keyboard_nav(
                            ui,
                            ListTarget::RuleList,
                            rlen,
                            false,
                        ) {
                            self.selected_rule_idx = nav_idx;
                            self.inspected_step_idx = None;
                            self.sel_steps.clear();
                            self.preview_playing = false;
                            self.preview_pos_ms = 0.0;
                            self.scroll_to_item = Some((ListTarget::RuleList, nav_idx));
                        }

                        // Ctrl+X / Ctrl+C / Ctrl+V when RuleList focused
                        let mut ctx_rdup = false;
                        let mut ctx_rcut = false;
                        let mut ctx_rcopy = false;
                        let mut ctx_rpaste = false;
                        let mut ctx_rdel = false;
                        let mut ctx_rtog = false;
                        if (self.focused_list == Some(ListTarget::RuleList)
                            || self.profile.rules.is_empty())
                            && !ui.ctx().wants_keyboard_input()
                            && self.capture_target.is_none()
                        {
                            let (cut, copy, paste) = ui.input(|i| {
                                (
                                    i.modifiers.ctrl && i.key_pressed(egui::Key::X),
                                    i.modifiers.ctrl && i.key_pressed(egui::Key::C),
                                    i.modifiers.ctrl && i.key_pressed(egui::Key::V),
                                )
                            });
                            if cut && !self.sel_rule_items.is_empty() {
                                ctx_rcut = true;
                            }
                            if copy && !self.sel_rule_items.is_empty() {
                                ctx_rcopy = true;
                            }
                            if paste && !self.rule_clipboard.is_empty() {
                                ctx_rpaste = true;
                            }
                        }

                        let mut move_rlist: Option<(usize, usize)> = None;
                        let mut rule_rects: Vec<(usize, Rect)> = Vec::new();
                        let mut rule_child_hit: Vec<bool> = Vec::new();

                        // Dynamic remaining height — never miscalculates or clips top row (#6)
                        let rlist_h = ui.available_height().max(120.0);
                        let rlist_scroll = egui::ScrollArea::vertical()
                            .id_salt("scroll_editor_rules")
                            .drag_to_scroll(false)
                            .max_height(rlist_h)
                            .show(ui, |ui| {
                                ui.set_min_height((rlist_h - 4.0).max(80.0));
                                let rlist_len = self.profile.rules.len();
                                let rlist_top_y = ui.cursor().top();
                                let rlist_pitch = if self.drag_measured_pitch > 10.0
                                    && self.rule_list_drag_src.is_some()
                                {
                                    self.drag_measured_pitch
                                } else {
                                    30.0
                                };
                                if let (Some(_), Some(p)) = (self.rule_list_drag_src, pointer_pos) {
                                    let max_slot = rlist_len.saturating_sub(1);
                                    self.drag_hover_idx = Some(compute_drag_slot(
                                        p.y,
                                        rlist_top_y,
                                        rlist_pitch,
                                        max_slot,
                                        self.drag_hover_idx,
                                    ));
                                }
                                let mut visual_r = 0usize;
                                for i in 0..rlist_len {
                                    if let Some(src) = self.rule_list_drag_src {
                                        if src == i {
                                            continue;
                                        }
                                        if self.drag_hover_idx == Some(visual_r) {
                                            let _ = draw_drop_slot_placeholder(
                                                ui,
                                                ("rlist_slot", visual_r),
                                                26.0,
                                                &pal,
                                            );
                                        }
                                    }
                                    let is_active = i == self.selected_rule_idx;
                                    let is_multi = self.sel_rule_items.contains(i);
                                    let label = self.profile.rules[i].name.clone();
                                    let r_en = self.profile.rules[i].enabled;
                                    let mut child_hit = false;

                                    let row_resp = ui
                                        .horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let h = ui.add(
                                                egui::Label::new(
                                                    RichText::new("⠿")
                                                        .color(pal.text_muted)
                                                        .size(13.0),
                                                )
                                                .sense(egui::Sense::click_and_drag()),
                                            );
                                            if self.rule_list_drag_src.is_none()
                                                && (h.is_pointer_button_down_on()
                                                    || h.drag_started())
                                            {
                                                self.rule_list_drag_src = Some(i);
                                                self.drag_hover_idx = Some(i);
                                                self.drag_ghost_label = label.clone();
                                                child_hit = true;
                                            }
                                            let disp = if r_en {
                                                label.clone()
                                            } else {
                                                format!("{} {}", label, t.status_disabled_tag_short)
                                            };
                                            // Visual button (Sense::hover) so unified full-row click/Ctrl/Shift/Right-click works cleanly!
                                            let avail_w = ui.available_width().max(90.0);
                                            let (brect, bresp) = ui.allocate_exact_size(
                                                Vec2::new(avail_w, 26.0),
                                                egui::Sense::hover(),
                                            );
                                            let is_hov = bresp.hovered();
                                            let (hover_fill, pill_stroke, txt_col) = if is_active {
                                                if r_en {
                                                    (pal.accent, Stroke::NONE, pal.accent_fg())
                                                } else {
                                                    // Active + disabled: desaturated mixed accent so it clearly still looks disabled!
                                                    (
                                                        crate::theme::mix_color(
                                                            pal.disabled_fill(),
                                                            pal.accent,
                                                            0.54,
                                                        ),
                                                        Stroke::new(1.1_f32, pal.accent),
                                                        pal.accent_fg(),
                                                    )
                                                }
                                            } else if is_multi {
                                                let (f, st) = pal.item_surface(
                                                    pal.bg_card,
                                                    r_en,
                                                    true,
                                                    is_hov,
                                                );
                                                let tc = if r_en {
                                                    pal.text_main
                                                } else {
                                                    pal.text_muted
                                                };
                                                (f, st, tc)
                                            } else if r_en {
                                                let f = if is_hov {
                                                    crate::theme::mix_color(
                                                        pal.bg_card,
                                                        pal.accent,
                                                        if pal.is_light { 0.10 } else { 0.16 },
                                                    )
                                                } else {
                                                    Color32::TRANSPARENT
                                                };
                                                (f, Stroke::NONE, pal.text_main)
                                            } else {
                                                // Disabled [停]: hover stays strictly muted grey (NEVER turns bright like enabled!)
                                                let f = if is_hov {
                                                    pal.disabled_hover_fill()
                                                } else {
                                                    pal.disabled_fill()
                                                };
                                                (f, Stroke::NONE, pal.text_muted)
                                            };
                                            ui.painter().rect(
                                                brect,
                                                Rounding::same(5.0),
                                                hover_fill,
                                                pill_stroke,
                                            );
                                            ui.painter().text(
                                                brect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                disp,
                                                egui::FontId::proportional(12.0),
                                                txt_col,
                                            );
                                        })
                                        .response;

                                    rule_rects.push((i, row_resp.rect));
                                    rule_child_hit.push(child_hit);
                                    if self.scroll_to_item == Some((ListTarget::RuleList, i)) {
                                        row_resp.scroll_to_me(Some(egui::Align::Center));
                                        self.scroll_to_item = None;
                                    }
                                    if self.settings.highlight_new_item {
                                        if let Some((ListTarget::RuleList, fi, ts)) = self.flash_item
                                        {
                                            if fi == i {
                                                paint_new_item_glow(
                                                    ui,
                                                    row_resp.rect,
                                                    ts.elapsed().as_secs_f32(),
                                                    &pal,
                                                );
                                            }
                                        }
                                    }
                                    visual_r += 1;
                                    ui.add_space(3.0);
                                }
                                if self.rule_list_drag_src.is_some()
                                    && self.drag_hover_idx == Some(visual_r)
                                {
                                    let _ = draw_drop_slot_placeholder(
                                        ui,
                                        ("rlist_slot", visual_r),
                                        26.0,
                                        &pal,
                                    );
                                }
                                if rlist_len > 0 && self.rule_list_drag_src.is_some() {
                                    let measured =
                                        (ui.cursor().top() - rlist_top_y) / (rlist_len as f32);
                                    if measured > 15.0 && measured < 120.0 {
                                        self.drag_measured_pitch = measured;
                                    }
                                }
                            });

                        if let Some(clicked_i) = self.handle_list_pointer_interaction(
                            ui,
                            ListTarget::RuleList,
                            rlist_scroll.id,
                            rlist_scroll.inner_rect,
                            &rule_rects,
                            &rule_child_hit,
                            self.rule_list_drag_src.is_some(),
                        ) {
                            if clicked_i < self.profile.rules.len() {
                                self.selected_rule_idx = clicked_i;
                                self.inspected_step_idx = None;
                                self.sel_steps.clear();
                                self.preview_playing = false;
                                self.preview_pos_ms = 0.0;
                            }
                        }

                        let any_en = self
                            .sel_rule_items
                            .cursor
                            .and_then(|i| self.profile.rules.get(i))
                            .map(|r| r.enabled)
                            .unwrap_or(true);
                        let has_rc = !self.rule_clipboard.is_empty();
                        let cur_r_idx = self.sel_rule_items.cursor;
                        let mut ctx_rrename: Option<usize> = None;
                        self.render_floating_context_menu(
                            ui.ctx(),
                            ListTarget::RuleList,
                            |ui, close| {
                                if ui
                                    .button(if any_en { t.ctx_disable_sel } else { t.ctx_enable_sel })
                                    .clicked()
                                {
                                    ctx_rtog = true;
                                    *close = true;
                                }
                                if let Some(ci) = cur_r_idx {
                                    if ui.button(t.ctx_rename_f2).clicked() {
                                        ctx_rrename = Some(ci);
                                        *close = true;
                                    }
                                }
                                if ui.button(t.ctx_duplicate).clicked() {
                                    ctx_rdup = true;
                                    *close = true;
                                }
                                if ui.button(t.ctx_cut).clicked() {
                                    ctx_rcut = true;
                                    *close = true;
                                }
                                if ui.button(t.ctx_copy).clicked() {
                                    ctx_rcopy = true;
                                    *close = true;
                                }
                                if has_rc && ui.button(t.ctx_paste).clicked() {
                                    ctx_rpaste = true;
                                    *close = true;
                                }
                                ui.separator();
                                if ui
                                    .button(RichText::new(t.ctx_delete_sel).color(pal.danger))
                                    .clicked()
                                {
                                    ctx_rdel = true;
                                    *close = true;
                                }
                            },
                        );

                        if ui.input(|inp| inp.pointer.any_released()) {
                            if let (Some(src), Some(slot)) =
                                (self.rule_list_drag_src, self.drag_hover_idx)
                            {
                                move_rlist = Some((src, slot));
                            }
                            self.rule_list_drag_src = None;
                            self.drag_hover_idx = None;
                            self.drag_ghost_label.clear();
                        }
                        if let Some((from, slot)) = move_rlist {
                            self.push_undo_snapshot();
                            if let Some(dest) =
                                apply_visual_reorder(&mut self.profile.rules, from, slot)
                            {
                                self.selected_rule_idx = dest;
                                self.sel_rule_items.select_only(dest);
                                changed = true;
                            }
                        }
                        if let Some(ci) = ctx_rrename {
                            if let Some(r) = self.profile.rules.get(ci) {
                                self.rename_rule_modal = Some((ci, r.name.clone()));
                            }
                        }
                        if ctx_rtog {
                            self.push_undo_snapshot();
                            for i in self.sel_rule_items.sorted_indices() {
                                if let Some(r) = self.profile.rules.get_mut(i) {
                                    r.enabled = !r.enabled;
                                }
                            }
                            changed = true;
                        }
                        if ctx_rcopy || ctx_rcut {
                            let idxs = self.sel_rule_items.sorted_indices();
                            self.copy_rules_to_clipboard(&idxs);
                            if ctx_rcut {
                                self.push_undo_snapshot();
                                for i in idxs.into_iter().rev() {
                                    if i < self.profile.rules.len() {
                                        self.profile.rules.remove(i);
                                    }
                                }
                                self.sel_rule_items.clear();
                                if self.selected_rule_idx >= self.profile.rules.len() {
                                    self.selected_rule_idx =
                                        self.profile.rules.len().saturating_sub(1);
                                }
                                changed = true;
                                self.toast(format!("Cut {} macro(s)", self.rule_clipboard.len()));
                            } else {
                                self.toast(format!("Copied {} macro(s)", self.rule_clipboard.len()));
                            }
                        }
                        if ctx_rdup {
                            self.push_undo_snapshot();
                            let idxs = self.sel_rule_items.sorted_indices();
                            let ins = idxs
                                .last()
                                .map(|m| (m + 1).min(self.profile.rules.len()))
                                .unwrap_or(self.profile.rules.len());
                            let mut copies = Vec::new();
                            for &i in &idxs {
                                if let Some(mut c) = self.profile.rules.get(i).cloned() {
                                    c.id = format!(
                                        "rule_dup_{}_{}",
                                        self.profile.rules.len() + copies.len() + 1,
                                        i
                                    );
                                    c.name = format!("{} 複製", c.name);
                                    copies.push(c);
                                }
                            }
                            for (off, c) in copies.into_iter().enumerate() {
                                self.profile.rules.insert(ins + off, c);
                            }
                            self.selected_rule_idx = ins;
                            self.sel_rule_items.select_only(ins);
                            self.trigger_item_highlight(ListTarget::RuleList, ins);
                            changed = true;
                        }
                        if ctx_rpaste && !self.rule_clipboard.is_empty() {
                            self.push_undo_snapshot();
                            let ins = insert_index_for(
                                &self.sel_rule_items.items,
                                self.sel_rule_items.cursor,
                                self.profile.rules.len(),
                            );
                            if self.paste_rules_from_clipboard(ins) > 0 {
                                self.selected_rule_idx = ins;
                                self.sel_rule_items.select_only(ins);
                                self.trigger_item_highlight(ListTarget::RuleList, ins);
                                changed = true;
                            }
                        }
                        if ctx_rdel {
                            self.push_undo_snapshot();
                            for i in self.sel_rule_items.sorted_indices().into_iter().rev() {
                                if i < self.profile.rules.len() {
                                    self.profile.rules.remove(i);
                                }
                            }
                            self.sel_rule_items.clear();
                            if self.selected_rule_idx >= self.profile.rules.len() {
                                self.selected_rule_idx = self.profile.rules.len().saturating_sub(1);
                            }
                            self.inspected_step_idx = None;
                            self.sel_steps.clear();
                            changed = true;
                        }
                    });
                },
            );

            ui.add_space(10.0);

            // Right Timeline + Visual Mini-Keyboard Inspector + Playback Bar (#9) + Cycle Duration (#27)
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), full_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if self.profile.rules.is_empty() {
                        ui.label(RichText::new(t.editor_empty_hint).color(pal.text_muted));
                        return;
                    }
                    if self.selected_rule_idx >= self.profile.rules.len() {
                        self.selected_rule_idx = 0;
                    }
                    let ridx = self.selected_rule_idx;

                    // Build playback timeline once per frame when Preview Panel is visible (#9)
                    let timeline = if self.settings.show_step_preview {
                        Some(PlaybackTimeline::build(&self.profile.rules[ridx].steps))
                    } else {
                        self.preview_playing = false;
                        self.preview_last_tick = None;
                        None
                    };

                    // Advance playback clock smoothly while playing (#9)
                    if let Some(ref tl) = timeline {
                        if self.preview_playing {
                            let now = Instant::now();
                            if let Some(prev) = self.preview_last_tick {
                                let dt_ms = now.duration_since(prev).as_secs_f64() * 1000.0;
                                self.preview_pos_ms += dt_ms * (self.preview_speed as f64);
                            }
                            self.preview_last_tick = Some(now);
                            if self.preview_pos_ms >= tl.total_ms {
                                self.preview_pos_ms = tl.total_ms;
                                self.preview_playing = false;
                                self.preview_last_tick = None;
                            }
                            if let Some(st_i) = tl.step_at_ms(self.preview_pos_ms) {
                                self.inspected_step_idx = Some(st_i);
                            }
                            ui.ctx().request_repaint();
                        } else {
                            self.preview_last_tick = None;
                            if self.preview_pos_ms > tl.total_ms {
                                self.preview_pos_ms = tl.total_ms;
                            }
                        }
                    }

                    pal.card().show(ui, |ui| {
                        let mut del_rule = false;
                        let mut dup_rule = false;
                        let mut cap_req: Option<CaptureTarget> = None;
                        let mut delay_recorded: Option<u64> = None;
                        let mut edit_comment_req: Option<usize> = None;

                        // Row 1: Rule Name, Note, Trigger, Mode, Record/Dup/Del (spacious, never overlaps!)
                        let trig_disp = self.profile.rules[ridx].trigger.display();
                        ui.horizontal_wrapped(|ui| {
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.profile.rules[ridx].name)
                                        .desired_width(92.0),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.profile.rules[ridx].note)
                                        .desired_width(94.0)
                                        .hint_text(t.editor_note_hint),
                                )
                                .changed();
                            self.capture_button(ui, CaptureTarget::RuleTrigger(ridx), trig_disp);
                            let is_cap_this = self.capture_target == Some(CaptureTarget::RuleTrigger(ridx));
                            if !is_cap_this && !self.profile.rules[ridx].trigger.is_unbound() {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("✕").size(10.5).color(pal.text_muted))
                                            .fill(pal.bg_row)
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .rounding(Rounding::same(5.0))
                                            .min_size(Vec2::new(20.0, 20.0)),
                                    )
                                    .on_hint_hover(show_hints, t.tip_clear_key)
                                    .clicked()
                                {
                                    self.push_undo_snapshot();
                                    self.profile.rules[ridx].trigger = KeyCombo::unbound();
                                    self.profile.rules[ridx].trigger_binding = None;
                                    changed = true;
                                }
                            }
                            if !self.profile.key_bindings.is_empty() {
                                let cur_tb = self.profile.rules[ridx].trigger_binding.clone();
                                let tb_lbl = match &cur_tb {
                                    Some(name) => format!("🔗 {}", name),
                                    None => t.trig_follow_bind.to_string(),
                                };
                                let bind_list: Vec<(String, KeyCombo)> = self
                                    .profile
                                    .key_bindings
                                    .iter()
                                    .map(|b| (b.name.clone(), b.combo.clone()))
                                    .collect();
                                egui::ComboBox::from_id_salt(("rule_trig_bind", ridx))
                                    .selected_text(RichText::new(tb_lbl).size(11.0))
                                    .width(90.0)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(cur_tb.is_none(), t.trig_follow_none)
                                            .clicked()
                                        {
                                            self.profile.rules[ridx].trigger_binding = None;
                                            changed = true;
                                        }
                                        for (bname, bcombo) in &bind_list {
                                            let active = cur_tb.as_deref() == Some(bname.as_str());
                                            let row_txt = format!("{} ({})", bname, bcombo.display());
                                            if ui.selectable_label(active, row_txt).clicked() {
                                                self.profile.rules[ridx].trigger_binding =
                                                    Some(bname.clone());
                                                self.profile.rules[ridx].trigger = bcombo.clone();
                                                changed = true;
                                            }
                                        }
                                    })
                                    .response
                                    .on_hint_hover(show_hints, t.trig_follow_tip);
                            }

                            let r = &mut self.profile.rules[ridx];
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if compact_text_option(
                                ui,
                                t.mode_hold,
                                r.trigger_mode == TriggerMode::Hold,
                                &pal,
                            )
                            .clicked()
                            {
                                r.trigger_mode = TriggerMode::Hold;
                                changed = true;
                            }
                            if compact_text_option(
                                ui,
                                t.mode_toggle,
                                r.trigger_mode == TriggerMode::Toggle,
                                &pal,
                            )
                            .clicked()
                            {
                                r.trigger_mode = TriggerMode::Toggle;
                                changed = true;
                            }
                            if compact_text_option(
                                ui,
                                t.mode_once,
                                r.trigger_mode == TriggerMode::Once,
                                &pal,
                            )
                            .clicked()
                            {
                                r.trigger_mode = TriggerMode::Once;
                                changed = true;
                            }

                            ui.add_space(4.0);
                            let pt_lbl = if r.passthrough_trigger {
                                t.trig_passthrough
                            } else {
                                t.trig_swallow
                            };
                            egui::ComboBox::from_id_salt(("rule_trig_pt", ridx))
                                .selected_text(RichText::new(pt_lbl).size(11.5))
                                .width(78.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(&mut r.passthrough_trigger, false, t.trig_swallow)
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if ui
                                        .selectable_value(&mut r.passthrough_trigger, true, t.trig_passthrough)
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                })
                                .response
                                .on_hint_hover(show_hints, t.trig_passthrough_tip);

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if red_delete_button(ui, t.btn_del, &pal).clicked() {
                                    del_rule = true;
                                }
                                if ui.small_button(t.btn_dup).clicked() {
                                    dup_rule = true;
                                }
                                if self.settings.recorder_enabled {
                                    let rec_lbl = if recording {
                                        t.btn_stop_record
                                    } else {
                                        t.btn_record
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(rec_lbl).size(12.0).color(
                                                    if recording {
                                                        Color32::WHITE
                                                    } else {
                                                        pal.dot_on
                                                    },
                                                ),
                                            )
                                            .fill(if recording { pal.dot_off } else { pal.bg_row }),
                                        )
                                        .clicked()
                                    {
                                        self.engine.toggle_recording();
                                    }
                                }
                            });
                        });

                        ui.add_space(5.0);

                        let bindings_clone = self.profile.key_bindings.clone();
                        let binding_names: Vec<String> =
                            bindings_clone.iter().map(|b| b.name.clone()).collect();
                        let mut toast_msg: Option<String> = None;
                        let def_delay = self.settings.next_default_delay();

                        // Unified ↑/↓, Shift+↑/↓, Ctrl+A on Steps list (#10, #11)
                        let step_count = self.profile.rules[ridx].steps.len();
                        let steps_is_default = self.focused_list != Some(ListTarget::RuleList);
                        if let Some(nav_idx) = self.handle_list_keyboard_nav(
                            ui,
                            ListTarget::Steps,
                            step_count,
                            steps_is_default,
                        ) {
                            self.inspected_step_idx = Some(nav_idx);
                            self.scroll_to_item = Some((ListTarget::Steps, nav_idx));
                            if let Some(ref tl) = timeline {
                                if let Some(ms) = tl.start_ms_for_step(nav_idx) {
                                    self.preview_playing = false;
                                    self.preview_pos_ms = ms;
                                }
                            }
                        }

                        // Keyboard shortcuts: Playback (Space, ←/→ #9) + Cut/Copy/Paste
                        let text_focused = ui.ctx().wants_keyboard_input();
                        if !text_focused && self.capture_target.is_none() {
                            let (do_cut, do_copy, do_paste, do_space, do_left, do_right, do_del) =
                                ui.input(|i| {
                                    (
                                        i.modifiers.ctrl && i.key_pressed(egui::Key::X),
                                        i.modifiers.ctrl && i.key_pressed(egui::Key::C),
                                        i.modifiers.ctrl && i.key_pressed(egui::Key::V),
                                        i.key_pressed(egui::Key::Space),
                                        i.key_pressed(egui::Key::ArrowLeft),
                                        i.key_pressed(egui::Key::ArrowRight),
                                        i.key_pressed(egui::Key::Delete),
                                    )
                                });

                            if do_del {
                                if self.focused_list == Some(ListTarget::RuleList)
                                    && !self.sel_rule_items.is_empty()
                                {
                                    self.confirm_delete_macros = Some((
                                        ListTarget::RuleList,
                                        self.sel_rule_items.sorted_indices(),
                                    ));
                                } else if self.focused_list == Some(ListTarget::Steps)
                                    && !self.sel_steps.is_empty()
                                {
                                    self.push_undo_snapshot();
                                    let idxs = self.sel_steps.sorted_indices();
                                    for si in idxs.into_iter().rev() {
                                        if si < self.profile.rules[ridx].steps.len() {
                                            self.profile.rules[ridx].steps.remove(si);
                                        }
                                    }
                                    self.sel_steps.clear();
                                    self.inspected_step_idx = None;
                                    changed = true;
                                }
                            }

                            // Playback controls when Preview Panel is ON (#9!), NOT when Macro List is focused
                            if let Some(ref tl) = timeline {
                                if do_space && self.focused_list != Some(ListTarget::RuleList) {
                                    if !self.preview_playing
                                        && self.preview_pos_ms >= tl.total_ms - 1.0
                                    {
                                        self.preview_pos_ms = 0.0;
                                    }
                                    self.preview_playing = !self.preview_playing;
                                }
                                if do_left && self.focused_list != Some(ListTarget::RuleList) {
                                    if let Some((ms, st_i)) =
                                        tl.step_prev_next_ms(self.preview_pos_ms, -1)
                                    {
                                        self.preview_playing = false;
                                        self.preview_pos_ms = ms;
                                        self.inspected_step_idx = Some(st_i);
                                        self.sel_steps.select_only(st_i);
                                        self.scroll_to_item = Some((ListTarget::Steps, st_i));
                                    }
                                } else if do_right
                                    && self.focused_list != Some(ListTarget::RuleList)
                                {
                                    if let Some((ms, st_i)) =
                                        tl.step_prev_next_ms(self.preview_pos_ms, 1)
                                    {
                                        self.preview_playing = false;
                                        self.preview_pos_ms = ms;
                                        self.inspected_step_idx = Some(st_i);
                                        self.sel_steps.select_only(st_i);
                                        self.scroll_to_item = Some((ListTarget::Steps, st_i));
                                    }
                                }
                            } else if do_space && steps_is_default {
                                // When Preview Panel is OFF, Space toggles disable on selected steps
                                let targets: Vec<usize> = if !self.sel_steps.is_empty() {
                                    self.sel_steps.sorted_indices()
                                } else if let Some(insp) = self.inspected_step_idx {
                                    vec![insp]
                                } else {
                                    Vec::new()
                                };
                                if !targets.is_empty() {
                                    self.push_undo_snapshot();
                                    for si in targets {
                                        if let Some(st) =
                                            self.profile.rules[ridx].steps.get_mut(si)
                                        {
                                            st.enabled = !st.enabled;
                                            changed = true;
                                        }
                                    }
                                }
                            }

                            if steps_is_default && (do_cut || do_copy) && !self.sel_steps.is_empty()
                            {
                                let idxs = self.sel_steps.sorted_indices();
                                self.step_clipboard = idxs
                                    .iter()
                                    .filter_map(|&i| self.profile.rules[ridx].steps.get(i).cloned())
                                    .collect();
                                if do_cut {
                                    self.push_undo_snapshot();
                                    for i in idxs.into_iter().rev() {
                                        if i < self.profile.rules[ridx].steps.len() {
                                            self.profile.rules[ridx].steps.remove(i);
                                        }
                                    }
                                    self.sel_steps.clear();
                                    self.inspected_step_idx = None;
                                    changed = true;
                                    toast_msg =
                                        Some(format!("已剪下 {} 個步驟", self.step_clipboard.len()));
                                } else {
                                    toast_msg =
                                        Some(format!("已複製 {} 個步驟", self.step_clipboard.len()));
                                }
                            }
                            if steps_is_default && do_paste && !self.step_clipboard.is_empty() {
                                self.push_undo_snapshot();
                                let ins = insert_index_for(
                                    &self.sel_steps.items,
                                    self.sel_steps.cursor,
                                    self.profile.rules[ridx].steps.len(),
                                );
                                for (off, st) in self.step_clipboard.iter().cloned().enumerate() {
                                    self.profile.rules[ridx].steps.insert(ins + off, st);
                                }
                                self.sel_steps.select_only(ins);
                                self.inspected_step_idx = Some(ins);
                                self.trigger_item_highlight(ListTarget::Steps, ins);
                                changed = true;
                                toast_msg =
                                    Some(format!("已貼上 {} 個步驟", self.step_clipboard.len()));
                            }
                        }

                        let mut add_steps: Option<Vec<MacroStep>> = None;
                        let mut jump_to_step: Option<usize> = None;

                        let comment_bookmarks: Vec<(usize, String)> = self.profile.rules[ridx]
                            .steps
                            .iter()
                            .enumerate()
                            .filter_map(|(i, st)| {
                                if let MacroAction::Comment { text } = &st.action {
                                    let lbl = if text.trim().is_empty() {
                                        format!("#{:02} (備註)", i + 1)
                                    } else {
                                        format!("#{:02} {}", i + 1, text.trim())
                                    };
                                    Some((i, lbl))
                                } else if !st.comment.trim().is_empty() {
                                    Some((i, format!("#{:02} 💬 {}", i + 1, st.comment.trim())))
                                } else {
                                    None
                                }
                            })
                            .collect();

                        // Row 2: Step Add Toolbar + Undo/Redo + Game Key Match + Bookmarks + Preview Toggle
                        ui.horizontal_wrapped(|ui| {
                            if !binding_names.is_empty()
                                && ui.small_button(t.editor_add_game_key).clicked()
                            {
                                add_steps = Some(vec![MacroStep::new(MacroAction::NamedTap {
                                    action_name: binding_names[0].clone(),
                                    press_mode: PressMode::Tap,
                                    repeat_mode: TapRepeatMode::Count,
                                    count: 1,
                                    hold_ms: def_delay,
                                    release_ms: def_delay,
                                })]);
                            }
                            if ui.small_button(t.editor_add_key).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::KeyTap {
                                    combo: KeyCombo::single(KeyCode::Space),
                                    press_mode: PressMode::Tap,
                                    repeat_mode: TapRepeatMode::Count,
                                    count: 1,
                                    hold_ms: def_delay,
                                    release_ms: def_delay,
                                })]);
                            }
                            if ui.small_button(t.editor_add_coord).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::MouseMoveAbs {
                                    x: 0,
                                    y: 0,
                                    client_x: 0,
                                    client_y: 0,
                                    use_window_coord: false,
                                    smooth_ms: 0,
                                    delay_ms: def_delay,
                                    target_exe: String::new(),
                                })]);
                            }
                            if ui
                                .small_button(t.editor_add_rel_move)
                                .on_hint_hover(show_hints, t.step_rel_move_hint)
                                .clicked()
                            {
                                add_steps = Some(vec![MacroStep::new(MacroAction::MouseMoveRel {
                                    dx: 0,
                                    dy: 0,
                                    smooth_ms: 0,
                                    delay_ms: def_delay,
                                    raw_delta: false,
                                })]);
                            }
                            if ui.small_button(t.editor_add_wait).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::Delay {
                                    ms: def_delay,
                                    max_ms: None,
                                })]);
                            }
                            if ui.small_button(t.editor_add_loop).clicked() {
                                add_steps = Some(vec![
                                    MacroStep::new(MacroAction::LoopStart {
                                        mode: LoopMode::Count,
                                        value: 3,
                                    }),
                                    MacroStep::new(MacroAction::LoopEnd),
                                ]);
                            }
                            if ui.small_button(t.editor_add_comment).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::Comment {
                                    text: String::new(),
                                })]);
                            }
                            if ui.small_button(t.editor_add_open).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::OpenTarget {
                                    target: "ms-screenclip:".to_string(),
                                    args: String::new(),
                                    run_as_admin: false,
                                    focus_window_only: false,
                                    delay_ms: def_delay,
                                })]);
                            }
                            if ui.small_button(t.editor_add_text).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::SendText {
                                    text: String::new(),
                                    paste_mode: true,
                                    delay_ms: def_delay,
                                })]);
                            }
                            if ui.small_button(t.editor_add_ime).clicked() {
                                add_steps = Some(vec![MacroStep::new(MacroAction::SwitchIme {
                                    lang_id: 0,
                                    profile_id: String::new(),
                                    ime_mode: ImeMode::English,
                                    delay_ms: def_delay,
                                })]);
                            }

                            ui.separator();

                            if ui
                                .add_enabled(
                                    !self.undo_stack.is_empty(),
                                    egui::Button::new(RichText::new("↶").size(12.0))
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .clicked()
                            {
                                self.perform_undo();
                            }
                            if ui
                                .add_enabled(
                                    !self.redo_stack.is_empty(),
                                    egui::Button::new(RichText::new("↷").size(12.0))
                                        .min_size(Vec2::new(22.0, 20.0)),
                                )
                                .clicked()
                            {
                                self.perform_redo();
                            }

                            if ui.small_button(t.editor_match_game_keys).clicked() {
                                self.push_undo_snapshot();
                                let r = &mut self.profile.rules[ridx];
                                let targets: Vec<usize> = if self.sel_steps.is_empty() {
                                    (0..r.steps.len()).collect()
                                } else {
                                    self.sel_steps.sorted_indices()
                                };
                                let (to_game, to_raw) = toggle_steps_game_keybinds(
                                    &mut r.steps,
                                    &targets,
                                    &bindings_clone,
                                );
                                if to_game > 0 {
                                    changed = true;
                                    toast_msg = Some(format!("已將 {} 步轉為遊戲按鍵", to_game));
                                } else if to_raw > 0 {
                                    changed = true;
                                    toast_msg = Some(format!("已將 {} 步轉為一般按鍵", to_raw));
                                }
                            }

                            if !comment_bookmarks.is_empty() {
                                egui::ComboBox::from_id_salt("jump_to_comment")
                                    .selected_text(
                                        RichText::new(format!(
                                            "📌 備註({})",
                                            comment_bookmarks.len()
                                        ))
                                        .size(11.5),
                                    )
                                    .width(96.0)
                                    .show_ui(ui, |ui| {
                                        for (si, lbl) in &comment_bookmarks {
                                            if ui.selectable_label(false, lbl).clicked() {
                                                jump_to_step = Some(*si);
                                            }
                                        }
                                    });
                            }

                            if ui
                                .checkbox(
                                    &mut self.settings.show_step_preview,
                                    t.editor_preview_panel,
                                )
                                .changed()
                            {
                                config::save_settings(&self.settings);
                            }

                            self.hint_icon(
                                ui,
                                t.tip_editor_steps,
                            );
                        });

                        if let Some(new_items) = add_steps {
                            self.push_undo_snapshot();
                            let ins = insert_index_for(
                                &self.sel_steps.items,
                                self.sel_steps.cursor,
                                self.profile.rules[ridx].steps.len(),
                            );
                            for (off, st) in new_items.into_iter().enumerate() {
                                self.profile.rules[ridx].steps.insert(ins + off, st);
                            }
                            self.sel_steps.select_only(ins);
                            self.inspected_step_idx = Some(ins);
                            self.focused_list = Some(ListTarget::Steps);
                                                                self.nav_zone = super::NavZone::Content;
                            self.trigger_item_highlight(ListTarget::Steps, ins);
                            changed = true;
                        }
                        if let Some(si) = jump_to_step {
                            self.sel_steps.select_only(si);
                            self.inspected_step_idx = Some(si);
                            self.focused_list = Some(ListTarget::Steps);
                                                                self.nav_zone = super::NavZone::Content;
                            self.trigger_item_highlight(ListTarget::Steps, si);
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);

                        let mut rm_step: Option<usize> = None;
                        let mut dup_step: Option<usize> = None;
                        let mut move_step: Option<(usize, usize)> = None;
                        let mut start_step_drag: Option<(usize, usize)> = None;
                        let mut ctx_step_cut = false;
                        let mut ctx_step_copy = false;
                        let mut ctx_step_paste = false;
                        let mut ctx_step_toggle = false;
                        let mut ctx_step_convert = false;
                        let mut ctx_step_del_sel = false;
                        let mut loop_depth = 0usize;
                        let mut step_rects: Vec<(usize, Rect)> = Vec::new();
                        let mut step_child_hit: Vec<bool> = Vec::new();

                        // Reserve height for bottom duration footer (22px) + Preview Panel with Playback Bar (216px)
                        let preview_h = if self.settings.show_step_preview {
                            216.0
                        } else {
                            0.0
                        };
                        let footer_h = 24.0;
                        let list_h = (ui.available_height() - preview_h - footer_h - 6.0).max(90.0);

                        let r = &mut self.profile.rules[ridx];
                        let step_len = r.steps.len();
                        let scroll_out = egui::ScrollArea::vertical()
                            .id_salt("scroll_editor_steps")
                            .drag_to_scroll(false)
                            .vertical_scroll_offset(self.step_scroll_y)
                            .max_height(list_h)
                            .show(ui, |ui| {
                                ui.set_min_height((list_h - 6.0).max(80.0));
                                let step_top_y = ui.cursor().top();
                                let step_pitch = if self.drag_measured_pitch > 10.0
                                    && self.step_drag_src.is_some()
                                {
                                    self.drag_measured_pitch
                                } else {
                                    39.5
                                };
                                if let (Some(_), Some(p)) = (self.step_drag_src, pointer_pos) {
                                    let max_slot = step_len.saturating_sub(1);
                                    self.drag_hover_idx = Some(compute_drag_slot(
                                        p.y,
                                        step_top_y,
                                        step_pitch,
                                        max_slot,
                                        self.drag_hover_idx,
                                    ));
                                }
                                let mut visual_s = 0usize;
                                for sidx in 0..step_len {
                                    if let Some(src) = self.step_drag_src {
                                        if src == sidx {
                                            continue;
                                        }
                                        if self.drag_hover_idx == Some(visual_s) {
                                            let _ = draw_drop_slot_placeholder(
                                                ui,
                                                ("step_slot", visual_s),
                                                32.0,
                                                &pal,
                                            );
                                        }
                                    }
                                    if matches!(r.steps[sidx].action, MacroAction::LoopEnd) {
                                        loop_depth = loop_depth.saturating_sub(1);
                                    }
                                    let indent = (loop_depth as f32) * 18.0;
                                    let is_selected = self.sel_steps.contains(sidx);
                                    let is_inspected = self.inspected_step_idx == Some(sidx);
                                    let is_enabled = r.steps[sidx].enabled;
                                    let is_comment =
                                        matches!(r.steps[sidx].action, MacroAction::Comment { .. });
                                    let mut child_hit = false;

                                    let resp = ui
                                        .horizontal(|ui| {
                                            if indent > 0.0 {
                                                ui.add_space(indent);
                                            }
                                            let st_hov_id =
                                                ui.make_persistent_id(("step_row_hov", ridx, sidx));
                                            let st_was_hov = ui
                                                .ctx()
                                                .data(|d| d.get_temp::<bool>(st_hov_id))
                                                .unwrap_or(false);
                                            let (row_fill, row_stroke) = if is_inspected
                                                && self.preview_playing
                                                && is_enabled
                                            {
                                                (
                                                    crate::theme::mix_color(
                                                        pal.bg_row,
                                                        pal.dot_on,
                                                        0.18,
                                                    ),
                                                    Stroke::new(1.25_f32, pal.dot_on),
                                                )
                                            } else if !is_enabled || is_selected {
                                                pal.item_surface(
                                                    pal.bg_row,
                                                    is_enabled,
                                                    is_selected || is_inspected,
                                                    st_was_hov,
                                                )
                                            } else if is_inspected {
                                                (
                                                    crate::theme::mix_color(
                                                        pal.bg_row,
                                                        pal.accent,
                                                        0.12,
                                                    ),
                                                    Stroke::new(1.15_f32, pal.accent),
                                                )
                                            } else if is_comment {
                                                (
                                                    crate::theme::mix_color(
                                                        pal.bg_row,
                                                        pal.accent,
                                                        0.07,
                                                    ),
                                                    Stroke::new(
                                                        0.75_f32,
                                                        crate::theme::mix_color(
                                                            pal.soft_border(),
                                                            pal.accent,
                                                            0.35,
                                                        ),
                                                    ),
                                                )
                                            } else {
                                                pal.item_surface(
                                                    pal.bg_row,
                                                    true,
                                                    false,
                                                    st_was_hov,
                                                )
                                            };
                                            let step_frame = egui::Frame::none()
                                                .fill(row_fill)
                                                .rounding(Rounding::same(6.0))
                                                .stroke(row_stroke)
                                                .inner_margin(egui::Margin::symmetric(9.0, 5.0))
                                                .show(ui, |ui| {
                                                    if !is_enabled {
                                                        ui.multiply_opacity(0.52);
                                                    }
                                                    let step_comment = r.steps[sidx].comment.clone();
                                                    ui.horizontal(|ui| {
                                                        let handle = ui.add(
                                                            egui::Label::new(
                                                                RichText::new("⠿")
                                                                    .color(pal.text_muted)
                                                                    .size(14.0),
                                                            )
                                                            .sense(egui::Sense::click_and_drag()),
                                                        );
                                                        if self.step_drag_src.is_none()
                                                            && (handle.is_pointer_button_down_on()
                                                                || handle.drag_started())
                                                        {
                                                            self.step_drag_src = Some(sidx);
                                                            self.drag_hover_idx = Some(sidx);
                                                            self.drag_ghost_label =
                                                                format!("步驟 {:02}", sidx + 1);
                                                            child_hit = true;
                                                        }

                                                        if ui.checkbox(&mut r.steps[sidx].enabled, "").clicked() {
                                                            changed = true;
                                                            child_hit = true;
                                                        }
                                                        if !r.steps[sidx].enabled {
                                                            ui.multiply_opacity(0.45);
                                                        }
                                                        ui.label(
                                                            RichText::new(format!("{:02}", sidx + 1))
                                                                .size(11.0)
                                                                .color(pal.text_muted),
                                                        );

                                                        match &mut r.steps[sidx].action {
                                                            MacroAction::NamedTap {
                                                                action_name,
                                                                press_mode,
                                                                repeat_mode,
                                                                count,
                                                                hold_ms,
                                                                release_ms,
                                                            } => {
                                                                let is_missing = !binding_names
                                                                    .iter()
                                                                    .any(|bn| bn == action_name);
                                                                ui.label(
                                                                    RichText::new(t.step_game_key)
                                                                        .size(12.0)
                                                                        .color(if is_missing {
                                                                            pal.dot_off
                                                                        } else {
                                                                            pal.dot_on
                                                                        }),
                                                                );
                                                                let sel_text = if is_missing {
                                                                    RichText::new(format!(
                                                                        "⚠ {}",
                                                                        action_name
                                                                    ))
                                                                    .color(pal.dot_off)
                                                                } else {
                                                                    RichText::new(
                                                                        action_name.as_str(),
                                                                    )
                                                                };
                                                                let cb = egui::ComboBox::from_id_salt(
                                                                    format!("named_{}_{}", ridx, sidx),
                                                                )
                                                                .selected_text(sel_text)
                                                                .width(88.0)
                                                                .show_ui(ui, |ui| {
                                                                    for bn in &binding_names {
                                                                        changed |= ui
                                                                            .selectable_value(
                                                                                action_name,
                                                                                bn.clone(),
                                                                                bn,
                                                                            )
                                                                            .changed();
                                                                    }
                                                                });
                                                                if is_missing {
                                                                    cb.response.clone().on_hint_hover(show_hints, 
                                                                        t.step_game_key_missing_tip,
                                                                    );
                                                                }
                                                                if cb.response.clicked() || cb.response.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if press_mode_selector(
                                                                    ui,
                                                                    format!("npm_{}_{}", ridx, sidx),
                                                                    press_mode,
                                                                    t,
                                                                    &mut changed,
                                                                ) {
                                                                    child_hit = true;
                                                                }
                                                                if render_tap_down_up_fields(
                                                                    ui,
                                                                    format!("nrm_{}_{}", ridx, sidx),
                                                                    false,
                                                                    *press_mode,
                                                                    repeat_mode,
                                                                    count,
                                                                    hold_ms,
                                                                    release_ms,
                                                                    &pal,
                                                                    t,
                                                                    &mut changed,
                                                                    &mut delay_recorded,
                                                                ) {
                                                                    child_hit = true;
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
                                                                ui.label(
                                                                    RichText::new(t.step_key)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                let is_cap = self.capture_target
                                                                    == Some(CaptureTarget::StepCombo(
                                                                        ridx, sidx,
                                                                    ));
                                                                let kb = ui.button(if is_cap {
                                                                    t.btn_capturing.to_string()
                                                                } else {
                                                                    combo.display()
                                                                });
                                                                if kb.clicked() {
                                                                    cap_req = Some(
                                                                        CaptureTarget::StepCombo(
                                                                            ridx, sidx,
                                                                        ),
                                                                    );
                                                                    child_hit = true;
                                                                }
                                                                let is_scroll = combo.key.is_scroll();
                                                                if !is_scroll
                                                                    && press_mode_selector(
                                                                        ui,
                                                                        format!(
                                                                            "kpm_{}_{}",
                                                                            ridx, sidx
                                                                        ),
                                                                        press_mode,
                                                                        t,
                                                                        &mut changed,
                                                                    )
                                                                {
                                                                    child_hit = true;
                                                                }
                                                                if render_tap_down_up_fields(
                                                                    ui,
                                                                    format!("krm_{}_{}", ridx, sidx),
                                                                    is_scroll,
                                                                    *press_mode,
                                                                    repeat_mode,
                                                                    count,
                                                                    hold_ms,
                                                                    release_ms,
                                                                    &pal,
                                                                    t,
                                                                    &mut changed,
                                                                    &mut delay_recorded,
                                                                ) {
                                                                    child_hit = true;
                                                                }
                                                            }
                                                            MacroAction::KeyDown { combo } => {
                                                                ui.label(
                                                                    RichText::new(t.step_press_down)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                if ui.button(combo.display()).clicked() {
                                                                    cap_req = Some(
                                                                        CaptureTarget::StepCombo(
                                                                            ridx, sidx,
                                                                        ),
                                                                    );
                                                                    child_hit = true;
                                                                }
                                                            }
                                                            MacroAction::KeyUp { combo } => {
                                                                ui.label(
                                                                    RichText::new(t.step_press_up)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                if ui.button(combo.display()).clicked() {
                                                                    cap_req = Some(
                                                                        CaptureTarget::StepCombo(
                                                                            ridx, sidx,
                                                                        ),
                                                                    );
                                                                    child_hit = true;
                                                                }
                                                            }
                                                            MacroAction::Mouse {
                                                                kind,
                                                                press_mode,
                                                                count,
                                                                wait_ms,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_mouse_label)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                let cb = egui::ComboBox::from_id_salt(
                                                                    format!("mkind_{}_{}", ridx, sidx),
                                                                )
                                                                .selected_text(kind.label())
                                                                .width(68.0)
                                                                .show_ui(ui, |ui| {
                                                                    for k in [
                                                                        MouseActionKind::Left,
                                                                        MouseActionKind::Right,
                                                                        MouseActionKind::Middle,
                                                                        MouseActionKind::ScrollUp,
                                                                        MouseActionKind::ScrollDown,
                                                                    ] {
                                                                        changed |= ui
                                                                            .selectable_value(
                                                                                kind,
                                                                                k,
                                                                                k.label(),
                                                                            )
                                                                            .changed();
                                                                    }
                                                                });
                                                                if cb.response.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if !kind.is_scroll()
                                                                    && press_mode_selector(
                                                                        ui,
                                                                        format!(
                                                                            "umpm_{}_{}",
                                                                            ridx, sidx
                                                                        ),
                                                                        press_mode,
                                                                        t,
                                                                        &mut changed,
                                                                    )
                                                                {
                                                                    child_hit = true;
                                                                }
                                                                let d1 = ui.add(
                                                                    egui::DragValue::new(count)
                                                                        .range(1..=1000)
                                                                        .suffix(t.step_times_suffix),
                                                                );
                                                                if d1.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                changed |= d1.changed();
                                                                ui.label(
                                                                    RichText::new(t.step_wait)
                                                                        .size(11.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let d2 = ui.add(
                                                                    egui::DragValue::new(wait_ms)
                                                                        .range(0..=10000)
                                                                        .suffix("ms"),
                                                                );
                                                                if d2.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if d2.changed() {
                                                                    changed = true;
                                                                    delay_recorded = Some(*wait_ms);
                                                                }
                                                            }
                                                            MacroAction::MouseClick {
                                                                button,
                                                                press_mode,
                                                                double,
                                                                wait_ms,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_mouse_label)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                for (b, l) in [
                                                                    (MouseButton::Left, t.step_mouse_left),
                                                                    (MouseButton::Right, t.step_mouse_right),
                                                                    (MouseButton::Middle, t.step_mouse_middle),
                                                                ] {
                                                                    let r1 = ui.selectable_value(
                                                                        button, b, l,
                                                                    );
                                                                    if r1.clicked() {
                                                                        child_hit = true;
                                                                    }
                                                                    changed |= r1.changed();
                                                                }
                                                                if press_mode_selector(
                                                                    ui,
                                                                    format!("mpm_{}_{}", ridx, sidx),
                                                                    press_mode,
                                                                    t,
                                                                    &mut changed,
                                                                ) {
                                                                    child_hit = true;
                                                                }
                                                                if *press_mode == PressMode::Tap {
                                                                    let ck = ui.checkbox(
                                                                        double, t.step_mouse_double,
                                                                    );
                                                                    if ck.clicked() {
                                                                        child_hit = true;
                                                                    }
                                                                    changed |= ck.changed();
                                                                }
                                                                ui.label(
                                                                    RichText::new(t.step_wait)
                                                                        .size(11.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let dw = ui.add(
                                                                    egui::DragValue::new(wait_ms)
                                                                        .range(0..=10000)
                                                                        .suffix("ms"),
                                                                );
                                                                if dw.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if dw.changed() {
                                                                    changed = true;
                                                                    delay_recorded = Some(*wait_ms);
                                                                }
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
                                                                ui.label(
                                                                    RichText::new(t.step_coord)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                if ui
                                                                    .small_button(
                                                                        if *use_window_coord {
                                                                            t.step_scope_window
                                                                        } else {
                                                                            t.step_scope_screen
                                                                        },
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    *use_window_coord =
                                                                        !*use_window_coord;
                                                                    changed = true;
                                                                    child_hit = true;
                                                                }
                                                                let (rx, ry) = if *use_window_coord {
                                                                    (
                                                                        ui.add(
                                                                            egui::DragValue::new(
                                                                                client_x,
                                                                            )
                                                                            .prefix("X:"),
                                                                        ),
                                                                        ui.add(
                                                                            egui::DragValue::new(
                                                                                client_y,
                                                                            )
                                                                            .prefix("Y:"),
                                                                        ),
                                                                    )
                                                                } else {
                                                                    (
                                                                        ui.add(
                                                                            egui::DragValue::new(x)
                                                                                .prefix("X:"),
                                                                        ),
                                                                        ui.add(
                                                                            egui::DragValue::new(y)
                                                                                .prefix("Y:"),
                                                                        ),
                                                                    )
                                                                };
                                                                if rx.hovered() || ry.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                changed |=
                                                                    rx.changed() || ry.changed();
                                                                let sm_btn = ui
                                                                    .small_button(
                                                                        if *smooth_ms > 0 {
                                                                            t.step_move_smooth
                                                                        } else {
                                                                            t.step_move_instant
                                                                        },
                                                                    )
                                                                    .on_hint_hover(show_hints, 
                                                                        t.step_move_smooth_hint,
                                                                    );
                                                                if sm_btn.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if sm_btn.clicked() {
                                                                    *smooth_ms = if *smooth_ms > 0 {
                                                                        0
                                                                    } else {
                                                                        120
                                                                    };
                                                                    changed = true;
                                                                    child_hit = true;
                                                                }
                                                                if *smooth_ms > 0 {
                                                                    let ds = ui.add(
                                                                        egui::DragValue::new(
                                                                            smooth_ms,
                                                                        )
                                                                        .range(10..=5000)
                                                                        .suffix("ms"),
                                                                    );
                                                                    if ds.hovered() {
                                                                        child_hit = true;
                                                                    }
                                                                    changed |= ds.changed();
                                                                }
                                                                ui.label(
                                                                    RichText::new(t.step_wait_label)
                                                                        .size(11.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let dd = ui.add(
                                                                    egui::DragValue::new(delay_ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if dd.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if dd.changed() {
                                                                    changed = true;
                                                                    delay_recorded =
                                                                        Some(*delay_ms);
                                                                }
                                                                if !target_exe.is_empty() {
                                                                    ui.label(
                                                                        RichText::new(
                                                                            target_exe.as_str(),
                                                                        )
                                                                        .size(11.0)
                                                                        .color(pal.dot_on),
                                                                    );
                                                                }
                                                                let drag_pt = crosshair_button(
                                                                    ui,
                                                                    20.0,
                                                                    pal.bg_card,
                                                                    pal.accent,
                                                                );
                                                                if drag_pt
                                                                    .is_pointer_button_down_on()
                                                                {
                                                                    start_step_drag =
                                                                        Some((ridx, sidx));
                                                                    child_hit = true;
                                                                }
                                                            }
                                                            MacroAction::MouseMoveRel {
                                                                dx,
                                                                dy,
                                                                smooth_ms,
                                                                delay_ms,
                                                                raw_delta,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(
                                                                        t.step_rel_move_label,
                                                                    )
                                                                    .size(12.0)
                                                                    .color(pal.accent),
                                                                )
                                                                .on_hint_hover(show_hints, 
                                                                    t.step_rel_move_hint,
                                                                );
                                                                let rx = ui
                                                                    .add(
                                                                        egui::DragValue::new(dx)
                                                                            .range(-5000..=5000)
                                                                            .prefix("X:")
                                                                            .suffix("px"),
                                                                    )
                                                                    .on_hint_hover(show_hints, 
                                                                        t.step_rel_move_hint,
                                                                    );
                                                                let ry = ui
                                                                    .add(
                                                                        egui::DragValue::new(dy)
                                                                            .range(-5000..=5000)
                                                                            .prefix("Y:")
                                                                            .suffix("px"),
                                                                    )
                                                                    .on_hint_hover(show_hints, 
                                                                        t.step_rel_move_hint,
                                                                    );
                                                                if rx.hovered() || ry.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                changed |=
                                                                    rx.changed() || ry.changed();
                                                                let sm_btn = ui
                                                                    .small_button(
                                                                        if *smooth_ms > 0 {
                                                                            t.step_move_smooth
                                                                        } else {
                                                                            t.step_move_instant
                                                                        },
                                                                    )
                                                                    .on_hint_hover(show_hints, 
                                                                        t.step_move_smooth_hint,
                                                                    );
                                                                if sm_btn.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if sm_btn.clicked() {
                                                                    *smooth_ms = if *smooth_ms > 0 {
                                                                        0
                                                                    } else {
                                                                        120
                                                                    };
                                                                    changed = true;
                                                                    child_hit = true;
                                                                }
                                                                if *smooth_ms > 0 {
                                                                    let ds = ui.add(
                                                                        egui::DragValue::new(
                                                                            smooth_ms,
                                                                        )
                                                                        .range(10..=5000)
                                                                        .suffix("ms"),
                                                                    );
                                                                    if ds.hovered() {
                                                                        child_hit = true;
                                                                    }
                                                                    changed |= ds.changed();
                                                                }
                                                                let raw_btn = ui
                                                                    .small_button(if *raw_delta {
                                                                        t.step_rel_raw
                                                                    } else {
                                                                        t.step_rel_pixel
                                                                    })
                                                                    .on_hint_hover(
                                                                        show_hints,
                                                                        t.step_rel_raw_hint,
                                                                    );
                                                                if raw_btn.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if raw_btn.clicked() {
                                                                    *raw_delta = !*raw_delta;
                                                                    changed = true;
                                                                    child_hit = true;
                                                                }
                                                                ui.label(
                                                                    RichText::new(t.step_wait_label)
                                                                        .size(11.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let dd = ui.add(
                                                                    egui::DragValue::new(delay_ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if dd.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if dd.changed() {
                                                                    changed = true;
                                                                    delay_recorded =
                                                                        Some(*delay_ms);
                                                                }
                                                            }
                                                            MacroAction::MouseScroll {
                                                                up,
                                                                count,
                                                                interval_ms,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_scroll_label)
                                                                        .size(12.0)
                                                                        .color(pal.accent),
                                                                );
                                                                let r1 = ui.selectable_value(
                                                                    up, true, t.step_scroll_up,
                                                                );
                                                                let r2 = ui.selectable_value(
                                                                    up, false, t.step_scroll_down,
                                                                );
                                                                if r1.clicked() || r2.clicked() {
                                                                    child_hit = true;
                                                                }
                                                                changed |=
                                                                    r1.changed() || r2.changed();
                                                                let dc = ui.add(
                                                                    egui::DragValue::new(count)
                                                                        .range(1..=1000)
                                                                        .suffix("次"),
                                                                );
                                                                if dc.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                changed |= dc.changed();
                                                                ui.label(
                                                                    RichText::new(t.step_wait_label)
                                                                        .size(11.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let di = ui.add(
                                                                    egui::DragValue::new(
                                                                        interval_ms,
                                                                    )
                                                                    .range(0..=5000)
                                                                    .suffix("ms"),
                                                                );
                                                                if di.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if di.changed() {
                                                                    changed = true;
                                                                    delay_recorded =
                                                                        Some(*interval_ms);
                                                                }
                                                            }
                                                            MacroAction::Delay { ms, max_ms } => {
                                                                ui.label(
                                                                    RichText::new(t.step_wait_label)
                                                                        .size(12.0)
                                                                        .color(pal.text_muted),
                                                                );
                                                                let mode_btn = ui
                                                                    .small_button(
                                                                        if max_ms.is_some() {
                                                                            t.step_wait_random
                                                                        } else {
                                                                            t.step_wait_fixed
                                                                        },
                                                                    )
                                                                    .on_hint_hover(show_hints, 
                                                                        t.step_wait_mode_hint,
                                                                    );
                                                                if mode_btn.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if mode_btn.clicked() {
                                                                    if max_ms.is_some() {
                                                                        *max_ms = None;
                                                                    } else {
                                                                        *max_ms = Some(
                                                                            (*ms)
                                                                                .saturating_add(50)
                                                                                .max(10),
                                                                        );
                                                                    }
                                                                    changed = true;
                                                                    child_hit = true;
                                                                }
                                                                let dm = ui.add(
                                                                    egui::DragValue::new(ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if dm.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                if dm.changed() {
                                                                    if let Some(max) = max_ms {
                                                                        if *max < *ms {
                                                                            *max = *ms;
                                                                        }
                                                                    }
                                                                    changed = true;
                                                                    delay_recorded = Some(*ms);
                                                                }
                                                                if let Some(max) = max_ms {
                                                                    ui.label(
                                                                        RichText::new("~")
                                                                            .size(12.0)
                                                                            .color(pal.text_muted),
                                                                    );
                                                                    let dmax = ui.add(
                                                                        egui::DragValue::new(max)
                                                                            .range(0..=60000)
                                                                            .suffix("ms"),
                                                                    );
                                                                    if dmax.hovered() {
                                                                        child_hit = true;
                                                                    }
                                                                    if dmax.changed() {
                                                                        if *max < *ms {
                                                                            *ms = *max;
                                                                        }
                                                                        changed = true;
                                                                    }
                                                                }
                                                            }
                                                            MacroAction::LoopStart {
                                                                mode,
                                                                value,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_loop_start)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                                let r1 = ui.selectable_value(
                                                                    mode,
                                                                    LoopMode::Count,
                                                                    t.step_count_label,
                                                                );
                                                                let r2 = ui.selectable_value(
                                                                    mode,
                                                                    LoopMode::DurationMs,
                                                                    t.step_time_label,
                                                                );
                                                                if r1.clicked() || r2.clicked() {
                                                                    child_hit = true;
                                                                }
                                                                changed |=
                                                                    r1.changed() || r2.changed();
                                                                let dv = match mode {
                                                                    LoopMode::Count => ui.add(
                                                                        egui::DragValue::new(value)
                                                                            .range(1..=100000)
                                                                            .suffix(" 次"),
                                                                    ),
                                                                    LoopMode::DurationMs => ui.add(
                                                                        egui::DragValue::new(value)
                                                                            .range(10..=3600000)
                                                                            .suffix(" ms"),
                                                                    ),
                                                                };
                                                                if dv.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                changed |= dv.changed();
                                                            }
                                                            MacroAction::LoopEnd => {
                                                                ui.label(
                                                                    RichText::new(t.step_loop_end)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                            }
                                                            MacroAction::Comment { text } => {
                                                                ui.label(
                                                                    RichText::new(t.step_comment_label)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                                let te = ui.add(
                                                                    egui::TextEdit::singleline(text)
                                                                        .desired_width(240.0)
                                                                        .hint_text(
                                                                            t.step_comment_hint,
                                                                        ),
                                                                );
                                                                if te.hovered() || te.has_focus() {
                                                                    child_hit = true;
                                                                }
                                                                changed |= te.changed();
                                                            }
                                                            MacroAction::OpenTarget {
                                                                target,
                                                                run_as_admin,
                                                                focus_window_only,
                                                                delay_ms,
                                                                ..
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_open_label)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                                let presets: [(&str, &str); 9] = [
                                                                    (t.preset_snip, "ms-screenclip:"),
                                                                    (t.preset_voice, "__VOICE_TYPING__"),
                                                                    ("PowerShell", "powershell.exe"),
                                                                    (t.preset_win_settings, "ms-settings:"),
                                                                    (t.preset_notepad, "notepad.exe"),
                                                                    (t.preset_calc, "calc.exe"),
                                                                    (t.preset_explorer, "explorer.exe"),
                                                                    (t.preset_taskmgr, "taskmgr.exe"),
                                                                    (t.preset_paint, "mspaint.exe"),
                                                                ];
                                                                let cur_p = presets
                                                                    .iter()
                                                                    .find(|(_, cmd)| cmd.eq_ignore_ascii_case(target.trim()))
                                                                    .map(|(lbl, _)| *lbl)
                                                                    .unwrap_or(t.preset_group_label);
                                                                let cb = egui::ComboBox::from_id_salt(format!(
                                                                    "open_pre_{}_{}",
                                                                    ridx, sidx
                                                                ))
                                                                .selected_text(cur_p)
                                                                .width(84.0)
                                                                .show_ui(ui, |ui| {
                                                                    for (lbl, cmd) in presets {
                                                                        if ui.selectable_label(target.eq_ignore_ascii_case(cmd), lbl).clicked() {
                                                                            *target = cmd.to_string();
                                                                            changed = true;
                                                                        }
                                                                    }
                                                                });
                                                                if cb.response.hovered() || cb.response.clicked() {
                                                                    child_hit = true;
                                                                }
                                                                if ui.small_button("📁").on_hint_hover(show_hints, t.step_open_pick_tip).clicked() {
                                                                    child_hit = true;
                                                                    if let Some(p) = rfd::FileDialog::new().pick_file() {
                                                                        *target = p.display().to_string();
                                                                        changed = true;
                                                                    }
                                                                }
                                                                let te = ui.add(
                                                                    egui::TextEdit::singleline(target)
                                                                        .desired_width(135.0)
                                                                        .hint_text(t.step_open_hint),
                                                                );
                                                                let fc = ui
                                                                    .checkbox(focus_window_only, RichText::new(t.step_open_focus).size(11.0))
                                                                    .on_hint_hover(show_hints, t.step_open_focus_tip);
                                                                let ad = ui
                                                                    .checkbox(run_as_admin, RichText::new(t.step_open_admin).size(11.0))
                                                                    .on_hint_hover(show_hints, t.step_open_admin_tip);
                                                                ui.label(RichText::new(t.step_open_wait).size(11.0).color(pal.text_muted));
                                                                let dv = ui.add(
                                                                    egui::DragValue::new(delay_ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if te.hovered() || te.has_focus() || fc.hovered() || ad.hovered() || dv.hovered() || dv.dragged() {
                                                                    child_hit = true;
                                                                }
                                                                if dv.changed() || fc.changed() || ad.changed() {
                                                                    changed = true;
                                                                }
                                                                changed |= te.changed();
                                                            }
                                                            MacroAction::SendText {
                                                                text,
                                                                paste_mode,
                                                                delay_ms,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_text_label)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                                let mode_lbl = if *paste_mode { t.step_text_paste } else { t.step_text_type };
                                                                if ui
                                                                    .small_button(mode_lbl)
                                                                    .on_hint_hover(show_hints, t.step_text_mode_hint)
                                                                    .clicked()
                                                                {
                                                                    *paste_mode = !*paste_mode;
                                                                    child_hit = true;
                                                                    changed = true;
                                                                }
                                                                let te = ui.add(
                                                                    egui::TextEdit::singleline(text)
                                                                        .desired_width(210.0)
                                                                        .hint_text(t.step_text_hint),
                                                                );
                                                                ui.label(RichText::new(t.step_open_wait).size(11.0).color(pal.text_muted));
                                                                let dv = ui.add(
                                                                    egui::DragValue::new(delay_ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if te.hovered() || te.has_focus() || dv.hovered() || dv.dragged() {
                                                                    child_hit = true;
                                                                }
                                                                if dv.changed() {
                                                                    changed = true;
                                                                }
                                                                changed |= te.changed();
                                                            }
                                                            MacroAction::SwitchIme {
                                                                lang_id,
                                                                profile_id,
                                                                ime_mode,
                                                                delay_ms,
                                                            } => {
                                                                ui.label(
                                                                    RichText::new(t.step_ime_label)
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(pal.accent),
                                                                );
                                                                let installed = engine::list_installed_ime_profiles();
                                                                let cur_lang_lbl = if *lang_id == 0 && profile_id.is_empty() {
                                                                    t.step_ime_lang_keep.to_string()
                                                                } else if !profile_id.is_empty() {
                                                                    installed
                                                                        .iter()
                                                                        .find(|p| p.profile_id == *profile_id)
                                                                        .map(|p| p.label.clone())
                                                                        .unwrap_or_else(|| engine::ime_lang_label(*lang_id))
                                                                } else {
                                                                    installed
                                                                        .iter()
                                                                        .find(|p| p.lang_id == *lang_id)
                                                                        .map(|p| p.label.clone())
                                                                        .unwrap_or_else(|| engine::ime_lang_label(*lang_id))
                                                                };
                                                                let cb_resp = egui::ComboBox::from_id_salt(("ime_lang", ridx, sidx))
                                                                    .selected_text(RichText::new(cur_lang_lbl).size(11.5))
                                                                    .width(170.0)
                                                                    .show_ui(ui, |ui| {
                                                                        if ui.selectable_label(*lang_id == 0 && profile_id.is_empty(), t.step_ime_lang_keep).clicked() {
                                                                            *lang_id = 0;
                                                                            profile_id.clear();
                                                                            changed = true;
                                                                        }
                                                                        for prof in &installed {
                                                                            let sel = if !profile_id.is_empty() {
                                                                                *profile_id == prof.profile_id
                                                                            } else {
                                                                                *lang_id == prof.lang_id
                                                                            };
                                                                            if ui.selectable_label(sel, &prof.label).clicked() {
                                                                                *lang_id = prof.lang_id;
                                                                                *profile_id = prof.profile_id.clone();
                                                                                changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                if cb_resp.response.hovered() {
                                                                    child_hit = true;
                                                                }
                                                                let mode_lbl = match ime_mode {
                                                                    ImeMode::Keep => t.step_ime_mode_keep,
                                                                    ImeMode::English => t.step_ime_mode_en,
                                                                    ImeMode::Native => t.step_ime_mode_native,
                                                                };
                                                                if ui.small_button(mode_lbl).clicked() {
                                                                    *ime_mode = match ime_mode {
                                                                        ImeMode::Keep => ImeMode::English,
                                                                        ImeMode::English => ImeMode::Native,
                                                                        ImeMode::Native => ImeMode::Keep,
                                                                    };
                                                                    child_hit = true;
                                                                    changed = true;
                                                                }
                                                                ui.label(RichText::new(t.step_open_wait).size(11.0).color(pal.text_muted));
                                                                let dv = ui.add(
                                                                    egui::DragValue::new(delay_ms)
                                                                        .range(0..=60000)
                                                                        .suffix("ms"),
                                                                );
                                                                if dv.hovered() || dv.dragged() {
                                                                    child_hit = true;
                                                                }
                                                                if dv.changed() {
                                                                    changed = true;
                                                                }
                                                            }
                                                        }

                                                        if !step_comment.is_empty() && !is_comment {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "💬 {}",
                                                                    step_comment
                                                                ))
                                                                .size(11.0)
                                                                .color(pal.text_muted),
                                                            );
                                                        }

                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if red_delete_button(ui, "✕", &pal)
                                                                    .clicked()
                                                                {
                                                                    rm_step = Some(sidx);
                                                                    child_hit = true;
                                                                }
                                                                if ui
                                                                    .small_button(t.btn_dup)
                                                                    .clicked()
                                                                {
                                                                    dup_step = Some(sidx);
                                                                    child_hit = true;
                                                                }
                                                                if !is_enabled {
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
                                            let st_now_hov =
                                                ui.rect_contains_pointer(step_frame.response.rect);
                                            if st_now_hov != st_was_hov {
                                                ui.ctx().data_mut(|d| {
                                                    d.insert_temp(st_hov_id, st_now_hov)
                                                });
                                                ui.ctx().request_repaint();
                                            }
                                        })
                                        .response;

                                    step_rects.push((sidx, resp.rect));
                                    step_child_hit.push(child_hit);
                                    if self.scroll_to_item == Some((ListTarget::Steps, sidx)) {
                                        resp.scroll_to_me(Some(egui::Align::Center));
                                        self.scroll_to_item = None;
                                    }
                                    if self.settings.highlight_new_item {
                                        if let Some((ListTarget::Steps, fi, ts)) = self.flash_item {
                                            if fi == sidx {
                                                paint_new_item_glow(
                                                    ui,
                                                    resp.rect,
                                                    ts.elapsed().as_secs_f32(),
                                                    &pal,
                                                );
                                            }
                                        }
                                    }

                                    if matches!(r.steps[sidx].action, MacroAction::LoopStart { .. })
                                    {
                                        loop_depth += 1;
                                    }

                                    visual_s += 1;
                                    ui.add_space(4.0);
                                }
                                if self.step_drag_src.is_some()
                                    && self.drag_hover_idx == Some(visual_s)
                                {
                                    let _ = draw_drop_slot_placeholder(
                                        ui,
                                        ("step_slot", visual_s),
                                        32.0,
                                        &pal,
                                    );
                                }
                                if step_len > 0 && self.step_drag_src.is_some() {
                                    let measured =
                                        (ui.cursor().top() - step_top_y) / (step_len as f32);
                                    if measured > 15.0 && measured < 120.0 {
                                        self.drag_measured_pitch = measured;
                                    }
                                }
                            });

                        self.step_scroll_y = scroll_out.state.offset.y;
                        let scroll_rect = scroll_out.inner_rect;
                        if self.step_drag_src.is_some() {
                            if let Some(p) = pointer_pos {
                                let edge = 36.0;
                                if p.y < scroll_rect.top() + edge && p.y >= scroll_rect.top() - 40.0
                                {
                                    self.step_scroll_y = (self.step_scroll_y - 9.0).max(0.0);
                                    ui.ctx().request_repaint();
                                } else if p.y > scroll_rect.bottom() - edge
                                    && p.y <= scroll_rect.bottom() + 40.0
                                {
                                    let max_y =
                                        (scroll_out.content_size.y - scroll_rect.height()).max(0.0);
                                    self.step_scroll_y = (self.step_scroll_y + 9.0).min(max_y);
                                    ui.ctx().request_repaint();
                                }
                            }
                        }

                        // Unified full-row Single/Ctrl/Shift/Right-click & Clipped Marquee (#2, #3, #7, #10)
                        if let Some(clicked_si) = self.handle_list_pointer_interaction(
                            ui,
                            ListTarget::Steps,
                            scroll_out.id,
                            scroll_rect,
                            &step_rects,
                            &step_child_hit,
                            self.step_drag_src.is_some(),
                        ) {
                            self.inspected_step_idx = Some(clicked_si);
                            if let Some(ref tl) = timeline {
                                if let Some(ms) = tl.start_ms_for_step(clicked_si) {
                                    self.preview_playing = false;
                                    self.preview_pos_ms = ms;
                                }
                            }
                        }

                        // Floating full-row context menu for Steps
                        let target_si = self.sel_steps.cursor;
                        let step_en = target_si
                            .and_then(|i| self.profile.rules[ridx].steps.get(i))
                            .map(|s| s.enabled)
                            .unwrap_or(true);
                        let step_is_cmt = target_si
                            .and_then(|i| self.profile.rules[ridx].steps.get(i))
                            .map(|s| matches!(s.action, MacroAction::Comment { .. }))
                            .unwrap_or(false);
                        let has_sc = !self.step_clipboard.is_empty();
                        self.render_floating_context_menu(
                            ui.ctx(),
                            ListTarget::Steps,
                            |ui, close| {
                                if ui
                                    .button(if step_en { t.ctx_disable_sel } else { t.ctx_enable_sel })
                                    .clicked()
                                {
                                    ctx_step_toggle = true;
                                    *close = true;
                                }
                                if !step_is_cmt {
                                    if let Some(si) = target_si {
                                        if ui.button("💬 編輯步驟留言").clicked() {
                                            edit_comment_req = Some(si);
                                            *close = true;
                                        }
                                    }
                                }
                                if ui.button(t.ctx_cut).clicked() {
                                    ctx_step_cut = true;
                                    *close = true;
                                }
                                if ui.button(t.ctx_copy).clicked() {
                                    ctx_step_copy = true;
                                    *close = true;
                                }
                                if has_sc && ui.button(t.ctx_paste).clicked() {
                                    ctx_step_paste = true;
                                    *close = true;
                                }
                                if ui.button(t.editor_match_game_keys).clicked() {
                                    ctx_step_convert = true;
                                    *close = true;
                                }
                                ui.separator();
                                if ui
                                    .button(RichText::new(t.ctx_delete_sel).color(pal.danger))
                                    .clicked()
                                {
                                    ctx_step_del_sel = true;
                                    *close = true;
                                }
                            },
                        );

                        // Preview Panel with interactive Playback Bar (#9!)
                        if let Some(ref tl) = timeline {
                            ui.add_space(4.0);
                            let target_step = self
                                .inspected_step_idx
                                .or_else(|| self.sel_steps.cursor)
                                .or_else(|| self.sel_steps.items.iter().copied().min());
                            let pres = draw_step_preview_bottom(
                                ui,
                                &self.profile.rules[ridx].steps,
                                &bindings_clone,
                                target_step,
                                &mut self.settings.show_preview_mouse,
                                self.settings.preview_detailed,
                                &mut self.preview_playing,
                                &mut self.preview_pos_ms,
                                &mut self.preview_speed,
                                tl,
                                t,
                                &pal,
                            );
                            if pres.mouse_toggled {
                                config::save_settings(&self.settings);
                            }
                            if let Some(sc_si) = pres.scrubbed_step {
                                self.inspected_step_idx = Some(sc_si);
                                self.sel_steps.select_only(sc_si);
                            }
                        }

                        // Bottom-right Single-Cycle Total Duration (#27)
                        let (lo_ms, hi_ms) =
                            engine::compute_rule_duration_range_ms(&self.profile.rules[ridx].steps);
                        let dur_txt = if self.settings.cycle_duration_show_range && lo_ms != hi_ms {
                            format!(
                                "{} ~ {}",
                                engine::format_duration_ms(lo_ms),
                                engine::format_duration_ms(hi_ms)
                            )
                        } else {
                            engine::format_duration_ms(lo_ms.saturating_add(hi_ms) / 2)
                        };
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            if !self.sel_steps.is_empty() {
                                ui.label(
                                    RichText::new(format!("已選 {} 步", self.sel_steps.len()))
                                        .size(11.0)
                                        .color(pal.accent),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("{}{}", t.editor_cycle_time, dur_txt))
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    );
                                },
                            );
                        });

                        if let Some(d_ms) = delay_recorded {
                            self.record_input_delay(d_ms);
                        }
                        if let Some(si) = edit_comment_req {
                            self.step_comment_target = Some((ridx, si));
                            self.step_comment_draft =
                                self.profile.rules[ridx].steps[si].comment.clone();
                        }
                        if ctx_step_toggle {
                            self.push_undo_snapshot();
                            for si in self.sel_steps.sorted_indices() {
                                if let Some(st) = self.profile.rules[ridx].steps.get_mut(si) {
                                    st.enabled = !st.enabled;
                                }
                            }
                            changed = true;
                        }
                        if ctx_step_cut || ctx_step_copy {
                            let idxs = self.sel_steps.sorted_indices();
                            self.step_clipboard = idxs
                                .iter()
                                .filter_map(|&i| self.profile.rules[ridx].steps.get(i).cloned())
                                .collect();
                            if ctx_step_cut {
                                self.push_undo_snapshot();
                                for si in idxs.into_iter().rev() {
                                    if si < self.profile.rules[ridx].steps.len() {
                                        self.profile.rules[ridx].steps.remove(si);
                                    }
                                }
                                self.sel_steps.clear();
                                self.inspected_step_idx = None;
                                changed = true;
                                toast_msg =
                                    Some(format!("已剪下 {} 個步驟", self.step_clipboard.len()));
                            } else {
                                toast_msg =
                                    Some(format!("已複製 {} 個步驟", self.step_clipboard.len()));
                            }
                        }
                        if ctx_step_paste && !self.step_clipboard.is_empty() {
                            self.push_undo_snapshot();
                            let ins = insert_index_for(
                                &self.sel_steps.items,
                                self.sel_steps.cursor,
                                self.profile.rules[ridx].steps.len(),
                            );
                            for (off, st) in self.step_clipboard.iter().cloned().enumerate() {
                                self.profile.rules[ridx].steps.insert(ins + off, st);
                            }
                            self.sel_steps.select_only(ins);
                            self.inspected_step_idx = Some(ins);
                            self.trigger_item_highlight(ListTarget::Steps, ins);
                            changed = true;
                            toast_msg =
                                Some(format!("已貼上 {} 個步驟", self.step_clipboard.len()));
                        }
                        if ctx_step_convert {
                            self.push_undo_snapshot();
                            let targets = self.sel_steps.sorted_indices();
                            let (to_game, to_raw) = toggle_steps_game_keybinds(
                                &mut self.profile.rules[ridx].steps,
                                &targets,
                                &bindings_clone,
                            );
                            if to_game > 0 {
                                changed = true;
                                toast_msg = Some(format!("已將 {} 步轉為遊戲按鍵", to_game));
                            } else if to_raw > 0 {
                                changed = true;
                                toast_msg = Some(format!("已將 {} 步轉為一般按鍵", to_raw));
                            }
                        }
                        if ctx_step_del_sel {
                            self.push_undo_snapshot();
                            for si in self.sel_steps.sorted_indices().into_iter().rev() {
                                if si < self.profile.rules[ridx].steps.len() {
                                    self.profile.rules[ridx].steps.remove(si);
                                }
                            }
                            self.sel_steps.clear();
                            self.inspected_step_idx = None;
                            changed = true;
                        }

                        if ui.input(|i| i.pointer.any_released()) {
                            if let (Some(src), Some(slot)) = (self.step_drag_src, self.drag_hover_idx)
                            {
                                move_step = Some((src, slot));
                            }
                            self.step_drag_src = None;
                            self.drag_hover_idx = None;
                            self.drag_ghost_label.clear();
                        }
                        if let Some((from, slot)) = move_step {
                            self.push_undo_snapshot();
                            if apply_visual_reorder(&mut self.profile.rules[ridx].steps, from, slot)
                                .is_some()
                            {
                                self.sel_steps.clear();
                                changed = true;
                            }
                        }
                        if let Some(d) = dup_step {
                            self.push_undo_snapshot();
                            let copy = self.profile.rules[ridx].steps[d].clone();
                            self.profile.rules[ridx].steps.insert(d + 1, copy);
                            self.sel_steps.select_only(d + 1);
                            self.trigger_item_highlight(ListTarget::Steps, d + 1);
                            changed = true;
                        }
                        if let Some(rm) = rm_step {
                            self.push_undo_snapshot();
                            self.profile.rules[ridx].steps.remove(rm);
                            self.inspected_step_idx = None;
                            self.sel_steps.clear();
                            changed = true;
                        }
                        if let Some((ri, si)) = start_step_drag {
                            self.start_drag(DragMode::MacroStepPos(ri, si));
                        }

                        if dup_rule {
                            self.push_undo_snapshot();
                            let mut copy = self.profile.rules[ridx].clone();
                            copy.id = format!("rule_{}", self.profile.rules.len() + 1);
                            copy.name = format!("{} 複製", copy.name);
                            let ins = (ridx + 1).min(self.profile.rules.len());
                            self.profile.rules.insert(ins, copy);
                            self.selected_rule_idx = ins;
                            self.sel_rule_items.select_only(ins);
                            self.trigger_item_highlight(ListTarget::RuleList, ins);
                            changed = true;
                        }
                        if del_rule {
                            self.push_undo_snapshot();
                            self.profile.rules.remove(ridx);
                            self.selected_rule_idx = self
                                .selected_rule_idx
                                .min(self.profile.rules.len().saturating_sub(1));
                            self.inspected_step_idx = None;
                            self.sel_steps.clear();
                            changed = true;
                        }
                        if let Some(req) = cap_req {
                            self.begin_capture(req);
                        }
                        if let Some(msg) = toast_msg {
                            self.toast(msg);
                        }
                    });
                },
            );
        });

        if changed {
            self.sync_and_save();
        }
    }
}

/// Renders Tap / Down / Up timing fields; returns true if any inner control was interacted with.
#[allow(clippy::too_many_arguments)]
fn render_tap_down_up_fields(
    ui: &mut egui::Ui,
    id: String,
    is_scroll: bool,
    press_mode: PressMode,
    repeat_mode: &mut TapRepeatMode,
    count: &mut u32,
    hold_ms: &mut u64,
    release_ms: &mut u64,
    pal: &crate::theme::Palette,
    t: &'static crate::i18n::Strings,
    changed: &mut bool,
    delay_recorded: &mut Option<u64>,
) -> bool {
    let mut hit = false;
    if is_scroll {
        let r1 = ui.add(
            egui::DragValue::new(count)
                .range(1..=1000)
                .suffix(t.step_times_suffix),
        );
        hit |= r1.hovered();
        *changed |= r1.changed();
        ui.label(RichText::new(t.step_wait).size(11.0).color(pal.text_muted));
        let r2 = ui.add(
            egui::DragValue::new(release_ms)
                .range(0..=10000)
                .suffix("ms"),
        );
        hit |= r2.hovered();
        if r2.changed() {
            *changed = true;
            *delay_recorded = Some(*release_ms);
        }
        return hit;
    }

    match press_mode {
        PressMode::Tap => {
            ui.label(RichText::new(t.step_hold).size(11.0).color(pal.text_muted));
            let r1 = ui.add(egui::DragValue::new(hold_ms).range(0..=10000).suffix("ms"));
            hit |= r1.hovered();
            if r1.changed() {
                *changed = true;
                *delay_recorded = Some(*hold_ms);
            }
            ui.label(RichText::new(t.step_wait).size(11.0).color(pal.text_muted));
            let r2 = ui.add(
                egui::DragValue::new(release_ms)
                    .range(0..=10000)
                    .suffix("ms"),
            );
            hit |= r2.hovered();
            if r2.changed() {
                *changed = true;
                *delay_recorded = Some(*release_ms);
            }
            let rm_lbl = match repeat_mode {
                TapRepeatMode::Count => t.step_repeat_count,
                TapRepeatMode::DurationMs => t.step_repeat_time,
            };
            let cb = egui::ComboBox::from_id_salt(id)
                .selected_text(RichText::new(rm_lbl).size(11.5))
                .width(56.0)
                .show_ui(ui, |ui| {
                    *changed |= ui
                        .selectable_value(repeat_mode, TapRepeatMode::Count, t.step_repeat_count)
                        .changed();
                    *changed |= ui
                        .selectable_value(
                            repeat_mode,
                            TapRepeatMode::DurationMs,
                            t.step_repeat_time,
                        )
                        .changed();
                });
            hit |= cb.response.hovered();
            let r3 = match repeat_mode {
                TapRepeatMode::Count => ui.add(
                    egui::DragValue::new(count)
                        .range(1..=10000)
                        .suffix(t.step_times_suffix),
                ),
                TapRepeatMode::DurationMs => {
                    ui.add(egui::DragValue::new(count).range(1..=3600000).suffix("ms"))
                }
            };
            hit |= r3.hovered();
            *changed |= r3.changed();
        }
        PressMode::Down => {
            ui.label(RichText::new(t.step_wait).size(11.0).color(pal.text_muted));
            let r1 = ui.add(egui::DragValue::new(hold_ms).range(0..=10000).suffix("ms"));
            hit |= r1.hovered();
            if r1.changed() {
                *changed = true;
                *delay_recorded = Some(*hold_ms);
            }
        }
        PressMode::Up => {
            ui.label(RichText::new(t.step_wait).size(11.0).color(pal.text_muted));
            let r1 = ui.add(
                egui::DragValue::new(release_ms)
                    .range(0..=10000)
                    .suffix("ms"),
            );
            hit |= r1.hovered();
            if r1.changed() {
                *changed = true;
                *delay_recorded = Some(*release_ms);
            }
        }
    }
    hit
}
