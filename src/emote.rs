//! 角色頭旁的漫畫式小符號，用動作說明正在做什麼。
use crate::chara::puppet::Mood;
use crate::upstream::anim::{ease_out_cubic, hash01, lerp, smoothstep};
use crate::upstream::paint::{alpha, Card, H};
use crate::upstream::theme::{self, W};
use eframe::egui::Color32;
use std::f32::consts::{PI, TAU};

const INK: Color32 = Color32::from_rgb(44, 40, 58);

/// `(x, y)` 是對話泡泡的中心；`t` 為秒。
pub fn draw(c: &Card, x: f32, y: f32, mood: Mood, t: f32, tint: Color32) {
    if mood == Mood::Sleep {
        for i in 0..3 {
            let k = (t * 0.32 + i as f32 / 3.0).fract();
            let fade = (k * PI).sin();
            let (dx, dy) = (k * 10.0 + 3.0 * (k * TAU).sin(), 12.0 - k * 26.0);
            c.text(x + dx - 6.0, y + dy, "z", 9.0 + k * 6.0, W::Bold, alpha(c.skin.text, fade * 0.9), H::Center);
        }
        return;
    }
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

pub fn heart(c: &Card, x: f32, y: f32, r: f32, color: Color32) {
    c.circle(x - r * 0.45, y - r * 0.25, r * 0.55, color);
    c.circle(x + r * 0.45, y - r * 0.25, r * 0.55, color);
    c.poly(&[(x - r * 0.93, y + r * 0.02), (x, y - r * 0.3), (x + r * 0.93, y + r * 0.02), (x, y + r)], color);
}

/// 完成時灑下的紙花。`t` 為登場後經過的秒數，座標範圍 `w × h`。
pub fn confetti(c: &Card, w: f32, h: f32, t: f32, tint: Color32) {
    let colors = [tint, Color32::from_rgb(255, 214, 102), Color32::from_rgb(255, 138, 160), Color32::from_rgb(130, 214, 255), Color32::WHITE];
    for i in 0..34u64 {
        let r = |k: u64| hash01(i * 31 + k);
        let t = t - r(1) * 0.35;
        if !(0.0..2.8).contains(&t) {
            continue;
        }
        // 從左側角色附近噴出，受重力與空氣阻力落下。
        let drag = 1.0 - (-2.2 * t).exp();
        let x = 74.0 + (r(2) - 0.25) * w * 0.95 * drag + 5.0 * (t * 4.0 + r(3) * TAU).sin();
        let y = h * 0.55 - (90.0 + 120.0 * r(4)) * drag + 62.0 * t * t * (0.5 + 0.5 * r(5));
        let spin = t * (3.0 + 5.0 * r(6)) + r(7) * TAU;
        let (dx, dy) = (spin.cos() * 3.2, spin.sin() * 3.2);
        let flat = (t * 6.0 + r(8) * TAU).cos() * 1.5;
        let color = alpha(colors[i as usize % colors.len()], 1.0 - smoothstep(2.0, 2.8, t));
        c.poly(&[(x - dx - dy * 0.4, y - dy + flat), (x + dy * 0.4 + flat, y - dx), (x + dx, y + dy - flat), (x - dy * 0.4, y + dx)], color);
    }
}

/// 在兩人之間飛的東西。
pub fn parcel(c: &Card, x: f32, y: f32, kind: crate::model::TalkKind, tint: Color32) {
    use crate::model::TalkKind::*;
    let paper = Color32::from_rgb(255, 252, 244);
    match kind {
        Message => {
            c.fill(x - 11.0, y - 7.5, 22.0, 15.0, 2.5, paper);
            c.path(&[(x - 10.0, y - 6.5), (x, y + 1.5), (x + 10.0, y - 6.5)], 1.5, INK);
            heart(c, x, y + 1.5, 3.4, Color32::from_rgb(255, 104, 130));
        }
        Spawn => {
            c.fill(x - 8.0, y - 10.0, 16.0, 20.0, 2.5, paper);
            for i in 0..3 {
                let ly = y - 5.0 + i as f32 * 5.0;
                c.ring(x - 4.2, ly, 1.3, 1.0, INK);
                c.seg((x - 0.8, ly), (x + 5.0, ly), 1.5, tint);
            }
        }
        Report | Setback => {
            let tint = if kind == Setback { Color32::from_rgb(150, 150, 160) } else { tint };
            c.fill(x - 9.0, y - 5.0, 18.0, 13.0, 2.0, tint);
            c.fill(x - 10.5, y - 8.0, 21.0, 5.0, 1.8, paper);
            c.fill(x - 1.8, y - 8.0, 3.6, 16.0, 0.0, theme::YELLOW);
            c.ring(x - 3.2, y - 10.4, 2.6, 1.8, theme::YELLOW);
            c.ring(x + 3.2, y - 10.4, 2.6, 1.8, theme::YELLOW);
        }
        Handoff => {
            c.seg((x - 9.0, y + 5.0), (x + 9.0, y - 5.0), 6.0, paper);
            c.seg((x - 3.0, y + 1.7), (x + 3.0, y - 1.7), 6.0, tint);
        }
    }
}

/// 收到東西的瞬間往外冒的愛心、星星或汗珠。`k` 0..1。
pub fn burst(c: &Card, x: f32, y: f32, k: f32, kind: crate::model::TalkKind) {
    use crate::model::TalkKind;
    if !(0.0..1.0).contains(&k) {
        return;
    }
    let out = ease_out_cubic(k);
    let fade = 1.0 - smoothstep(0.45, 1.0, k);
    c.ring_centered(x, y, 16.0 + 44.0 * out, 2.4 * (1.0 - k) + 0.1, alpha(c.skin.text, 0.6 * (1.0 - k)));
    for i in 0..9 {
        let a = i as f32 / 9.0 * TAU + 0.4;
        let far = 0.75 + 0.5 * hash01(i as u64 + 3);
        let (px, py) = (x + a.cos() * (22.0 + 38.0 * out) * far, y + a.sin() * (18.0 + 30.0 * out) * far + 14.0 * k * k);
        let size = 0.7 + 0.6 * hash01(i as u64 + 40);
        match kind {
            TalkKind::Message => heart(c, px, py, 5.0 * size, alpha(Color32::from_rgb(255, 120, 146), fade)),
            TalkKind::Setback => drop(c, px, py, 5.0 * size, alpha(Color32::from_rgb(140, 200, 255), fade)),
            _ => star(c, px, py, 7.5 * size, alpha(Color32::from_rgb(255, 222, 120), fade)),
        }
    }
}
