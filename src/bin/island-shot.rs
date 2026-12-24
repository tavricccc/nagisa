//! 開發用：不開視窗，直接把各個場景算成 PNG。
//!
//! 用法：island-shot [場景 …]，省略時全部輸出到 out/。
use eframe::egui::{self, Color32, Pos2, Rect};
use t3_island::demo;
use t3_island::island::{Island, Pointer, CANVAS};
use t3_island::upstream::{raster::Raster, theme};

const PPP: f32 = 2.0;

fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect();
    std::fs::create_dir_all("out").expect("無法建立 out/");
    std::thread::scope(|s| {
        for scene in demo::SCENES.iter().filter(|x| only.is_empty() || only.iter().any(|o| o == x.name)) {
            s.spawn(move || shoot(scene));
        }
    });
}

fn shoot(scene: &demo::Scene) {
    let ctx = egui::Context::default();
    theme::load_fonts(&ctx);
    let mut island = Island::default();
    island.library.blocking = true;
    let mut cues = scene.cues.iter().peekable();
    let mut raster = Raster::new((CANVAS.x * PPP) as usize, (CANVAS.y * PPP) as usize);
    let at = scene.hover.map(|(x, y)| Pos2::new(CANVAS.x / 2.0 + x, y));
    let last = *scene.at.last().expect("至少一個時間點");
    let mut shots = scene.at.iter().peekable();
    for frame in 0..=(last * 60.0).ceil() as usize {
        let t = frame as f32 / 60.0;
        while let Some((_, cue)) = cues.next_if(|(at, _)| t >= *at) {
            cue(&mut island);
        }
        // 先碰到膠囊讓它展開，再移到指定位置。
        let at = at.map(|p| if t < 0.4 { Pos2::new(CANVAS.x / 2.0, 8.0) } else { p });
        island.step(t, 1.0 / 60.0, Pointer { at, ..Default::default() });
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, CANVAS)), time: Some(t as f64), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(PPP);
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| island.paint(ui));
        });
        raster.update_textures(&out.textures_delta);
        if shots.peek().is_some_and(|s| t + 1e-3 >= **s) {
            let at = shots.next().expect("剛確認過");
            raster.buf.fill(backdrop());
            raster.draw(&ctx.tessellate(out.shapes, PPP), PPP);
            let mut rgba = Vec::new();
            raster.to_rgba8(&mut rgba);
            let path = format!("out/{}-{at:.2}.png", scene.name);
            image::save_buffer(&path, &rgba, raster.w as u32, raster.h as u32, image::ColorType::Rgba8).expect("寫入 PNG");
        }
    }
}

fn backdrop() -> [f32; 4] {
    let c = Color32::from_rgb(120, 146, 176);
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
}
