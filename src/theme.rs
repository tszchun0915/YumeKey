use crate::config::{
    CustomTheme, KeyBinding, LoopMode, MacroAction, MacroStep, MouseActionKind, MouseButton,
    PressMode, TapRepeatMode, ThemeMode,
};
use crate::engine;
use crate::i18n::Strings;
use crate::keys::KeyCode;
use egui::{Color32, FontId, Pos2, Rect, RichText, Rounding, Stroke, TextStyle, Vec2};
use std::collections::HashSet;

/// Word-style unified typography & semantic text roles
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Title,
    Heading1,
    Heading2,
    Option,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_root: Color32,
    pub bg_bar: Color32,
    pub bg_card: Color32,
    pub bg_row: Color32,
    pub bg_disabled: Color32,
    pub border: Color32,
    pub text_main: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub dot_on: Color32,
    pub dot_off: Color32,
    pub danger: Color32,
    pub is_light: bool,
}

pub fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
    )
}

fn rgb_to_hsl(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s < 1e-5 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return Color32::from_rgb(v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let r = (hue2rgb(h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (hue2rgb(h) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (hue2rgb(h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(r, g, b)
}

/// Applies true single-hue monochromatic styling using THAT theme's own hue (#8!)
/// Neutral themes (純黑 / 奶味白) stay pure monochrome black/white/gray, while colored themes
/// (冰峰藍 / 猛男粉 / 青椒 / 狗布 / 幻紫 / 暗黑死神 / 自訂) become sleek tonal single-hue palettes!
fn apply_single_hue_monochrome(pal: &mut Palette) {
    let (h, s, _) = rgb_to_hsl(pal.accent);
    let is_neutral = s < 0.08;
    let sat = |v: f32| if is_neutral { 0.0 } else { v };

    if pal.is_light {
        pal.bg_root = hsl_to_rgb(h, sat(0.24), 0.96);
        pal.bg_bar = hsl_to_rgb(h, sat(0.28), 0.915);
        pal.bg_card = hsl_to_rgb(h, sat(0.20), 0.985);
        pal.bg_row = hsl_to_rgb(h, sat(0.26), 0.935);
        pal.bg_disabled = hsl_to_rgb(h, sat(0.16), 0.875);
        pal.border = hsl_to_rgb(h, sat(0.32), 0.79);
        pal.text_main = hsl_to_rgb(h, sat(0.38), 0.16);
        pal.text_muted = hsl_to_rgb(h, sat(0.24), 0.43);
        pal.accent = if is_neutral {
            Color32::from_rgb(54, 54, 60)
        } else {
            hsl_to_rgb(h, (s * 0.88).clamp(0.42, 0.74), 0.48)
        };
    } else {
        pal.bg_root = hsl_to_rgb(h, sat(0.30), 0.08);
        pal.bg_bar = hsl_to_rgb(h, sat(0.32), 0.115);
        pal.bg_card = hsl_to_rgb(h, sat(0.32), 0.145);
        pal.bg_row = hsl_to_rgb(h, sat(0.30), 0.105);
        pal.bg_disabled = hsl_to_rgb(h, sat(0.24), 0.055);
        pal.border = hsl_to_rgb(h, sat(0.36), 0.26);
        pal.text_main = hsl_to_rgb(h, sat(0.24), 0.94);
        pal.text_muted = hsl_to_rgb(h, sat(0.22), 0.66);
        pal.accent = if is_neutral {
            Color32::from_rgb(206, 206, 214)
        } else {
            hsl_to_rgb(h, (s * 0.88).clamp(0.46, 0.78), 0.62)
        };
    }
}

pub fn preset_theme_list(t: &Strings) -> Vec<(ThemeMode, &'static str)> {
    // Pinned: Auto, PureBlack, PureWhite; rest strictly sorted by color family (White/Gray -> Red/Pink -> Yellow -> Green -> Blue -> Purple)
    vec![
        (ThemeMode::Auto, t.theme_auto),
        (ThemeMode::PureBlack, t.theme_pure_black),
        (ThemeMode::PureWhite, t.theme_pure_white),
        (ThemeMode::MilkyWhite, t.theme_milky_white),
        (ThemeMode::GrayCat, t.theme_gray_cat),
        (ThemeMode::DarkReaper, t.theme_dark_reaper),
        (ThemeMode::MachoPink, t.theme_macho_pink),
        (ThemeMode::ShibaGold, t.theme_shiba_gold),
        (ThemeMode::Goblin, t.theme_goblin),
        (ThemeMode::GreenPepper, t.theme_green_pepper),
        (ThemeMode::BugcatCapoo, t.theme_bugcat_capoo),
        (ThemeMode::NightRain, t.theme_night_rain),
        (ThemeMode::DreamViolet, t.theme_dream_violet),
    ]
}

impl Palette {
    pub fn from_mode_with_custom(
        mode: &ThemeMode,
        customs: &[CustomTheme],
        monochrome: bool,
    ) -> Self {
        let mut pal = match mode {
            ThemeMode::Auto => {
                if engine::is_windows_light_theme() {
                    Self::from_preset(&ThemeMode::PureWhite)
                } else {
                    Self::from_preset(&ThemeMode::PureBlack)
                }
            }
            ThemeMode::Custom(name) => {
                if let Some(ct) = customs.iter().find(|c| c.name == *name) {
                    let c3 = |a: [u8; 3]| Color32::from_rgb(a[0], a[1], a[2]);
                    let bg_disabled = if ct.is_light {
                        Color32::from_rgb(222, 224, 230)
                    } else {
                        Color32::from_rgb(16, 16, 22)
                    };
                    Self {
                        bg_root: c3(ct.bg_root),
                        bg_bar: c3(ct.bg_bar),
                        bg_card: c3(ct.bg_card),
                        bg_row: c3(ct.bg_row),
                        bg_disabled,
                        border: c3(ct.border),
                        text_main: c3(ct.text_main),
                        text_muted: c3(ct.text_muted),
                        accent: c3(ct.accent),
                        dot_on: Color32::from_rgb(56, 206, 138),
                        dot_off: Color32::from_rgb(230, 88, 92),
                        danger: Color32::from_rgb(208, 56, 66),
                        is_light: ct.is_light,
                    }
                } else {
                    Self::from_preset(&ThemeMode::DreamViolet)
                }
            }
            other => Self::from_preset(other),
        };

        if monochrome {
            apply_single_hue_monochrome(&mut pal);
        }

        pal
    }

    fn from_preset(mode: &ThemeMode) -> Self {
        match mode {
            // 純白: crisp pure white/gray/charcoal
            ThemeMode::PureWhite => Self {
                bg_root: Color32::from_rgb(248, 248, 250),
                bg_bar: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_row: Color32::from_rgb(241, 242, 246),
                bg_disabled: Color32::from_rgb(224, 226, 232),
                border: Color32::from_rgb(212, 214, 220),
                text_main: Color32::from_rgb(24, 24, 28),
                text_muted: Color32::from_rgb(104, 106, 114),
                accent: Color32::from_rgb(64, 68, 78),
                dot_on: Color32::from_rgb(32, 178, 116),
                dot_off: Color32::from_rgb(218, 72, 78),
                danger: Color32::from_rgb(208, 56, 62),
                is_light: true,
            },
            // 奶味白: 玉桂狗牛奶白（純淨雪白底＋柔粉頰紅邊框＋清澈水藍強調＋墨黑字，完全不偏黃！）
            ThemeMode::MilkyWhite => Self {
                bg_root: Color32::from_rgb(252, 250, 253),
                bg_bar: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_row: Color32::from_rgb(245, 251, 255),
                bg_disabled: Color32::from_rgb(236, 238, 244),
                border: Color32::from_rgb(236, 178, 194),
                text_main: Color32::from_rgb(34, 38, 46),
                text_muted: Color32::from_rgb(122, 130, 146),
                accent: Color32::from_rgb(42, 186, 224),
                dot_on: Color32::from_rgb(52, 198, 152),
                dot_off: Color32::from_rgb(232, 114, 138),
                danger: Color32::from_rgb(220, 88, 114),
                is_light: true,
            },
            // 純黑: true monochrome black/gray/white
            ThemeMode::PureBlack => Self {
                bg_root: Color32::from_rgb(11, 11, 13),
                bg_bar: Color32::from_rgb(17, 17, 20),
                bg_card: Color32::from_rgb(23, 23, 27),
                bg_row: Color32::from_rgb(16, 16, 19),
                bg_disabled: Color32::from_rgb(9, 9, 11),
                border: Color32::from_rgb(46, 46, 52),
                text_main: Color32::from_rgb(240, 240, 244),
                text_muted: Color32::from_rgb(144, 146, 154),
                accent: Color32::from_rgb(186, 192, 204),
                dot_on: Color32::from_rgb(56, 206, 138),
                dot_off: Color32::from_rgb(230, 88, 92),
                danger: Color32::from_rgb(204, 54, 62),
                is_light: false,
            },
            // 肺寶: 貓貓蟲咖波 Bugcat Capoo（乾淨雪白底 + 亮天咖波藍 + 暖紙箱淺米邊框）
            ThemeMode::BugcatCapoo => Self {
                bg_root: Color32::from_rgb(244, 251, 255),
                bg_bar: Color32::from_rgb(232, 246, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_row: Color32::from_rgb(238, 249, 255),
                bg_disabled: Color32::from_rgb(218, 232, 244),
                border: Color32::from_rgb(156, 212, 246),
                text_main: Color32::from_rgb(22, 46, 68),
                text_muted: Color32::from_rgb(86, 126, 158),
                accent: Color32::from_rgb(56, 182, 248),
                dot_on: Color32::from_rgb(32, 186, 130),
                dot_off: Color32::from_rgb(226, 84, 96),
                danger: Color32::from_rgb(214, 60, 72),
                is_light: true,
            },
            // 夜雨: 憂鬱深夜雨色藍（孤獨微光淺藍點綴深海夜幕）
            ThemeMode::NightRain => Self {
                bg_root: Color32::from_rgb(13, 21, 34),
                bg_bar: Color32::from_rgb(18, 29, 46),
                bg_card: Color32::from_rgb(23, 36, 56),
                bg_row: Color32::from_rgb(17, 27, 43),
                bg_disabled: Color32::from_rgb(10, 16, 26),
                border: Color32::from_rgb(52, 78, 114),
                text_main: Color32::from_rgb(224, 238, 252),
                text_muted: Color32::from_rgb(132, 162, 198),
                accent: Color32::from_rgb(102, 178, 238),
                dot_on: Color32::from_rgb(66, 206, 162),
                dot_off: Color32::from_rgb(226, 98, 114),
                danger: Color32::from_rgb(210, 66, 82),
                is_light: false,
            },
            // 哥布林: 清新舒服淺薄荷綠底色
            ThemeMode::Goblin => Self {
                bg_root: Color32::from_rgb(236, 247, 234),
                bg_bar: Color32::from_rgb(224, 242, 220),
                bg_card: Color32::from_rgb(245, 252, 244),
                bg_row: Color32::from_rgb(228, 244, 225),
                bg_disabled: Color32::from_rgb(210, 228, 208),
                border: Color32::from_rgb(162, 204, 158),
                text_main: Color32::from_rgb(24, 52, 28),
                text_muted: Color32::from_rgb(84, 120, 86),
                accent: Color32::from_rgb(68, 166, 86),
                dot_on: Color32::from_rgb(34, 176, 108),
                dot_off: Color32::from_rgb(220, 78, 84),
                danger: Color32::from_rgb(208, 56, 62),
                is_light: true,
            },
            // 灰貓: 暖銀灰貓主調 + 柔粉小鼻頭點綴
            ThemeMode::GrayCat => Self {
                bg_root: Color32::from_rgb(34, 34, 39),
                bg_bar: Color32::from_rgb(42, 42, 49),
                bg_card: Color32::from_rgb(50, 50, 59),
                bg_row: Color32::from_rgb(39, 39, 46),
                bg_disabled: Color32::from_rgb(26, 26, 30),
                border: Color32::from_rgb(92, 92, 104),
                text_main: Color32::from_rgb(242, 240, 244),
                text_muted: Color32::from_rgb(174, 172, 182),
                accent: Color32::from_rgb(232, 138, 154),
                dot_on: Color32::from_rgb(76, 208, 152),
                dot_off: Color32::from_rgb(232, 96, 108),
                danger: Color32::from_rgb(214, 62, 74),
                is_light: false,
            },
            // 狗布: warm Shiba-Inu golden cream & amber (#32)
            ThemeMode::ShibaGold => Self {
                bg_root: Color32::from_rgb(252, 244, 228),
                bg_bar: Color32::from_rgb(255, 250, 240),
                bg_card: Color32::from_rgb(255, 252, 246),
                bg_row: Color32::from_rgb(246, 235, 212),
                bg_disabled: Color32::from_rgb(230, 220, 202),
                border: Color32::from_rgb(220, 194, 148),
                text_main: Color32::from_rgb(66, 44, 22),
                text_muted: Color32::from_rgb(138, 106, 68),
                accent: Color32::from_rgb(214, 134, 38),
                dot_on: Color32::from_rgb(46, 168, 108),
                dot_off: Color32::from_rgb(214, 72, 72),
                danger: Color32::from_rgb(204, 60, 56),
                is_light: true,
            },
            // 猛男粉: soft sakura pastel pink with crisp dark berry text (#32)
            ThemeMode::MachoPink => Self {
                bg_root: Color32::from_rgb(254, 236, 243),
                bg_bar: Color32::from_rgb(255, 245, 249),
                bg_card: Color32::from_rgb(255, 249, 252),
                bg_row: Color32::from_rgb(250, 224, 235),
                bg_disabled: Color32::from_rgb(234, 212, 222),
                border: Color32::from_rgb(236, 178, 204),
                text_main: Color32::from_rgb(74, 28, 48),
                text_muted: Color32::from_rgb(144, 84, 110),
                accent: Color32::from_rgb(232, 96, 152),
                dot_on: Color32::from_rgb(42, 178, 122),
                dot_off: Color32::from_rgb(220, 68, 92),
                danger: Color32::from_rgb(208, 52, 78),
                is_light: true,
            },
            // 青椒: deep emerald green (#32)
            ThemeMode::GreenPepper => Self {
                bg_root: Color32::from_rgb(14, 28, 22),
                bg_bar: Color32::from_rgb(19, 37, 29),
                bg_card: Color32::from_rgb(24, 46, 36),
                bg_row: Color32::from_rgb(18, 35, 27),
                bg_disabled: Color32::from_rgb(10, 20, 16),
                border: Color32::from_rgb(52, 96, 74),
                text_main: Color32::from_rgb(234, 252, 242),
                text_muted: Color32::from_rgb(142, 188, 164),
                accent: Color32::from_rgb(76, 214, 134),
                dot_on: Color32::from_rgb(84, 228, 148),
                dot_off: Color32::from_rgb(232, 92, 98),
                danger: Color32::from_rgb(210, 62, 68),
                is_light: false,
            },
            // 暗黑死神: pitch dark with subtle crimson-rose accent (#32)
            ThemeMode::DarkReaper => Self {
                bg_root: Color32::from_rgb(14, 11, 14),
                bg_bar: Color32::from_rgb(21, 15, 20),
                bg_card: Color32::from_rgb(28, 19, 26),
                bg_row: Color32::from_rgb(20, 14, 19),
                bg_disabled: Color32::from_rgb(10, 8, 10),
                border: Color32::from_rgb(78, 42, 56),
                text_main: Color32::from_rgb(246, 236, 240),
                text_muted: Color32::from_rgb(172, 136, 148),
                accent: Color32::from_rgb(228, 78, 116),
                dot_on: Color32::from_rgb(72, 208, 146),
                dot_off: Color32::from_rgb(236, 78, 96),
                danger: Color32::from_rgb(204, 42, 68),
                is_light: false,
            },
            // 幻紫: 柔霧淺幻紫（線條柔和清晰、不刺眼）
            _ => Self {
                bg_root: Color32::from_rgb(243, 239, 249),
                bg_bar: Color32::from_rgb(234, 227, 245),
                bg_card: Color32::from_rgb(250, 247, 253),
                bg_row: Color32::from_rgb(239, 233, 247),
                bg_disabled: Color32::from_rgb(220, 213, 231),
                border: Color32::from_rgb(200, 185, 224),
                text_main: Color32::from_rgb(48, 38, 66),
                text_muted: Color32::from_rgb(114, 98, 140),
                accent: Color32::from_rgb(158, 98, 214),
                dot_on: Color32::from_rgb(60, 178, 134),
                dot_off: Color32::from_rgb(218, 84, 118),
                danger: Color32::from_rgb(212, 78, 112),
                is_light: true,
            },
        }
    }

    pub fn swatches(&self) -> [Color32; 4] {
        [self.bg_root, self.bg_card, self.accent, self.text_main]
    }

    pub fn accent_fg(&self) -> Color32 {
        let luma = 0.299 * self.accent.r() as f32
            + 0.587 * self.accent.g() as f32
            + 0.114 * self.accent.b() as f32;
        if luma > 165.0 {
            Color32::from_rgb(22, 22, 26)
        } else {
            Color32::WHITE
        }
    }

    pub fn styled(&self, text: impl Into<String>, role: TextRole, active: bool) -> RichText {
        let rt = RichText::new(text);
        match role {
            TextRole::Title => rt.size(15.5).strong().color(self.accent),
            TextRole::Heading1 => {
                rt.size(13.5)
                    .strong()
                    .color(if active { self.accent } else { self.text_main })
            }
            TextRole::Heading2 => {
                rt.size(12.5)
                    .strong()
                    .color(if active { self.accent } else { self.text_main })
            }
            TextRole::Option => {
                if active {
                    rt.size(12.0).strong().color(self.accent)
                } else {
                    rt.size(12.0).color(self.text_muted)
                }
            }
        }
    }

    pub fn soft_border(&self) -> Color32 {
        mix_color(self.bg_card, self.border, 0.54)
    }

    pub fn input_border(&self) -> Color32 {
        mix_color(self.bg_card, self.border, 0.78)
    }

    pub fn disabled_fill(&self) -> Color32 {
        if self.is_light {
            mix_color(self.bg_disabled, Color32::from_rgb(154, 148, 168), 0.14)
        } else {
            self.bg_disabled
        }
    }

    pub fn disabled_hover_fill(&self) -> Color32 {
        let dis = self.disabled_fill();
        if self.is_light {
            mix_color(dis, self.text_muted, 0.10)
        } else {
            mix_color(dis, self.border, 0.18)
        }
    }

    /// Unified row/card fill & stroke for enabled vs disabled items:
    /// - Disabled hover stays strictly muted in the disabled color family (never turns bright like enabled!)
    /// - Disabled selection mixes `disabled_fill` + `accent` so both "disabled" and "selected" are unmistakable!
    pub fn item_surface(
        &self,
        enabled_base: Color32,
        enabled: bool,
        selected: bool,
        hovered: bool,
    ) -> (Color32, Stroke) {
        if enabled {
            if selected {
                (
                    mix_color(
                        enabled_base,
                        self.accent,
                        if self.is_light { 0.18 } else { 0.24 },
                    ),
                    Stroke::new(1.3_f32, self.accent),
                )
            } else if hovered {
                (
                    mix_color(
                        enabled_base,
                        self.accent,
                        if self.is_light { 0.07 } else { 0.12 },
                    ),
                    Stroke::new(0.85_f32, mix_color(self.soft_border(), self.accent, 0.42)),
                )
            } else {
                (enabled_base, Stroke::new(0.7_f32, self.soft_border()))
            }
        } else {
            let dis = self.disabled_fill();
            if selected {
                (
                    mix_color(dis, self.accent, if self.is_light { 0.34 } else { 0.36 }),
                    Stroke::new(1.35_f32, mix_color(self.text_muted, self.accent, 0.74)),
                )
            } else if hovered {
                (
                    self.disabled_hover_fill(),
                    Stroke::new(0.75_f32, mix_color(dis, self.border, 0.55)),
                )
            } else {
                (
                    dis,
                    Stroke::new(0.65_f32, mix_color(dis, self.border, 0.42)),
                )
            }
        }
    }

    /// Applies palette + text scale + UI zoom with strict foreground stroke lock (immune to Windows Dark/Light mode! #1, #29, #30)
    pub fn apply(&self, ctx: &egui::Context, text_scale: f32, ui_zoom: f32) {
        ctx.set_zoom_factor(ui_zoom.clamp(0.85, 1.50));
        let ts = text_scale.clamp(0.80, 1.45);
        ctx.options_mut(|o| {
            o.theme_preference = if self.is_light {
                egui::ThemePreference::Light
            } else {
                egui::ThemePreference::Dark
            };
        });
        // Mutate BOTH Light and Dark styles so `selectable_labels = false` prevents I-beam text cursor
        // on non-editable labels & `ⓘ` icons in every theme!
        ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
            s.interaction.tooltip_delay = 0.06;
            s.animation_time = 0.18;
            s.text_styles.insert(TextStyle::Small, FontId::proportional(10.5 * ts));
            s.text_styles.insert(TextStyle::Body, FontId::proportional(12.5 * ts));
            s.text_styles.insert(TextStyle::Button, FontId::proportional(12.5 * ts));
            s.text_styles.insert(TextStyle::Heading, FontId::proportional(15.5 * ts));
            s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0 * ts));
        });

        let soft_b = self.soft_border();
        let input_b = self.input_border();
        let mut v = if self.is_light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.window_fill = self.bg_root;
        v.window_stroke = Stroke::new(0.8_f32, soft_b);
        v.panel_fill = self.bg_root;
        v.faint_bg_color = self.bg_row;
        v.extreme_bg_color = if self.is_light {
            Color32::from_rgb(255, 255, 255)
        } else {
            self.bg_root
        };
        v.widgets.noninteractive.bg_fill = self.bg_card;
        v.widgets.noninteractive.bg_stroke = Stroke::new(0.7_f32, soft_b);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        v.widgets.inactive.bg_fill = self.bg_row;
        v.widgets.inactive.weak_bg_fill = self.bg_row;
        v.widgets.inactive.bg_stroke = Stroke::new(0.7_f32, input_b);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        v.widgets.hovered.bg_fill = mix_color(
            self.bg_row,
            self.accent,
            if self.is_light { 0.18 } else { 0.28 },
        );
        v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.widgets.hovered.bg_stroke = Stroke::new(1.15_f32, self.accent);
        v.widgets.hovered.expansion = 0.5;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        v.widgets.active.bg_fill = mix_color(
            self.bg_row,
            self.accent,
            if self.is_light { 0.22 } else { 0.30 },
        );
        v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
        v.widgets.active.bg_stroke = Stroke::new(1.1_f32, self.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        v.widgets.open.bg_fill = self.bg_card;
        v.widgets.open.bg_stroke = Stroke::new(0.95_f32, self.accent);
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, self.text_main);
        v.selection.bg_fill = Color32::from_rgba_unmultiplied(
            self.accent.r(),
            self.accent.g(),
            self.accent.b(),
            if self.is_light { 88 } else { 110 },
        );
        v.selection.stroke = Stroke::new(1.25_f32, self.accent);
        v.override_text_color = Some(self.text_main);
        ctx.set_visuals_of(egui::Theme::Dark, v.clone());
        ctx.set_visuals_of(egui::Theme::Light, v);
    }

    pub fn card(&self) -> egui::Frame {
        egui::Frame::none()
            .fill(self.bg_card)
            .rounding(Rounding::same(8.0))
            .stroke(Stroke::new(0.75_f32, self.soft_border()))
            .inner_margin(egui::Margin::same(11.0))
    }

    pub fn row(&self, highlighted: bool) -> egui::Frame {
        let (fill, stroke) = self.item_surface(self.bg_row, true, highlighted, false);
        egui::Frame::none()
            .fill(fill)
            .rounding(Rounding::same(6.0))
            .stroke(stroke)
            .inner_margin(egui::Margin::symmetric(9.0, 5.0))
    }
}

/// Cute Mac-style Diagonal White/Black Split Preview Card for `Auto` theme!
pub fn draw_auto_theme_preview_card(
    ui: &mut egui::Ui,
    name: &str,
    selected: bool,
    app_pal: &Palette,
) -> egui::Response {
    let size = Vec2::new(132.0, 92.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let border_col = if selected {
            app_pal.accent
        } else if resp.hovered() {
            app_pal.accent.linear_multiply(0.7)
        } else {
            Color32::from_rgb(128, 128, 136)
        };
        let border_w = if selected { 2.2_f32 } else { 1.1_f32 };

        // Base fill White + Diagonal Black bottom-right triangle split!
        let inner = rect.shrink(1.0);
        p.rect_filled(rect, Rounding::same(8.0), Color32::from_rgb(250, 250, 252));
        let dark_tri = egui::Shape::convex_polygon(
            vec![
                Pos2::new(inner.right(), inner.top()),
                Pos2::new(inner.right(), inner.bottom()),
                Pos2::new(inner.left(), inner.bottom()),
            ],
            Color32::from_rgb(18, 18, 22),
            Stroke::NONE,
        );
        p.add(dark_tri);

        // Crisp diagonal divider line
        p.line_segment(
            [
                Pos2::new(inner.left() + 2.0, inner.bottom() - 2.0),
                Pos2::new(inner.right() - 2.0, inner.top() + 2.0),
            ],
            Stroke::new(1.4_f32, Color32::from_rgb(142, 146, 156)),
        );

        // 3 Mac traffic lights at top-left (on the white side)
        let cy = rect.top() + 9.0;
        p.circle_filled(Pos2::new(rect.left() + 9.0, cy), 3.0, Color32::from_rgb(255, 95, 86));
        p.circle_filled(Pos2::new(rect.left() + 18.0, cy), 3.0, Color32::from_rgb(255, 189, 46));
        p.circle_filled(Pos2::new(rect.left() + 27.0, cy), 3.0, Color32::from_rgb(39, 201, 63));

        // Mini light card badge (top-left) & mini dark card badge (bottom-right)
        p.rect(
            Rect::from_min_size(rect.min + Vec2::new(10.0, 22.0), Vec2::new(40.0, 22.0)),
            Rounding::same(4.0),
            Color32::WHITE,
            Stroke::new(0.8_f32, Color32::from_rgb(206, 208, 214)),
        );
        p.rect_filled(
            Rect::from_min_size(rect.min + Vec2::new(15.0, 28.0), Vec2::new(22.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgb(48, 50, 56),
        );
        p.rect(
            Rect::from_min_size(rect.min + Vec2::new(82.0, 40.0), Vec2::new(40.0, 22.0)),
            Rounding::same(4.0),
            Color32::from_rgb(30, 30, 36),
            Stroke::new(0.8_f32, Color32::from_rgb(70, 72, 80)),
        );
        p.rect_filled(
            Rect::from_min_size(rect.min + Vec2::new(87.0, 46.0), Vec2::new(22.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgb(232, 234, 240),
        );

        // Footer label pill + white/black swatches
        let footer_y = rect.bottom() - 12.0;
        p.text(
            Pos2::new(rect.left() + 8.0, footer_y),
            egui::Align2::LEFT_CENTER,
            name,
            FontId::proportional(11.0),
            Color32::from_rgb(242, 244, 248),
        );
        p.circle(
            Pos2::new(rect.right() - 22.0, footer_y),
            4.2,
            Color32::WHITE,
            Stroke::new(0.9_f32, Color32::from_rgb(130, 130, 138)),
        );
        p.circle(
            Pos2::new(rect.right() - 10.0, footer_y),
            4.2,
            Color32::from_rgb(16, 16, 20),
            Stroke::new(0.9_f32, Color32::from_rgb(180, 182, 190)),
        );

        // Outer rounded border
        p.rect_stroke(rect, Rounding::same(8.0), Stroke::new(border_w, border_col));
    }
    resp
}

/// Cute Mac-style Mini Window Preview Card for each theme (#34)
pub fn draw_theme_preview_card(
    ui: &mut egui::Ui,
    name: &str,
    preview_pal: &Palette,
    selected: bool,
    app_pal: &Palette,
) -> egui::Response {
    let size = Vec2::new(132.0, 92.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let border_col = if selected {
            app_pal.accent
        } else if resp.hovered() {
            app_pal.accent.linear_multiply(0.7)
        } else {
            preview_pal.border
        };
        let border_w = if selected { 2.2_f32 } else { 1.1_f32 };

        // Mini window outer shell
        p.rect(
            rect,
            Rounding::same(8.0),
            preview_pal.bg_root,
            Stroke::new(border_w, border_col),
        );

        // Mini Mac titlebar with 3 traffic lights
        let bar = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + 18.0));
        p.rect_filled(
            bar,
            Rounding {
                nw: 8.0,
                ne: 8.0,
                sw: 0.0,
                se: 0.0,
            },
            preview_pal.bg_bar,
        );
        let cy = bar.center().y;
        p.circle_filled(Pos2::new(bar.left() + 9.0, cy), 3.0, Color32::from_rgb(255, 95, 86));
        p.circle_filled(Pos2::new(bar.left() + 18.0, cy), 3.0, Color32::from_rgb(255, 189, 46));
        p.circle_filled(Pos2::new(bar.left() + 27.0, cy), 3.0, Color32::from_rgb(39, 201, 63));

        // Mini sidebar + card preview
        let content = Rect::from_min_max(
            Pos2::new(rect.left() + 6.0, bar.bottom() + 5.0),
            Pos2::new(rect.right() - 6.0, rect.bottom() - 24.0),
        );
        let side = Rect::from_min_max(content.min, Pos2::new(content.left() + 26.0, content.bottom()));
        p.rect_filled(side, Rounding::same(4.0), preview_pal.bg_bar);
        p.rect_filled(
            Rect::from_min_size(side.min + Vec2::new(3.0, 4.0), Vec2::new(20.0, 6.0)),
            Rounding::same(2.0),
            preview_pal.accent,
        );
        p.rect_filled(
            Rect::from_min_size(side.min + Vec2::new(3.0, 14.0), Vec2::new(16.0, 5.0)),
            Rounding::same(2.0),
            preview_pal.text_muted.linear_multiply(0.5),
        );

        let card = Rect::from_min_max(
            Pos2::new(side.right() + 5.0, content.top()),
            content.max,
        );
        p.rect(
            card,
            Rounding::same(4.0),
            preview_pal.bg_card,
            Stroke::new(0.8_f32, preview_pal.border),
        );
        // Mini text + accent pill inside card
        p.rect_filled(
            Rect::from_min_size(card.min + Vec2::new(5.0, 6.0), Vec2::new(42.0, 5.0)),
            Rounding::same(2.0),
            preview_pal.text_main,
        );
        p.rect_filled(
            Rect::from_min_size(card.min + Vec2::new(5.0, 15.0), Vec2::new(58.0, 10.0)),
            Rounding::same(3.0),
            preview_pal.bg_row,
        );
        p.rect_filled(
            Rect::from_min_size(card.min + Vec2::new(52.0, 5.0), Vec2::new(18.0, 7.0)),
            Rounding::same(3.0),
            preview_pal.accent,
        );

        // Bottom strip: theme name + 4 swatch circles
        let footer_y = rect.bottom() - 12.0;
        p.text(
            Pos2::new(rect.left() + 8.0, footer_y),
            egui::Align2::LEFT_CENTER,
            name,
            FontId::proportional(11.0),
            preview_pal.text_main,
        );
        let swatches = preview_pal.swatches();
        for (i, sw) in swatches.iter().enumerate() {
            let cx = rect.right() - 10.0 - ((3 - i) as f32) * 11.0;
            p.circle(
                Pos2::new(cx, footer_y),
                4.0,
                *sw,
                Stroke::new(0.8_f32, preview_pal.border),
            );
        }
    }
    resp
}

/// Subtle fade-out glow border on newly added or jumped-to items (#7, #13)
pub fn paint_new_item_glow(ui: &egui::Ui, rect: Rect, elapsed_secs: f32, pal: &Palette) {
    let dur = 1.4_f32;
    if elapsed_secs >= dur {
        return;
    }
    let alpha = (1.0 - elapsed_secs / dur).powf(1.3).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_stroke(
        rect.expand(1.5),
        Rounding::same(7.0),
        Stroke::new(2.4_f32, pal.accent.linear_multiply(alpha)),
    );
    p.rect_filled(
        rect,
        Rounding::same(6.0),
        pal.accent.linear_multiply(0.14 * alpha),
    );
    ui.ctx().request_repaint();
}

/// Narrow, unified-color text option selector (uniform 22px height)
pub fn compact_text_option(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    pal: &Palette,
) -> egui::Response {
    let text = pal.styled(label, TextRole::Option, selected);
    ui.add(
        egui::Button::new(text)
            .fill(if selected {
                mix_color(
                    pal.bg_card,
                    pal.accent,
                    if pal.is_light { 0.16 } else { 0.24 },
                )
            } else {
                Color32::TRANSPARENT
            })
            .stroke(if selected {
                Stroke::new(0.85_f32, mix_color(pal.soft_border(), pal.accent, 0.55))
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(5.0))
            .min_size(Vec2::new(0.0, 22.0)),
    )
}

/// Constant-height open drop-slot placeholder (zero height jump = zero flicker during drag-reorder!)
pub fn draw_drop_slot_placeholder(
    ui: &mut egui::Ui,
    _id_salt: impl std::hash::Hash,
    h: f32,
    pal: &Palette,
) -> Rect {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::hover());
    ui.painter().rect(
        rect,
        Rounding::same(6.0),
        pal.accent.linear_multiply(0.14),
        Stroke::new(1.5_f32, pal.accent),
    );
    ui.add_space(4.0);
    rect
}

/// Custom-painted pixel-centered vector crosshair button
pub fn crosshair_button(ui: &mut egui::Ui, size: f32, bg: Color32, fg: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if resp.hovered() {
            bg.linear_multiply(1.12)
        } else {
            bg
        };
        p.rect_filled(rect, Rounding::same(6.0), fill);
        let c = rect.center();
        let r = size * 0.27;
        let arm = size * 0.36;
        let st = Stroke::new(1.6_f32, fg);
        p.circle_stroke(c, r, st);
        p.line_segment([Pos2::new(c.x - arm, c.y), Pos2::new(c.x + arm, c.y)], st);
        p.line_segment([Pos2::new(c.x, c.y - arm), Pos2::new(c.x, c.y + arm)], st);
    }
    resp
}

pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, pal: &Palette) -> egui::Response {
    let desired_size = Vec2::new(40.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = 0.5 * rect.height();
        let bg = if *on {
            pal.dot_on
        } else if pal.is_light {
            Color32::from_rgb(190, 196, 208)
        } else {
            Color32::from_rgb(66, 68, 82)
        };
        ui.painter().rect_filled(rect, radius, bg);
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        ui.painter()
            .circle_filled(Pos2::new(circle_x, rect.center().y), 0.78 * radius, Color32::WHITE);
    }
    response
}

/// Consistent red delete button across the entire app (uniform 22px height)
pub fn red_delete_button(ui: &mut egui::Ui, label: &str, pal: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE).size(12.0))
            .fill(pal.danger)
            .rounding(Rounding::same(5.0))
            .min_size(Vec2::new(0.0, 22.0)),
    )
}

