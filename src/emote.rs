//! 傳話時飛來飛去的紙。
use crate::upstream::paint::{alpha, Card};
use eframe::egui::Color32;

const INK: Color32 = Color32::from_rgb(44, 40, 58);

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
