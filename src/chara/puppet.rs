//! 讓一張立繪動起來：呼吸、點頭、髮絲與裙襬飄動、眨眼、跳躍。
//!
//! 畫面內容完全來自原圖，只移動網格頂點；姿勢目標隨時可換，實際數值由彈簧追上。

use super::charm;
use super::roster::{Eye, Figure};
use crate::mask::Mask;
use crate::upstream::anim::{hash01, lerp, smoothstep, Spring};
use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::mpsc::{channel, Receiver};

/// 角色正在做的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mood {
    Think,
    /// 執行指令
    Run,
    /// 改檔案
    Write,
    Read,
    Search,
    /// 正在回覆文字
    Talk,
    /// 派工給隊友
    Delegate,
    /// 等隊友或背景工作
    Wait,
    /// 需要你回覆
    Ask,
    Done,
    Fail,
    /// 對話中的聽眾
    Listen,
}

#[derive(Clone)]
struct Sheet {
    texture: TextureHandle,
    /// 原圖寬度（高度固定 1200）。
    width: f32,
}

enum Slot {
    /// 背景執行緒正在縮圖
    Baking(Receiver<ColorImage>),
    Ready(Sheet),
}

/// 依「角色 × 解析度」快取縮好的貼圖。解碼與縮圖在背景做，不會卡住動畫。
#[derive(Default)]
pub struct Library {
    slots: HashMap<(&'static str, u32), Slot>,
    /// 截圖工具用：等貼圖好了才畫。
    pub blocking: bool,
}

const IMAGE_H: f32 = 1200.0;
/// 模糊版在快取裡的編號、縮到幾成、模糊幾個像素（縮小之後的）
const SOFT: u32 = 0;
const SOFT_SCALE: f32 = 0.12;
const SOFT_BLUR: f32 = 1.8;

impl Library {
    fn get(&mut self, ctx: &egui::Context, figure: &'static Figure, scale: f32) -> Option<Sheet> {
        // 每 1/20 一級，避免相近尺寸各存一張。
        self.load(ctx, figure, (scale * 20.0).ceil().clamp(2.0, 20.0) as u32)
    }

    /// 模糊的版本，墊在文字後面用。
    fn soft(&mut self, ctx: &egui::Context, figure: &'static Figure) -> Option<Sheet> {
        self.load(ctx, figure, SOFT)
    }

    fn load(&mut self, ctx: &egui::Context, figure: &'static Figure, step: u32) -> Option<Sheet> {
        let slot = self.slots.entry((figure.key, step)).or_insert_with(|| {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(shrink(figure, step));
                ctx.request_repaint();
            });
            Slot::Baking(rx)
        });
        if let Slot::Baking(rx) = slot {
            let image = if self.blocking { rx.recv().ok() } else { rx.try_recv().ok() }?;
            let width = image.width() as f32 * IMAGE_H / image.height() as f32;
            let texture = ctx.load_texture(format!("chara-{}-{step}", figure.key), image, TextureOptions::LINEAR);
            *slot = Slot::Ready(Sheet { texture, width });
        }
        match slot {
            Slot::Ready(sheet) => Some(sheet.clone()),
            Slot::Baking(_) => None,
        }
    }
}

fn shrink(figure: &Figure, step: u32) -> ColorImage {
    let k = if step == SOFT { SOFT_SCALE } else { step as f32 / 20.0 };
    let source = image::load_from_memory(figure.image).expect("立繪資源有效");
    let (w, h) = ((source.width() as f32 * k).round() as u32, (IMAGE_H * k).round() as u32);
    // 先預乘再縮小，邊緣才不會帶出背景色。
    let mut px = source.to_rgba32f();
    for p in px.pixels_mut() {
        let a = p.0[3];
        p.0 = [p.0[0] * a, p.0[1] * a, p.0[2] * a, a];
    }
    let mut small = image::imageops::resize(&px, w, h, image::imageops::FilterType::CatmullRom);
    if step == SOFT {
        small = image::imageops::blur(&small, SOFT_BLUR);
    }
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let pixels = small.pixels().map(|p| Color32::from_rgba_premultiplied(q(p.0[0]), q(p.0[1]), q(p.0[2]), q(p.0[3]))).collect();
    ColorImage { size: [w as usize, h as usize], pixels }
}

