//! 配色、字型與字重。改自岛仔的 `theme.rs`：中文改用微軟正黑體 UI。

use crate::fonts::Face;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, FontTweak};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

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
/// `custom` 是自選字型的三種粗細，排在最前面；它沒有的字仍由後備補上。
pub fn load_fonts(ctx: &egui::Context, custom: Option<[Face; 3]>) {
    ctx.options_mut(|options| options.preload_font_glyphs = false);
    let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
    let weights: [(FontFamily, &[(&str, u32)]); 3] = [
        (FontFamily::Proportional, &[("segoeui.ttf", 0), ("msjh.ttc", 1), ("msyh.ttc", 1), ("malgun.ttf", 0), ("seguisym.ttf", 0)]),
        (FontFamily::Name("semibold".into()), &[("seguisb.ttf", 0), ("msjhbd.ttc", 1), ("msyhbd.ttc", 1), ("malgunbd.ttf", 0), ("seguisym.ttf", 0)]),
        (FontFamily::Name("bold".into()), &[("segoeuib.ttf", 0), ("msjhbd.ttc", 1), ("msyhbd.ttc", 1), ("malgunbd.ttf", 0), ("seguisym.ttf", 0)]),
    ];
    let mut fonts = FontDefinitions::default();
    let builtin = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (level, (family, files)) in weights.into_iter().enumerate() {
        let mut list = Vec::new();
        if let Some(face) = custom.as_ref().map(|faces| &faces[level]) {
            let name = format!("{}#{}", face.path.display(), face.index);
            if let Some(data) = custom_font(face, &dir.join(files[0].0)) {
                fonts.font_data.insert(name.clone(), Arc::new(data));
                list.push(name);
            }
        }
        for &(name, index) in files {
            if !fonts.font_data.contains_key(name) {
                let Some(bytes) = map_file(&dir.join(name)) else { continue };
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
pub(crate) fn map_file(path: &Path) -> Option<&'static [u8]> {
    static MAPPED: LazyLock<Mutex<HashMap<PathBuf, &'static [u8]>>> = LazyLock::new(Mutex::default);
    let mut mapped = MAPPED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(bytes) = mapped.get(path) {
        return Some(bytes);
    }
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: 系統字型唯讀開啟，映射與程序同壽命。
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    let bytes: &'static [u8] = Box::leak(Box::new(map));
    mapped.insert(path.to_owned(), bytes);
    Some(bytes)
}

/// 混用不同字型時 egui 是對齊整行的中間，不是基線；補上差距，字才會站在同一條線上。
fn custom_font(face: &Face, fallback: &Path) -> Option<FontData> {
    /// 基線在行中間以下多少，以字級為單位
    fn drop(face: &ttf_parser::Face) -> f32 {
        (f32::from(face.ascender()) + f32::from(face.descender()) - f32::from(face.line_gap())) / 2.0 / f32::from(face.units_per_em())
    }
    let bytes = map_file(&face.path)?;
    let parsed = ttf_parser::Face::parse(bytes, face.index).ok()?;
    let mut data = FontData::from_static(bytes);
    data.index = face.index;
    if let Some(other) = map_file(fallback).and_then(|b| ttf_parser::Face::parse(b, 0).ok()) {
        // egui 的比例是對「字高」而不是字級
        let tall = f32::from(parsed.height()) / f32::from(parsed.units_per_em());
        data.tweak = FontTweak { baseline_offset_factor: (drop(&other) - drop(&parsed)) / tall, ..Default::default() };
    }
    Some(data)
}

/// 換了字型：之前記住的排版都不算數。
pub fn forget_layout(ctx: &egui::Context) {
    ctx.memory_mut(|m| m.caches = Default::default());
}
