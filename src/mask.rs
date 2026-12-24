//! 把網格裁進「下緣兩角是圓的」區域。egui 只能裁矩形，立繪貼著圓角卡片時需要這個。
use eframe::egui::{epaint::Vertex, Color32, Mesh, Pos2, Rect};

#[derive(Clone, Copy, Debug)]
pub struct Mask {
    pub rect: Rect,
    pub radius: f32,
}

impl Mask {
    /// 裁切用的半平面：`(x, y)·n <= d` 為內側。上緣不裁，角色的頭可以探出去。
    fn planes(&self) -> Vec<(f32, f32, f32)> {
        const STEPS: usize = 9;
        let r = self.radius.min(self.rect.width() / 2.0).max(0.0);
        let mut out = Vec::with_capacity(STEPS * 2 + 2);
        for (cx, dir) in [(self.rect.right() - r, 1.0), (self.rect.left() + r, -1.0)] {
            for i in 0..=STEPS {
                let a = i as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
                let (nx, ny) = (a.cos() * dir, a.sin());
                out.push((nx, ny, nx * cx + ny * (self.rect.bottom() - r) + r));
            }
        }
        out
    }

    pub fn apply(&self, mesh: &Mesh) -> Mesh {
        let planes = self.planes();
        let mut out = Mesh::with_texture(mesh.texture_id);
        out.vertices.clone_from(&mesh.vertices);
        // 先算每個頂點在不在裡面；整顆在內或在外的三角形不必細裁。
        let (r, sides) = (self.radius.min(self.rect.width() / 2.0).max(0.0), self.rect.left()..=self.rect.right());
        let clear = |p: Pos2| sides.contains(&p.x) && p.y <= self.rect.bottom() - r;
        let outside: Vec<u32> = mesh
            .vertices
            .iter()
            .map(|v| if clear(v.pos) { 0 } else { planes.iter().enumerate().filter(|(_, p)| v.pos.x * p.0 + v.pos.y * p.1 > p.2).fold(0, |bits, (i, _)| bits | 1 << i) })
            .collect();
        for tri in mesh.indices.as_chunks::<3>().0 {
            let bits = [outside[tri[0] as usize], outside[tri[1] as usize], outside[tri[2] as usize]];
            if bits[0] & bits[1] & bits[2] != 0 {
                continue;
            }
            let cut = bits[0] | bits[1] | bits[2];
            if cut == 0 {
                out.indices.extend_from_slice(tri);
                continue;
            }
            let mut poly: Vec<Vertex> = tri.iter().map(|i| mesh.vertices[*i as usize]).collect();
            for (i, plane) in planes.iter().enumerate() {
                if cut & 1 << i != 0 {
                    poly = slice(&poly, *plane);
                }
            }
            let base = out.vertices.len() as u32;
            for i in 2..poly.len() as u32 {
                out.add_triangle(base, base + i - 1, base + i);
            }
            out.vertices.extend(poly);
        }
        out
    }
}

fn slice(poly: &[Vertex], (nx, ny, d): (f32, f32, f32)) -> Vec<Vertex> {
    let side = |v: &Vertex| v.pos.x * nx + v.pos.y * ny - d;
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, b) in poly.iter().enumerate() {
        let a = &poly[(i + poly.len() - 1) % poly.len()];
        let (sa, sb) = (side(a), side(b));
        if (sa > 0.0) != (sb > 0.0) {
            out.push(between(a, b, sa / (sa - sb)));
        }
        if sb <= 0.0 {
            out.push(*b);
        }
    }
    out
}

fn between(a: &Vertex, b: &Vertex, k: f32) -> Vertex {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    let (p, q) = (a.color.to_array(), b.color.to_array());
    let [r, g, bl, al] = std::array::from_fn(|i| mix(p[i], q[i]));
    Vertex {
        pos: a.pos + (b.pos - a.pos) * k,
        uv: Pos2::new(a.uv.x + (b.uv.x - a.uv.x) * k, a.uv.y + (b.uv.y - a.uv.y) * k),
        color: Color32::from_rgba_premultiplied(r, g, bl, al),
    }
}

/// 垂直漸層色塊，`stops` 為（y, 顏色），由上到下。
pub fn gradient(x0: f32, x1: f32, stops: &[(f32, Color32)]) -> Mesh {
    let mut mesh = Mesh::default();
    for (i, &(y, color)) in stops.iter().enumerate() {
        mesh.colored_vertex(Pos2::new(x0, y), color);
        mesh.colored_vertex(Pos2::new(x1, y), color);
        if i > 0 {
            let n = i as u32 * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_left_is_inside_the_rounded_corners() {
        let mask = Mask { rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 80.0)), radius: 20.0 };
        let stops: Vec<_> = (0..12).map(|i| (-20.0 + i as f32 * 10.0, Color32::WHITE)).collect();
        let cut = mask.apply(&gradient(-30.0, 130.0, &stops));
        assert!(!cut.indices.is_empty());
        let mut top = f32::MAX;
        for i in &cut.indices {
            let p = cut.vertices[*i as usize].pos;
            top = top.min(p.y);
            assert!((-0.01..=100.01).contains(&p.x) && p.y <= 80.01);
            for cx in [20.0, 80.0] {
                if p.y > 60.0 && (p.x - 50.0).abs() > 30.0 && (p.x - 50.0) * (cx - 50.0) > 0.0 {
                    assert!(p.distance(Pos2::new(cx, 60.0)) < 20.4, "{p:?}");
                }
            }
        }
        assert_eq!(top, -20.0, "上緣保留");
    }
}
