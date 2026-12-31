use super::YumeKeyApp;
use crate::config::{self, NoteImage, NoteImageAlign};
use crate::engine;
use crate::theme::{compact_text_option, red_delete_button};
use egui::{
    text::LayoutJob, Color32, FontFamily, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke,
    TextFormat, Vec2,
};
use std::os::windows::process::CommandExt;
use std::path::Path;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Converts any Windows-supported image (PNG, JPG, JPEG, BMP, GIF, TIFF) into a local PNG copy
/// inside `YumeKey_Date/notes_assets/` so egui loads it 100% reliably and sharing `YumeKey_Date/`
/// preserves all images.
fn import_image_to_local_png(src_path: &Path, dst_png: &Path) -> Result<(f32, f32), String> {
    if let Ok(bytes) = std::fs::read(src_path) {
        if let Ok(im) = image::load_from_memory(&bytes) {
            let iw = im.width().max(1) as f32;
            let ih = im.height().max(1) as f32;
            im.save_with_format(dst_png, image::ImageFormat::Png)
                .map_err(|e| format!("儲存 PNG 失敗: {}", e))?;
            let tw = iw.min(280.0).max(120.0);
            let th = (ih * (tw / iw)).clamp(80.0, 340.0);
            return Ok((tw, th));
        }
    }

    // Fallback via Windows built-in .NET System.Drawing (supports JPG/JPEG/BMP/GIF/TIFF/PNG)
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "Add-Type -AssemblyName System.Drawing; \
         $img = [System.Drawing.Image]::FromFile('{src}'); \
         $img.Save('{dst}', [System.Drawing.Imaging.ImageFormat]::Png); \
         $img.Dispose()",
        src = esc(src_path),
        dst = esc(dst_png),
    );
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("圖片轉檔失敗: {}", e))?;

    if !status.success() || !dst_png.exists() {
        return Err("無法讀取此圖片格式（支援 PNG / JPG / BMP / GIF）".to_string());
    }

    let bytes = std::fs::read(dst_png).map_err(|e| e.to_string())?;
    let im = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let iw = im.width().max(1) as f32;
    let ih = im.height().max(1) as f32;
    let tw = iw.min(280.0).max(120.0);
    let th = (ih * (tw / iw)).clamp(80.0, 340.0);
    Ok((tw, th))
}

impl YumeKeyApp {
    /// Load (or fetch cached) texture for a NoteImage stored in `YumeKey_Date/notes_assets/`.
    /// Automatically converts legacy non-PNG files (e.g. `.jpg`) into `.png` on first load.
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
        let rgba = match image::load_from_memory(&bytes) {
            Ok(im) => im.to_rgba8(),
            Err(_) => {
                // Auto-convert legacy JPG/BMP/GIF into a sibling .png cache and load it
                let converted = full.with_extension("converted.png");
                if !converted.exists() {
                    let _ = import_image_to_local_png(&full, &converted);
                }
                let cb = std::fs::read(&converted).ok()?;
                image::load_from_memory(&cb).ok()?.to_rgba8()
            }
        };
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
        let tex = ctx.load_texture(
            format!("note_img_{}", rel_or_abs),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        self.note_textures
            .insert(rel_or_abs.to_string(), tex.clone());
        Some(tex)
    }

    /// Rich Word/PDF-like per-profile Notes tab:
    /// - Partial bold (`**text**`), partial italic (`*text*`), partial font size (`<size=18>text</size>`)
    /// - Headings (`## Title`) & styled Markdown tables (`| col | col |`)
    /// - Local PNG-copied images with fixed Left / Right / Free placement & resize
    /// - Edit / Split / Read modes + 1-click standalone HTML export & open in browser
    pub(super) fn ui_notes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.t();
        let pal = self.pal;
        let mut changed = false;