#[derive(Default)]
struct SimulatedState {
    held: HashSet<KeyCode>,
    step_down: HashSet<KeyCode>,
    step_up: HashSet<KeyCode>,
    step_tap: HashSet<KeyCode>,
    scroll_up: bool,
    scroll_down: bool,
    move_pos: Option<(i32, i32)>,
    move_rel: Option<(i32, i32)>,
}

fn simulate_until_step(
    steps: &[MacroStep],
    bindings: &[KeyBinding],
    target_idx: usize,
) -> SimulatedState {
    let mut sim = SimulatedState::default();
    for (i, st) in steps.iter().enumerate().take(target_idx + 1) {
        if !st.enabled {
            continue;
        }
        let is_cur = i == target_idx;
        let mut apply_key = |k: KeyCode, pm: PressMode| match pm {
            PressMode::Down => {
                if is_cur {
                    sim.step_down.insert(k);
                } else {
                    sim.held.insert(k);
                }
            }
            PressMode::Up => {
                sim.held.remove(&k);
                if is_cur {
                    sim.step_up.insert(k);
                }
            }
            PressMode::Tap => {
                if is_cur {
                    sim.step_tap.insert(k);
                }
            }
        };

        match &st.action {
            MacroAction::KeyTap {
                combo, press_mode, ..
            } => {
                if combo.key == KeyCode::ScrollUp && is_cur {
                    sim.scroll_up = true;
                } else if combo.key == KeyCode::ScrollDown && is_cur {
                    sim.scroll_down = true;
                } else {
                    apply_key(combo.key, *press_mode);
                }
            }
            MacroAction::KeyDown { combo } => apply_key(combo.key, PressMode::Down),
            MacroAction::KeyUp { combo } => apply_key(combo.key, PressMode::Up),
            MacroAction::NamedTap {
                action_name,
                press_mode,
                ..
            } => {
                if let Some(b) = bindings.iter().find(|b| b.name == *action_name) {
                    apply_key(b.combo.key, *press_mode);
                }
            }
            MacroAction::Mouse {
                kind, press_mode, ..
            } => match kind {
                MouseActionKind::Left => apply_key(KeyCode::MouseLeft, *press_mode),
                MouseActionKind::Right => apply_key(KeyCode::MouseRight, *press_mode),
                MouseActionKind::Middle => apply_key(KeyCode::MouseMiddle, *press_mode),
                MouseActionKind::ScrollUp if is_cur => sim.scroll_up = true,
                MouseActionKind::ScrollDown if is_cur => sim.scroll_down = true,
                _ => {}
            },
            MacroAction::MouseClick {
                button, press_mode, ..
            } => {
                let k = match button {
                    MouseButton::Left => KeyCode::MouseLeft,
                    MouseButton::Right => KeyCode::MouseRight,
                    MouseButton::Middle => KeyCode::MouseMiddle,
                };
                apply_key(k, *press_mode);
            }
            MacroAction::MouseScroll { up, .. } if is_cur => {
                if *up {
                    sim.scroll_up = true;
                } else {
                    sim.scroll_down = true;
                }
            }
            MacroAction::MouseMoveAbs { x, y, .. } if is_cur => {
                sim.move_pos = Some((*x, *y));
            }
            MacroAction::MouseMoveRel { dx, dy, .. } if is_cur => {
                sim.move_rel = Some((*dx, *dy));
            }
            _ => {}
        }
    }
    sim
}

