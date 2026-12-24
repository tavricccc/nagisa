//! 面板内绘制：局部坐标画布 `Card` + 全部矢量图标。
//!
//! `Card` 把「面板局部逻辑点」映射到屏幕，并自带裁剪、整体透明度与可交互开关：
//! 切页时旧页用 `live = false` 的画布绘制，只画不响应点击，也不会和新页抢 id。

use super::theme::{font, W};
use crate::memo::memo;
use eframe::egui::{self, Color32, FontId, Id, Pos2, Rect, Response, Sense, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum H {
    Left,
    Center,
    Right,
}

#[derive(Clone)]
pub struct Card<'a> {
    pub ui: &'a egui::Ui,
    pub painter: egui::Painter,
    pub origin: Pos2,
    pub s: f32,
    pub live: bool,
    /// 目前主題的配色
    pub skin: crate::skin::Skin,
}

impl<'a> Card<'a> {
    pub fn new(ui: &'a egui::Ui, origin: Pos2, clip: Rect, skin: crate::skin::Skin) -> Self {
        let painter = ui.painter().with_clip_rect(clip);
        Self { ui, painter, origin, s: 1.0, live: true, skin }
    }

    pub fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.s
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), Vec2::new(w, h) * self.s)
    }
    pub fn to_local(&self, p: Pos2) -> Pos2 {
        let v = (p - self.origin) / self.s;
        Pos2::new(v.x, v.y)
    }

    // ---------- 派生画布 ----------
    pub fn faded(&self, alpha: f32) -> Self {
        let mut c = self.clone();
        c.painter.multiply_opacity(alpha.clamp(0.0, 1.0));
        c
    }
    pub fn shifted(&self, dx: f32, dy: f32) -> Self {
        let mut c = self.clone();
        c.origin += Vec2::new(dx, dy) * self.s;
        c
    }
    /// 以局部点 (cx, cy) 为中心整体缩放（按钮按下的回弹）。
    pub fn scaled(&self, cx: f32, cy: f32, k: f32) -> Self {
        let mut c = self.clone();
        let center = self.pos(cx, cy);
        c.origin = center + (self.origin - center) * k;
        c.s = self.s * k;
        c
    }
    pub fn ghost(&self) -> Self {
        let mut c = self.clone();
        c.live = false;
        c
    }
    pub fn clipped(&self, x: f32, y: f32, w: f32, h: f32) -> Self {
        let mut c = self.clone();
        let r = self.rect(x, y, w, h).intersect(self.painter.clip_rect());
        c.painter.set_clip_rect(r);
        c
    }

    /// 控件靠近形变边缘时整颗淡出，避免露出半个按钮或留下半块热区。
    pub(crate) fn edge_control(&self, x: f32, y: f32, w: f32, h: f32) -> Option<Self> {
        let clip = self.painter.clip_rect();
        let rect = self.rect(x, y, w, h);
        let margin = (rect.left() - clip.left()).min(clip.right() - rect.right());
        if margin <= 0.0 || rect.top() < clip.top() || rect.bottom() > clip.bottom() {
            return None;
        }
        let alpha = super::anim::smoothstep(0.0, 6.0 * self.s, margin);
        let control = self.faded(alpha);
        Some(if alpha < 0.8 { control.ghost() } else { control })
    }

    // ---------- 文字（y 一律是基线，跨字体对齐稳定） ----------
    pub fn font(&self, size: f32, w: W) -> FontId {
        font(size * self.s, w)
    }
    pub fn galley(&self, t: &str, size: f32, w: W, color: Color32) -> std::sync::Arc<egui::Galley> {
        self.painter.layout_no_wrap(t.to_owned(), self.font(size, w), color)
    }
    pub fn text_w(&self, t: &str, size: f32, w: W) -> f32 {
        self.galley(t, size, w, Color32::WHITE).size().x / self.s
    }
    /// 返回局部坐标下的文字宽度。
    pub fn text(&self, x: f32, base: f32, t: &str, size: f32, w: W, color: Color32, h: H) -> f32 {
        let g = self.galley(t, size, w, color);
        let gw = g.size().x;
        let asc = g.rows.first().and_then(|r| r.glyphs.first()).map(|g| g.pos.y).unwrap_or(size * self.s);
        let mut p = self.pos(x, base) - Vec2::new(0.0, asc);
        match h {
            H::Left => {}
            H::Center => p.x -= gw / 2.0,
            H::Right => p.x -= gw,
        }
        self.painter.galley(p, g, color);
        gw / self.s
    }
    /// 以字形的实际可见范围对齐垂直中心，保持中英文状态文字居中。
    pub fn centered_text(&self, x:f32, cy:f32, t:&str, size:f32, w:W, color:Color32, h:H) {
        if t.is_empty(){return;}
        let g=self.galley(t,size,w,color);
        let dx=match h {H::Left=>0.0,H::Center=>g.size().x/2.0,H::Right=>g.size().x};
        let pos=self.pos(x,cy)-Vec2::new(dx,g.mesh_bounds.center().y);
        self.painter.galley(pos,g,color);
    }
    /// 超宽时末尾加省略号。
    pub fn fit(&self, t: &str, size: f32, w: W, max_w: f32) -> String {
        memo(self.ui.ctx(), ("fit", t, w, self.text_key(size, max_w)), || self.fit_now(t, size, w, max_w))
    }
    /// 除了文字本身，還有哪些數字會影響排版結果。
    fn text_key(&self, size: f32, max_w: f32) -> [u32; 4] {
        [size, max_w, self.s, self.ui.ctx().pixels_per_point()].map(f32::to_bits)
    }
    fn fit_now(&self, t: &str, size: f32, w: W, max_w: f32) -> String {
        if self.text_w(t, size, w) <= max_w {
            return t.to_owned();
        }
        let chars: Vec<char> = t.chars().collect();
        let (mut low, mut high) = (0, chars.len().saturating_sub(1));
        while low < high {
            let n = low + (high - low + 1) / 2;
            let s: String = chars[..n].iter().collect::<String>() + "…";
            if self.text_w(&s, size, w) <= max_w {
                low = n;
            } else {
                high = n - 1;
            }
        }
        chars[..low].iter().collect::<String>() + "…"
    }

    /// 按宽度折行，最多 `max_lines` 行，还有剩余内容时最后一行加省略号。
    pub fn wrap(&self, t: &str, size: f32, w: W, max_w: f32, max_lines: usize) -> std::sync::Arc<Vec<String>> {
        memo(self.ui.ctx(), ("wrap", t, w, max_lines, self.text_key(size, max_w)), || self.wrap_now(t, size, w, max_w, max_lines).into())
    }
    fn wrap_now(&self, t: &str, size: f32, w: W, max_w: f32, max_lines: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut used = 0usize;
        let mut total = 0usize;
        for ch in t.chars() {
            total += 1;
            if ch == '\n' {
                used = total;
                out.push(std::mem::take(&mut cur));
            } else {
                cur.push(ch);
                if self.text_w(&cur, size, w) > max_w && cur.chars().count() > 1 {
                    let rest = cur.split_off(break_at(&cur));
                    used = total - rest.chars().count();
                    out.push(std::mem::replace(&mut cur, rest.trim_start().to_owned()));
                }
            }
            if out.len() == max_lines {
                break;
            }
        }
        if out.len() < max_lines && !cur.is_empty() {
            used = total;
            out.push(cur);
        }
        if out.len() == max_lines && used < t.chars().count() {
            if let Some(last) = out.last_mut() {
                // 後面還有字：一定要看得出來被截短。
                *last = self.fit(&format!("{}…", last.trim_end()), size, w, max_w);
            }
        }
        out
    }

    // ---------- 图形 ----------
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color32) {
        self.painter.rect_filled(self.rect(x, y, w, h), r * self.s, color);
    }
    pub fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Color32) {
        self.painter.rect_stroke(
            self.rect(x, y, w, h),
            r * self.s,
            Stroke::new(width * self.s, color),
            egui::StrokeKind::Middle,
        );
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, color: Color32) {
        self.painter.circle_filled(self.pos(x, y), r * self.s, color);
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, width: f32, color: Color32) {
        self.painter.circle_stroke(self.pos(x, y), r * self.s, Stroke::new(width * self.s, color));
    }
    /// 以半径为中线的圆环描边，和 arc 同一套几何。
    /// egui 的 circle_stroke 把线宽整段画在半径外侧，和圆弧叠放时会错开半个线宽。
    pub fn ring_centered(&self, x: f32, y: f32, r: f32, width: f32, color: Color32) {
        let n = self.round(r, 0.02);
        let v: Vec<Pos2> = (0..n).map(|i| {let a = TAU * i as f32 / n as f32; self.pos(x + r * a.cos(), y + r * a.sin())}).collect();
        self.painter.add(egui::Shape::closed_line(v, Stroke::new(width * self.s, color)));
    }
    /// 半徑 `r` 的圓要切幾段，才能讓誤差小於 `error` 點；小圓不必切得和大圓一樣細。
    fn round(&self, r: f32, error: f32) -> usize {
        (PI / (2.0 * error / (r.abs() * self.s).max(0.1)).sqrt()).clamp(16.0, 96.0) as usize
    }
    pub fn seg(&self, a: (f32, f32), b: (f32, f32), width: f32, color: Color32) {
        self.painter.line_segment([self.pos(a.0, a.1), self.pos(b.0, b.1)], Stroke::new(width * self.s, color));
    }
    pub fn path(&self, pts: &[(f32, f32)], width: f32, color: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.painter.add(egui::Shape::line(v, Stroke::new(width * self.s, color)));
    }
    pub fn poly(&self, pts: &[(f32, f32)], color: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.painter.add(egui::Shape::convex_polygon(v, color, Stroke::NONE));
    }
    /// 整圈描边，线宽以半径为中线向内外各占一半，和 [`Self::arc`] 的弧线完全重合。
    /// （`ring` 用的 `circle_stroke` 把线宽整个画在半径外侧，做进度环的轨道会和弧错开半个线宽。）
    pub fn track(&self, cx: f32, cy: f32, r: f32, width: f32, color: Color32) {
        let pts: Vec<Pos2> = (0..96)
            .map(|i| {
                let a = i as f32 / 96.0 * TAU;
                self.pos(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.painter.add(egui::Shape::closed_line(pts, Stroke::new(width * self.s, color)));
    }
    /// 圆弧描边（角度单位弧度，0 = 正右，顺时针为正）。
    pub fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, width: f32, color: Color32) {
        let n = (((a1 - a0).abs() / TAU) * self.round(r, 0.02) as f32).ceil().max(2.0) as usize;
        let pts: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.path(&pts, width, color);
    }
    /// 径向柔光（中心 color → 边缘透明）。
    pub fn glow(&self, cx: f32, cy: f32, r: f32, color: Color32) {
        let mut mesh = egui::Mesh::default();
        let c = self.pos(cx, cy);
        mesh.colored_vertex(c, color);
        // 外緣是透明的，切粗一點看不出來。
        let n = self.round(r, 0.06).min(48);
        for i in 0..=n {
            let a = i as f32 / n as f32 * TAU;
            // 中间加一圈 45% 处的半透明，近似高斯衰减
            mesh.colored_vertex(c + Vec2::angled(a) * r * 0.45 * self.s, color.gamma_multiply(0.45));
            mesh.colored_vertex(c + Vec2::angled(a) * r * self.s, Color32::TRANSPARENT);
        }
        for i in 0..n as u32 {
            let (m0, o0, m1, o1) = (1 + i * 2, 2 + i * 2, 3 + i * 2, 4 + i * 2);
            mesh.add_triangle(0, m0, m1);
            mesh.add_triangle(m0, o0, o1);
            mesh.add_triangle(m0, o1, m1);
        }
        self.painter.add(egui::Shape::mesh(mesh));
    }
    /// 圆角竖直渐变，沿用 egui 的边缘抗锯齿。
    pub fn vgrad(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, top: Color32, bottom: Color32) {
        self.gradient(self.rect(x, y, w, h), radius, top, bottom, true);
    }
    /// 圆角水平渐变（左 → 右），同样沿用 egui 的边缘抗锯齿。
    pub fn hgrad(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, left: Color32, right: Color32) {
        if w > 0.0 {
            self.gradient(self.rect(x, y, w, h), radius, left, right, false);
        }
    }
    fn gradient(&self, r: Rect, radius: f32, from: Color32, to: Color32, down: bool) {
        let (ctx, clip) = (self.ui.ctx(), self.painter.clip_rect());
        let ppp = ctx.pixels_per_point();
        // 裁切範圍只決定要不要整塊略過，不影響網格長相。
        if !clip.intersects(r) {
            return;
        }
        let key = ("gradient", [r.min.x, r.min.y, r.max.x, r.max.y, radius * self.s, ppp].map(f32::to_bits), from, to, down);
        let mesh = memo(ctx, key, || {
            let shape = egui::Shape::rect_filled(r, radius * self.s, Color32::WHITE);
            let mut out = egui::Mesh::default();
            for primitive in ctx.tessellate(vec![egui::epaint::ClippedShape { clip_rect: Rect::EVERYTHING, shape }], ppp) {
                let egui::epaint::Primitive::Mesh(mut mesh) = primitive.primitive else { continue };
                mesh.texture_id = egui::TextureId::default();
                for v in &mut mesh.vertices {
                    let t = if down { (v.pos.y - r.top()) / r.height() } else { (v.pos.x - r.left()) / r.width() };
                    v.color = alpha(mix(from, to, t.clamp(0.0, 1.0)), v.color.a() as f32 / 255.0);
                }
                out.append(mesh);
            }
            std::sync::Arc::new(out)
        });
        self.painter.add(egui::Shape::Mesh(mesh));
    }
    /// 虚线圆角框；`phase` 让虚线沿边「流动」。
    pub fn dashed(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Color32, phase: f32) {
        let mut pts = Vec::new();
        let corner = |cx: f32, cy: f32, a0: f32, pts: &mut Vec<Pos2>| {
            for i in 0..=8 {
                let a = a0 + FRAC_PI_2 * i as f32 / 8.0;
                pts.push(self.pos(cx + r * a.cos(), cy + r * a.sin()));
            }
        };
        corner(x + w - r, y + r, -FRAC_PI_2, &mut pts);
        corner(x + w - r, y + h - r, 0.0, &mut pts);
        corner(x + r, y + h - r, FRAC_PI_2, &mut pts);
        corner(x + r, y + r, PI, &mut pts);
        pts.push(pts[0]);
        let dash = 4.0 * self.s;
        let gap = 3.5 * self.s;
        let off = (phase * self.s).rem_euclid(dash + gap);
        let shapes = egui::Shape::dashed_line_with_offset(&pts, Stroke::new(width * self.s, color), &[dash], &[gap], off);
        self.painter.extend(shapes);
    }

    // ---------- 交互 ----------
    pub fn hit(&self, x: f32, y: f32, w: f32, h: f32, id: impl std::hash::Hash) -> Response {
        let rect = self.rect(x, y, w, h).intersect(self.painter.clip_rect());
        let sense = if self.live { Sense::click() } else { Sense::hover() };
        let id = Id::new(("card", self.live, id));
        self.ui.interact(rect, id, sense)
    }

    pub fn hit_drag(&self,x:f32,y:f32,w:f32,h:f32,id:impl std::hash::Hash)->Response {
        let rect=self.rect(x,y,w,h).intersect(self.painter.clip_rect());
        self.ui.interact(rect,Id::new(("card-drag",self.live,id)),if self.live{Sense::click_and_drag()}else{Sense::hover()})
    }
    /// 悬停 / 按下的平滑过渡量（0..1）。
    pub fn hover_t(&self, r: &Response) -> (f32, f32) {
        let ctx = self.ui.ctx();
        let h = ctx.animate_bool_with_time(r.id.with("h"), self.live && r.hovered(), 0.14);
        let p = ctx.animate_bool_with_time(r.id.with("p"), self.live && r.is_pointer_button_down_on(), 0.07);
        (h, p)
    }


}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// 胶囊按钮：悬停提亮、按下轻微缩小，返回 (响应, 内容画布)。
pub fn capsule<'a>(
    c: &Card<'a>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: &str,
    base: Color32,
    hover: Color32,
) -> (Response, Card<'a>) {
    let r = c.hit(x, y, w, h, id);
    let (ht, pt) = c.hover_t(&r);
    let k = 1.0 - 0.05 * pt;
    let inner = c.scaled(x + w / 2.0, y + h / 2.0, k);
    inner.fill(x, y, w, h, h / 2.0, mix(base, hover, ht));
    (r, inner)
}

