//! 各場景共用的文字處理與排版小工具。
use super::*;
use crate::upstream::paint::H;
use crate::upstream::theme::W;

pub(super) fn elapsed(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    match s {
        0..60 => format!("{s} 秒"),
        60..3600 => format!("{} 分", s / 60),
        _ => format!("{} 小時 {} 分", s / 3600, s / 60 % 60),
    }
}

/// `claude-opus-5-6` → `Opus 5.6`，`bazaarlink/deepseek-v4.1-flash-1214:floor` → `Deepseek V4.1 Flash`
pub(super) fn model_name(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model).split(':').next().unwrap_or_default();
    let mut words: Vec<String> = Vec::new();
    for part in name.trim_start_matches("claude-").split(['-', '_', ' ']) {
        let digits = part.chars().all(|c| c.is_ascii_digit() || c == '.');
        if part.is_empty() || (digits && part.len() >= 4) {
            continue;
        }
        match words.last_mut() {
            // 連續的單獨數字是版號：5-6 → 5.6
            Some(last) if digits && last.chars().all(|c| c.is_ascii_digit()) => *last += &format!(".{part}"),
            _ if part.eq_ignore_ascii_case("gpt") => words.push("GPT".into()),
            _ => {
                let mut chars = part.chars();
                words.push(chars.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + chars.as_str()));
            }
        }
        if words.len() == 3 {
            break;
        }
    }
    words.join(" ")
}

/// 一段內文，逐行浮現。`since` 為出場後的秒數。
#[allow(clippy::too_many_arguments)]
pub(super) fn paragraph(c: &Card, x: f32, y: f32, text: &str, w: f32, lines: usize, since: f32) {
    for (i, line) in c.wrap(text, 12.5, W::Regular, w, lines).iter().enumerate() {
        let k = smoothstep(0.0, 0.3, since - 0.28 - i as f32 * 0.08);
        c.faded(k).text(x, y + i as f32 * 18.5 + (1.0 - k) * 7.0, line, 12.5, W::Regular, Color32::from_rgb(206, 206, 216), H::Left);
    }
}

/// 像在說話一樣一個字一個字出現；行寬事先排好，字不會跳行。
#[allow(clippy::too_many_arguments)]
pub(super) fn type_out(c: &Card, x: f32, y: f32, lines: &[String], size: f32, leading: f32, color: Color32, since: f32) {
    let mut left = (since * 48.0).max(0.0) as usize;
    for (i, line) in lines.iter().enumerate() {
        let part: String = line.chars().take(left).collect();
        if part.is_empty() {
            break;
        }
        c.text(x, y + i as f32 * leading, &part, size, W::Regular, color, H::Left);
        left = left.saturating_sub(line.chars().count());
    }
}

/// 疊在立繪下緣的漸層文字底：`top` 透明 → `full` 以下全深。
#[allow(clippy::too_many_arguments)]
pub(super) fn scrim(c: &Card, x: f32, top: f32, w: f32, full: f32, bottom: f32, color: Color32, mask: Mask) {
    let at = |y: f32| c.pos(0.0, y).y;
    let stops = [(at(top), Color32::TRANSPARENT), (at(full), color), (at(bottom), color)];
    let mesh = crate::mask::gradient(c.pos(x, 0.0).x, c.pos(x + w, 0.0).x, &stops);
    c.painter.add(egui::Shape::mesh(mask.apply(&mesh)));
}
