//! 島緣的流光：每位正在工作的人貢獻自己的代表色，沿著下緣慢慢流動。
use crate::upstream::anim::{lerp, smoothstep};
use crate::upstream::paint::{alpha, mix};
use eframe::egui::{self, Color32, Mesh, Pos2, Vec2};

const STEP: f32 = 7.0;

/// `outline` 為島的外輪廓（右上 → 下緣 → 左上）；`strength` 0..1。
pub fn draw(painter: &egui::Painter, outline: &[Pos2], colors: &[Color32], t: f32, strength: f32) {
    if colors.is_empty() || strength < 0.02 {
        return;
    }
    let points = resample(outline);
    let last = points.len() - 1;
    let mut mesh = Mesh::default();
    for (i, &p) in points.iter().enumerate() {
        let u = i as f32 / last as f32;
        let along = (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalized();
        let inward = Vec2::new(-along.y, along.x);
        // 越靠近螢幕上緣越淡，看起來像從下面透上來。
        let edge = smoothstep(0.0, 0.2, u) * smoothstep(1.0, 0.8, u);
        let comet: f32 = (0..2)
            .map(|k| {
                let d = (u - (t * 0.1 + k as f32 * 0.5).fract() * 1.2 + 0.1) / 0.07;
                (-d * d).exp()
            })
            .sum();
        let color = blend(colors, u + t * 0.05);
        let glow = strength * edge * (0.30 + 0.55 * comet);
        // 最外側的羽化，邊緣才不會有鋸齒
        mesh.colored_vertex(p - inward * 0.6, Color32::TRANSPARENT);
        mesh.colored_vertex(p + inward * 0.3, alpha(mix(color, Color32::WHITE, 0.4 * comet), glow));
        mesh.colored_vertex(p + inward * 1.5, alpha(color, glow * 0.8));
        mesh.colored_vertex(p + inward * lerp(6.0, 13.0, comet.min(1.0)), Color32::TRANSPARENT);
        if i > 0 {
            let n = i as u32 * 4;
            for k in 0..3 {
                mesh.add_triangle(n + k - 4, n + k - 3, n + k);
                mesh.add_triangle(n + k - 3, n + k + 1, n + k);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 頭尾相接的多色漸層。
fn blend(colors: &[Color32], u: f32) -> Color32 {
    let at = u.rem_euclid(1.0) * colors.len() as f32;
    let i = at as usize % colors.len();
    mix(colors[i], colors[(i + 1) % colors.len()], smoothstep(0.2, 0.8, at.fract()))
}

fn resample(line: &[Pos2]) -> Vec<Pos2> {
    let mut out = vec![line[0]];
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / STEP).ceil() as usize;
        out.extend((1..=n).map(|k| w[0].lerp(w[1], k as f32 / n as f32)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_edges_are_split_and_ends_kept() {
        let line = [Pos2::ZERO, Pos2::new(0.0, 20.0), Pos2::new(0.0, 20.0), Pos2::new(100.0, 20.0)];
        let out = resample(&line);
        assert_eq!((out[0], *out.last().unwrap()), (line[0], line[3]));
        assert!(out.windows(2).all(|w| (0.01..=STEP).contains(&w[0].distance(w[1]))));
    }
}
