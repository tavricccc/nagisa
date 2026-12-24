//! 卡片背景裡隨動作改變的氛圍：讓人不看文字也感覺得到她在忙什麼。
use crate::chara::puppet::Mood;
use crate::upstream::anim::{hash01, lerp, smoothstep};
use crate::upstream::paint::{alpha, mix, Card, H};
use crate::upstream::theme::W;
use eframe::egui::{Color32, Mesh, Rect};
use std::f32::consts::{PI, TAU};

/// 畫在 `area`（局部座標）內；`focus` 是臉的位置，`seed` 讓每張卡錯開。
pub fn draw(c: &Card, area: Rect, focus: (f32, f32), mood: Mood, t: f32, color: Color32, seed: u64) {
    let (x, y, w, h) = (area.left(), area.top(), area.width(), area.height());
    let c = &c.clipped(x, y, w, h);
    let light = mix(color, c.skin.text, 0.45);
    // 光暈一定要比底色亮，淺色主題才不會像污漬
    let shine = mix(color, Color32::WHITE, 0.45);
    let r = |i: u64, k: u64| hash01(seed ^ (i * 101 + k));
    // 由下往上飄的一群東西：位置與淡入淡出
    let float = |i: u64, speed: f32| {
        let k = (t * speed * (0.7 + 0.6 * r(i, 1)) + r(i, 2)).fract();
        let sway = 5.0 * (t * 0.9 + r(i, 3) * TAU).sin();
        (x + w * (0.06 + 0.88 * r(i, 4)) + sway, y + h * (0.95 - 0.9 * k), (k * PI).sin())
    };
    match mood {
        Mood::Think | Mood::Read | Mood::Listen => {
            for i in 0..9 {
                let (px, py, fade) = float(i, 0.09);
                c.glow(px, py, 5.0 + 7.0 * r(i, 5), alpha(shine, 0.42 * fade));
            }
        }
        // 終端機輸出不斷往上捲
        Mood::Run => {
            const ROW: f32 = 9.0;
            let scroll = t * 16.0;
            for i in 0..(h / ROW) as u64 + 2 {
                let line = i + (scroll / ROW) as u64;
                let py = y + i as f32 * ROW - scroll % ROW;
                let start = x + 8.0 + 10.0 * (r(line, 1) * 3.0).floor();
                let len = w * (0.15 + 0.5 * r(line, 2));
                c.seg((start, py), (start + len, py), 2.6, alpha(light, 0.17));
                c.seg((start + len + 5.0, py), (start + len + 5.0 + w * 0.2 * r(line, 3), py), 2.6, alpha(color, 0.30));
            }
        }
        // 一行一行寫出來
        Mood::Write => {
            const ROWS: u64 = 9;
            let at = t * 1.5 + r(0, 9) * ROWS as f32;
            for i in 0..ROWS {
                let age = (at - i as f32).rem_euclid(ROWS as f32);
                let grow = smoothstep(0.0, 1.0, age);
                let py = y + 12.0 + i as f32 * (h * 0.62 / ROWS as f32);
                let len = (w - 24.0) * (0.35 + 0.6 * r(i, 1)) * grow;
                let fade = smoothstep(ROWS as f32, ROWS as f32 - 3.0, age);
                c.seg((x + 12.0, py), (x + 12.0 + len, py), 2.6, alpha(light, 0.24 * fade));
                if age < 1.0 {
                    c.glow(x + 12.0 + len, py, 9.0, alpha(shine, 0.85));
                }
            }
        }
        // 雷達：一圈圈往外找
        Mood::Search => {
            for i in 0..3 {
                let k = (t * 0.34 + i as f32 / 3.0).fract();
                c.ring_centered(focus.0, focus.1, 26.0 + k * w * 0.75, 1.6, alpha(light, 0.42 * (1.0 - k)));
            }
            for i in 0..5 {
                let blink = (t * 1.1 + r(i, 1) * TAU).sin().max(0.0);
                c.circle(x + w * r(i, 2), y + h * 0.7 * r(i, 3), 1.7, alpha(light, 0.7 * blink));
            }
        }
        // 聲波與號召的光芒
        Mood::Talk | Mood::Delegate => {
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU + t * 0.12;
                let beat = 0.5 + 0.5 * (t * 5.0 + i as f32 * 1.7).sin();
                let (from, to) = (44.0, lerp(58.0, w * 0.62, beat));
                let at = |d: f32| (focus.0 + a.cos() * d, focus.1 + a.sin() * d);
                c.seg(at(from), at(to), 2.4, alpha(light, 0.20));
            }
        }
        // 鐘面慢慢轉
        Mood::Wait => {
            for i in 0..24 {
                let a = i as f32 / 24.0 * TAU + t * 0.1;
                let on = ((t * 4.0) as u64 % 24) == i;
                c.circle(focus.0 + a.cos() * 54.0, focus.1 + a.sin() * 54.0, if on { 2.6 } else { 1.4 }, alpha(light, if on { 0.9 } else { 0.35 }));
            }
        }
        Mood::Ask => {
            for i in 0..6 {
                let (px, py, fade) = float(i, 0.16);
                c.text(px, py, "?", 12.0 + 12.0 * r(i, 5), W::Bold, alpha(c.skin.yellow, 0.42 * fade), H::Center);
            }
        }
        Mood::Done => {
            for i in 0..12 {
                let (px, py, fade) = float(i, 0.28);
                crate::emote::star(c, px, py, 3.0 + 4.0 * r(i, 5), alpha(Color32::from_rgb(255, 226, 140), 0.85 * fade));
            }
        }
        Mood::Fail => {
            for i in 0..14 {
                let k = (t * (0.9 + 0.5 * r(i, 1)) + r(i, 2)).fract();
                let (px, py) = (x + w * r(i, 3), y + h * k);
                c.seg((px, py), (px - 1.5, py + 9.0), 1.2, alpha(Color32::from_rgb(140, 190, 235), 0.34));
            }
        }
        Mood::Sleep => {
            for i in 0..12 {
                let twinkle = 0.5 + 0.5 * (t * (0.6 + r(i, 1)) + r(i, 2) * TAU).sin();
                crate::emote::star(c, x + w * r(i, 3), y + h * 0.75 * r(i, 4), 1.6 + 2.2 * r(i, 5), alpha(mix(c.skin.text, color, 0.15), 0.75 * twinkle));
            }
        }
    }
}

/// 斜斜掃過 `area` 的一道光，`k` 0..1。
pub fn sheen(c: &Card, area: Rect, k: f32, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    if !(0.0..1.0).contains(&k) {
        return mesh;
    }
    let (band, slant) = (area.width().min(150.0) * 0.55, 34.0);
    let mid = lerp(area.left() - band - slant, area.right() + band, k);
    for (dx, a) in [(-band, 0.0), (0.0, 1.0), (band * 0.35, 0.0)] {
        // 光帶兩端超出卡片，靠裁切收邊
        mesh.colored_vertex(c.pos((mid + dx + slant).clamp(area.left(), area.right()), area.top()), alpha(color, a));
        mesh.colored_vertex(c.pos((mid + dx).clamp(area.left(), area.right()), area.bottom()), alpha(color, a));
    }
    for n in [0, 2] {
        mesh.add_triangle(n, n + 1, n + 2);
        mesh.add_triangle(n + 1, n + 3, n + 2);
    }
    mesh
}