        let mut wrap_req: Option<(&'static str, &'static str, &'static str)> = None;
        let mut insert_block_req: Option<&'static str> = None;

        // Top Word-like formatting & action toolbar
        pal.card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                // Custom Note Title
                let hint = format!("{} {}", self.profile.name, t.notes_title_suffix);
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.profile.profile_notes.title)
                            .desired_width(135.0)
                            .hint_text(hint),
                    )
                    .changed();

                ui.separator();

                // Global base font size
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

                ui.separator();

                // Partial Selection Formatting: Bold, Italic, Size+, Size-, Heading, Table
                if ui
                    .add(
                        egui::Button::new(RichText::new("B").size(12.5).strong())
                            .min_size(Vec2::new(24.0, 22.0)),
                    )
                    .on_hover_text("**Bold** (wraps selection)")
                    .clicked()
                {
                    wrap_req = Some(("**", "**", "粗體"));
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("I").size(12.5).italics())
                            .min_size(Vec2::new(24.0, 22.0)),
                    )
                    .on_hover_text("*Italic* (wraps selection)")
                    .clicked()
                {
                    wrap_req = Some(("*", "*", "斜體"));
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("T+").size(11.5).strong())
                            .min_size(Vec2::new(26.0, 22.0)),
                    )
                    .on_hover_text("<size=20>Large</size> (wraps selection)")
                    .clicked()
                {
                    wrap_req = Some(("<size=20>", "</size>", "大字"));
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("T-").size(11.0))
                            .min_size(Vec2::new(26.0, 22.0)),
                    )
                    .on_hover_text("<size=11>Small</size> (wraps selection)")
                    .clicked()
                {
                    wrap_req = Some(("<size=11>", "</size>", "小字"));
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("H").size(12.0).strong())
                            .min_size(Vec2::new(24.0, 22.0)),
                    )
                    .on_hover_text("## Heading")
                    .clicked()
                {
                    insert_block_req = Some("\n## 標題\n");
                }
                if ui.small_button(t.notes_insert_table).clicked() {
                    insert_block_req = Some(
                        "\n| 項目 | 按鍵 / 條件 | 說明 |\n| --- | --- | --- |\n| 範例 1 | Ctrl | 內容 |\n| 範例 2 | Alt | 內容 |\n",
                    );
                }

                ui.separator();

                // View mode switcher: Edit | Split | Read
                if compact_text_option(ui, t.notes_mode_edit, self.note_view_mode == 0, &pal)
                    .clicked()
                {
                    self.note_view_mode = 0;
                }
                if compact_text_option(ui, t.notes_mode_split, self.note_view_mode == 1, &pal)
                    .clicked()
                {
                    self.note_view_mode = 1;
                }
                if compact_text_option(ui, t.notes_mode_preview, self.note_view_mode == 2, &pal)
                    .clicked()
                {
                    self.note_view_mode = 2;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(format!("💾 {}", t.btn_save)).clicked() {
                        self.sync_and_save();
                        self.toast(t.btn_save);
                    }
                    if ui.small_button(t.notes_open_browser).clicked() {
                        self.sync_and_save();
                        match export_note_to_html_and_open(
                            &self.profile.name,
                            &self.profile.profile_notes,
                            &pal,
                        ) {
                            Ok(path) => self.toast(format!("🌐 {}", path)),
                            Err(e) => self.toast(e),
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t.notes_insert_image)
                                    .size(12.0)
                                    .color(pal.accent_fg()),
                            )
                            .fill(pal.accent)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(5.0))
                            .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        if let Some(src_path) = rfd::FileDialog::new()
                            .add_filter(
                                "Images",
                                &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "ico"],
                            )
                            .pick_file()
                        {
                            let assets_dir = config::notes_assets_dir();
                            let _ = std::fs::create_dir_all(&assets_dir);
                            let ts = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0);
                            let fname = format!(
                                "img_{}_{}.png",
                                ts,
                                self.profile.profile_notes.images.len(),
                            );
                            let dst = assets_dir.join(&fname);
                            match import_image_to_local_png(&src_path, &dst) {
                                Ok((w, h)) => {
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
                                    self.toast("🖼 OK");
                                }
                                Err(e) => self.toast(e),
                            }
                        }
                    }
                });
            });
        });

        ui.add_space(6.0);

        // Apply toolbar wrap/insert requests immediately
        if let Some((pre, post, sample)) = wrap_req {
            let text = &mut self.profile.profile_notes.text;
            let total_chars = text.chars().count();
            let (c0, c1) = self.note_last_cursor.unwrap_or((total_chars, total_chars));
            let lo = c0.min(c1).min(total_chars);
            let hi = c0.max(c1).min(total_chars);
            let b0 = char_to_byte(text, lo);
            let b1 = char_to_byte(text, hi);
            let inner = if lo < hi {
                text[b0..b1].to_string()
            } else {
                sample.to_string()
            };
            let rep = format!("{}{}{}", pre, inner, post);
            text.replace_range(b0..b1, &rep);
            let new_end = lo + rep.chars().count();
            self.note_last_cursor = Some((new_end, new_end));
            changed = true;
        }
        if let Some(blk) = insert_block_req {
            let text = &mut self.profile.profile_notes.text;
            let total_chars = text.chars().count();
            let (_, c1) = self.note_last_cursor.unwrap_or((total_chars, total_chars));
            let pos = c1.min(total_chars);
            let b = char_to_byte(text, pos);
            text.insert_str(b, blk);
            let new_end = pos + blk.chars().count();
            self.note_last_cursor = Some((new_end, new_end));
            changed = true;
        }

        // Main scrollable document canvas:
        // - Horizontal width fits Fit Size (fixed base width, shows H-scrollbar when window shrinks)
        // - Vertical height stretches with window height, shows V-scrollbar on overflow
        // - Wheel = vertical scroll, Ctrl + wheel = horizontal scroll
        let avail_h = ui.available_height().max(200.0);
        let avail_w = ui.available_width().max(200.0);
        let base_doc_w = avail_w.max(760.0);
        pal.card().show(ui, |ui| {
            let canvas_h = (avail_h - 22.0).max(160.0);
            ui.set_min_height(canvas_h);
            ui.set_max_height(canvas_h);

            let (ctrl_held, wheel_y) = ui.input(|i| (i.modifiers.ctrl, i.smooth_scroll_delta.y));
            let mut scroll = egui::ScrollArea::both()
                .id_salt("scroll_profile_notes")
                .auto_shrink([false, false]);
            if ctrl_held && wheel_y.abs() > 0.1 {
                let id = ui.make_persistent_id("scroll_profile_notes");
                let mut state =
                    egui::scroll_area::State::load(ui.ctx(), id).unwrap_or_default();
                state.offset.x = (state.offset.x - wheel_y).max(0.0);
                state.store(ui.ctx(), id);
                scroll = scroll.vertical_scroll_offset(state.offset.y);
            }
            scroll.show(ui, |ui| {
                ui.set_min_width(base_doc_w - 24.0);
                ui.set_max_width(base_doc_w - 24.0);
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

                let total_w = base_doc_w - 24.0;
                let left_col_w = if left_indices.is_empty() {
                    0.0
                } else {
                    left_indices
                        .iter()
                        .map(|&i| self.profile.profile_notes.images[i].width + 14.0)
                        .fold(0.0_f32, f32::max)
                        .min(total_w * 0.40)
                };
                let right_col_w = if right_indices.is_empty() {
                    0.0
                } else {
                    right_indices
                        .iter()
                        .map(|&i| self.profile.profile_notes.images[i].width + 14.0)
                        .fold(0.0_f32, f32::max)
                        .min(total_w * 0.40)
                };
                let gap = (if left_col_w > 0.0 { 10.0 } else { 0.0 })
                    + (if right_col_w > 0.0 { 10.0 } else { 0.0 });
                let center_w = (total_w - left_col_w - right_col_w - gap).max(200.0);

                    let base_fs = self.profile.profile_notes.font_size.clamp(10.0, 36.0);
                    let note_font = FontId::new(
                        base_fs,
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
                                            t,
                                            &mut changed,
                                            &mut remove_idx,
                                        );
                                        ui.add_space(8.0);
                                    }
                                },
                            );
                            ui.add_space(8.0);
                        }

                        // Center area: Edit / Split / Preview
                        ui.allocate_ui_with_layout(
                            Vec2::new(center_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let show_edit = self.note_view_mode == 0 || self.note_view_mode == 1;
                                let show_prev = self.note_view_mode == 1 || self.note_view_mode == 2;
                                let edit_w = if show_edit && show_prev {
                                    (center_w * 0.48).max(150.0)
                                } else {
                                    center_w
                                };
                                let prev_w = if show_edit && show_prev {
                                    (center_w - edit_w - 14.0).max(150.0)
                                } else {
                                    center_w
                                };

                                ui.horizontal_top(|ui| {
                                    if show_edit {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(edit_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                let te_id =
                                                    ui.make_persistent_id("profile_notes_multiline");
                                                let mut out = egui::TextEdit::multiline(
                                                    &mut self.profile.profile_notes.text,
                                                )
                                                .id(te_id)
                                                .font(note_font.clone())
                                                .desired_width(edit_w)
                                                .desired_rows(22)
                                                .frame(false)
                                                .hint_text(t.notes_hint)
                                                .show(ui);

                                                if out.response.changed() {
                                                    changed = true;
                                                }
                                                if let Some(cr) = out.cursor_range {
                                                    self.note_last_cursor = Some((
                                                        cr.primary.ccursor.index,
                                                        cr.secondary.ccursor.index,
                                                    ));
                                                }

                                                let mut do_cut = false;
                                                let mut do_copy = false;
                                                let mut do_paste = false;
                                                let mut do_sel_all = false;
                                                out.response.context_menu(|ui| {
                                                    if ui.button(t.ctx_cut).clicked() {
                                                        do_cut = true;
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(t.ctx_copy).clicked() {
                                                        do_copy = true;
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(t.ctx_paste).clicked() {
                                                        do_paste = true;
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui.button(t.ctx_select_all).clicked() {
                                                        do_sel_all = true;
                                                        ui.close_menu();
                                                    }
                                                });

                                                let total_c =
                                                    self.profile.profile_notes.text.chars().count();
                                                let (c0, c1) =
                                                    self.note_last_cursor.unwrap_or((total_c, total_c));
                                                let lo = c0.min(c1).min(total_c);
                                                let hi = c0.max(c1).min(total_c);

                                                if do_copy || do_cut {
                                                    let text = &self.profile.profile_notes.text;
                                                    let (b0, b1) = if lo < hi {
                                                        (
                                                            char_to_byte(text, lo),
                                                            char_to_byte(text, hi),
                                                        )
                                                    } else {
                                                        (0, text.len())
                                                    };
                                                    let slice = &text[b0..b1];
                                                    if !slice.is_empty() {
                                                        engine::clipboard_set_text(slice);
                                                        if do_cut {
                                                            self.profile
                                                                .profile_notes
                                                                .text
                                                                .replace_range(b0..b1, "");
                                                            let new_c = egui::text::CCursor::new(
                                                                if lo < hi { lo } else { 0 },
                                                            );
                                                            out.state.cursor.set_char_range(Some(
                                                                egui::text::CCursorRange::one(
                                                                    new_c,
                                                                ),
                                                            ));
                                                            out.state.clone().store(ctx, te_id);
                                                            changed = true;
                                                        }
                                                    }
                                                } else if do_paste {
                                                    if let Some(clip) = engine::clipboard_get_text()
                                                    {
                                                        let text =
                                                            &mut self.profile.profile_notes.text;
                                                        let b0 = char_to_byte(text, lo);
                                                        let b1 = char_to_byte(text, hi);
                                                        text.replace_range(b0..b1, &clip);
                                                        let new_pos = lo + clip.chars().count();
                                                        let new_c =
                                                            egui::text::CCursor::new(new_pos);
                                                        out.state.cursor.set_char_range(Some(
                                                            egui::text::CCursorRange::one(new_c),
                                                        ));
                                                        out.state.clone().store(ctx, te_id);
                                                        changed = true;
                                                    }
                                                } else if do_sel_all {
                                                    let end = self
                                                        .profile
                                                        .profile_notes
                                                        .text
                                                        .chars()
                                                        .count();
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
                                    }

                                    if show_edit && show_prev {
                                        ui.separator();
                                    }

                                    if show_prev {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(prev_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                render_rich_notes_preview(
                                                    ui,
                                                    &self.profile.profile_notes.title,
                                                    &self.profile.profile_notes.text,
                                                    base_fs,
                                                    &pal,
                                                );
                                            },
                                        );
                                    }
                                });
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
                                            t,
                                            &mut changed,
                                            &mut remove_idx,
                                        );
                                        ui.add_space(8.0);
                                    }
                                },
                            );
                        }
                    });

                    // Free-floating draggable & resizable images with saved fixed positions
                    for &idx in &free_indices {
                        let im = &mut self.profile.profile_notes.images[idx];
                        let pos = canvas_origin + Vec2::new(im.x.max(0.0), im.y.max(0.0));
                        let frame_rect =
                            Rect::from_min_size(pos, Vec2::new(im.width + 8.0, im.height + 30.0));
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(frame_rect), |ui| {
                            egui::Frame::none()
                                .fill(pal.bg_card)
                                .stroke(Stroke::new(1.1_f32, pal.accent.linear_multiply(0.75)))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::same(4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let drag_bar = ui.add(
                                            egui::Label::new(
                                                RichText::new(t.notes_img_drag)
                                                    .size(10.5)
                                                    .color(pal.accent),
                                            )
                                            .selectable(false)
                                            .sense(Sense::drag()),
                                        );
                                        if drag_bar.dragged() {
                                            let d = drag_bar.drag_delta();
                                            im.x = (im.x + d.x).max(0.0);
                                            im.y = (im.y + d.y).max(0.0);
                                            changed = true;
                                        }
                                        if compact_text_option(ui, t.notes_img_left, false, &pal)
                                            .clicked()
                                        {
                                            im.align = NoteImageAlign::Left;
                                            changed = true;
                                        }
                                        if compact_text_option(ui, t.notes_img_right, false, &pal)
                                            .clicked()
                                        {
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
                                        t,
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

/// Renders rich Markdown-like notes with partial bold (`**..**`), partial italic (`*..*`),
/// partial font size (`<size=N>..</size>`), headings (`# / ## / ###`), bullets, and tables (`| a | b |`).
fn render_rich_notes_preview(
    ui: &mut egui::Ui,
    title: &str,
    text: &str,
    base_fs: f32,
    pal: &crate::theme::Palette,
) {
    if !title.trim().is_empty() {
        ui.label(
            RichText::new(title.trim())
                .size((base_fs + 5.0).min(30.0))
                .strong()
                .color(pal.accent),
        );
        ui.separator();
    }

    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut table_id = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // Markdown Table block
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 3 {
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() {
                let tl = lines[i].trim();
                if !(tl.starts_with('|') && tl.ends_with('|')) {
                    break;
                }
                let cells: Vec<String> = tl
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .collect();
                let is_sep = !cells.is_empty()
                    && cells.iter().all(|c| {
                        !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
                    });
                if !is_sep {
                    rows.push(cells);
                }
                i += 1;
            }

            if !rows.is_empty() {
                table_id += 1;
                egui::Frame::none()
                    .fill(pal.bg_row)
                    .stroke(Stroke::new(0.8_f32, pal.soft_border()))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        egui::Grid::new(format!("note_tbl_{}", table_id))
                            .striped(true)
                            .spacing(Vec2::new(12.0, 5.0))
                            .show(ui, |ui| {
                                for (r_i, row) in rows.iter().enumerate() {
                                    for cell in row {
                                        let job = build_inline_job(
                                            cell,
                                            base_fs,
                                            r_i == 0,
                                            false,
                                            pal,
                                        );
                                        ui.label(job);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(4.0);
            }
            continue;
        }

        if let Some(h) = trimmed.strip_prefix("### ") {
            ui.label(build_inline_job(h, base_fs + 2.0, true, false, pal));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            ui.label(build_inline_job(h, base_fs + 4.0, true, false, pal));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            ui.label(build_inline_job(h, base_fs + 6.0, true, false, pal));
        } else if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let mut job = LayoutJob::default();
            job.append(
                "• ",
                0.0,
                TextFormat::simple(FontId::proportional(base_fs), pal.accent),
            );
            append_inline_spans(&mut job, b, base_fs, false, false, pal);
            ui.label(job);
        } else if trimmed.is_empty() {
            ui.add_space(5.0);
        } else {
            ui.label(build_inline_job(line, base_fs, false, false, pal));
        }
        i += 1;
    }
}

fn build_inline_job(
    text: &str,
    size: f32,
    bold: bool,
    italic: bool,
    pal: &crate::theme::Palette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    append_inline_spans(&mut job, text, size, bold, italic, pal);
    job
}

fn append_inline_spans(
    job: &mut LayoutJob,
    s: &str,
    size: f32,
    bold: bool,
    italic: bool,
    pal: &crate::theme::Palette,
) {
    let mut rest = s;
    let push = |job: &mut LayoutJob, txt: &str, sz: f32, b: bool, it: bool| {
        if txt.is_empty() {
            return;
        }
        let fam = if b {
            FontFamily::Name("bold".into())
        } else {
            FontFamily::Proportional
        };
        let mut tf = TextFormat::simple(FontId::new(sz.clamp(9.0, 40.0), fam), pal.text_main);
        tf.italics = it;
        job.append(txt, 0.0, tf);
    };

    while !rest.is_empty() {
        let next_size = rest.find("<size=");
        let next_bold = rest.find("**");
        let next_ital = rest.find('*');

        // Pick earliest valid token
        let mut best: Option<(usize, u8)> = None;
        if let Some(p) = next_size {
            best = Some((p, 0));
        }
        if let Some(p) = next_bold {
            if best.map(|(bp, _)| p < bp).unwrap_or(true) {
                best = Some((p, 1));
            }
        }
        if let Some(p) = next_ital {
            // Avoid mistaking ** for *
            if !rest[p..].starts_with("**") && best.map(|(bp, _)| p < bp).unwrap_or(true) {
                best = Some((p, 2));
            }
        }

        let Some((pos, kind)) = best else {
            push(job, rest, size, bold, italic);
            break;
        };

        if pos > 0 {
            push(job, &rest[..pos], size, bold, italic);
            rest = &rest[pos..];
        }

        match kind {
            0 => {
                // <size=N>...</size>
                if let Some(gt) = rest.find('>') {
                    if let Ok(new_sz) = rest[6..gt].trim().parse::<f32>() {
                        let after_open = &rest[gt + 1..];
                        if let Some(end) = after_open.find("</size>") {
                            append_inline_spans(
                                job,
                                &after_open[..end],
                                new_sz,
                                bold,
                                italic,
                                pal,
                            );
                            rest = &after_open[end + 7..];
                            continue;
                        }
                    }
                }
                push(job, "<size=", size, bold, italic);
                rest = &rest[6..];
            }
            1 => {
                let after = &rest[2..];
                if let Some(end) = after.find("**") {
                    append_inline_spans(job, &after[..end], size, true, italic, pal);
                    rest = &after[end + 2..];
                } else {
                    push(job, "**", size, bold, italic);
                    rest = after;
                }
            }
            _ => {
                let after = &rest[1..];
                if let Some(end) = after.find('*') {
                    append_inline_spans(job, &after[..end], size, bold, true, pal);
                    rest = &after[end + 1..];
                } else {
                    push(job, "*", size, bold, italic);
                    rest = after;
                }
            }
        }
    }
}

/// Exports the current note to a standalone shareable HTML file (with embedded base64 images
/// and Word/PDF-like fixed A4 page layout) and opens it directly in the default browser.
fn export_note_to_html_and_open(
    profile_name: &str,
    notes: &config::ProfileNotes,
    pal: &crate::theme::Palette,
) -> Result<String, String> {
    let safe: String = profile_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dir = config::notes_assets_dir();
    let _ = std::fs::create_dir_all(&dir);
    let html_path = dir.join(format!(
        "{}_note.html",
        if safe.is_empty() { "profile" } else { &safe }
    ));

    let title = if notes.title.trim().is_empty() {
        format!("{} - YumeKey Notes", profile_name)
    } else {
        notes.title.trim().to_string()
    };

    let mut body = String::new();
    let lines: Vec<&str> = notes.text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let tl = lines[i].trim();
        if tl.starts_with('|') && tl.ends_with('|') && tl.len() >= 3 {
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() {
                let r = lines[i].trim();
                if !(r.starts_with('|') && r.ends_with('|')) {
                    break;
                }
                let cells: Vec<String> = r
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .collect();
                let is_sep = !cells.is_empty()
                    && cells.iter().all(|c| {
                        !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
                    });
                if !is_sep {
                    rows.push(cells);
                }
                i += 1;
            }
            if !rows.is_empty() {
                body.push_str("<table>");
                for (ri, r) in rows.iter().enumerate() {
                    body.push_str("<tr>");
                    let tag = if ri == 0 { "th" } else { "td" };
                    for c in r {
                        body.push_str(&format!("<{t}>{v}</{t}>", t = tag, v = inline_to_html(c)));
                    }
                    body.push_str("</tr>");
                }
                body.push_str("</table>\n");
            }
            continue;
        }
        if let Some(h) = tl.strip_prefix("### ") {
            body.push_str(&format!("<h3>{}</h3>\n", inline_to_html(h)));
        } else if let Some(h) = tl.strip_prefix("## ") {
            body.push_str(&format!("<h2>{}</h2>\n", inline_to_html(h)));
        } else if let Some(h) = tl.strip_prefix("# ") {
            body.push_str(&format!("<h1>{}</h1>\n", inline_to_html(h)));
        } else if let Some(b) = tl.strip_prefix("- ").or_else(|| tl.strip_prefix("* ")) {
            body.push_str(&format!("<li>{}</li>\n", inline_to_html(b)));
        } else if tl.is_empty() {
            body.push_str("<br/>\n");
        } else {
            body.push_str(&format!("<p>{}</p>\n", inline_to_html(lines[i])));
        }
        i += 1;
    }

    // Embed local images as base64 data URIs so the HTML file is 100% portable
    let mut left_imgs = String::new();
    let mut right_imgs = String::new();
    let mut free_imgs = String::new();
    for im in &notes.images {
        let p = Path::new(&im.path);
        let full = if p.is_absolute() && p.exists() {
            p.to_path_buf()
        } else {
            config::notes_assets_dir().join(&im.path)
        };
        if let Ok(bytes) = std::fs::read(&full) {
            let b64 = base64_encode(&bytes);
            let tag = format!(
                "<img src=\"data:image/png;base64,{}\" style=\"width:{}px;height:{}px;object-fit:contain;border-radius:6px;\" />",
                b64, im.width as i32, im.height as i32
            );
            match im.align {
                NoteImageAlign::Left => left_imgs.push_str(&format!("<div class='img-box'>{}</div>", tag)),
                NoteImageAlign::Right => right_imgs.push_str(&format!("<div class='img-box'>{}</div>", tag)),
                NoteImageAlign::Free => free_imgs.push_str(&format!(
                    "<div class='free-img' style='left:{}px;top:{}px;'>{}</div>",
                    im.x as i32, im.y as i32, tag
                )),
            }
        }
    }

    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let html = format!(
        "<!DOCTYPE html><html lang='zh-Hant'><head><meta charset='utf-8'/><title>{title}</title>\
         <style>\
         body{{margin:0;padding:28px;background:{bg};color:{fg};font-family:'Segoe UI','Microsoft JhengHei',sans-serif;font-size:{fs}px;line-height:1.65;}}\
         .page{{position:relative;max-width:920px;margin:0 auto;background:{card};border:1px solid {bd};border-radius:12px;padding:28px 34px;box-shadow:0 8px 28px rgba(0,0,0,0.08);}}\
         h1,h2,h3{{color:{acc};margin:12px 0 6px;}}\
         .layout{{display:flex;gap:18px;align-items:flex-start;}}\
         .col-text{{flex:1;min-width:0;}}\
         .col-img{{display:flex;flex-direction:column;gap:10px;}}\
         .img-box{{padding:4px;border:1px solid {bd};border-radius:8px;background:{row};}}\
         .free-img{{position:absolute;padding:4px;border:1px solid {acc};border-radius:8px;background:{card};}}\
         table{{border-collapse:collapse;width:100%;margin:10px 0;}}\
         th,td{{border:1px solid {bd};padding:7px 10px;text-align:left;}}\
         th{{background:{row};color:{acc};font-weight:700;}}\
         tr:nth-child(even) td{{background:{row};}}\
         </style></head><body>\
         <div class='page'><h1>{title}</h1><div class='layout'>{left}<div class='col-text'>{body}</div>{right}</div>{free}</div>\
         </body></html>",
        title = html_escape(&title),
        bg = hex(pal.bg_root),
        fg = hex(pal.text_main),
        card = hex(pal.bg_card),
        row = hex(pal.bg_row),
        bd = hex(pal.border),
        acc = hex(pal.accent),
        fs = notes.font_size.clamp(10.0, 36.0) as i32,
        left = if left_imgs.is_empty() { String::new() } else { format!("<div class='col-img'>{}</div>", left_imgs) },
        right = if right_imgs.is_empty() { String::new() } else { format!("<div class='col-img'>{}</div>", right_imgs) },
        body = body,
        free = free_imgs,
    );

    std::fs::write(&html_path, html).map_err(|e| format!("匯出 HTML 失敗: {}", e))?;
    engine::open_url_in_browser(&html_path.to_string_lossy());
    Ok(html_path.file_name().unwrap_or_default().to_string_lossy().to_string())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline_to_html(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let next_size = rest.find("<size=");
        let next_bold = rest.find("**");
        let next_ital = rest.find('*');
        let mut best: Option<(usize, u8)> = None;
        if let Some(p) = next_size {
            best = Some((p, 0));
        }
        if let Some(p) = next_bold {
            if best.map(|(bp, _)| p < bp).unwrap_or(true) {
                best = Some((p, 1));
            }
        }
        if let Some(p) = next_ital {
            if !rest[p..].starts_with("**") && best.map(|(bp, _)| p < bp).unwrap_or(true) {
                best = Some((p, 2));
            }
        }
        let Some((pos, kind)) = best else {
            out.push_str(&html_escape(rest));
            break;
        };
        if pos > 0 {
            out.push_str(&html_escape(&rest[..pos]));
            rest = &rest[pos..];
        }
        match kind {
            0 => {
                if let Some(gt) = rest.find('>') {
                    if let Ok(sz) = rest[6..gt].trim().parse::<u32>() {
                        let after = &rest[gt + 1..];
                        if let Some(end) = after.find("</size>") {
                            out.push_str(&format!(
                                "<span style='font-size:{}px'>{}</span>",
                                sz.clamp(9, 44),
                                inline_to_html(&after[..end])
                            ));
                            rest = &after[end + 7..];
                            continue;
                        }
                    }
                }
                out.push_str(&html_escape("<size="));
                rest = &rest[6..];
            }
            1 => {
                let after = &rest[2..];
                if let Some(end) = after.find("**") {
                    out.push_str(&format!("<strong>{}</strong>", inline_to_html(&after[..end])));
                    rest = &after[end + 2..];
                } else {
                    out.push_str("**");
                    rest = after;
                }
            }
            _ => {
                let after = &rest[1..];
                if let Some(end) = after.find('*') {
                    out.push_str(&format!("<em>{}</em>", inline_to_html(&after[..end])));
                    rest = &after[end + 1..];
                } else {
                    out.push('*');
                    rest = after;
                }
            }
        }
    }
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn draw_wrapped_note_image(
    ui: &mut egui::Ui,
    idx: usize,
    im: &mut NoteImage,
    tex: Option<&egui::TextureHandle>,
    pal: &crate::theme::Palette,
    t: &'static crate::i18n::Strings,
    changed: &mut bool,
    remove_idx: &mut Option<usize>,
) {
    egui::Frame::none()
        .fill(pal.bg_row)
        .stroke(Stroke::new(0.8_f32, pal.soft_border()))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if compact_text_option(ui, t.notes_img_left, im.align == NoteImageAlign::Left, pal)
                    .clicked()
                {
                    im.align = NoteImageAlign::Left;
                    *changed = true;
                }
                if compact_text_option(
                    ui,
                    t.notes_img_right,
                    im.align == NoteImageAlign::Right,
                    pal,
                )
                .clicked()
                {
                    im.align = NoteImageAlign::Right;
                    *changed = true;
                }
                if compact_text_option(ui, t.notes_img_free, im.align == NoteImageAlign::Free, pal)
                    .clicked()
                {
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
            paint_image_with_resize(ui, idx, im, tex, pal, t, changed);
        });
}

fn paint_image_with_resize(
    ui: &mut egui::Ui,
    idx: usize,
    im: &mut NoteImage,
    tex: Option<&egui::TextureHandle>,
    pal: &crate::theme::Palette,
    t: &'static crate::i18n::Strings,
    changed: &mut bool,
) {
    let sz = Vec2::new(im.width.clamp(80.0, 620.0), im.height.clamp(60.0, 520.0));
    let (img_rect, _) = ui.allocate_exact_size(sz, Sense::hover());
    if let Some(tex) = tex {
        egui::Image::new((tex.id(), sz))
            .rounding(Rounding::same(4.0))
            .paint_at(ui, img_rect);
    } else {
        ui.painter()
            .rect_filled(img_rect, Rounding::same(4.0), pal.bg_disabled);
        ui.painter().text(
            img_rect.center(),
            egui::Align2::CENTER_CENTER,
            t.notes_img_fail,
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