fn state_colors(pal: &Palette) -> (Color32, Color32, Color32, Color32) {
    (
        pal.accent,
        Color32::from_rgb(56, 212, 132),
        Color32::from_rgb(246, 178, 66),
        Color32::from_rgb(192, 126, 255),
    )
}

fn key_matches_set(kc: KeyCode, set: &HashSet<KeyCode>) -> bool {
    if set.contains(&kc) {
        return true;
    }
    match kc {
        KeyCode::LCtrl | KeyCode::RCtrl => set.contains(&KeyCode::Ctrl),
        KeyCode::LAlt | KeyCode::RAlt => set.contains(&KeyCode::Alt),
        KeyCode::LShift | KeyCode::RShift => set.contains(&KeyCode::Shift),
        _ => false,
    }
}

fn key_paint_colors(
    kc: KeyCode,
    sim: &SimulatedState,
    detailed: bool,
    pal: &Palette,
) -> (Color32, Color32) {
    let (col_held, col_down, col_up, col_tap) = state_colors(pal);
    if !detailed {
        // Simple mode (default): binary Pressed vs Unpressed only!
        let pressed = key_matches_set(kc, &sim.held)
            || key_matches_set(kc, &sim.step_down)
            || key_matches_set(kc, &sim.step_tap);
        return if pressed {
            (pal.accent, pal.accent_fg())
        } else {
            (pal.bg_row, pal.text_muted)
        };
    }
    if key_matches_set(kc, &sim.step_down) {
        (col_down, Color32::from_rgb(12, 16, 14))
    } else if key_matches_set(kc, &sim.step_up) {
        (col_up, Color32::from_rgb(20, 16, 10))
    } else if key_matches_set(kc, &sim.step_tap) {
        (col_tap, Color32::WHITE)
    } else if key_matches_set(kc, &sim.held) {
        (col_held, pal.accent_fg())
    } else {
        (pal.bg_row, pal.text_muted)
    }
}