/// 勾：`t` 0..1 逐笔画出。
pub fn check(c: &Card, cx: f32, cy: f32, s: f32, t: f32, width: f32, color: Color32) {
    let a = (cx - s * 0.45, cy + s * 0.02);
    let b = (cx - s * 0.12, cy + s * 0.34);
    let d = (cx + s * 0.48, cy - s * 0.32);
    let t1 = (t / 0.4).clamp(0.0, 1.0);
    let t2 = ((t - 0.4) / 0.6).clamp(0.0, 1.0);
    if t1 <= 0.0 {
        return;
    }
    let p1 = (a.0 + (b.0 - a.0) * t1, a.1 + (b.1 - a.1) * t1);
    if t2 <= 0.0 {
        c.path(&[a, p1], width, color);
    } else {
        let p2 = (b.0 + (d.0 - b.0) * t2, b.1 + (d.1 - b.1) * t2);
        c.path(&[a, b, p2], width, color);
    }
}

pub(crate) fn bell_swing(elapsed:f64)->f32 {
    if !(0.0..0.95).contains(&elapsed) {return 0.0;}
    let t=elapsed as f32/0.95;
    (t*TAU*2.0).sin()*0.48*(1.0-t).sqrt()
}

/// 超寬的一行該從哪裡斷（位元組索引）：英文單字不拆開，標點不放行首。
fn break_at(line: &str) -> usize {
    let word = |c: char| c.is_ascii_graphic();
    let hangs = |c: char| "，。、；：！？）」』》…,.;:!?)".contains(c);
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let last = chars.len() - 1;
    (1..=last)
        .rev()
        .find(|&i| !(hangs(chars[i].1) || word(chars[i - 1].1) && word(chars[i].1)))
        .map_or(chars[last].0, |i| chars[i].0)
}

#[cfg(test)]
mod tests {
    use super::break_at;

    #[test]
    fn lines_break_between_words_and_before_no_punctuation() {
        let cut = |s: &str| s.split_at(break_at(s)).0.to_owned();
        assert_eq!(cut("放在 docs/pri"), "放在 ");
        assert_eq!(cut("都檢查過了。"), "都檢查過");
        assert_eq!(cut("一二三四"), "一二三");
        assert_eq!(cut("supercalifragi"), "supercalifrag", "整行一個字時只好拆開");
    }
}