#[derive(Clone, Copy, PartialEq)]
enum Lids {
    /// 自然眨眼
    Open,
    /// 微微垂下
    Half,
    /// 笑成彎月
    Smile,
    Closed,
}

struct Pose {
    tilt: f32,
    lean: f32,
    hop: f32,
    lids: Lids,
}

fn pose(mood: Mood, t: f32) -> Pose {
    let wave = |hz: f32| (t * hz * TAU).sin();
    let mut p = Pose { tilt: 0.022 * wave(0.17), lean: 0.006 * wave(0.11), hop: 0.0, lids: Lids::Open };
    match mood {
        Mood::Think => p.tilt = 0.05 + 0.02 * wave(0.16),
        Mood::Run => p.hop = 2.2 * wave(1.9).abs(),
        Mood::Write => p.tilt = -0.035 + 0.02 * wave(0.45),
        Mood::Read => {
            p.tilt = 0.035 * wave(0.22);
            p.lids = Lids::Half;
        }
        Mood::Search => {
            p.tilt = 0.06 * wave(0.4);
            p.lean = 0.016 * wave(0.4);
        }
        Mood::Talk => {
            p.tilt = 0.035 * wave(0.62);
            p.hop = 2.5 * wave(1.24).max(0.0);
        }
        Mood::Delegate => {
            p.lean = 0.02 * wave(0.8);
            p.hop = 6.0 * wave(1.6).max(0.0);
        }
        Mood::Wait => p.lids = if (t * 0.13).fract() > 0.55 { Lids::Closed } else { Lids::Half },
        Mood::Ask => {
            p.tilt = 0.07 * wave(0.55);
            p.lean = 0.012 * wave(0.55);
            p.hop = 7.0 * wave(1.1).max(0.0);
        }
        Mood::Done => {
            p.hop = 34.0 * ((t * 1.45).fract() * std::f32::consts::PI).sin() * (1.6 - t * 0.35).clamp(0.12, 1.0);
            p.tilt = 0.045 * wave(0.72);
            p.lids = Lids::Smile;
        }
        Mood::Fail => {
            p.tilt = 0.085 + 0.008 * wave(3.4);
            p.hop = -10.0;
            p.lids = Lids::Half;
        }
        Mood::Listen => {
            p.tilt = 0.03 * wave(0.5);
            p.hop = 3.0 * wave(1.0).max(0.0);
        }
    }
    p
}

/// 立繪在畫面上的擺法。
#[derive(Clone, Copy)]
pub struct Stand {
    /// 臉部中心
    pub face: Pos2,
    /// 每個原圖像素的邏輯點數
    pub scale: f32,
    /// 貼圖解析度對應的比例，縮放動畫期間保持固定
    pub bake: f32,
    pub tint: Color32,
    pub mask: Mask,
    /// 往右淡出的範圍（起, 迄），避免手或道具蓋到旁邊的文字
    pub fade: Option<(f32, f32)>,
    /// 往下由清楚變模糊的範圍（起, 迄），之後慢慢淡掉
    pub melt: (f32, f32),
}

/// 一位登場的角色。
pub struct Puppet {
    pub figure: &'static Figure,
    /// 同一張立繪的第幾位分身
    pub variant: u8,
    pub accent: Color32,
    seed: u64,
    mood: Mood,
    mood_at: f32,
    tilt: Spring,
    lean: Spring,
    hop: Spring,
    /// 頭髮與裙襬慢半拍追著身體，才有份量。
    drift: Spring,
    lid: Spring,
    curve: f32,
    last_x: Option<f32>,
    t: f32,
}