fn paint_keycap(
    ui: &mut egui::Ui,
    kc: KeyCode,
    lbl: &str,
    w: f32,
    sim: &SimulatedState,
    detailed: bool,
    pal: &Palette,
) {
    let (bg, fg) = key_paint_colors(kc, sim, detailed, pal);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), egui::Sense::hover());
    ui.painter().rect(
        rect,
        Rounding::same(3.5),
        bg,
        Stroke::new(0.7_f32, pal.soft_border()),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        lbl,
        FontId::proportional(9.0),
        fg,
    );
}

fn draw_tkl_keyboard(ui: &mut egui::Ui, sim: &SimulatedState, detailed: bool, pal: &Palette) {
    let main_rows: &[&[(KeyCode, &str, f32)]] = &[
        &[
            (KeyCode::Escape, "Esc", 24.0),
            (KeyCode::F1, "F1", 19.0), (KeyCode::F2, "F2", 19.0), (KeyCode::F3, "F3", 19.0), (KeyCode::F4, "F4", 19.0),
            (KeyCode::F5, "F5", 19.0), (KeyCode::F6, "F6", 19.0), (KeyCode::F7, "F7", 19.0), (KeyCode::F8, "F8", 19.0),
            (KeyCode::F9, "F9", 23.5), (KeyCode::F10, "F10", 23.5), (KeyCode::F11, "F11", 23.5), (KeyCode::F12, "F12", 23.5),
        ],
        &[
            (KeyCode::Grave, "`", 18.0),
            (KeyCode::Num1, "1", 18.0), (KeyCode::Num2, "2", 18.0), (KeyCode::Num3, "3", 18.0),
            (KeyCode::Num4, "4", 18.0), (KeyCode::Num5, "5", 18.0), (KeyCode::Num6, "6", 18.0),
            (KeyCode::Num7, "7", 18.0), (KeyCode::Num8, "8", 18.0), (KeyCode::Num9, "9", 18.0),
            (KeyCode::Num0, "0", 18.0), (KeyCode::Minus, "-", 18.0), (KeyCode::Equal, "=", 18.0),
            (KeyCode::Backspace, "Bksp", 34.0),
        ],
        &[
            (KeyCode::Tab, "Tab", 28.0),
            (KeyCode::Q, "Q", 18.0), (KeyCode::W, "W", 18.0), (KeyCode::E, "E", 18.0),
            (KeyCode::R, "R", 18.0), (KeyCode::T, "T", 18.0), (KeyCode::Y, "Y", 18.0),
            (KeyCode::U, "U", 18.0), (KeyCode::I, "I", 18.0), (KeyCode::O, "O", 18.0),
            (KeyCode::P, "P", 18.0), (KeyCode::BracketLeft, "[", 18.0), (KeyCode::BracketRight, "]", 18.0),
            (KeyCode::Backslash, "\\", 24.0),
        ],
        &[
            (KeyCode::CapsLock, "Caps", 34.0),
            (KeyCode::A, "A", 18.0), (KeyCode::S, "S", 18.0), (KeyCode::D, "D", 18.0),
            (KeyCode::F, "F", 18.0), (KeyCode::G, "G", 18.0), (KeyCode::H, "H", 18.0),
            (KeyCode::J, "J", 18.0), (KeyCode::K, "K", 18.0), (KeyCode::L, "L", 18.0),
            (KeyCode::Semicolon, ";", 18.0), (KeyCode::Quote, "'", 18.0),
            (KeyCode::Enter, "Enter", 38.0),
        ],
        &[
            (KeyCode::LShift, "Shift", 44.0),
            (KeyCode::Z, "Z", 18.0), (KeyCode::X, "X", 18.0), (KeyCode::C, "C", 18.0),
            (KeyCode::V, "V", 18.0), (KeyCode::B, "B", 18.0), (KeyCode::N, "N", 18.0),
            (KeyCode::M, "M", 18.0), (KeyCode::Comma, ",", 18.0), (KeyCode::Period, ".", 18.0),
            (KeyCode::Slash, "/", 18.0),
            (KeyCode::RShift, "Shift", 48.0),
        ],
        &[
            (KeyCode::LCtrl, "Ctrl", 28.0),
            (KeyCode::Win, "Win", 22.0),
            (KeyCode::LAlt, "Alt", 22.0),
            (KeyCode::Space, "Space", 112.0),
            (KeyCode::RAlt, "Alt", 22.0),
            (KeyCode::RWin, "Win", 22.0),
            (KeyCode::Apps, "Menu", 24.0),
            (KeyCode::RCtrl, "Ctrl", 28.0),
        ],
    ];

    let right_rows: &[&[Option<(KeyCode, &str)>]] = &[
        &[
            Some((KeyCode::PrintScreen, "Prt")),
            Some((KeyCode::ScrollLock, "Scr")),
            Some((KeyCode::Pause, "Pau")),
        ],
        &[
            Some((KeyCode::Insert, "Ins")),
            Some((KeyCode::Home, "Hm")),
            Some((KeyCode::PageUp, "PU")),
        ],
        &[
            Some((KeyCode::Delete, "Del")),
            Some((KeyCode::End, "End")),
            Some((KeyCode::PageDown, "PD")),
        ],
        &[None, None, None],
        &[None, Some((KeyCode::Up, "↑")), None],
        &[
            Some((KeyCode::Left, "←")),
            Some((KeyCode::Down, "↓")),
            Some((KeyCode::Right, "→")),
        ],
    ];

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for row_idx in 0..6 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(kc, lbl, w) in main_rows[row_idx] {
                    paint_keycap(ui, kc, lbl, w, sim, detailed, pal);
                }
                ui.add_space(8.0);
                for slot in right_rows[row_idx] {
                    if let Some((kc, lbl)) = *slot {
                        paint_keycap(ui, kc, lbl, 22.0, sim, detailed, pal);
                    } else {
                        ui.allocate_exact_size(Vec2::new(22.0, 18.0), egui::Sense::hover());
                    }
                }
            });
        }
    });
}

