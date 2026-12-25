//! 調主題的畫面：挑現成的，或直接在色盤上拖；整座島就是預覽。
use super::*;
use crate::skin::{legible, Rgb, PRESETS};
use crate::upstream::paint::{alpha, H};
use crate::upstream::theme::W;

pub(super) const STUDIO: Vec2 = Vec2::new(578.0, 232.0);
/// 右半邊的左緣
const LEFT: f32 = 178.0;
const PAD_W: f32 = 182.0;
const PAD_H: f32 = 66.0;
const PAD_Y: f32 = 108.0;
/// 滑鼠離開這麼久就自己收起來，免得一直擋著膠囊
const FORGET: f32 = 45.0;

/// 兩個色盤的飽和度與明度範圍（下 → 上）。
const BASE: (f32, f32, f32) = (0.35, 0.02, 0.98);
const ACCENT: (f32, f32, f32) = (0.72, 0.40, 0.82);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pad {
    Base,
    Accent,
}

pub(super) struct Studio {
    grip: Option<Pad>,
    /// 滑鼠上次在島上的時間
    seen: f32,
    /// 兩個色盤上圓點的位置，0..1
    base: Vec2,
    accent: Vec2,
    /// 正在挑字型
    listing: bool,
}

/// 字型清單的位置與每一格的大小，一排兩個
const LIST: Rect = Rect { min: Pos2::new(LEFT, 14.0), max: Pos2::new(LEFT + 2.0 * PAD_W + 16.0, 180.0) };
const ROW: f32 = 28.0;

fn spot(color: Rgb, (_, low, high): (f32, f32, f32)) -> Vec2 {
    let (h, l) = color.hue_light();
    Vec2::new(h, ((high - l) / (high - low)).clamp(0.0, 1.0))
}

fn pick(at: Vec2, (s, low, high): (f32, f32, f32)) -> Rgb {
    // 色相繞一圈會回到起點，最右邊留一點避免跳回紅色。
    Rgb::hsl(at.x * 0.999, s, high + (low - high) * at.y)
}

impl Island {
    pub fn open_studio(&mut self) {
        self.studio = Some(Studio { grip: None, seen: self.t, base: Vec2::ZERO, accent: Vec2::ZERO, listing: false });
        self.place_dots();
    }

    fn place_dots(&mut self) {
        let theme = self.theme;
        if let Some(s) = &mut self.studio {
            s.base = spot(theme.base, BASE);
            s.accent = spot(theme.accent.unwrap_or(Rgb(236, 128, 78)), ACCENT);
        }
    }

    pub(super) fn listing(&self) -> bool {
        self.studio.as_ref().is_some_and(|s| s.listing)
    }

    /// 先顯示上次的清單，同時請外殼重新整理。
    pub fn open_fonts(&mut self) {
        if let Some(s) = &mut self.studio {
            s.listing = true;
        }
        let last = std::mem::take(&mut self.fonts);
        self.show_fonts(last);
        self.actions.push(Action::ListFonts);
    }

    /// 列出可以挑的字型，並捲到目前用的那一個。
    pub fn show_fonts(&mut self, fonts: Vec<String>) {
        if fonts == self.fonts {
            return; // 重新整理後沒變，別動使用者捲到的位置
        }
        self.fonts = fonts;
        let current = self.font.as_ref().and_then(|f| self.fonts.iter().position(|n| n == f)).map_or(0, |i| i + 1);
        self.scroll.snap((current / 2) as f32 * ROW - (LIST.height() - ROW) / 2.0);
        self.scroll.snap(self.scroll.pos.clamp(0.0, self.overflow()));
    }

    /// 清單比看得到的多出多少。第一格是「預設」。
    fn overflow(&self) -> f32 {
        ((self.fonts.len() + 1).div_ceil(2) as f32 * ROW - LIST.height()).max(0.0)
    }

    pub(super) fn step_studio(&mut self, inside: bool) {
        let Some(s) = &mut self.studio else { return };
        if inside {
            s.seen = self.t;
        }
        if self.t - s.seen > FORGET {
            self.studio = None;
        } else if s.grip.is_some() && !self.down {
            s.grip = None;
            self.keep_theme();
        }
    }

    fn keep_theme(&mut self) {
        self.actions.push(Action::Restyle { theme: self.theme, mine: self.mine });
    }

    /// 換成現成的主題，或回到上次自己調的。
    fn choose(&mut self, theme: Theme) {
        self.set_theme(theme);
        self.place_dots();
        self.keep_theme();
    }

    /// 自己調的：記下來，之後換去別的主題還找得回來。
    fn adjust(&mut self, theme: Theme) {
        self.set_theme(theme);
        self.mine = Some(theme);
    }