impl Puppet {
    pub fn new(figure: &'static Figure, variant: u8, accent: Color32, seed: u64) -> Self {
        Self {
            figure,
            variant,
            accent,
            seed,
            mood: Mood::Listen,
            mood_at: 0.0,
            tilt: Spring::new(0.0, 70.0, 0.75),
            lean: Spring::new(0.0, 70.0, 0.75),
            hop: Spring::new(0.0, 420.0, 0.7),
            drift: Spring::new(0.0, 34.0, 0.3),
            lid: Spring::new(0.0, 900.0, 1.0),
            curve: 0.0,
            last_x: None,
            t: 0.0,
        }
    }

    /// 推一下：被點到、收到訊息時的小彈跳。
    pub fn poke(&mut self) {
        self.hop.vel += 330.0;
        self.drift.vel += 1.6;
    }

    /// `x` 是目前的水平位置，移動時頭髮往反方向飄；`look` 是游標相對臉部的方向，頭會微微跟過去。
    pub fn step(&mut self, t: f32, dt: f32, mood: Mood, x: f32, look: Option<Vec2>) {
        // 每個人的節拍錯開，才不會整齊劃一。
        self.t = t + hash01(self.seed) * 20.0;
        if mood != self.mood {
            self.mood = mood;
            self.mood_at = t;
            self.hop.vel += 120.0;
        }
        let p = pose(mood, if mood == Mood::Done { t - self.mood_at } else { self.t });
        // 面向另一邊的分身，畫面上的左右與原圖相反。
        let side = self.side();
        self.tilt.target = p.tilt + look.map_or(0.0, |v| (v.x * side / 160.0).clamp(-1.0, 1.0) * 0.07);
        self.lean.target = p.lean;
        self.hop.target = p.hop;
        self.lid.target = match p.lids {
            Lids::Open => self.blink(),
            Lids::Half => self.blink().max(0.3),
            Lids::Smile | Lids::Closed => 1.0,
        };
        let curve = if p.lids == Lids::Smile { -1.0 } else { 0.45 };
        self.curve += (curve - self.curve) * (1.0 - (-12.0 * dt).exp());
        let vx = self.last_x.map_or(0.0, |last| (x - last) * side / dt.max(1e-3));
        self.last_x = Some(x);
        self.drift.target = (-vx * 0.0011).clamp(-0.8, 0.8) - self.tilt.pos * 0.8;
        for spring in [&mut self.tilt, &mut self.lean, &mut self.hop, &mut self.drift, &mut self.lid] {
            spring.step(dt);
        }
    }

    /// 原圖往右，在畫面上是往右（1）還是往左（-1）。
    fn side(&self) -> f32 {
        if charm::mirrored(self.variant) { -1.0 } else { 1.0 }
    }

    /// 髮飾別在瀏海側邊：由兩眼的位置推出頭的大小與歪斜。回傳（位置, 大小, 角度），以原圖為準。
    fn clip(&self) -> (Pos2, f32, f32) {
        let f = self.figure;
        let (Some(a), Some(b)) = (f.eyes.first(), f.eyes.last()) else { return (f.face, 0.0, 0.0) };
        let (a, b) = (Pos2::new(a.x, a.y), Pos2::new(b.x, b.y));
        let across = b - a;
        if across.length() < 1.0 {
            return (f.face, 0.0, 0.0);
        }
        let up = Vec2::new(across.y, -across.x);
        // 一律落在畫面左側，右上角要留給說明動作的小泡泡。
        let along = if charm::mirrored(self.variant) { 1.32 } else { -0.32 };
        (a + across * along + up * 0.92, across.length() * 0.30, across.angle())
    }

    fn blink(&self) -> f32 {
        // 約 3.6 秒一輪，偶爾連眨兩下。
        let (cycle, at) = ((self.t / 3.6) as u64, self.t % 3.6);
        let start = 0.6 + 2.2 * hash01(self.seed ^ cycle);
        let again = hash01(self.seed ^ cycle ^ 0xb1) > 0.7;
        f32::from((start..start + 0.12).contains(&at) || (again && (start + 0.28..start + 0.4).contains(&at)))
    }

