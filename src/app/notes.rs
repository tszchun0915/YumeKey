use super::YumeKeyApp;
use crate::config::{self, NoteImage, NoteImageAlign};
use crate::engine;
use crate::theme::{compact_text_option, red_delete_button};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::path::Path;

impl YumeKeyApp {
    /// Load (or fetch cached) texture for a NoteImage stored in notes_assets or absolute path.
    fn get_note_texture(
        &mut self,
        ctx: &egui::Context,
        rel_or_abs: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(tex) = self.note_textures.get(rel_or_abs) {
            return Some(tex.clone());
        }
        let p = Path::new(rel_or_abs);
        let full = if p.is_absolute() && p.exists() {
            p.to_path_buf()
        } else {
            config::notes_assets_dir().join(rel_or_abs)
        };
        let bytes = std::fs::read(&full).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
        let tex = ctx.load_texture(
            format!("note_img_{}", rel_or_abs),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        self.note_textures
            .insert(rel_or_abs.to_string(), tex.clone());
        Some(tex)
    }

    /// Per-profile Notes tab (#5, #12): custom title, font size, bold toggle,
    /// right-click Cut/Copy/Paste/Select-All, plus Word-like movable/resizable images.
    pub(super) fn ui_notes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;

        // Top toolbar: Custom Title + Font Size + Bold + Insert Image + Save (#5)
        pal.card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // Editable custom note title (#5)
                let hint = format!("{} {}", self.profile.name, t.notes_title_suffix);
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.profile.profile_notes.title)
                            .desired_width(150.0)
                            .hint_text(hint),
                    )
                    .changed();

                ui.separator();

                // Font size controls (A- / DragValue / A+) (#5)
                if ui.small_button("A-").clicked() {
                    self.profile.profile_notes.font_size =
                        (self.profile.profile_notes.font_size - 1.0).clamp(10.0, 36.0);
                    changed = true;
                }
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut self.profile.profile_notes.font_size)
                            .range(10.0..=36.0)
                            .speed(0.5)
                            .fixed_decimals(0)
                            .suffix("px"),
                    )
                    .changed();
                if ui.small_button("A+").clicked() {
                    self.profile.profile_notes.font_size =
                        (self.profile.profile_notes.font_size + 1.0).clamp(10.0, 36.0);
                    changed = true;
                }

                // Bold toggle button (B) (#5)
                let is_bold = self.profile.profile_notes.bold;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("B")
                                .size(13.0)
                                .strong()
                                .color(if is_bold { pal.accent_fg() } else { pal.text_main }),
                        )
                        .fill(if is_bold { pal.accent } else { pal.bg_row })
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(5.0))
                        .min_size(Vec2::new(26.0, 22.0)),
                    )
                    .clicked()
                {
                    self.profile.profile_notes.bold = !is_bold;
                    changed = true;
                }

                self.hint_icon(
                    ui,
                    "可自訂備註名稱、調整字體大小與粗體；編輯區支援右鍵剪下/複製/貼上/全選，以及插入圖片左/右繞文或自由拖放縮放",
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(format!("💾 {}", t.btn_save)).clicked() {
                        self.sync_and_save();
                        self.toast(t.btn_save);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t.notes_insert_image)
                                    .size(12.0)
                                    .color(pal.accent_fg()),
                            )
                            .fill(pal.accent)
                            .rounding(Rounding::same(5.0))
                            .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        if let Some(src_path) = rfd::FileDialog::new()
                            .add_filter("圖片檔案", &["png", "jpg", "jpeg", "webp", "bmp"])
                            .pick_file()
                        {
                            if let Ok(bytes) = std::fs::read(&src_path) {
                                let (w, h) = image::load_from_memory(&bytes)
                                    .map(|im| {
                                        let iw = im.width().max(1) as f32;
                                        let ih = im.height().max(1) as f32;
                                        let target_w = iw.min(260.0).max(120.0);
                                        let target_h = (ih * (target_w / iw)).clamp(80.0, 320.0);
                                        (target_w, target_h)
                                    })
                                    .unwrap_or((240.0, 160.0));

                                let assets_dir = config::notes_assets_dir();
                                let _ = std::fs::create_dir_all(&assets_dir);
                                let ext = src_path
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or("png");
                                let ts = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_millis())
                                    .unwrap_or(0);
                                let fname = format!(
                                    "img_{}_{}.{}",
                                    ts,
                                    self.profile.profile_notes.images.len(),
                                    ext
                                );
                                let dst = assets_dir.join(&fname);
                                if std::fs::write(&dst, &bytes).is_ok() {
                                    self.push_undo_snapshot();
                                    self.profile.profile_notes.images.push(NoteImage {
                                        path: fname,
                                        x: 24.0
                                            + (self.profile.profile_notes.images.len() as f32)
                                                * 18.0,
                                        y: 24.0
                                            + (self.profile.profile_notes.images.len() as f32)
                                                * 18.0,
                                        width: w,
                                        height: h,
                                        align: NoteImageAlign::Right,
                                    });
                                    changed = true;
                                    self.toast("已插入圖片");
                                }
                            }
                        }
                    }

                    if !self.profile.profile_notes.images.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "圖片: {} 張",
                                self.profile.profile_notes.images.len()
                            ))
                            .size(11.5)
                            .color(pal.text_muted),
                        );
                    }
                });
            });
        });

        ui.add_space(6.0);

        // Main scrollable document canvas
        let avail_h = ui.available_height().max(200.0);
        pal.card().show(ui, |ui| {
            ui.set_min_height(avail_h - 22.0);
            egui::ScrollArea::vertical()
                .id_salt("scroll_profile_notes")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let canvas_origin = ui.cursor().min;

                    let paths: Vec<String> = self
                        .profile
                        .profile_notes
                        .images
                        .iter()
                        .map(|im| im.path.clone())
                        .collect();
                    let textures: Vec<Option<egui::TextureHandle>> = paths
                        .iter()
                        .map(|p| self.get_note_texture(ctx, p))
                        .collect();

                    let mut remove_idx: Option<usize> = None;

                    let left_indices: Vec<usize> = self
                        .profile
                        .profile_notes
                        .images
                        .iter()
                        .enumerate()
                        .filter(|(_, im)| im.align == NoteImageAlign::Left)
                        .map(|(i, _)| i)
                        .collect();
                    let right_indices: Vec<usize> = self
                        .profile
                        .profile_notes
                        .images
                        .iter()
                        .enumerate()
                        .filter(|(_, im)| im.align == NoteImageAlign::Right)
                        .map(|(i, _)| i)
                        .collect();
                    let free_indices: Vec<usize> = self
                        .profile
                        .profile_notes
                        .images
                        .iter()
                        .enumerate()
                        .filter(|(_, im)| im.align == NoteImageAlign::Free)
                        .map(|(i, _)| i)
                        .collect();

                    let total_w = ui.available_width();
                    let left_col_w = if left_indices.is_empty() {
                        0.0
                    } else {
                        left_indices
                            .iter()
                            .map(|&i| self.profile.profile_notes.images[i].width + 14.0)
                            .fold(0.0_f32, f32::max)
                            .min(total_w * 0.45)
                    };
                    let right_col_w = if right_indices.is_empty() {
                        0.0
                    } else {
                        right_indices
                            .iter()
                            .map(|&i| self.profile.profile_notes.images[i].width + 14.0)
                            .fold(0.0_f32, f32::max)
                            .min(total_w * 0.45)
                    };
                    let gap = (if left_col_w > 0.0 { 10.0 } else { 0.0 })
                        + (if right_col_w > 0.0 { 10.0 } else { 0.0 });
                    let text_w = (total_w - left_col_w - right_col_w - gap).max(160.0);

                    let note_font = FontId::new(
                        self.profile.profile_notes.font_size.clamp(10.0, 36.0),
                        if self.profile.profile_notes.bold {
                            FontFamily::Name("bold".into())
                        } else {
                            FontFamily::Proportional
                        },
                    );

                    ui.horizontal_top(|ui| {
                        if !left_indices.is_empty() {
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_col_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    for &idx in &left_indices {
                                        draw_wrapped_note_image(
                                            ui,
                                            idx,
                                            &mut self.profile.profile_notes.images[idx],
                                            textures[idx].as_ref(),
                                            &pal,
                                            &mut changed,
                                            &mut remove_idx,
                                        );
                                        ui.add_space(8.0);
                                    }
                                },
                            );
                            ui.add_space(8.0);
                        }

                        // Multiline Note Editor with custom size, real Bold font & Right-Click Cut/Copy/Paste/SelectAll (#5)
                        ui.allocate_ui_with_layout(
                            Vec2::new(text_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let te_id = ui.make_persistent_id("profile_notes_multiline");
                                let mut out = egui::TextEdit::multiline(
                                    &mut self.profile.profile_notes.text,
                                )
                                .id(te_id)
                                .font(note_font)
                                .desired_width(text_w)
                                .desired_rows(22)
                                .frame(false)
                                .hint_text("在此輸入設定檔備註、操作心得、連招筆記...\n支援右鍵剪下/複製/貼上/全選，以及插入圖片左/右繞文與自由拖曳縮放。")
                                .show(ui);

                                if out.response.changed() {
                                    changed = true;
                                }

                                // Remember last cursor range so right-click menu still knows selection
                                if let Some(cr) = out.cursor_range {
                                    self.note_last_cursor = Some((cr.primary.ccursor.index, cr.secondary.ccursor.index));
                                }

                                let mut do_cut = false;
                                let mut do_copy = false;
                                let mut do_paste = false;
                                let mut do_sel_all = false;
                                out.response.context_menu(|ui| {
                                    if ui.button("✂ 剪下 (Ctrl+X)").clicked() {
                                        do_cut = true;
                                        ui.close_menu();
                                    }
                                    if ui.button("📋 複製 (Ctrl+C)").clicked() {
                                        do_copy = true;
                                        ui.close_menu();
                                    }
                                    if ui.button("📥 貼上 (Ctrl+V)").clicked() {
                                        do_paste = true;
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("全選 (Ctrl+A)").clicked() {
                                        do_sel_all = true;
                                        ui.close_menu();
                                    }
                                });

                                let (c0, c1) = self.note_last_cursor.unwrap_or((
                                    self.profile.profile_notes.text.chars().count(),
                                    self.profile.profile_notes.text.chars().count(),
                                ));
                                let lo = c0.min(c1);
                                let hi = c0.max(c1);

                                if do_copy || do_cut {
                                    let text = &self.profile.profile_notes.text;
                                    let (b0, b1) = if lo < hi {
                                        (char_to_byte(text, lo), char_to_byte(text, hi))
                                    } else {
                                        (0, text.len())
                                    };
                                    let slice = &text[b0..b1];
                                    if !slice.is_empty() {
                                        engine::clipboard_set_text(slice);
                                        if do_cut {
                                            self.profile.profile_notes.text.replace_range(b0..b1, "");
                                            let new_c = egui::text::CCursor::new(if lo < hi { lo } else { 0 });
                                            out.state.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::one(new_c),
                                            ));
                                            out.state.clone().store(ctx, te_id);
                                            changed = true;
                                        }
                                    }
                                } else if do_paste {
                                    if let Some(clip) = engine::clipboard_get_text() {
                                        let text = &mut self.profile.profile_notes.text;
                                        let b0 = char_to_byte(text, lo);
                                        let b1 = char_to_byte(text, hi);
                                        text.replace_range(b0..b1, &clip);
                                        let new_pos = lo + clip.chars().count();
                                        let new_c = egui::text::CCursor::new(new_pos);
                                        out.state.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(new_c),
                                        ));
                                        out.state.clone().store(ctx, te_id);
                                        changed = true;
                                    }
                                } else if do_sel_all {
                                    let end = self.profile.profile_notes.text.chars().count();
                                    out.state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::two(
                                            egui::text::CCursor::new(0),
                                            egui::text::CCursor::new(end),
                                        ),
                                    ));
                                    out.state.store(ctx, te_id);
                                    out.response.request_focus();
                                }
                            },
                        );

                        if !right_indices.is_empty() {
                            ui.add_space(8.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_col_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    for &idx in &right_indices {
                                        draw_wrapped_note_image(
                                            ui,
                                            idx,
                                            &mut self.profile.profile_notes.images[idx],
                                            textures[idx].as_ref(),
                                            &pal,
                                            &mut changed,
                                            &mut remove_idx,
                                        );
                                        ui.add_space(8.0);
                                    }
                                },
                            );
                        }
                    });

                    // Free-floating draggable & resizable images
                    for &idx in &free_indices {
                        let im = &mut self.profile.profile_notes.images[idx];
                        let pos = canvas_origin + Vec2::new(im.x.max(0.0), im.y.max(0.0));
                        let frame_rect =
                            Rect::from_min_size(pos, Vec2::new(im.width + 8.0, im.height + 30.0));
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(frame_rect), |ui| {
                            egui::Frame::none()
                                .fill(pal.bg_card)
                                .stroke(Stroke::new(1.2_f32, pal.accent.linear_multiply(0.75)))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::same(4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let drag_bar = ui.add(
                                            egui::Label::new(
                                                RichText::new("✥ 拖曳")
                                                    .size(10.5)
                                                    .color(pal.accent),
                                            )
                                            .sense(Sense::drag()),
                                        );
                                        if drag_bar.dragged() {
                                            let d = drag_bar.drag_delta();
                                            im.x = (im.x + d.x).max(0.0);
                                            im.y = (im.y + d.y).max(0.0);
                                            changed = true;
                                        }
                                        if compact_text_option(ui, "左", false, &pal).clicked() {
                                            im.align = NoteImageAlign::Left;
                                            changed = true;
                                        }
                                        if compact_text_option(ui, "右", false, &pal).clicked() {
                                            im.align = NoteImageAlign::Right;
                                            changed = true;
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if red_delete_button(ui, "✕", &pal).clicked() {
                                                    remove_idx = Some(idx);
                                                }
                                            },
                                        );
                                    });
                                    paint_image_with_resize(
                                        ui,
                                        idx,
                                        im,
                                        textures[idx].as_ref(),
                                        &pal,
                                        &mut changed,
                                    );
                                });
                        });
                    }

                    if let Some(rm) = remove_idx {
                        self.push_undo_snapshot();
                        self.profile.profile_notes.images.remove(rm);
                        changed = true;
                    }
                });
        });

        if changed {
            self.sync_and_save();
        }
    }
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn draw_wrapped_note_image(
    ui: &mut egui::Ui,
    idx: usize,
    im: &mut NoteImage,
    tex: Option<&egui::TextureHandle>,
    pal: &crate::theme::Palette,
    changed: &mut bool,
    remove_idx: &mut Option<usize>,
) {
    egui::Frame::none()
        .fill(pal.bg_row)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if compact_text_option(ui, "左繞", im.align == NoteImageAlign::Left, pal).clicked() {
                    im.align = NoteImageAlign::Left;
                    *changed = true;
                }
                if compact_text_option(ui, "右繞", im.align == NoteImageAlign::Right, pal).clicked()
                {
                    im.align = NoteImageAlign::Right;
                    *changed = true;
                }
                if compact_text_option(ui, "自由", im.align == NoteImageAlign::Free, pal).clicked() {
                    im.align = NoteImageAlign::Free;
                    *changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if red_delete_button(ui, "✕", pal).clicked() {
                        *remove_idx = Some(idx);
                    }
                });
            });
            ui.add_space(3.0);
            paint_image_with_resize(ui, idx, im, tex, pal, changed);
        });
}

