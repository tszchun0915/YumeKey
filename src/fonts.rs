use crate::config::Language;
use egui::{FontData, FontDefinitions, FontFamily};
use std::fs;

/// Loads Windows Unicode system fonts covering Traditional Chinese, Simplified Chinese,
/// English, Korean, Thai, plus a dedicated Bold family for Notes rich text (#5).
pub fn configure_fonts(ctx: &egui::Context, preferred_lang: Language) {
    let mut fonts = FontDefinitions::default();

    let candidates: &[(&str, &str)] = &[
        ("cjk_tw", r"C:\Windows\Fonts\msjh.ttc"),
        ("cjk_tw_bold", r"C:\Windows\Fonts\msjhbd.ttc"),
        ("cjk_cn", r"C:\Windows\Fonts\msyh.ttc"),
        ("cjk_cn_bold", r"C:\Windows\Fonts\msyhbd.ttc"),
        ("cjk_cn_fb", r"C:\Windows\Fonts\simhei.ttf"),
        ("korean", r"C:\Windows\Fonts\malgun.ttf"),
        ("korean_bold", r"C:\Windows\Fonts\malgunbd.ttf"),
        ("thai", r"C:\Windows\Fonts\LeelawUI.ttf"),
        ("thai_fb", r"C:\Windows\Fonts\tahoma.ttf"),
        ("symbols", r"C:\Windows\Fonts\seguisym.ttf"),
    ];

    let mut loaded = Vec::new();
    for (name, path) in candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert((*name).to_string(), FontData::from_owned(bytes));
            loaded.push(*name);
        }
    }

    let order: Vec<&str> = match preferred_lang {
        Language::ZhTW => vec!["cjk_tw", "cjk_cn", "cjk_cn_fb", "korean", "thai", "thai_fb", "symbols"],
        Language::ZhCN => vec!["cjk_cn", "cjk_tw", "cjk_cn_fb", "korean", "thai", "thai_fb", "symbols"],
        Language::Ko => vec!["korean", "cjk_tw", "cjk_cn", "thai", "thai_fb", "symbols"],
        Language::Th => vec!["thai", "thai_fb", "cjk_tw", "cjk_cn", "korean", "symbols"],
        Language::En => vec!["cjk_tw", "cjk_cn", "korean", "thai", "thai_fb", "symbols"],
    };

    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        let mut insert_idx = 0;
        for name in &order {
            if loaded.contains(name) {
                prop.insert(insert_idx, (*name).to_string());
                insert_idx += 1;
            }
        }
    }

    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        for name in &order {
            if loaded.contains(name) {
                mono.push((*name).to_string());
            }
        }
    }

    // Dedicated Bold font family for Notes editor (#5)
    let mut bold_chain: Vec<String> = Vec::new();
    let bold_order: &[&str] = match preferred_lang {
        Language::ZhCN => &["cjk_cn_bold", "cjk_tw_bold", "korean_bold"],
        Language::Ko => &["korean_bold", "cjk_tw_bold", "cjk_cn_bold"],
        _ => &["cjk_tw_bold", "cjk_cn_bold", "korean_bold"],
    };
    for b in bold_order {
        if loaded.contains(b) {
            bold_chain.push((*b).to_string());
        }
    }
    for name in &order {
        if loaded.contains(name) {
            bold_chain.push((*name).to_string());
        }
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional).cloned() {
        for f in prop {
            if !bold_chain.contains(&f) {
                bold_chain.push(f);
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_chain);

    ctx.set_fonts(fonts);
}