fn draw_mouse_visual(
    ui: &mut egui::Ui,
    sim: &SimulatedState,
    detailed: bool,
    mouse_l: &str,
    mouse_r: &str,
    pal: &Palette,
) {
    let (_, _, _, col_tap) = state_colors(pal);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 122.0), egui::Sense::hover());
    let p = ui.painter();

    let soft_b = pal.soft_border();
    let body = Rect::from_min_size(rect.min + Vec2::new(14.0, 4.0), Vec2::new(72.0, 108.0));
    p.rect(
        body,
        Rounding::same(28.0),
        pal.bg_row,
        Stroke::new(1.0_f32, soft_b),
    );

    let (lbg, lfg) = key_paint_colors(KeyCode::MouseLeft, sim, detailed, pal);
    let lbtn = Rect::from_min_max(
        Pos2::new(body.left() + 4.0, body.top() + 4.0),
        Pos2::new(body.center().x - 2.0, body.top() + 46.0),
    );
    p.rect(lbtn, Rounding::same(14.0), lbg, Stroke::new(0.7_f32, soft_b));
    p.text(lbtn.center(), egui::Align2::CENTER_CENTER, mouse_l, FontId::proportional(10.5), lfg);

    let (rbg, rfg) = key_paint_colors(KeyCode::MouseRight, sim, detailed, pal);
    let rbtn = Rect::from_min_max(
        Pos2::new(body.center().x + 2.0, body.top() + 4.0),
        Pos2::new(body.right() - 4.0, body.top() + 46.0),
    );
    p.rect(rbtn, Rounding::same(14.0), rbg, Stroke::new(0.7_f32, soft_b));
    p.text(rbtn.center(), egui::Align2::CENTER_CENTER, mouse_r, FontId::proportional(10.5), rfg);

    let (mbg, mfg) = if sim.scroll_up || sim.scroll_down {
        if detailed {
            (col_tap, Color32::WHITE)
        } else {
            (pal.accent, pal.accent_fg())
        }
    } else {
        key_paint_colors(KeyCode::MouseMiddle, sim, detailed, pal)
    };
    let wheel = Rect::from_center_size(Pos2::new(body.center().x, body.top() + 26.0), Vec2::new(12.0, 26.0));
    p.rect(wheel, Rounding::same(5.0), mbg, Stroke::new(0.7_f32, soft_b));
    let w_txt = if sim.scroll_up {
        "▲"
    } else if sim.scroll_down {
        "▼"
    } else {
        "●"
    };
    p.text(wheel.center(), egui::Align2::CENTER_CENTER, w_txt, FontId::proportional(9.0), mfg);

    let (x1bg, x1fg) = key_paint_colors(KeyCode::MouseX1, sim, detailed, pal);
    let x1 = Rect::from_min_size(Pos2::new(rect.left() + 2.0, body.top() + 48.0), Vec2::new(11.0, 18.0));
    p.rect(x1, Rounding::same(3.0), x1bg, Stroke::new(0.7_f32, soft_b));
    p.text(x1.center(), egui::Align2::CENTER_CENTER, "4", FontId::proportional(8.5), x1fg);

    let (x2bg, x2fg) = key_paint_colors(KeyCode::MouseX2, sim, detailed, pal);
    let x2 = Rect::from_min_size(Pos2::new(rect.left() + 2.0, body.top() + 70.0), Vec2::new(11.0, 18.0));
    p.rect(x2, Rounding::same(3.0), x2bg, Stroke::new(0.7_f32, soft_b));
    p.text(x2.center(), egui::Align2::CENTER_CENTER, "5", FontId::proportional(8.5), x2fg);

    if let Some((dx, dy)) = sim.move_rel {
        let center = Pos2::new(body.center().x, body.bottom() - 32.0);
        let radius = 19.0_f32;
        let ring_bg = mix_color(pal.bg_row, pal.accent, 0.08);
        p.circle(center, radius, ring_bg, Stroke::new(1.1_f32, pal.accent));
        // Subtle crosshair axes
        let axis_col = soft_b;
        p.line_segment(
            [Pos2::new(center.x - radius + 3.0, center.y), Pos2::new(center.x + radius - 3.0, center.y)],
            Stroke::new(0.6_f32, axis_col),
        );
        p.line_segment(
            [Pos2::new(center.x, center.y - radius + 3.0), Pos2::new(center.x, center.y + radius - 3.0)],
            Stroke::new(0.6_f32, axis_col),
        );
        let fx = dx as f32;
        let fy = dy as f32;
        let mag = fx.hypot(fy);
        let knob = if mag > 0.01 {
            let max_r = radius - 4.5;
            let len = (mag / 100.0).clamp(0.0, 1.0) * max_r;
            let len = len.max(5.0_f32.min(max_r));
            Pos2::new(center.x + (fx / mag) * len, center.y + (fy / mag) * len)
        } else {
            center
        };
        if mag > 0.01 {
            p.line_segment([center, knob], Stroke::new(2.0_f32, pal.accent));
        }
        p.circle_filled(knob, 4.0, pal.accent);
        p.text(
            Pos2::new(body.center().x, body.bottom() - 7.0),
            egui::Align2::CENTER_CENTER,
            format!("{:+},{:+}", dx, dy),
            FontId::proportional(8.5),
            pal.accent,
        );
    } else if let Some((mx, my)) = sim.move_pos {
        p.text(
            Pos2::new(body.center().x, body.bottom() - 22.0),
            egui::Align2::CENTER_CENTER,
            format!("{},{}", mx, my),
            FontId::proportional(9.5),
            pal.accent,
        );
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlaybackSegment {
    pub step_idx: usize,
    pub start_ms: f64,
    pub end_ms: f64,
}

#[derive(Debug, Clone)]
pub struct PlaybackTimeline {
    pub segments: Vec<PlaybackSegment>,
    pub total_ms: f64,
}

impl PlaybackTimeline {
    /// Expands enabled steps (including nested Loops capped cleanly) into a timed playback timeline (#9)
    pub fn build(steps: &[MacroStep]) -> Self {
        let mut segments = Vec::new();
        let mut cursor = 0.0_f64;
        expand_timeline(steps, 0, steps.len(), &mut segments, &mut cursor, 0);
        Self {
            segments,
            total_ms: cursor,
        }
    }

    pub fn step_at_ms(&self, pos_ms: f64) -> Option<usize> {
        if self.segments.is_empty() {
            return None;
        }
        let clamped = pos_ms.clamp(0.0, self.total_ms);
        for seg in &self.segments {
            if clamped >= seg.start_ms && clamped <= seg.end_ms {
                return Some(seg.step_idx);
            }
        }
        self.segments.last().map(|s| s.step_idx)
    }

    pub fn start_ms_for_step(&self, step_idx: usize) -> Option<f64> {
        self.segments
            .iter()
            .find(|s| s.step_idx == step_idx)
            .map(|s| s.start_ms)
    }

    pub fn step_prev_next_ms(&self, pos_ms: f64, delta: isize) -> Option<(f64, usize)> {
        if self.segments.is_empty() {
            return None;
        }
        let cur_seg = self
            .segments
            .iter()
            .position(|s| pos_ms >= s.start_ms && pos_ms <= s.end_ms)
            .unwrap_or_else(|| {
                if pos_ms <= 0.0 {
                    0
                } else {
                    self.segments.len() - 1
                }
            });
        let next_idx = (cur_seg as isize + delta)
            .clamp(0, (self.segments.len() - 1) as isize) as usize;
        let seg = self.segments[next_idx];
        Some((seg.start_ms, seg.step_idx))
    }
}

fn step_duration_preview_ms(step: &MacroStep) -> f64 {
    if !step.enabled {
        return 0.0;
    }
    match &step.action {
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
        } => match press_mode {
            PressMode::Tap => match repeat_mode {
                TapRepeatMode::Count => ((*hold_ms + *release_ms) as f64) * ((*count).max(1) as f64),
                TapRepeatMode::DurationMs => (*count).max(1) as f64,
            },
            PressMode::Down => *hold_ms as f64,
            PressMode::Up => *release_ms as f64,
        },
        MacroAction::Mouse { count, wait_ms, .. } => (*wait_ms as f64) * ((*count).max(1) as f64),
        MacroAction::MouseClick { wait_ms, .. } => *wait_ms as f64,
        MacroAction::MouseMoveAbs {
            smooth_ms,
            delay_ms,
            ..
        } => (*smooth_ms + *delay_ms) as f64,
        MacroAction::MouseScroll {
            count, interval_ms, ..
        } => (*interval_ms as f64) * ((*count).max(1) as f64),
        MacroAction::Delay { ms, max_ms } => match max_ms {
            Some(max) if *max > *ms => (*ms as f64 + *max as f64) * 0.5,
            _ => *ms as f64,
        },
        MacroAction::MouseMoveRel {
            smooth_ms,
            delay_ms,
            ..
        } => ((*smooth_ms + *delay_ms) as f64).max(10.0),
        MacroAction::KeyDown { .. } | MacroAction::KeyUp { .. } => 10.0,
        MacroAction::OpenTarget { delay_ms, .. }
        | MacroAction::SendText { delay_ms, .. }
        | MacroAction::SwitchIme { delay_ms, .. } => {
            (*delay_ms as f64).max(15.0)
        }
        MacroAction::LoopStart { .. }
        | MacroAction::LoopEnd
        | MacroAction::Comment { .. } => 0.0,
    }
}

