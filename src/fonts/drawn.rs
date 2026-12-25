//! 請 Windows 畫出每個字的輪廓。
//! 標楷體、細明體這類老字型把筆畫位置寫成指令，不執行的話筆畫會散掉，而繪圖引擎不會執行。
use super::instance::Outline;
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};
use windows::Win32::Graphics::Gdi::*;

/// 選好字型的畫布；一個單位剛好是一個像素。
pub struct Pen {
    dc: HDC,
    font: HFONT,
    before: HGDIOBJ,
    buffer: Vec<u8>,
}

impl Pen {
    /// Windows 挑到的若不是 `face` 這個檔案，字形編號會對不上，回傳 `None`。
    pub fn new(font: &LOGFONTW, face: &Face) -> Option<Self> {
        let font = LOGFONTW { lfHeight: -i32::from(face.units_per_em()), lfWidth: 0, ..*font };
        // SAFETY: 建立的東西在 `Drop` 歸還。
        let pen = unsafe {
            let dc = CreateCompatibleDC(None);
            let font = CreateFontIndirectW(&font);
            Self { dc, font, before: SelectObject(dc, font.into()), buffer: Vec::new() }
        };
        // 檔頭有檢查碼與修改時間，每個檔案都不同。
        let head = face.raw_face().table(Tag::from_bytes(b"head"))?;
        let mut theirs = vec![0; head.len()];
        let got = unsafe { GetFontData(pen.dc, u32::from_le_bytes(*b"head"), 0, Some(theirs.as_mut_ptr().cast()), theirs.len() as u32) };
        (got as usize == head.len() && theirs == head).then_some(pen)
    }

    pub fn draw(&mut self, id: GlyphId, out: &mut Outline) {
        const ONE: FIXED = FIXED { fract: 0, value: 1 };
        const ZERO: FIXED = FIXED { fract: 0, value: 0 };
        let upright = MAT2 { eM11: ONE, eM12: ZERO, eM21: ZERO, eM22: ONE };
        let how = GET_GLYPH_OUTLINE_FORMAT(GGO_NATIVE.0 | GGO_GLYPH_INDEX.0);
        let mut about = GLYPHMETRICS::default();
        // SAFETY: 先問大小，再給一樣大的空間。
        unsafe {
            let size = GetGlyphOutlineW(self.dc, id.0.into(), how, &mut about, 0, None, &upright);
            if size == 0 || size == GDI_ERROR as u32 {
                return;
            }
            self.buffer.resize(size as usize, 0);
            if GetGlyphOutlineW(self.dc, id.0.into(), how, &mut about, size, Some(self.buffer.as_mut_ptr().cast()), &upright) == GDI_ERROR as u32 {
                return;
            }
        }
        // 內容殘缺就畫到哪算哪。
        let _ = rings(&self.buffer, out);
    }

    /// 自己讀出來的輪廓和 Windows 畫的差很多，就是需要執行指令的字型。
    pub fn disagrees(&mut self, face: &Face) -> bool {
        let slack = i32::from(face.units_per_em()) / 12;
        "把的國門語一A".chars().filter_map(|c| face.glyph_index(c)).any(|id| {
            let (mut theirs, mut ours) = (Outline::default(), Outline::default());
            self.draw(id, &mut theirs);
            let _ = face.outline_glyph(id, &mut ours);
            // Windows 沒畫出來就無從比較。
            if theirs.is_empty() {
                return false;
            }
            let (a, b) = (theirs.corners(), ours.corners());
            let apart = |p: i16, q: i16| (i32::from(p) - i32::from(q)).abs() > slack;
            a.len() != b.len() || a.iter().zip(&b).any(|(p, q)| apart(p.0, q.0) || apart(p.1, q.1))
        })
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        // SAFETY: 都是 `new` 建立的，只歸還一次。
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.font.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// 讀 `GGO_NATIVE` 的格式：每圈一個標頭（16 位元組），後面接一段段的線。
fn rings(mut data: &[u8], out: &mut Outline) -> Option<()> {
    let short = |d: &[u8], at: usize| Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?));
    let fixed = |d: &[u8], at: usize| Some(f32::from(short(d, at + 2)? as i16) + f32::from(short(d, at)?) / 65536.0);
    let point = |d: &[u8], at: usize| Some((fixed(d, at)?, fixed(d, at + 4)?));
    while !data.is_empty() {
        let size = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let mut ring = data.get(16..size)?;
        let (x, y) = point(data, 8)?;
        out.move_to(x, y);
        data = &data[size..];
        while !ring.is_empty() {
            let (kind, count) = (short(ring, 0)?, short(ring, 2)? as usize);
            let points: Vec<_> = (0..count).map(|i| point(ring, 4 + i * 8)).collect::<Option<_>>()?;
            ring = &ring[4 + count * 8..];
            if u32::from(kind) == TT_PRIM_LINE {
                points.iter().for_each(|p| out.line_to(p.0, p.1));
                continue;
            }
            // 二次曲線：除了最後一點都是控制點，相鄰兩個的中間就是線上的點。
            for pair in points.windows(2).enumerate() {
                let (i, &[c, next]) = pair else { continue };
                let end = if i + 2 == count { next } else { ((c.0 + next.0) / 2.0, (c.1 + next.1) / 2.0) };
                out.quad_to(c.0, c.1, end.0, end.1);
            }
        }
        out.close();
    }
    Some(())
}