    /// 畫出立繪；超出 `stand.mask` 的部分不畫。
    pub fn draw(&self, painter: &egui::Painter, library: &mut Library, stand: Stand) {
        let Stand { face, scale, bake, tint, fade, melt, .. } = stand;
        let Some(sheet) = library.get(painter.ctx(), self.figure, bake * painter.ctx().pixels_per_point()) else { return };
        let across = |p: Pos2| fade.map_or(1.0, |(a, b)| 1.0 - smoothstep(a, b, p.x));
        let (from, to) = melt;
        // 模糊的墊在底下，清楚的疊上去往下淡出
        if let Some(soft) = library.soft(painter.ctx(), self.figure) {
            self.lay(painter, &soft, stand, |p| tint.gamma_multiply(across(p) * smoothstep(from - 6.0, from + 6.0, p.y)));
        }
        self.lay(painter, &sheet, stand, |p| tint.gamma_multiply(across(p) * (1.0 - smoothstep(from, to, p.y))));
        let (at, size, angle) = self.clip();
        if self.variant > 0 && size > 0.0 {
            let v = self.warp(at, sheet.width) - self.figure.face;
            let at = face + Vec2::new(v.x * self.side(), v.y) * scale;
            charm::draw(painter, at, size * scale, (angle + self.tilt.pos) * self.side(), self.variant, self.accent);
        }
    }

    /// 把一張貼圖照目前的姿勢鋪上去，`color` 決定每個位置多濃。
    fn lay(&self, painter: &egui::Painter, sheet: &Sheet, stand: Stand, color: impl Fn(Pos2) -> Color32) {
        let Stand { face, scale, mask, .. } = stand;
        // 裁切線以下的網格不必產生。
        let bottom = (self.figure.face.y + (mask.rect.bottom() - face.y) / scale + 80.0).clamp(self.figure.chin + 60.0, IMAGE_H);
        let xs = lines(0.0, sheet.width, 34.0, self.figure.eyes.iter().map(|e| (e.x, e.w * 1.6, 7.0)));
        let ys = lines(0.0, bottom, 30.0, self.figure.eyes.iter().map(|e| (e.y, e.h * 2.7, 4.0)));
        let mut mesh = Mesh::with_texture(sheet.texture.id());
        mesh.reserve_vertices(xs.len() * ys.len());
        mesh.reserve_triangles((xs.len() - 1) * (ys.len() - 1) * 2);
        let bend = Bend::new(self, sheet.width);
        let cols: Vec<Col> = xs.iter().map(|&x| bend.col(x)).collect();
        for &y in &ys {
            let row = bend.row(y);
            for col in &cols {
                let x = col.x;
                let v = bend.at(&row, col) - self.figure.face;
                let pos = face + Vec2::new(v.x * self.side(), v.y) * scale;
                mesh.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(x / sheet.width, y / IMAGE_H), color: color(pos) });
            }
        }
        let n = xs.len() as u32;
        for j in 0..ys.len() as u32 - 1 {
            for i in 0..n - 1 {
                let a = j * n + i;
                mesh.add_triangle(a, a + 1, a + n);
                mesh.add_triangle(a + 1, a + n + 1, a + n);
            }
        }
        painter.add(egui::Shape::mesh(mask.apply(&mesh)));
    }

    /// 圓形頭像，裁成半徑 `radius` 的圓。
    pub fn draw_avatar(&self, painter: &egui::Painter, library: &mut Library, center: Pos2, radius: f32, bake_radius: f32, tint: Color32) {
        /// 頭像涵蓋的原圖半徑。
        const REACH: f32 = 84.0;
        let Some(sheet) = library.get(painter.ctx(), self.figure, bake_radius / REACH * painter.ctx().pixels_per_point()) else { return };
        let feather = 1.0 / painter.ctx().pixels_per_point();
        let turn = egui::emath::Rot2::from_angle(-self.tilt.pos * 1.6);
        let bob = Vec2::new(0.0, self.hop.pos * 0.35);
        let mut mesh = Mesh::with_texture(sheet.texture.id());
        let n = 40u32;
        for (r, color) in [(0.0, tint), (radius - feather, tint), (radius, Color32::TRANSPARENT)] {
            for i in 0..=n {
                let d = Vec2::angled(i as f32 / n as f32 * TAU) * r;
                let at = self.figure.face + Vec2::new(0.0, -8.0) + bob + turn * Vec2::new(d.x * self.side(), d.y) / radius * REACH;
                mesh.vertices.push(egui::epaint::Vertex { pos: center + d, uv: Pos2::new(at.x / sheet.width, at.y / IMAGE_H), color });
            }
        }
        for ring in 0..2 {
            for i in 0..n {
                let a = ring * (n + 1) + i;
                mesh.add_triangle(a, a + 1, a + n + 1);
                mesh.add_triangle(a + 1, a + n + 2, a + n + 1);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
        if self.variant > 0 {
            // 頭像太小看不清髮飾，改別在圓框邊上。
            let at = center + Vec2::new(-0.68, -0.70) * radius;
            charm::draw(painter, at, radius * 0.32, -0.25, self.variant, self.accent);
        }
    }

    /// 原圖座標 → 變形後的原圖座標。整張網格要用時，改用 [`Bend`] 免得每個點都重算。
    fn warp(&self, p: Pos2, width: f32) -> Pos2 {
        let bend = Bend::new(self, width);
        bend.at(&bend.row(p.y), &bend.col(p.x))
    }
}

/// 這一刻的變形。只跟橫列或直行有關的部分先各算一次，網格上的點再合起來。
struct Bend<'a> {
    puppet: &'a Puppet,
    width: f32,
    breath: f32,
    squash: f32,
    lean: egui::emath::Rot2,
    lid: f32,
}