fn expand_timeline(
    steps: &[MacroStep],
    start: usize,
    end: usize,
    out: &mut Vec<PlaybackSegment>,
    cursor: &mut f64,
    depth: usize,
) {
    if depth > 6 || out.len() >= 2500 || *cursor >= 600_000.0 {
        return;
    }
    let mut i = start;
    while i < end && out.len() < 2500 && *cursor < 600_000.0 {
        let st = &steps[i];
        if !st.enabled {
            i += 1;
            continue;
        }
        if let MacroAction::LoopStart { mode, value } = st.action {
            let mut d = 1usize;
            let mut j = i + 1;
            while j < end && d > 0 {
                match steps[j].action {
                    MacroAction::LoopStart { .. } => d += 1,
                    MacroAction::LoopEnd => d -= 1,
                    _ => {}
                }
                if d > 0 {
                    j += 1;
                }
            }
            let body_start = i + 1;
            let body_end = j.min(end);
            match mode {
                LoopMode::Count => {
                    let reps = value.clamp(1, 200);
                    for _ in 0..reps {
                        if out.len() >= 2500 || *cursor >= 600_000.0 {
                            break;
                        }
                        expand_timeline(steps, body_start, body_end, out, cursor, depth + 1);
                    }
                }
                LoopMode::DurationMs => {
                    let limit = (*cursor + (value as f64)).min(600_000.0);
                    let mut guard = 0;
                    while *cursor < limit && out.len() < 2500 && guard < 200 {
                        let before = *cursor;
                        expand_timeline(steps, body_start, body_end, out, cursor, depth + 1);
                        if (*cursor - before).abs() < 0.01 {
                            *cursor = limit;
                            break;
                        }
                        guard += 1;
                    }
                }
            }
            i = (j + 1).min(end);
            continue;
        }
        if matches!(st.action, MacroAction::LoopEnd | MacroAction::Comment { .. }) {
            i += 1;
            continue;
        }
        let dur = step_duration_preview_ms(st).max(8.0);
        let seg_start = *cursor;
        *cursor += dur;
        out.push(PlaybackSegment {
            step_idx: i,
            start_ms: seg_start,
            end_ms: *cursor,
        });
        i += 1;
    }
}

