//! 開發用：不開視窗，直接把各個場景算成 PNG。
//!
//! 用法：island-shot [場景 …]，省略時全部輸出到 out/。
//! `--font=字型名稱` 換一種字型。
//! 加上 `--bench` 改成量每一幀花多少時間，不輸出圖。
use eframe::egui::{self, Color32, Pos2, Rect};
use nagisa::{demo, fonts};
use nagisa::island::{Island, Pointer, CANVAS};
use std::time::{Duration, Instant};
use nagisa::upstream::{raster::Raster, theme};

const PPP: f32 = 2.0;

fn main() {
    let (flags, only): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    if flags.iter().any(|f| f == "--bench") {
        // 一次量一個，彼此才不會搶處理器。
        println!("{:<16}{:>8}{:>8}{:>8}{:>10}", "場景", "推進", "排版", "切網格", "頂點");
        demo::SCENES.iter().filter(|x| only.is_empty() || only.iter().any(|o| o == x.name)).for_each(bench);
        return;
    }
    std::fs::create_dir_all("out").expect("無法建立 out/");
    std::thread::scope(|s| {
        for scene in demo::SCENES.iter().filter(|x| only.is_empty() || only.iter().any(|o| o == x.name)) {
            s.spawn(move || shoot(scene));
        }
    });
}

/// 把場景從頭演到尾，每一幀的畫面交給 `each`。
fn play(scene: &demo::Scene, last: f32, mut each: impl FnMut(f32, &egui::Context, egui::FullOutput, [Duration; 2])) {
    let ctx = egui::Context::default();
    let font = std::env::args().find_map(|a| a.strip_prefix("--font=").map(str::to_owned));
    theme::load_fonts(&ctx, font.as_deref().map(|f| fonts::faces(f).expect("找得到字型")));

    let mut island = Island::default();
    island.library.blocking = true;
    let mut cues = scene.cues.iter().peekable();
    let at = scene.hover.map(|(x, y)| Pos2::new(CANVAS.x / 2.0 + x, y));
    for frame in 0..=(last * 60.0).ceil() as usize {
        let t = frame as f32 / 60.0;
        while let Some((_, cue)) = cues.next_if(|(at, _)| t >= *at) {
            cue(&mut island);
        }
        // 先碰到膠囊讓它展開，再移到指定位置。
        let at = at.map(|p| if t < 0.4 { Pos2::new(if (p.x - CANVAS.x / 2.0).abs() > 90.0 { CANVAS.x / 2.0 } else { p.x }, 8.0) } else { p });
        let began = Instant::now();
        island.step(t, 1.0 / 60.0, Pointer { at, ..Default::default() });
        let stepped = began.elapsed();
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, CANVAS)), time: Some(t as f64), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(PPP);
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| island.paint(ui));
        });
        each(t, &ctx, out, [stepped, began.elapsed() - stepped]);
    }
}

/// 進場動畫跑完之後，平均每一幀的毫秒數。
fn bench(scene: &demo::Scene) {
    const WARM: f32 = 1.5;
    let (mut spent, mut frames, mut vertices) = ([Duration::ZERO; 3], 0u32, 0);
    play(scene, WARM + 3.0, |t, ctx, out, [step, paint]| {
        let began = Instant::now();
        let meshes = ctx.tessellate(out.shapes, PPP);
        if t < WARM {
            return;
        }
        for (sum, one) in spent.iter_mut().zip([step, paint, began.elapsed()]) {
            *sum += one;
        }
        frames += 1;
        vertices += meshes.iter().map(|m| if let egui::epaint::Primitive::Mesh(m) = &m.primitive { m.vertices.len() } else { 0 }).sum::<usize>();
    });
    let [step, paint, cut] = spent.map(|d| d.as_secs_f64() * 1000.0 / f64::from(frames));
    println!("{:<16}{step:>8.3}{paint:>8.3}{cut:>8.3}{:>10}", scene.name, vertices / frames as usize);
}

fn shoot(scene: &demo::Scene) {
    let mut raster = Raster::new((CANVAS.x * PPP) as usize, (CANVAS.y * PPP) as usize);
    let mut shots = scene.at.iter().peekable();
    play(scene, *scene.at.last().expect("至少一個時間點"), |t, ctx, out, _| {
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
    });
}

fn backdrop() -> [f32; 4] {
    let c = Color32::from_rgb(120, 146, 176);
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
}
