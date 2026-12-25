//! 使用者自選的字型：列出電腦裡有哪些，並找出每種粗細該用哪個檔案。
use crate::settings;
use crate::upstream::theme::map_file;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ttf_parser::Tag;
use windows::core::{w, Error, Interface, Result, HSTRING};
use windows::Win32::Foundation::DWRITE_E_NOFONT;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::LOGFONTW;

mod drawn;
mod instance;

/// 可以直接交給繪圖引擎的一種粗細。
#[derive(Clone, PartialEq, Eq)]
pub struct Face {
    pub path: PathBuf,
    pub index: u32,
}

/// 系統字型庫裡的一種粗細；可變字型另外帶著各軸的數值。
struct Source {
    face: Face,
    axes: Vec<(Tag, f32)>,
    /// 舊式介面怎麼稱呼它
    gdi: LOGFONTW,
}

/// 電腦裡裝好的字型，能寫中文的排前面。
pub fn families() -> Vec<String> {
    let mut found = unsafe { list() }.unwrap_or_else(|error| {
        eprintln!("讀不到字型清單：{error}");
        Vec::new()
    });
    found.sort_by_cached_key(|(name, chinese)| (!chinese, name.to_lowercase()));
    found.into_iter().map(|(name, _)| name).collect()
}

/// 每一種的名稱，以及能不能寫中文。
unsafe fn list() -> Result<Vec<(String, bool)>> {
    let collection = collection()?;
    let mut out = Vec::new();
    for i in 0..collection.GetFontFamilyCount() {
        let family = collection.GetFontFamily(i)?;
        let font = plain(&family)?;
        let has = |c: char| font.HasCharacter(c.into()).is_ok_and(|yes| yes.as_bool());
        // 圖示字型寫不出字
        if !font.IsSymbolFont().as_bool() && has('A') && has('7') {
            out.push((local_name(&family)?, has('的') && has('體')));
        }
    }
    Ok(out)
}

/// 有中文名稱就用中文的，例如「標楷體」。
unsafe fn local_name(family: &IDWriteFontFamily) -> Result<String> {
    let names = family.GetFamilyNames()?;
    let (mut index, mut exists) = (0, Default::default());
    for locale in [w!("zh-tw"), w!("en-us")] {
        names.FindLocaleName(locale, &mut index, &mut exists)?;
        if exists.as_bool() {
            break;
        }
        index = 0;
    }
    let mut text = vec![0; names.GetStringLength(index)? as usize + 1];
    names.GetString(index, &mut text)?;
    text.pop();
    Ok(String::from_utf16_lossy(&text))
}

unsafe fn collection() -> Result<IDWriteFontCollection> {
    let mut found = None;
    // 順便檢查有沒有剛裝好的
    factory()?.GetSystemFontCollection(&mut found, true)?;
    found.ok_or_else(Error::empty)
}

unsafe fn factory() -> Result<IDWriteFactory> {
    DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
}

unsafe fn plain(family: &IDWriteFontFamily) -> Result<IDWriteFont> {
    family.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
}

/// 一般、半粗、粗體各用哪個檔案。字型被移除或讀不懂時回傳 `None`。
pub fn faces(name: &str) -> Option<[Face; 3]> {
    // 連點好幾種時一次轉一種，不要搶處理器。
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let sources = match unsafe { find(name) } {
        Ok(sources) => sources,
        Err(error) => {
            eprintln!("找不到字型 {name}：{error}");
            return None;
        }
    };
    let mut out = Vec::new();
    for source in &sources {
        out.push(ready(source)?);
    }
    out.try_into().ok()
}

/// 一般字，以及往上加的另外兩種粗細。
unsafe fn find(name: &str) -> Result<[Source; 3]> {
    let collection = collection()?;
    let (mut index, mut exists) = (0, Default::default());
    collection.FindFamilyName(&HSTRING::from(name), &mut index, &mut exists)?;
    if !exists.as_bool() {
        return Err(Error::new(DWRITE_E_NOFONT, "沒有安裝"));
    }
    let family = collection.GetFontFamily(index)?;
    let regular = plain(&family)?;
    let gdi = factory()?.GetGdiInterop()?;
    let heavier = |by: i32| {
        let weight = DWRITE_FONT_WEIGHT((regular.GetWeight().0 + by).min(900));
        source(&gdi, &family.GetFirstMatchingFont(weight, regular.GetStretch(), regular.GetStyle())?)
    };
    Ok([source(&gdi, &regular)?, heavier(200)?, heavier(300)?])
}