pub struct PreviewPanelResult {
    pub mouse_toggled: bool,
    pub scrubbed_step: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_step_preview_bottom(
    ui: &mut egui::Ui,
    steps: &[MacroStep],
    bindings: &[KeyBinding],
    target_idx: Option<usize>,
    show_mouse: &mut bool,
    detailed: bool,
    playing: &mut bool,
    pos_ms: &mut f64,
    speed: &mut f32,
    timeline: &PlaybackTimeline,
    t: &Strings,
    pal: &Palette,
) -> PreviewPanelResult {
    let mut res = PreviewPanelResult {
        mouse_toggled: false,
        scrubbed_step: None,
    };
    let (col_held, col_down, col_up, col_tap) = state_colors(pal);
    let sim = target_idx
        .filter(|&i| i < steps.len())
        .map(|i| simulate_until_step(steps, bindings, i))
        .unwrap_or_default();

    pal.card().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let title = match target_idx {
                Some(i) if i < steps.len() => {
                    format!("{} {:02} {}", t.preview_step_prefix, i + 1, t.preview_step_suffix)
                }
                _ => t.preview_click_hint.to_string(),
            };
            ui.label(pal.styled(title, TextRole::Heading2, false));
            ui.add_space(6.0);
            if detailed {
                ui.label(RichText::new(t.preview_detail_held).size(10.5).color(col_held));
                ui.label(RichText::new(t.preview_detail_down).size(10.5).color(col_down));
                ui.label(RichText::new(t.preview_detail_up).size(10.5).color(col_up));
                ui.label(RichText::new(t.preview_detail_tap).size(10.5).color(col_tap));
            } else {
                ui.label(RichText::new(t.preview_simple_pressed).size(10.5).color(pal.accent));
                ui.label(RichText::new(t.preview_simple_unpressed).size(10.5).color(pal.text_muted));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.checkbox(show_mouse, t.preview_show_mouse).changed() {
                    res.mouse_toggled = true;
                }
            });
        });

        ui.add_space(4.0);

        // Playback Bar: [▶/⏸] [⏮] 0.42s/2.36s [===== Scrubber =====] [0.25x ▾] (single unified speed pill!)
        let total = timeline.total_ms.max(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let play_lbl = if *playing { "⏸" } else { "▶" };
            if ui
                .add(
                    egui::Button::new(RichText::new(play_lbl).size(12.0).color(pal.accent_fg()))
                        .fill(pal.accent)
                        .rounding(Rounding::same(5.0))
                        .min_size(Vec2::new(26.0, 22.0)),
                )
                .clicked()
            {
                if !*playing && *pos_ms >= total - 1.0 {
                    *pos_ms = 0.0;
                }
                *playing = !*playing;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("⏮").size(11.5))
                        .rounding(Rounding::same(5.0))
                        .min_size(Vec2::new(24.0, 22.0)),
                )
                .clicked()
            {
                *playing = false;
                *pos_ms = 0.0;
                res.scrubbed_step = timeline.step_at_ms(0.0);
            }

            let cur_s = *pos_ms / 1000.0;
            let tot_s = timeline.total_ms / 1000.0;
            ui.label(
                RichText::new(format!("{:.2}s / {:.2}s", cur_s, tot_s))
                    .size(11.0)
                    .color(pal.text_muted),
            );

            // Reserve exact room for the unified [1.00x ▾] pill on the right
            let avail_for_bar = (ui.available_width() - 80.0).max(70.0);
            ui.spacing_mut().slider_width = avail_for_bar;
            if ui
                .add(
                    egui::Slider::new(pos_ms, 0.0..=total)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                *playing = false;
                res.scrubbed_step = timeline.step_at_ms(*pos_ms);
            }

            // Single unified Speed Pill [0.25x ▾]:
            // - Scroll wheel over pill adjusts speed smoothly
            // - Click opens hybrid popover: 1-click preset grid (casual) + fine Slider/DragValue (power)
            let speed_popup_id = ui.make_persistent_id("unified_speed_popover");
            let speed_open = ui.memory(|m| m.is_popup_open(speed_popup_id));
            let sp_txt = if (*speed * 100.0).round() % 10.0 == 0.0 {
                format!("{:.1}x ▾", *speed)
            } else {
                format!("{:.2}x ▾", *speed)
            };
            let sp_btn = ui.add(
                egui::Button::new(RichText::new(sp_txt).size(11.5).color(if speed_open {
                    pal.accent_fg()
                } else {
                    pal.text_main
                }))
                .fill(if speed_open { pal.accent } else { pal.bg_row })
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(5.0))
                .min_size(Vec2::new(66.0, 22.0)),
            );
            if sp_btn.clicked() {
                ui.memory_mut(|m| m.toggle_popup(speed_popup_id));
            }
            if sp_btn.hovered() {
                let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 1.0 {
                    let step = if *speed < 0.5 { 0.05 } else { 0.25 };
                    *speed = (*speed + if scroll_y > 0.0 { step } else { -step }).clamp(0.05, 5.0);
                }
            }

            egui::popup_above_or_below_widget(
                ui,
                speed_popup_id,
                &sp_btn,
                egui::AboveOrBelow::Above,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(196.0);
                    ui.label(
                        RichText::new(t.preview_speed_title)
                            .size(11.5)
                            .strong()
                            .color(pal.text_main),
                    );
                    ui.add_space(4.0);
                    // Casual 1-click speed presets (2 neat rows)
                    for row in [
                        &[0.05_f32, 0.1, 0.25, 0.5][..],
                        &[1.0_f32, 1.5, 2.0, 5.0][..],
                    ] {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for &sp in row {
                                let active = (*speed - sp).abs() < 0.01;
                                let lbl = if (sp * 100.0).round() % 10.0 == 0.0 {
                                    format!("{:.1}x", sp)
                                } else {
                                    format!("{:.2}x", sp)
                                };
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(lbl).size(11.0).color(
                                            if active { pal.accent_fg() } else { pal.text_main },
                                        ))
                                        .fill(if active { pal.accent } else { pal.bg_row })
                                        .rounding(Rounding::same(4.0))
                                        .min_size(Vec2::new(44.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    *speed = sp;
                                }
                            }
                        });
                        ui.add_space(3.0);
                    }
                    ui.separator();
                    ui.add_space(2.0);
                    // Power-user fine continuous slider + direct numeric input (0.05x..5.00x)
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t.preview_speed_fine)
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                        ui.spacing_mut().slider_width = 104.0;
                        ui.add(
                            egui::Slider::new(speed, 0.05..=5.0)
                                .step_by(0.05)
                                .show_value(false),
                        );
                        ui.add(
                            egui::DragValue::new(speed)
                                .range(0.05..=5.0)
                                .speed(0.05)
                                .fixed_decimals(2)
                                .suffix("x"),
                        );
                    });
                },
            );
        });

        ui.add_space(4.0);

        ui.horizontal_top(|ui| {
            draw_tkl_keyboard(ui, &sim, detailed, pal);
            if *show_mouse {
                ui.add_space(10.0);
                draw_mouse_visual(ui, &sim, detailed, t.step_mouse_left, t.step_mouse_right, pal);
            }
        });
    });

    res
}
