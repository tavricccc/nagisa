//! 膠囊上的狀態：一個詞加一個小圖示。忙的時候圓弧轉圈、字上有光掃過；
//! 狀態一變，圓弧接成整圈、填滿，再畫出打勾、問號或驚嘆號，字則一個一個翻過去。
use super::*;
use crate::upstream::anim::{ease_in_out, ease_out_back, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum State {
    #[default]
    Quiet,
    Busy,
    Asking,
    Done,
    Failed,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Quiet => "",
            State::Busy => BUSY,
            State::Asking => "想問你",
            State::Done => "完成了",
            State::Failed => "沒有做成",
        }
    }

    pub fn ended(failed: bool) -> Self {
        if failed { State::Failed } else { State::Done }
    }

    fn color(self, skin: &Skin) -> Color32 {
        match self {
            State::Quiet | State::Busy => skin.body,
            State::Asking => skin.yellow,
            State::Done => skin.green,
            State::Failed => skin.red,
        }
    }
}

const SIZE: f32 = 12.0;
/// 圖示的半徑、與字的距離
const ICON: f32 = 6.5;
const ICON_GAP: f32 = 7.0;
/// 換狀態的動畫總長
pub(super) const TURN: f32 = 1.1;
/// 一個字翻過去要多久，下一個字晚多久開始
const FLIP: f32 = 0.34;
const STAGGER: f32 = 0.045;

/// 目前的狀態，以及它是什麼時候、從什麼變來的。
#[derive(Default)]
pub(super) struct Signal {
    pub now: State,
    before: State,
    pub at: f32,
}

impl Signal {
    pub fn set(&mut self, state: State, t: f32) {
        if state != self.now {
            self.before = std::mem::replace(&mut self.now, state);
            self.at = t;
        }
    }

    /// 要佔多寬。中文字寬固定，不需要字型就能算。
    pub fn width(&self) -> f32 {
        if self.now == State::Quiet { 0.0 } else { self.now.word().chars().count() as f32 * 12.2 + ICON_GAP + ICON * 2.0 }
    }

    /// 從 `x` 開始畫；`right` 是圖示的右緣，跟著膠囊一起移動。
    pub fn paint(&self, c: &Card, x: f32, right: f32, cy: f32, accent: Color32, t: f32) {
        let age = t - self.at;
        self.paint_word(c, x, cy, age, t);
        if self.now == State::Quiet {
            let k = ease_out_cubic(age / 0.18);
            if k < 1.0 && self.before != State::Quiet {
                icon(&c.faded(1.0 - k).scaled(right - ICON, cy, 1.0 - 0.5 * k), self.before, (right - ICON, cy), TURN, accent, t);
            }
            return;
        }
        if self.now == State::Busy && self.before != State::Quiet {
            // 回到忙碌：原本的圓縮回去，圓弧再出來
            let k = ease_in_out(age / 0.3);
            if k < 1.0 {
                icon(&c.scaled(right - ICON, cy, 1.0 - k), self.before, (right - ICON, cy), TURN, accent, t);
            }
        }
        icon(c, self.now, (right - ICON, cy), age, accent, t);
    }

    fn paint_word(&self, c: &Card, x: f32, cy: f32, age: f32, t: f32) {
        // 頭像要滑過來時，字得先讓開。
        let quick = if self.now == State::Quiet { 0.4 } else { 1.0 };
        for (state, leaving) in [(self.before, true), (self.now, false)] {
            let mut at = x;
            for (i, ch) in state.word().chars().enumerate() {
                let k = ease_in_out((age - i as f32 * STAGGER * quick) / (FLIP * quick));
                let (show, dy) = if leaving { (1.0 - k * 1.6, -11.0 * k) } else { (k * 1.6 - 0.6, 11.0 * (1.0 - k)) };
                let mut buffer = [0; 4];
                let ch: &str = ch.encode_utf8(&mut buffer);
                if show > 0.0 {
                    let mut color = state.color(&c.skin);
                    if state == State::Busy {
                        // 一道光由左到右掃過
                        let wave = (t * 0.45).fract() * 3.2 - 0.8 - i as f32 * 0.35;
                        color = mix(c.skin.gray, c.skin.text, (-wave * wave * 7.0).exp());
                    }
                    c.faded(show).centered_text(at, cy + dy, ch, SIZE, W::Semibold, color, H::Left);
                }
                at += c.text_w(ch, SIZE, W::Semibold);
            }
        }
    }
}