struct Row {
    y: f32,
    /// 髮絲、裙襬在這個高度擺多少
    loose: f32,
    /// 微風相位的 (sin, cos)
    breeze: (f32, f32),
    chest: f32,
    /// 胸口左右撐開的比例
    swell: f32,
    head: egui::emath::Rot2,
}

struct Col {
    x: f32,
    loose: f32,
    breeze: (f32, f32),
    lift: f32,
}

impl<'a> Bend<'a> {
    fn new(puppet: &'a Puppet, width: f32) -> Self {
        Self {
            puppet,
            width,
            breath: (puppet.t * 2.0).sin(),
            squash: (puppet.hop.vel * 0.00008).clamp(-0.03, 0.04),
            lean: egui::emath::Rot2::from_angle(puppet.lean.pos),
            lid: puppet.lid.pos.clamp(0.0, 1.0),
        }
    }

    fn row(&self, y: f32) -> Row {
        let chin = self.puppet.figure.chin;
        // 呼吸：胸口起伏，連帶把頭輕輕托高。
        let chest = 1.0 - smoothstep(chin + 40.0, chin + 330.0, y);
        // 點頭：下巴以上整塊轉，肩膀以下不動，中間平滑過渡。
        let head = 1.0 - smoothstep(chin - 8.0, chin + 120.0, y);
        Row {
            y,
            loose: smoothstep(chin - 60.0, chin + 220.0, y),
            breeze: (self.puppet.t * 1.15 + y * 0.0085).sin_cos(),
            chest,
            swell: 0.006 * self.breath * chest * smoothstep(chin - 10.0, chin + 90.0, y),
            head: egui::emath::Rot2::from_angle(self.puppet.tilt.pos * head),
        }
    }

    fn col(&self, x: f32) -> Col {
        // 髮絲、尾巴、裙襬：離身體中線越遠擺得越多，臉附近保持不動。
        let side = (x - self.puppet.figure.face.x) / (self.width * 0.5);
        Col { x, loose: smoothstep(0.32, 1.0, side.abs()), breeze: (side * 0.8).sin_cos(), lift: (self.puppet.t * 0.9 + x * 0.01).cos() }
    }

