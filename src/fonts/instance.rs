//! 把畫好的輪廓寫成一般的 TrueType，繪圖引擎才讀得懂。
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

/// 用 `draw` 畫出 `face` 的每個字；可變字型的各軸要先設好。只留下畫字需要的資料表。
pub fn fixed(face: &Face, mut draw: impl FnMut(GlyphId, &mut Outline)) -> Option<Vec<u8>> {
    let table = |tag: &[u8; 4]| face.raw_face().table(Tag::from_bytes(tag));
    let count = face.number_of_glyphs();
    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0; 4], Vec::new());
    for id in (0..count).map(GlyphId) {
        let mut outline = Outline::default();
        draw(id, &mut outline);
        let left = outline.write(&mut glyf);
        loca.extend((glyf.len() as u32).to_be_bytes());
        hmtx.extend(face.glyph_hor_advance(id).unwrap_or(0).to_be_bytes());
        hmtx.extend(left.to_be_bytes());
    }
    let mut head = table(b"head")?.to_vec();
    head.get_mut(50..52)?.copy_from_slice(&1u16.to_be_bytes()); // loca 用 32 位元
    let mut hhea = table(b"hhea")?.to_vec();
    hhea.get_mut(34..36)?.copy_from_slice(&count.to_be_bytes());
    // 表格要照名稱排序
    let mut tables = vec![(*b"cmap", table(b"cmap")?.to_vec()), (*b"glyf", glyf), (*b"head", head), (*b"hhea", hhea), (*b"hmtx", hmtx), (*b"loca", loca), (*b"maxp", table(b"maxp")?.to_vec())];
    if let Some(os2) = table(b"OS/2") {
        tables.insert(0, (*b"OS/2", os2.to_vec()));
    }
    Some(assemble(&tables))
}

fn assemble(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = 0x0001_0000u32.to_be_bytes().to_vec();
    out.extend((tables.len() as u16).to_be_bytes());
    out.extend([0; 6]); // 只供二分搜尋加速，讀取端不看
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in tables {
        out.extend(tag);
        out.extend([0; 4]); // 檢查碼，讀取端不看
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

/// 一個字的輪廓：每圈是 `(x, y, 在線上)`。
#[derive(Default)]
pub struct Outline {
    rings: Vec<Vec<(i16, i16, bool)>>,
    pen: (f32, f32),
}

impl Outline {
    pub fn is_empty(&self) -> bool {
        self.rings.is_empty()
    }

    /// 每一圈的左下角與右上角。
    pub fn corners(&self) -> Vec<(i16, i16)> {
        let edge = |ring: &[(i16, i16, bool)], pick: fn(i16, i16) -> i16| ring.iter().map(|p| (p.0, p.1)).reduce(|a, b| (pick(a.0, b.0), pick(a.1, b.1)));
        self.rings.iter().flat_map(|r| [edge(r, i16::min), edge(r, i16::max)]).flatten().collect()
    }

    fn add(&mut self, x: f32, y: f32, on: bool) {
        if let Some(ring) = self.rings.last_mut() {
            ring.push((x.round() as i16, y.round() as i16, on));
        }
        if on {
            self.pen = (x, y);
        }
    }

    /// 接在 `glyf` 後面，回傳最左邊的位置。
    fn write(mut self, glyf: &mut Vec<u8>) -> i16 {
        self.rings.retain(|r| r.len() > 2);
        let points: Vec<_> = self.rings.iter().flatten().copied().collect();
        let xs = || points.iter().map(|p| p.0);
        let ys = || points.iter().map(|p| p.1);
        let (Some(left), Some(right), Some(low), Some(high)) = (xs().min(), xs().max(), ys().min(), ys().max()) else { return 0 };
        for v in [self.rings.len() as i16, left, low, right, high] {
            glyf.extend(v.to_be_bytes());
        }
        let mut end = 0;
        for ring in &self.rings {
            end += ring.len();
            glyf.extend((end as u16 - 1).to_be_bytes());
        }
        glyf.extend([0, 0]); // 沒有微調指令
        let (mut flags, mut dx, mut dy) = (Vec::new(), Vec::new(), Vec::new());
        let mut from = (0, 0);
        for (x, y, on) in points {
            flags.push(u8::from(on) | delta(x.wrapping_sub(from.0), 0x02, 0x10, &mut dx) | delta(y.wrapping_sub(from.1), 0x04, 0x20, &mut dy));
            from = (x, y);
        }
        for part in [flags, dx, dy] {
            glyf.extend(part);
        }
        glyf.resize(glyf.len().next_multiple_of(4), 0);
        left
    }
}

/// 短距離用一個位元組記，回傳對應的旗標。
fn delta(d: i16, short: u8, same: u8, out: &mut Vec<u8>) -> u8 {
    match d {
        0 => same,
        -255..=255 => {
            out.push(d.unsigned_abs() as u8);
            short | if d > 0 { same } else { 0 }
        }
        _ => {
            out.extend(d.to_be_bytes());
            0
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.rings.push(Vec::new());
        self.add(x, y, true);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y, true);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.add(cx, cy, false);
        self.add(x, y, true);
    }

    /// TrueType 只有二次曲線，切成四段來逼近。
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        const PARTS: u8 = 4;
        let start = self.pen;
        let axis = |p: [f32; 4], t: f32| {
            let u = 1.0 - t;
            let at = u * u * u * p[0] + 3.0 * u * u * t * p[1] + 3.0 * u * t * t * p[2] + t * t * t * p[3];
            let slope = 3.0 * (u * u * (p[1] - p[0]) + 2.0 * u * t * (p[2] - p[1]) + t * t * (p[3] - p[2]));
            (at, slope)
        };
        let (px, py) = ([start.0, ax, bx, x], [start.1, ay, by, y]);
        let step = 1.0 / f32::from(PARTS);
        for i in 0..PARTS {
            let (t0, t1) = (f32::from(i) * step, f32::from(i + 1) * step);
            // 控制點取兩端切線各走一半的平均
            let mid = |p| {
                let ((a, da), (b, db)) = (axis(p, t0), axis(p, t1));
                (a + b) / 2.0 + (da - db) * step / 4.0
            };
            self.quad_to(mid(px), mid(py), axis(px, t1).0, axis(py, t1).0);
        }
    }

    fn close(&mut self) {
        if let Some(ring) = self.rings.last_mut() {
            // 收尾會自動連回起點，重複的那一點拿掉。
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
        }
    }
}
