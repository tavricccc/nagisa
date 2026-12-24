//! 同一個模型開好幾個對話時的分身記號：換代表色、換站向、別上不同的髮飾。
use eframe::egui::{self, ecolor::Hsva, epaint::PathStroke, Color32, Pos2, Shape, Vec2};
use std::f32::consts::TAU;

/// 分身有幾種；0 是本尊，沒有髮飾。
pub const VARIANTS: u8 = 6;

/// 第 `variant` 位分身的代表色：沿色相環錯開，濃淡不變。
pub fn accent(theme: Color32, variant: u8) -> Color32 {
    const TURN: [f32; VARIANTS as usize] = [0.0, 0.42, -0.17, 0.17, -0.34, 0.27];
    if variant == 0 {
        return theme;
    }
    let mut hsv = Hsva::from(theme);
    hsv.h = (hsv.h + TURN[(variant % VARIANTS) as usize]).rem_euclid(1.0);
    // 偏灰的代表色轉了色相也看不出差別，補一點飽和度。
    // 黃綠一帶看起來特別亮，太豔會刺眼，壓低一些。
    hsv.s = hsv.s.clamp(0.45, 0.68);
    let glare = 1.0 - ((hsv.h - 0.2).abs() / 0.12).min(1.0);
    hsv.v *= 1.0 - 0.22 * glare;
    Color32::from(hsv)
}

/// 奇數位分身面向另一邊。
pub fn mirrored(variant: u8) -> bool {
    variant % 2 == 1
}

/// 畫髮飾。`r` 是大小，`angle` 跟著頭部轉。
pub fn draw(painter: &egui::Painter, at: Pos2, r: f32, angle: f32, variant: u8, color: Color32) {
    let turn = egui::emath::Rot2::from_angle(angle);
    let p = |x: f32, y: f32| at + turn * Vec2::new(x, y) * r;
    let light = crate::upstream::paint::mix(color, Color32::WHITE, 0.35);
    let edge = crate::upstream::paint::mix(color, Color32::from_rgb(20, 18, 30), 0.72);
    let line = PathStroke::new((r * 0.16).max(0.6), edge);
    let blob = |points: Vec<Pos2>, fill: Color32| painter.add(Shape::convex_polygon(points, fill, line.clone()));
    let dot = |x: f32, y: f32, k: f32, fill: Color32| painter.circle(p(x, y), r * k, fill, (line.width, edge));
    match variant % VARIANTS {
        1 => {
            // 星星：五個尖角加中間的五邊形，外框另外描
            let tip = |i: usize, k: f32| {
                let a = i as f32 / 10.0 * TAU - TAU / 4.0;
                p(a.cos() * k, a.sin() * k)
            };
            let ring: Vec<Pos2> = (0..10).map(|i| tip(i, if i % 2 == 0 { 1.1 } else { 0.52 })).collect();
            painter.add(Shape::closed_line(ring.clone(), PathStroke::new(line.width * 2.0, edge)));
            for i in 0..5 {
                painter.add(Shape::convex_polygon(vec![ring[(i * 2 + 9) % 10], ring[i * 2], ring[i * 2 + 1]], light, egui::Stroke::NONE));
            }
            painter.add(Shape::convex_polygon((0..5).map(|i| ring[i * 2 + 1]).collect(), light, egui::Stroke::NONE));
        }
        2 => {
            // 蝴蝶結
            for s in [-1.0, 1.0] {
                blob(vec![p(0.0, 0.0), p(0.5 * s, 1.15), p(0.95 * s, 0.85)], color);
                blob(vec![p(0.0, 0.0), p(1.05 * s, -0.72), p(1.3 * s, -0.1), p(1.05 * s, 0.55)], light);
            }
            dot(0.0, 0.0, 0.34, color);
        }
        3 => {
            // 小花
            for i in 0..5 {
                let a = i as f32 / 5.0 * TAU - TAU / 4.0;
                dot(a.cos() * 0.62, a.sin() * 0.62, 0.48, light);
            }
            dot(0.0, 0.0, 0.36, Color32::from_rgb(255, 226, 130));
        }
        4 => {
            // 兩條平行髮夾
            for y in [-0.42, 0.42] {
                blob(vec![p(-1.1, y - 0.2), p(1.1, y - 0.2), p(1.1, y + 0.2), p(-1.1, y + 0.2)], light);
            }
        }
        5 => {
            // 愛心
            let points = (0..28).map(|i| {
                let a = i as f32 / 28.0 * TAU;
                let y = 13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
                p(a.sin().powi(3), -y / 15.0)
            });
            painter.add(Shape::Path(egui::epaint::PathShape { points: points.collect(), closed: true, fill: light, stroke: line }));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chara::roster;

    #[test]
    fn every_double_gets_a_clearly_different_colour() {
        for figure in roster::ALL {
            let hues: Vec<f32> = (1..VARIANTS).map(|v| Hsva::from(accent(figure.theme, v)).h).collect();
            for (i, a) in hues.iter().enumerate() {
                for b in &hues[i + 1..] {
                    let gap = (a - b).abs();
                    assert!(gap.min(1.0 - gap) > 0.06, "{} 的分身顏色太接近", figure.key);
                }
            }
        }
    }
}
