//! 立繪名冊，以及「模型名稱 → 角色」的對應。

use eframe::egui::{Color32, Pos2};

/// 一隻眼睛在立繪上的位置（像素），給眨眼變形用。
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// 一張立繪。座標都以高 1200 像素的原圖為準。
pub struct Figure {
    pub key: &'static str,
    pub image: &'static [u8],
    /// 代表色：卡片底色、光點、連線。
    pub theme: Color32,
    /// 臉的中心。
    pub face: Pos2,
    /// 下巴高度，頭部以上會跟著點頭。
    pub chin: f32,
    pub eyes: &'static [Eye],
}

const fn eye(x: f32, y: f32, w: f32, h: f32) -> Eye {
    Eye { x, y, w, h }
}

macro_rules! figure {
    ($id:ident, $file:literal, $theme:expr, $face:expr, $chin:expr, $eyes:expr) => {
        pub static $id: Figure = Figure {
            key: $file,
            image: include_bytes!(concat!("../../assets/chara/", $file, ".webp")),
            theme: Color32::from_rgb($theme.0, $theme.1, $theme.2),
            face: Pos2::new($face.0, $face.1),
            chin: $chin,
            eyes: $eyes,
        };
    };
}

figure!(CLAUDE, "claude", (236, 128, 78), (320.0, 108.0), 163.0, &[eye(297.0, 118.0, 17.0, 10.0), eye(343.0, 102.0, 17.0, 10.0)]);
figure!(GPT, "gpt", (178, 172, 232), (315.0, 168.0), 225.0, &[eye(283.0, 181.0, 17.0, 11.0), eye(343.0, 167.0, 17.0, 11.0)]);
figure!(GEMINI, "gemini", (142, 122, 255), (365.0, 160.0), 233.0, &[eye(331.0, 182.0, 17.0, 14.0), eye(393.0, 157.0, 17.0, 14.0)]);
figure!(DEEPSEEK, "deepseek", (84, 132, 232), (318.0, 145.0), 220.0, &[eye(285.0, 162.0, 18.0, 17.0), eye(345.0, 143.0, 18.0, 17.0)]);
figure!(DEEPSEEK_NOTE, "deepseek2", (84, 132, 232), (303.0, 195.0), 267.0, &[eye(267.0, 208.0, 18.0, 16.0), eye(337.0, 195.0, 18.0, 16.0)]);
figure!(GROK, "grok", (226, 70, 92), (408.0, 238.0), 305.0, &[eye(381.0, 260.0, 17.0, 14.0), eye(438.0, 241.0, 17.0, 14.0)]);
figure!(QWEN, "qwen", (118, 124, 238), (315.0, 132.0), 197.0, &[eye(290.0, 148.0, 16.0, 13.0), eye(343.0, 133.0, 16.0, 13.0)]);
figure!(KIMI, "kimi", (150, 156, 222), (300.0, 132.0), 199.0, &[eye(273.0, 149.0, 17.0, 13.0), eye(330.0, 131.0, 17.0, 13.0)]);
figure!(GLM, "glm", (112, 168, 214), (318.0, 120.0), 183.0, &[eye(292.0, 140.0, 15.0, 11.0), eye(344.0, 123.0, 15.0, 11.0)]);
figure!(HUNYUAN, "hunyuan", (214, 72, 72), (335.0, 112.0), 177.0, &[eye(305.0, 122.0, 16.0, 13.0), eye(365.0, 108.0, 16.0, 13.0)]);
figure!(LLAMA, "llama2", (216, 184, 148), (212.0, 175.0), 247.0, &[eye(183.0, 203.0, 17.0, 11.0), eye(240.0, 187.0, 17.0, 11.0)]);
// 揉眼睛的 Llama 娘：沒有人在工作時留守。
figure!(SLEEPY, "llama", (216, 184, 148), (215.0, 172.0), 237.0, &[eye(252.0, 180.0, 17.0, 10.0)]);
figure!(MIMO, "mimo", (255, 126, 40), (355.0, 205.0), 281.0, &[eye(325.0, 225.0, 17.0, 13.0), eye(388.0, 240.0, 17.0, 13.0)]);
figure!(MINIMAX, "minimax", (244, 124, 116), (278.0, 135.0), 208.0, &[eye(248.0, 149.0, 17.0, 14.0), eye(305.0, 137.0, 17.0, 14.0)]);
figure!(MISTRAL, "mistral", (240, 134, 52), (335.0, 145.0), 219.0, &[eye(309.0, 167.0, 16.0, 11.0), eye(367.0, 155.0, 16.0, 11.0)]);
figure!(SEED, "seed", (92, 168, 246), (290.0, 108.0), 178.0, &[eye(262.0, 123.0, 16.0, 13.0), eye(317.0, 108.0, 16.0, 13.0)]);

pub static ALL: [&Figure; 16] = [
    &CLAUDE, &GPT, &GEMINI, &DEEPSEEK, &DEEPSEEK_NOTE, &GROK, &QWEN, &KIMI, &GLM, &HUNYUAN, &LLAMA, &SLEEPY, &MIMO, &MINIMAX, &MISTRAL, &SEED,
];

/// 由模型名稱挑立繪；看不出來才參考提供者。`helper` 表示它是別人派出來的隊友。
pub fn cast(model: &str, driver: &str, helper: bool) -> &'static Figure {
    let deepseek = if helper { &DEEPSEEK_NOTE } else { &DEEPSEEK };
    let table: [(&[&str], &'static Figure); 14] = [
        (&["claude", "opus", "sonnet", "haiku", "fable"], &CLAUDE),
        (&["deepseek"], deepseek),
        (&["qwen", "qwq", "tongyi"], &QWEN),
        (&["kimi", "moonshot"], &KIMI),
        (&["glm", "zhipu", "z-ai"], &GLM),
        (&["grok", "xai"], &GROK),
        (&["gemini", "gemma", "antigravity"], &GEMINI),
        (&["mimo", "xiaomi"], &MIMO),
        (&["minimax"], &MINIMAX),
        (&["mistral", "codestral", "devstral", "magistral"], &MISTRAL),
        (&["hunyuan", "tencent"], &HUNYUAN),
        (&["doubao", "seed"], &SEED),
        (&["llama", "meta"], &LLAMA),
        (&["gpt", "codex", "openai", "o3", "o4"], &GPT),
    ];
    for name in [model, driver] {
        let name = name.to_lowercase();
        if let Some((_, figure)) = table.iter().find(|(keys, _)| keys.iter().any(|k| name.contains(k))) {
            return figure;
        }
    }
    &LLAMA
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_name_wins_over_driver() {
        assert_eq!(cast("claude-opus-5-5", "antigravity", false).key, "claude");
        assert_eq!(cast("qwen4-35b-a3b-ud-iq4_xs", "codex", false).key, "qwen");
        assert_eq!(cast("bazaarlink/deepseek-v4.1-flash-1214:floor", "pi", false).key, "deepseek");
        assert_eq!(cast("gemini-helium", "antigravity", false).key, "gemini");
        assert_eq!(cast("", "codex", false).key, "gpt");
        assert_eq!(cast("mystery", "pi", false).key, "llama2");
    }

    #[test]
    fn every_image_decodes_and_marks_stay_inside() {
        for f in ALL {
            let im = image::load_from_memory(f.image).unwrap_or_else(|e| panic!("{}: {e}", f.key));
            assert_eq!(im.height(), 1200, "{}", f.key);
            assert!(f.face.x < im.width() as f32 && f.eyes.iter().all(|e| e.x + e.w < im.width() as f32), "{}", f.key);
        }
    }
}
