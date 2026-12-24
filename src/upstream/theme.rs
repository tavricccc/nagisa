//! 配色、字型與字重。改自岛仔的 `theme.rs`：中文改用微軟正黑體 UI。

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const WHITE: Color32 = Color32::WHITE;
pub const RED: Color32 = Color32::from_rgb(255, 105, 110);
pub const GREEN: Color32 = Color32::from_rgb(82, 214, 124);
pub const YELLOW: Color32 = Color32::from_rgb(255, 196, 61);
pub const GRAY: Color32 = Color32::from_rgb(178, 178, 186);
pub const DIM: Color32 = Color32::from_rgb(142, 142, 153);

/// 字重檔位。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum W {
    Regular,
    Semibold,
    Bold,
}

pub fn font(size: f32, w: W) -> FontId {
    match w {
        W::Regular => FontId::proportional(size),
        W::Semibold => FontId::new(size, FontFamily::Name("semibold".into())),
        W::Bold => FontId::new(size, FontFamily::Name("bold".into())),
    }
}

/// 每檔字重 = 拉丁字型 + 繁中 + 簡中 / 日文 / 韓文後備；缺哪個就跳過。
pub fn load_fonts(ctx: &egui::Context) {
    ctx.options_mut(|options| options.preload_font_glyphs = false);
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    let weights: [(FontFamily, &[(&str, u32)]); 3] = [
        (FontFamily::Proportional, &[("segoeui.ttf", 0), ("msjh.ttc", 1), ("msyh.ttc", 1), ("malgun.ttf", 0), ("seguisym.ttf", 0)]),
        (FontFamily::Name("semibold".into()), &[("seguisb.ttf", 0), ("msjhbd.ttc", 1), ("msyhbd.ttc", 1), ("malgunbd.ttf", 0), ("seguisym.ttf", 0)]),
        (FontFamily::Name("bold".into()), &[("segoeuib.ttf", 0), ("msjhbd.ttc", 1), ("msyhbd.ttc", 1), ("malgunbd.ttf", 0), ("seguisym.ttf", 0)]),
    ];
    let mut fonts = FontDefinitions::default();
    let builtin = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, files) in weights {
        let mut list = Vec::new();
        for &(name, index) in files {
            if !fonts.font_data.contains_key(name) {
                let Some(bytes) = map_font(&dir.join(name)) else { continue };
                let mut data = FontData::from_static(bytes);
                data.index = index;
                fonts.font_data.insert(name.to_owned(), Arc::new(data));
            }
            list.push(name.to_owned());
        }
        list.extend(builtin.iter().cloned());
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

/// 字型檔動輒 20 MB，用唯讀映射共用系統快取，不複製進自己的記憶體。
fn map_font(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: 系統字型唯讀開啟，映射與程序同壽命。
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(Box::leak(Box::new(map)))
}