fn paint_image_with_resize(
    ui: &mut egui::Ui,
    idx: usize,
    im: &mut NoteImage,
    tex: Option<&egui::TextureHandle>,
    pal: &crate::theme::Palette,
    changed: &mut bool,
) {
    let sz = Vec2::new(im.width.clamp(80.0, 620.0), im.height.clamp(60.0, 520.0));
    let (img_rect, _) = ui.allocate_exact_size(sz, Sense::hover());
    if let Some(t) = tex {
        egui::Image::new((t.id(), sz))
            .rounding(Rounding::same(4.0))
            .paint_at(ui, img_rect);
    } else {
        ui.painter()
            .rect_filled(img_rect, Rounding::same(4.0), pal.bg_disabled);
        ui.painter().text(
            img_rect.center(),
            egui::Align2::CENTER_CENTER,
            "無法載入圖片",
            FontId::proportional(11.5),
            pal.text_muted,
        );
    }

    let handle_rect = Rect::from_min_max(
        Pos2::new(img_rect.right() - 16.0, img_rect.bottom() - 16.0),
        img_rect.max,
    );
    let handle_resp = ui.interact(
        handle_rect,
        ui.id().with(("note_img_resize", idx)),
        Sense::drag(),
    );
    if handle_resp.hovered() || handle_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if handle_resp.dragged() {
        let d = handle_resp.drag_delta();
        im.width = (im.width + d.x).clamp(80.0, 620.0);
        im.height = (im.height + d.y).clamp(60.0, 520.0);
        *changed = true;
    }
    let p = ui.painter();
    p.rect_filled(
        handle_rect,
        Rounding::same(3.0),
        if handle_resp.hovered() || handle_resp.dragged() {
            pal.accent
        } else {
            Color32::from_black_alpha(130)
        },
    );
    p.text(
        handle_rect.center(),
        egui::Align2::CENTER_CENTER,
        "↘",
        FontId::proportional(10.0),
        Color32::WHITE,
    );
}
