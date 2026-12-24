//! 角色頭旁的漫畫式小符號，用動作說明正在做什麼。
use crate::chara::puppet::Mood;
use crate::upstream::anim::{hash01, lerp, smoothstep};
use crate::upstream::paint::{alpha, Card, H};
use crate::upstream::theme::{self, W};
use eframe::egui::Color32;
use std::f32::consts::PI;

const INK: Color32 = Color32::from_rgb(44, 40, 58);

/// `(x, y)` 是對話泡泡的中心；`t` 為秒。
pub fn draw(c: &Card, x: f32, y: f32, mood: Mood, t: f32, tint: Color32) {
    if mood == Mood::Fail {
        // 冷汗
        for i in 0..2 {
            let k = (t * 0.7 + i as f32 * 0.5).fract();
            drop(c, x - 4.0 + i as f32 * 8.0, y - 4.0 + k * 12.0, 4.2, alpha(Color32::from_rgb(140, 210, 255), 1.0 - k * k));
        }
        return;
    }
    if mood == Mood::Done {
        for i in 0..3 {
            let k = (t * 0.8 + i as f32 / 3.0).fract();
            let (dx, dy) = [(0.0, -6.0), (9.0, 5.0), (-8.0, 6.0)][i];
            star(c, x + dx, y + dy, 6.5 * (k * PI).sin(), Color32::from_rgb(255, 222, 120));
        }
        return;
    }
    if mood == Mood::Listen {
        return;
    }
    let ask = mood == Mood::Ask;
    let bounce = 1.0 + 0.05 * (t * if ask { 7.0 } else { 2.2 }).sin();
    let c = &c.scaled(x, y, bounce);
    let (plate, ink) = if ask { (theme::YELLOW, INK) } else { (c.skin.paper, c.skin.ink) };
    c.poly(&[(x - 7.5, y + 5.0), (x - 1.0, y + 9.0), (x - 11.0, y + 14.0)], plate);
    c.fill(x - 13.0, y - 11.0, 26.0, 22.0, 11.0, plate);
    match mood {
        Mood::Think => dots(c, x, y, t, ink),
        Mood::Run => {
            c.path(&[(x - 7.0, y - 4.0), (x - 3.0, y), (x - 7.0, y + 4.0)], 1.9, ink);
            if (t * 1.6).fract() < 0.6 {
                c.seg((x, y + 4.0), (x + 6.5, y + 4.0), 1.9, tint);
            }
        }
        Mood::Write => {
            // 筆尖來回，留下一道線
            let k = (t * 0.9).fract();
            let px = lerp(-6.0, 5.0, k);
            c.seg((x - 7.0, y + 5.0), (x + px, y + 5.0), 1.6, tint);
            let (a, b) = ((x + px, y + 4.0 + (k * 40.0).sin() * 0.6), (x + px + 5.0, y - 5.0));
            c.seg(a, b, 3.0, ink);
        }
        Mood::Read => {
            for (i, w) in [11.0, 13.0, 8.0].into_iter().enumerate() {
                let ly = y - 4.5 + i as f32 * 4.5;
                c.seg((x - 6.5, ly), (x - 6.5 + w, ly), 1.6, alpha(ink, 0.28));
                let k = smoothstep(i as f32 / 3.0, (i as f32 + 1.0) / 3.0, (t * 0.45).fract());
                c.seg((x - 6.5, ly), (x - 6.5 + w * k + 0.01, ly), 1.6, ink);
            }
        }
        Mood::Search => {
            let (sx, sy) = (x - 1.0 + 2.4 * (t * 2.4).cos(), y - 1.0 + 1.8 * (t * 2.4).sin());
            c.circle(sx, sy, 4.6, alpha(tint, 0.3));
            c.ring(sx, sy, 4.6, 1.8, ink);
            c.seg((sx + 3.4, sy + 3.4), (sx + 6.6, sy + 6.6), 2.2, ink);
        }
        Mood::Talk => {
            for i in 0..4 {
                let h = 2.4 + 3.6 * hash01((t * 8.0) as u64 * 7 + i as u64);
                let bx = x - 6.0 + i as f32 * 4.0;
                c.seg((bx, y - h), (bx, y + h), 2.0, tint);
            }
        }
        Mood::Delegate => {
            c.poly(&[(x - 7.0, y - 2.0), (x + 1.0, y - 6.0), (x + 1.0, y + 6.0), (x - 7.0, y + 2.0)], ink);
            for i in 0..2 {
                let k = (t * 1.4 + i as f32 * 0.5).fract();
                c.arc(x + 1.0, y, 3.5 + k * 6.0, PI * 0.28, PI * 0.72, 1.6, alpha(tint, 1.0 - k));
            }
        }
        Mood::Wait => {
            c.ring(x, y, 6.6, 1.7, ink);
            c.seg((x, y), (x, y - 4.2), 1.6, ink);
            let a = t * 1.3;
            c.seg((x, y), (x + 3.6 * a.cos(), y + 3.6 * a.sin()), 1.6, tint);
        }
        Mood::Ask => c.centered_text(x, y, "?", 17.0, W::Bold, ink, H::Center),
        _ => {}
    }
}

fn dots(c: &Card, x: f32, y: f32, t: f32, color: Color32) {
    for i in 0..3 {
        let lift = (t * 5.0 - i as f32 * 0.8).sin().max(0.0) * 3.0;
        c.circle(x - 5.6 + i as f32 * 5.6, y + 1.0 - lift, 1.9, color);
    }
}

pub fn star(c: &Card, x: f32, y: f32, r: f32, color: Color32) {
    if r < 0.4 {
        return;
    }
    // 四角星由兩個細長菱形組成，凸多邊形才能正確填色。
    let k = r * 0.24;
    c.poly(&[(x, y - r), (x + k, y), (x, y + r), (x - k, y)], color);
    c.poly(&[(x - r, y), (x, y - k), (x + r, y), (x, y + k)], color);
}

fn drop(c: &Card, x: f32, y: f32, r: f32, color: Color32) {
    c.circle(x, y, r * 0.62, color);
    c.poly(&[(x, y - r * 1.5), (x + r * 0.56, y - r * 0.2), (x - r * 0.56, y - r * 0.2)], color);
}

/// 一張折了角的紙，飛來飛去時用。`h` 是紙的高度，`angle` 是傾斜的弧度。
pub fn sheet(c: &Card, x: f32, y: f32, h: f32, angle: f32) {
    let (sin, cos) = angle.sin_cos();
    let w = h * 0.78;
    // 以紙的中心為原點，寬高都是 -0.5..0.5
    let at = |u: f32, v: f32| {
        let (dx, dy) = (u * w, v * h);
        (x + dx * cos - dy * sin, y + dx * sin + dy * cos)
    };
    let corner = 0.24;
    let outline = |grow: f32| {
        let e = 0.5 + grow;
        [at(-e, -e), at(e - corner, -e), at(e, corner - e), at(e, e), at(-e, e)]
    };
    // 淺色主題上也要看得出邊
    c.poly(&outline(0.06), alpha(INK, 0.35));
    c.poly(&outline(0.0), Color32::from_rgb(255, 252, 244));
    c.poly(&[at(0.5 - corner, -0.5), at(0.5, corner - 0.5), at(0.5 - corner, corner - 0.5)], Color32::from_rgb(206, 212, 226));
    for v in [-0.12, 0.08, 0.28] {
        c.seg(at(-0.3, v), at(0.3, v), h * 0.06, Color32::from_rgb(126, 150, 200));
    }
}
