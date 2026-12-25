//! 一個人目前的狀態，以及頭像右下角說明狀態的小徽章。
use super::*;
use crate::upstream::anim::{ease_out_back, ease_out_cubic};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum State {
    /// 沒什麼好說的，例如在等別人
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
            State::Asking => ASKING,
            State::Done => "完成",
            State::Failed => "失敗",
        }
    }

    pub fn ended(failed: bool) -> Self {
        if failed { State::Failed } else { State::Done }
    }

    pub fn color(self, skin: &Skin) -> Color32 {
        match self {
            State::Quiet | State::Busy => skin.gray,
            State::Asking => skin.yellow,
            State::Done => skin.green,
            State::Failed => skin.red,
        }
    }
}

/// 換狀態時徽章的動畫長度
pub(super) const TURN: f32 = 0.7;

/// 目前的狀態，以及它是什麼時候、從什麼變來的。
#[derive(Clone, Copy)]
pub(super) struct Signal {
    pub now: State,
    before: State,
    pub at: f32,
}

impl Signal {
    /// 一直都是這個狀態，不必演變化。
    pub fn still(state: State) -> Self {
        Self { now: state, before: state, at: f32::NEG_INFINITY }
    }

    pub fn set(&mut self, state: State, t: f32) {
        if state != self.now {
            (self.before, self.now, self.at) = (self.now, state, t);
        }
    }

    /// 以 `(x, y)` 為中心。`on` 是背後的底色，用來和頭像隔出一點距離。
    pub fn paint(&self, c: &Card, at: (f32, f32), r: f32, on: Color32, t: f32) {
        let age = t - self.at;
        let out = 1.0 - ease_out_cubic(age / 0.12);
        if out > 0.0 {
            mark(c, self.before, at, r, out, on, f32::INFINITY, t);
        } else {
            mark(c, self.now, at, r, ease_out_back((age - 0.12) / 0.3), on, age - 0.24, t);
        }
    }
}

/// `drawn` 是記號開始畫了多久。
#[allow(clippy::too_many_arguments)]
fn mark(c: &Card, state: State, (x, y): (f32, f32), r: f32, size: f32, on: Color32, drawn: f32, t: f32) {
    if state == State::Quiet || size < 0.02 {
        return;
    }
    let c = &c.scaled(x, y, size);
    if state == State::Busy {
        // 小一號、慢慢明滅，忙的時候不搶眼
        let r = r * 0.6;
        c.circle(x, y, r + 1.8, on);
        c.circle(x, y, r, on);
        return c.circle(x, y, r, alpha(c.skin.text, 0.84 + 0.12 * (t * 2.6).sin()));
    }
    c.circle(x, y, r + 1.8, on);
    c.circle(x, y, r, state.color(&c.skin));
    let ink = c.skin.base;
    match state {
        State::Done => check(c, x, y, r, drawn / 0.24, r * 0.3, ink),
        State::Failed => {
            let d = r * 0.34;
            for s in [-1.0, 1.0] {
                c.seg((x - d, y - d * s), (x + d, y + d * s), r * 0.3, ink);
            }
        }
        _ => c.centered_text(x, y, "?", r * 1.65, W::Bold, ink, H::Center),
    }
}