    fn at(&self, row: &Row, col: &Col) -> Pos2 {
        let f = self.puppet.figure;
        let rest = Pos2::new(col.x, row.y);
        let mut p = rest;
        for eye in f.eyes {
            p.y += lid_shift(eye, rest, self.lid, self.puppet.curve);
        }
        let loose = row.loose * col.loose;
        let breeze = row.breeze.0 * col.breeze.1 + row.breeze.1 * col.breeze.0;
        p.x += loose * (7.5 * breeze + 46.0 * self.puppet.drift.pos);
        p.y += loose * 3.0 * col.lift;
        p.y -= self.breath * 3.0 * row.chest;
        p.x += (rest.x - f.face.x) * row.swell;
        let neck = Pos2::new(f.face.x, f.chin + 26.0);
        p = neck + row.head * (p - neck);
        // 全身傾斜、跳躍與落地擠壓。
        let feet = Pos2::new(f.face.x, IMAGE_H);
        let v = self.lean * (p - feet);
        feet + Vec2::new(v.x * (1.0 - self.squash), v.y * (1.0 + self.squash) - self.puppet.hop.pos)
    }
}

/// 眨眼：把上眼瞼壓到下眼瞼，上方皮膚與瀏海拉長補上。`curve` < 0 時閉成笑眼。
fn lid_shift(eye: &Eye, p: Pos2, amount: f32, curve: f32) -> f32 {
    let u = (p.x - eye.x) / eye.w;
    let v = (p.y - eye.y) / eye.h;
    if amount <= 0.0 || u.abs() > 1.55 || !(-2.6..0.75).contains(&v) {
        return 0.0;
    }
    let across = 1.0 - smoothstep(0.85, 1.55, u.abs());
    const CLOSED: f32 = 0.36;
    let moved = if v < -1.0 {
        lerp(-2.6, CLOSED, (v + 2.6) / 1.6)
    } else {
        lerp(CLOSED, 0.75, (v + 1.0) / 1.75)
    };
    let bend = curve * 0.42 * (1.0 - u * u).max(0.0) * smoothstep(-2.6, -1.0, v) * ((0.75 - v) / 1.75).min(1.0);
    (moved - v + bend) * eye.h * amount * across
}

/// 網格線：平常疏，眼睛附近加密。`dense` 為（中心, 半寬, 間距）。
fn lines(from: f32, to: f32, gap: f32, dense: impl Iterator<Item = (f32, f32, f32)>) -> Vec<f32> {
    let n = ((to - from) / gap).ceil().max(1.0) as usize;
    let mut out: Vec<f32> = (0..=n).map(|i| lerp(from, to, i as f32 / n as f32)).collect();
    for (center, half, step) in dense {
        let n = (half * 2.0 / step).ceil() as usize;
        out.extend((0..=n).map(|i| center - half + half * 2.0 * i as f32 / n as f32).filter(|v| (from..to).contains(v)));
    }
    out.sort_by(f32::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1.2);
    // 去重可能吃掉尾端，補回邊界。
    if let Some(last) = out.last_mut() {
        *last = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chara::roster;

    #[test]
    fn closed_lids_never_fold_the_mesh() {
        for figure in roster::ALL {
            for eye in figure.eyes {
                for curve in [-1.0, 0.45] {
                    for u in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                        let x = eye.x + eye.w * u;
                        let mut last = f32::MIN;
                        for i in 0..80 {
                            let y = eye.y - eye.h * 3.0 + i as f32 * eye.h * 0.05;
                            let moved = y + lid_shift(eye, Pos2::new(x, y), 1.0, curve);
                            assert!(moved >= last - 0.35, "{} 眨眼網格翻折", figure.key);
                            last = moved;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn grid_lines_cover_the_whole_range() {
        let l = lines(0.0, 650.0, 34.0, [(300.0, 20.0, 5.0)].into_iter());
        assert_eq!((l[0], *l.last().unwrap()), (0.0, 650.0));
        assert!(l.windows(2).all(|w| w[1] > w[0]));
    }
}