    pub(super) fn paint_studio(&mut self, c: &Card) {
        self.paint_sample(c);
        if self.listing() {
            return self.paint_fonts(c);
        }
        self.paint_swatches(c);
        self.paint_pad(c, Pad::Base, LEFT, "底色");
        self.paint_pad(c, Pad::Accent, LEFT + PAD_W + 16.0, "主色");
        let right = LEFT + PAD_W * 2.0 + 16.0;
        let follow = self.theme.accent.is_none();
        if self.chip(c, right - 68.0, PAD_Y - 25.0, 68.0, "跟著角色", follow) {
            let accent = if follow { self.studio.as_ref().map(|s| pick(s.accent, ACCENT)) } else { None };
            self.adjust(Theme { accent, ..self.theme });
            self.keep_theme();
        }
        let y = PAD_Y + PAD_H + 14.0;
        self.paint_font(c, y + 14.0);
        if self.finish(c) {
            self.studio = None;
        }
    }

    /// 右下角的「完成」；回傳這一刻有沒有被按下。
    fn finish(&self, c: &Card) -> bool {
        const W: f32 = 64.0;
        let (x, y) = (LEFT + PAD_W * 2.0 + 16.0 - W, PAD_Y + PAD_H + 14.0);
        let hover = self.hovered(c, x, y, W, 28.0);
        let fill = mix(c.skin.text, c.skin.base, if hover { 0.14 } else { 0.0 });
        c.fill(x, y, W, 28.0, 14.0, fill);
        c.centered_text(x + W / 2.0, y + 14.0, "完成", 12.0, W::Semibold, legible(c.skin.base, fill), H::Center);
        hover && self.clicked
    }

    /// 目前的字型，按下去換一種。`y` 是這一列的中間。
    fn paint_font(&mut self, c: &Card, y: f32) {
        c.centered_text(LEFT, y, "字型", 12.0, W::Semibold, c.skin.text, H::Left);
        let name = c.fit(self.font.as_deref().unwrap_or("預設"), 11.0, W::Regular, 200.0);
        let w = c.text_w(&name, 11.0, W::Regular) + 24.0;
        if self.chip(c, LEFT + 34.0, y - 10.5, w, &name, false) {
            self.open_fonts();
        }
    }

    /// 字型清單；點了立刻換，左邊的卡片就是預覽。
    fn paint_fonts(&mut self, c: &Card) {
        let overflow = self.overflow();
        self.scroll.target = self.scroll.target.clamp(0.0, overflow);
        let scroll = self.scroll.pos.clamp(0.0, overflow);
        let within = self.hovered(c, LIST.min.x, LIST.min.y, LIST.width(), LIST.height());
        let inner = c.clipped(LIST.min.x, LIST.min.y, LIST.width(), LIST.height());
        let mut chosen = None;
        for (i, name) in std::iter::once(None).chain(self.fonts.iter().map(Some)).enumerate() {
            let (x, y) = (LIST.min.x + (i % 2) as f32 * (PAD_W + 8.0), LIST.min.y + (i / 2) as f32 * ROW - scroll);
            if y + ROW < LIST.min.y || y > LIST.max.y {
                continue;
            }
            let on = name == self.font.as_ref();
            let hover = within && self.hovered(c, x, y, PAD_W, ROW);
            let fill = mix(c.skin.base, c.skin.text, if on { 0.2 } else if hover { 0.08 } else { 0.0 });
            inner.fill(x, y + 1.0, PAD_W, ROW - 2.0, 9.0, fill);
            let weight = if on { W::Semibold } else { W::Regular };
            let text = c.fit(name.map_or("預設", String::as_str), 12.0, weight, PAD_W - 20.0);
            inner.text(x + 10.0, y + ROW / 2.0 + 4.4, &text, 12.0, weight, legible(if on { c.skin.text } else { c.skin.gray }, fill), H::Left);
            if hover && self.clicked && !on {
                chosen = Some(name.cloned());
            }
        }
        if overflow > 0.0 {
            // 還有多少沒看到
            let tall = LIST.height() * LIST.height() / (LIST.height() + overflow);
            let y = LIST.min.y + (LIST.height() - tall) * scroll / overflow;
            c.fill(LIST.max.x - 3.0, y, 3.0, tall, 1.5, alpha(c.skin.text, 0.28));
        }
        if let Some(font) = chosen {
            self.font.clone_from(&font);
            self.actions.push(Action::Font(font));
        }
        if self.finish(c) {
            if let Some(s) = &mut self.studio {
                s.listing = false;
            }
        }
    }

