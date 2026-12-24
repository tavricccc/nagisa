//! 主題：使用者挑的兩個顏色，以及由它們推算出的整套配色。
//!
//! 只要底色與主色，其餘（文字、灰階、狀態色）都自動算到讀得清楚，隨便挑也不會看不見字。
use crate::upstream::paint::mix;
use crate::upstream::theme::{GREEN, RED, YELLOW};
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

/// 設定檔裡寫成 `#rrggbb` 的顏色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Rgb> for Color32 {
    fn from(c: Rgb) -> Self {
        Color32::from_rgb(c.0, c.1, c.2)
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> Self {
        format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        let hex = text.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        let [_, r, g, b] = hex.ok_or_else(|| format!("看不懂的顏色：{text}"))?.to_be_bytes();
        Ok(Self(r, g, b))
    }
}

impl Rgb {
    /// 色相、飽和度、明度都是 0..1。
    pub fn hsl(h: f32, s: f32, l: f32) -> Self {
        let a = s * l.min(1.0 - l);
        let f = |n: f32| {
            let k = (n + h * 12.0) % 12.0;
            ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
        };
        Self(f(0.0), f(8.0), f(4.0))
    }

    /// 色相與明度，給調色盤標出目前位置。
    pub fn hue_light(self) -> (f32, f32) {
        let [r, g, b] = [self.0, self.1, self.2].map(|v| v as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = match () {
            _ if d < 1e-4 => 0.0,
            _ if max == r => ((g - b) / d).rem_euclid(6.0),
            _ if max == g => (b - r) / d + 2.0,
            _ => (r - g) / d + 4.0,
        };
        (h / 6.0, (max + min) / 2.0)
    }
}

/// 使用者選的主題。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// 島的底色
    pub base: Rgb,
    /// 主色；`None` 時每位角色用自己的代表色
    pub accent: Option<Rgb>,
    /// 島緣的流光
    pub glow: bool,
}

impl Default for Theme {
    fn default() -> Self {
        PRESETS[0].1
    }
}

const fn preset(base: Rgb, accent: Option<Rgb>) -> Theme {
    Theme { base, accent, glow: true }
}

pub const PRESETS: [(&str, Theme); 6] = [
    ("夜", preset(Rgb(9, 9, 12), None)),
    ("雲", preset(Rgb(247, 246, 250), None)),
    ("海", preset(Rgb(8, 22, 36), Some(Rgb(92, 198, 240)))),
    ("櫻", preset(Rgb(255, 241, 244), Some(Rgb(240, 124, 156)))),
    ("抹茶", preset(Rgb(18, 28, 20), Some(Rgb(158, 206, 106)))),
    ("石墨", preset(Rgb(28, 29, 32), Some(Rgb(186, 190, 202)))),
];

/// 實際拿來畫的整套顏色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub base: Color32,
    /// 比底色浮起一點，卡片與島的下緣
    pub raised: Color32,
    /// 標題、內文、次要、更次要
    pub text: Color32,
    pub body: Color32,
    pub gray: Color32,
    pub dim: Color32,
    pub red: Color32,
    pub green: Color32,
    pub yellow: Color32,
    /// 對話泡泡與上面的字：和底色相反
    pub paper: Color32,
    pub ink: Color32,
}

impl Default for Skin {
    fn default() -> Self {
        Self::of(&Theme::default())
    }
}

impl Skin {
    pub fn of(theme: &Theme) -> Self {
        let base = Color32::from(theme.base);
        let (light, white, ink) = (bright(base), Color32::from_rgb(250, 249, 255), Color32::from_rgb(44, 40, 58));
        let text = if light { legible(mix(Color32::BLACK, base, 0.12), base) } else { Color32::WHITE };
        let shade = |k: f32| legible(mix(base, text, k), base);
        Self {
            base,
            raised: mix(base, text, if light { 0.03 } else { 0.045 }),
            text,
            body: shade(0.84),
            gray: shade(0.70),
            dim: shade(0.56),
            red: legible(RED, base),
            green: legible(GREEN, base),
            yellow: legible(YELLOW, base),
            paper: if light { ink } else { white },
            ink: if light { white } else { ink },
        }
    }

    pub fn light(&self) -> bool {
        bright(self.base)
    }

    /// 帶主色的文字，放在卡片上也讀得清楚。
    pub fn soft(&self, accent: Color32) -> Color32 {
        legible(mix(accent, self.text, 0.4), self.card(accent))
    }

    /// 卡片文字區的底色。
    pub fn card(&self, accent: Color32) -> Color32 {
        mix(self.raised, accent, 0.12)
    }

    /// 換主題時的漸變。
    pub fn lerp(a: &Self, b: &Self, k: f32) -> Self {
        let m = |f: fn(&Self) -> Color32| mix(f(a), f(b), k);
        Self {
            base: m(|s| s.base),
            raised: m(|s| s.raised),
            text: m(|s| s.text),
            body: m(|s| s.body),
            gray: m(|s| s.gray),
            dim: m(|s| s.dim),
            red: m(|s| s.red),
            green: m(|s| s.green),
            yellow: m(|s| s.yellow),
            paper: m(|s| s.paper),
            ink: m(|s| s.ink),
        }
    }
}

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// 對比度，1..21。
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// 這個底色該配深色字嗎？
fn bright(c: Color32) -> bool {
    contrast(c, Color32::BLACK) > contrast(c, Color32::WHITE)
}

/// 不夠清楚就往黑或白靠，直到在 `on` 上讀得清楚為止。
pub fn legible(color: Color32, on: Color32) -> Color32 {
    let far = if bright(on) { Color32::BLACK } else { Color32::WHITE };
    (0..=20).map(|i| mix(color, far, i as f32 / 20.0)).find(|c| contrast(*c, on) >= 4.5).unwrap_or(far)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_colour_the_user_picks_stays_readable() {
        for i in 0..36 {
            for l in 0..=20 {
                let base = Rgb::hsl(i as f32 / 36.0, 0.35, l as f32 / 20.0);
                let s = Skin::of(&Theme { base, ..Default::default() });
                for c in [s.text, s.body, s.gray, s.dim, s.red, s.green, s.yellow] {
                    assert!(contrast(c, s.base) >= 4.45, "{base:?} {c:?} {}", contrast(c, s.base));
                }
                for accent in [Rgb::hsl(0.0, 0.7, 0.6), Rgb::hsl(0.33, 0.7, 0.6), Rgb::hsl(0.7, 0.7, 0.4)] {
                    assert!(contrast(s.soft(accent.into()), s.card(accent.into())) >= 4.45);
                }
            }
        }
    }

    #[test]
    fn colours_survive_the_settings_file() {
        for (_, theme) in PRESETS {
            let text = serde_json::to_string(&theme).unwrap();
            assert_eq!(serde_json::from_str::<Theme>(&text).unwrap(), theme, "{text}");
        }
        assert!(Rgb::try_from("紅色".to_owned()).is_err());
        let (h, l) = Rgb::hsl(0.6, 0.7, 0.5).hue_light();
        assert!((h - 0.6).abs() < 0.01 && (l - 0.5).abs() < 0.01);
    }
}