/// `age` 是進入這個狀態多久了。
fn icon(c: &Card, state: State, (x, y): (f32, f32), age: f32, accent: Color32, t: f32) {
    if state == State::Quiet {
        return;
    }
    // 轉圈的圓弧：頭尾一快一慢，長度跟著伸縮
    let turn = t * 3.4;
    let long = 1.5 + 1.1 * (t * 2.3).sin();
    if state == State::Busy {
        let show = smoothstep(0.1, 0.4, age);
        let c = &c.faded(show);
        c.ring_centered(x, y, ICON - 1.0, 1.8, alpha(accent, 0.22));
        arc(c, (x, y), turn, turn + long, accent);
        return;
    }
    let color = state.color(&c.skin);
    // 圓弧接成整圈
    let close = ease_in_out(age / 0.3);
    if age < 0.5 {
        arc(c, (x, y), turn, turn + lerp(long, TAU, close), mix(accent, color, close));
    }
    // 填滿時往外盪開一圈
    let wave = ease_out_cubic((age - 0.24) / 0.6);
    if wave > 0.0 && wave < 1.0 {
        c.ring_centered(x, y, ICON + 7.0 * wave, 1.6 * (1.0 - wave) + 0.1, alpha(color, 0.8 * (1.0 - wave)));
    }
    if state == State::Asking && age > 0.8 {
        // 等你回答時一直輕輕呼吸
        let beat = (t * 0.7).fract();
        c.ring_centered(x, y, ICON + 5.0 * ease_out_cubic(beat), 1.4, alpha(color, 0.55 * (1.0 - beat)));
    }
    let full = ease_out_back((age - 0.2) / 0.34);
    if age <= 0.2 {
        return;
    }
    c.circle(x, y, ICON * full, color);
    let ink = c.skin.base;
    if state == State::Done {
        return check(c, x, y, ICON * 1.05, (age - 0.36) / 0.34, 1.8, ink);
    }
    let pop = ease_out_back((age - 0.36) / 0.3);
    if age > 0.36 {
        let shake = if state == State::Failed { (age * 34.0).sin() * 1.6 * (1.0 - smoothstep(0.36, 0.95, age)) } else { 0.0 };
        let mark = if state == State::Failed { "!" } else { "?" };
        c.scaled(x, y, pop.max(0.01)).centered_text(x + shake, y, mark, 10.5, W::Bold, ink, H::Center);
    }
}

/// 兩端圓頭的圓弧。
fn arc(c: &Card, (x, y): (f32, f32), from: f32, to: f32, color: Color32) {
    let r = ICON - 1.0;
    c.arc(x, y, r, from, to, 1.8, color);
    for a in [from, to] {
        c.circle(x + r * a.cos(), y + r * a.sin(), 0.9, color);
    }
}

/// 頭像角落的小徽章：做完打勾、失敗驚嘆號。`k` 是出現多久了。
pub(super) fn badge(c: &Card, (x, y): (f32, f32), state: State, age: f32) {
    if age <= 0.0 {
        return;
    }
    let color = state.color(&c.skin);
    let c = &c.scaled(x, y, ease_out_back(age / 0.36).max(0.01));
    c.circle(x, y, 7.0, c.skin.base);
    c.circle(x, y, 5.4, color);
    if state == State::Done {
        check(c, x, y, 5.4, (age - 0.16) / 0.3, 1.6, c.skin.base);
    } else {
        c.centered_text(x, y, "!", 9.0, W::Bold, c.skin.base, H::Center);
    }
}

/// 剛有變化時彈一下。
pub(super) fn bounce(age: f32) -> f32 {
    1.0 + 0.09 * ((age / 0.5).clamp(0.0, 1.0) * PI).sin()
}