    fn paint_swatches(&mut self, c: &Card) {
        let current = self.theme;
        let mine = self.mine.filter(|m| PRESETS.iter().all(|p| p.1 != *m));
        let all = PRESETS.iter().copied().chain(mine.map(|m| ("自訂", m)));
        for (i, (name, theme)) in all.enumerate() {
            let (x, y) = (LEFT + 17.0 + i as f32 * 53.0, 32.0);
            let chosen = theme == current;
            let hover = self.hovered(c, x - 24.0, y - 22.0, 48.0, 54.0);
            let r = 16.0;
            if chosen || hover {
                c.ring_centered(x, y, r + 3.5, 2.0, if chosen { c.skin.text } else { alpha(c.skin.text, 0.35) });
            }
            let base = Color32::from(theme.base);
            c.circle(x, y, r + 0.8, alpha(c.skin.text, 0.28));
            c.circle(x, y, r, base);
            match theme.accent {
                Some(accent) => c.circle(x, y, 7.0, accent.into()),
                // 每位角色各自的顏色
                None => {
                    for (k, who) in [&roster::CLAUDE, &roster::GEMINI, &roster::DEEPSEEK].into_iter().enumerate() {
                        let a = k as f32 / 3.0 * std::f32::consts::TAU - 1.57;
                        c.circle(x + a.cos() * 5.6, y + a.sin() * 5.6, 4.2, who.theme);
                    }
                }
            }
            let color = if chosen { c.skin.text } else { c.skin.gray };
            c.text(x, y + 34.0, name, 11.0, if chosen { W::Semibold } else { W::Regular }, color, H::Center);
            if hover && self.clicked {
                self.choose(theme);
            }
        }
    }

    fn paint_pad(&mut self, c: &Card, pad: Pad, x: f32, label: &str) {
        c.text(x, PAD_Y - 9.0, label, 12.0, W::Semibold, c.skin.text, H::Left);
        let range = if pad == Pad::Base { BASE } else { ACCENT };
        // 沒在用的色盤退後，但仍可直接拖來啟用。
        let c = &c.faded(if pad == Pad::Accent && self.theme.accent.is_none() { 0.45 } else { 1.0 });
        let area = c.rect(x, PAD_Y, PAD_W, PAD_H);
        const COLS: u32 = 36;
        const ROWS: u32 = 8;
        let mut mesh = egui::Mesh::default();
        for row in 0..=ROWS {
            for col in 0..=COLS {
                let at = Vec2::new(col as f32 / COLS as f32, row as f32 / ROWS as f32);
                mesh.colored_vertex(area.min + at * area.size(), pick(at, range).into());
                if row > 0 && col > 0 {
                    let n = row * (COLS + 1) + col;
                    mesh.add_triangle(n, n - 1, n - COLS - 1);
                    mesh.add_triangle(n - 1, n - COLS - 2, n - COLS - 1);
                }
            }
        }
        c.painter.add(egui::Shape::mesh(Mask { rect: area, radius: 12.0 * c.s }.apply(&mesh)));
        c.stroke(x, PAD_Y, PAD_W, PAD_H, 12.0, 1.0, alpha(c.skin.text, 0.18));

        let press = self.pressed && self.hovered(c, x, PAD_Y, PAD_W, PAD_H);
        let Some(studio) = &mut self.studio else { return };
        if press {
            studio.grip = Some(pad);
        }
        let held = studio.grip == Some(pad);
        let dot = if pad == Pad::Base { &mut studio.base } else { &mut studio.accent };
        let moved = self.cursor.filter(|_| held).map(|p| ((p - area.min) / area.size()).clamp(Vec2::ZERO, Vec2::splat(1.0)));
        if let Some(at) = moved {
            *dot = at;
        }
        let at = *dot;
        let r = if held { 9.0 } else { 7.0 };
        let (px, py) = (x + (at.x * PAD_W).clamp(r, PAD_W - r), PAD_Y + (at.y * PAD_H).clamp(r, PAD_H - r));
        c.circle(px, py, r + 1.0, alpha(Color32::BLACK, 0.35));
        c.circle(px, py, r, Color32::WHITE);
        c.circle(px, py, r - 2.5, pick(at, range).into());
        if moved.is_some() {
            let color = pick(at, range);
            let theme = if pad == Pad::Base { Theme { base: color, ..self.theme } } else { Theme { accent: Some(color), ..self.theme } };
            if theme != self.theme {
                self.adjust(theme);
                // 拖的時候要跟手，不做漸變。
                self.skin_at = f32::NEG_INFINITY;
            }
        }
    }

    /// 開關；回傳這一刻有沒有被按下。
    fn chip(&self, c: &Card, x: f32, y: f32, w: f32, label: &str, on: bool) -> bool {
        let h = 21.0;
        let hover = self.hovered(c, x, y, w, h);
        let fill = if on { mix(c.skin.base, c.skin.text, 0.24) } else { mix(c.skin.base, c.skin.text, 0.06) };
        let fill = mix(fill, c.skin.text, if hover { 0.08 } else { 0.0 });
        c.fill(x, y, w, h, h / 2.0, fill);
        let color = legible(if on { c.skin.text } else { c.skin.gray }, fill);
        c.centered_text(x + w / 2.0, y + h / 2.0, label, 11.0, if on { W::Semibold } else { W::Regular }, color, H::Center);
        hover && self.clicked
    }
}