unsafe fn source(gdi: &IDWriteGdiInterop, font: &IDWriteFont) -> Result<Source> {
    let (mut named, mut system) = (LOGFONTW::default(), Default::default());
    gdi.ConvertFontToLOGFONT(font, &mut named, &mut system)?;
    let face = font.CreateFontFace()?;
    let (mut count, mut file) = (1, None);
    face.GetFiles(&mut count, Some(&mut file))?;
    let file: IDWriteFontFile = file.ok_or_else(Error::empty)?;
    let (mut key, mut size) = (std::ptr::null_mut(), 0);
    file.GetReferenceKey(&mut key, &mut size)?;
    let loader: IDWriteLocalFontFileLoader = file.GetLoader()?.cast()?;
    let mut path = vec![0; loader.GetFilePathLengthFromKey(key, size)? as usize + 1];
    loader.GetFilePathFromKey(key, size, &mut path)?;
    path.pop();
    // 舊版 Windows 沒有可變字型的介面，當成一般字型。
    let mut axes = Vec::new();
    if let Ok(variable) = face.cast::<IDWriteFontFace5>() {
        if variable.HasVariations().as_bool() {
            let mut values = vec![DWRITE_FONT_AXIS_VALUE::default(); variable.GetFontAxisValueCount() as usize];
            variable.GetFontAxisValues(&mut values)?;
            axes = values.iter().map(|v| (Tag::from_bytes(&v.axisTag.0.to_le_bytes()), v.value)).collect();
        }
    }
    Ok(Source { face: Face { path: PathBuf::from(String::from_utf16_lossy(&path)), index: face.GetIndex() }, axes, gdi: named })
}

/// 確認讀得懂；繪圖引擎畫不對的先轉成一般字型，存起來下次直接用。
fn ready(source: &Source) -> Option<Face> {
    let Face { path, index } = &source.face;
    let bytes = map_file(path)?;
    let mut face = ttf_parser::Face::parse(bytes, *index).ok()?;
    // 沒有高度的字型畫不出來，繪圖引擎還會直接當掉。
    if face.ascender() <= face.descender() {
        return None;
    }
    let moved = face.variation_axes().into_iter().any(|a| source.axes.iter().any(|(tag, value)| *tag == a.tag && (value - a.def_value).abs() > 0.01));
    let mut pen = if moved { None } else { drawn::Pen::new(&source.gdi, &face) };
    if !moved && !pen.as_mut().is_some_and(|p| p.disagrees(&face)) {
        return Some(source.face.clone());
    }
    let made = settings::folder()?.join("fonts").join(format!("{}.ttf", stamp(source)?));
    if !made.exists() {
        for (tag, value) in &source.axes {
            // 檔案裡沒有的軸不必理會。
            let _ = face.set_variation(*tag, *value);
        }
        let bytes = match &mut pen {
            Some(pen) => instance::fixed(&face, |id, out| pen.draw(id, out)),
            None => outlined(&face),
        }?;
        // 別的地方同時做好了一樣可以用。
        if let Err(error) = store(&made, &bytes).or_else(|e| if made.exists() { Ok(()) } else { Err(e) }) {
            eprintln!("字型無法儲存：{error}");
            return None;
        }
    }
    ttf_parser::Face::parse(map_file(&made)?, 0).ok()?;
    Some(Face { path: made, index: 0 })
}

fn outlined(face: &ttf_parser::Face) -> Option<Vec<u8>> {
    instance::fixed(face, |id, out| {
        // 空白字沒有輪廓，留空就好。
        let _ = face.outline_glyph(id, out);
    })
}

/// 清掉轉好但沒在用的字型。
pub fn tidy(using: Option<&[Face; 3]>) {
    let Some(made) = settings::folder().and_then(|f| std::fs::read_dir(f.join("fonts")).ok()) else { return };
    for path in made.flatten().map(|f| f.path()) {
        if !using.is_some_and(|faces| faces.iter().any(|f| f.path == path)) {
            // 別的程式正開著就下次再說。
            let _ = std::fs::remove_file(path);
        }
    }
}

/// 先寫到旁邊再改名，中途被關掉也不會留下半個檔案。
fn store(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().expect("字型檔一定在資料夾裡"))?;
    let half = path.with_extension(format!("{:?}.part", (std::process::id(), std::thread::current().id())));
    std::fs::write(&half, bytes)?;
    std::fs::rename(half, path)
}

/// 原始檔案換了版本就要重做，所以把大小和時間也算進去。
fn stamp(source: &Source) -> Option<String> {
    let about = std::fs::metadata(&source.face.path).ok()?;
    let axes: Vec<_> = source.axes.iter().map(|(tag, value)| (tag.0, value.to_bits())).collect();
    let text = format!("{:?}", (&source.face.path, source.face.index, about.len(), about.modified().ok()?, axes));
    Some(Sha256::digest(text).iter().take(12).map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_font_has_three_weights_and_a_missing_one_has_none() {
        let faces = faces("Segoe UI").unwrap();
        assert!(faces[0] != faces[1] && faces[1] != faces[2]);
        assert!(super::faces("沒有這個字型").is_none());
    }

    #[test]
    fn the_list_puts_chinese_first_and_leaves_out_icons() {
        let names = families();
        let at = |name: &str| names.iter().position(|n| n == name);
        assert!(at("Segoe UI").is_some() && at("Wingdings").is_none());
        // 正黑體的名稱跟著系統語言走，任一種都要排在英文字型前面
        let chinese = ["微軟正黑體", "Microsoft JhengHei"].iter().find_map(|n| at(n));
        assert!(chinese.is_none_or(|i| i < at("Segoe UI").unwrap()));
        assert_eq!(names.iter().filter(|n| unsafe { find(n) }.is_err()).count(), 0, "列出來的都要找得到");
    }

    #[test]
    fn old_fonts_that_need_instructions_are_redrawn() {
        let redrawn = |name: &str| -> Vec<bool> {
            let Ok(sources) = (unsafe { find(name) }) else { return vec![] };
            let one = |source: &Source| {
                let face = ttf_parser::Face::parse(map_file(&source.face.path)?, source.face.index).ok()?;
                Some(drawn::Pen::new(&source.gdi, &face)?.disagrees(&face))
            };
            sources.iter().filter_map(one).collect()
        };
        for name in ["Segoe UI", "Microsoft JhengHei UI", "Microsoft YaHei UI"] {
            assert!(!redrawn(name).contains(&true), "{name} 的粗體不能配到一般體的字形");
        }
        // 不是每台電腦都裝了標楷體
        assert!(!redrawn("DFKai-SB").contains(&false));
    }

    #[test]
    fn variable_fonts_become_the_weight_that_was_asked_for() {
        // Windows 10 以後都內建
        let Ok([regular, _, bold]) = (unsafe { find("Bahnschrift") }) else { return };
        let ink = |source: &Source| {
            let bytes = map_file(&source.face.path).unwrap();
            let mut face = ttf_parser::Face::parse(bytes, source.face.index).unwrap();
            for (tag, value) in &source.axes {
                let _ = face.set_variation(*tag, *value);
            }
            let made = outlined(&face).unwrap();
            let fixed = ttf_parser::Face::parse(&made, 0).unwrap();
            assert_eq!(fixed.number_of_glyphs(), face.number_of_glyphs());
            let (old, new) = (face.glyph_index('l').unwrap(), fixed.glyph_index('l').unwrap());
            assert_eq!((old, face.glyph_hor_advance(old)), (new, fixed.glyph_hor_advance(new)));
            fixed.glyph_bounding_box(new).unwrap().width()
        };
        assert!(ink(&bold) > ink(&regular), "粗體的一豎要比較寬");
    }
}
