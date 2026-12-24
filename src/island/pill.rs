//! 收合時的膠囊：所有人的頭像疊成一排，旁邊只寫一句目前的狀態；
//! 代理之間有東西要給時，雙方往兩邊讓開，紙從中間飛過去，再疊回來。
use super::*;
use crate::upstream::anim::{ease_in_out, ease_out_cubic};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

const PILL_H: f32 = 36.0;
/// 頭像的中線
const MID: f32 = PILL_H / 2.0 - 1.0;
const AVATAR: f32 = 13.0;
const HELPER: f32 = 10.0;
/// 頭像離膠囊邊緣的距離
const EDGE: f32 = 7.0;
/// 一疊最多幾顆，其餘寫成「+n」
const STACK: usize = 5;
/// 紙飛過的空間
const FLIGHT: f32 = 92.0;
const MORE_W: f32 = 20.0;
/// 有音樂接著時，做完的結果留幾秒
const RESULT_STAY: f32 = 8.0;

/// 膠囊上的一行字，換行時舊的往上、新的從下面進來。
#[derive(Default)]
pub(super) struct Line {
    now: &'static str,
    before: &'static str,
    pub at: f32,
    color: Color32,
}

fn result(failed: bool) -> &'static str {
    if failed { "沒有做成" } else { "完成了" }
}

/// 中文字寬固定，不需要字型就能算。
fn text_width(text: &str) -> f32 {
    text.chars().count() as f32 * 12.2
}

fn radius(a: &Actor) -> f32 {
    if a.helper { HELPER } else { AVATAR }
}

impl Island {
    /// 把這些人從 `x` 開始疊成一疊，前面的蓋住後面的一半。回傳右緣。
    fn stack(&mut self, who: &[usize], x: f32, depth: usize) -> f32 {
        let (mut end, mut center) = (x, x);
        for (n, &i) in who.iter().enumerate() {
            let shown = n < STACK;
            if shown {
                let r = radius(&self.stage.actors[i]);
                center = if n == 0 { x + r } else { center + radius(&self.stage.actors[who[n - 1]]) + 2.0 };
                end = end.max(center + r);
            }
            // 放不下的人躲在最後一顆後面。
            self.stage.actors[i].sit(center, shown, depth + n);
        }
        end
    }

    pub(super) fn step_pill(&mut self) {
        if self.veiled() {
            // 正在收起來：維持原樣退場，不要邊收邊變。
            return;
        }
        if self.covered && self.concealed() {
            // 從收起來的狀態露面，不相干的人不必先出現再讓開。
            self.stage.actors.iter_mut().for_each(|a| a.seat.snap(0.0));
        }
        let mut width = self.arrange();
        let (text, color) = self.status();
        self.line.color = color;
        if text != self.line.now {
            self.line.before = std::mem::replace(&mut self.line.now, text);
            self.line.at = self.t;
        }
        if !text.is_empty() {
            width += 10.0 + text_width(text) + 9.0;
        }
        if self.player.showing(self.t) {
            // 沒有別人在場時從最左邊開始
            let alone = self.latest().is_none() && self.stage.actors.iter().all(|a| a.presence.target == 0.0);
            let x = if alone { EDGE } else { width + if text.is_empty() { 10.0 } else { 3.0 } };
            width = self.player.sit(x);
        } else {
            self.player.leave();
        }
        self.pill_w.target = width + EDGE;
        self.pill_w.step(self.dt);
    }

    /// 膠囊上還要交代的上一個結果；有音樂時只多留幾秒，不會陪著整首歌。
    fn latest(&self) -> Option<&Rested> {
        self.recent.front().filter(|r| self.t - r.at < RESULT_STAY || !self.player.showing(self.t))
    }

    /// 決定每顆頭像的位置，回傳內容的右緣。
    fn arrange(&mut self) -> f32 {
        self.act = if self.covered { None } else { self.act_on_pill() };
        let mut here: Vec<usize> = (0..self.stage.actors.len()).filter(|&i| self.stage.actors[i].presence.target > 0.0).collect();
        if self.covered {
            here.retain(|&i| self.urgent(&self.stage.actors[i]));
            for a in &mut self.stage.actors {
                a.seat.target = 0.0;
            }
        }
        self.more = 0;
        if let Some(act) = &self.act {
            let find = |ids: &[String]| ids.iter().filter_map(|id| here.iter().copied().find(|&i| self.stage.actors[i].agent.who.id == *id)).collect::<Vec<_>>();
            let (left, right) = (find(&act.left), find(&act.right));
            if !left.is_empty() && !right.is_empty() {
                for a in &mut self.stage.actors {
                    a.seat.target = 0.0;
                }
                let end = self.stack(&left, EDGE, 0);
                return self.stack(&right, end + FLIGHT, STACK);
            }
            self.act = None;
        }
        // 要你處理的人站最前面。
        let mut order = here;
        order.sort_by_key(|&i| match &self.stage.actors[i] {
            a if a.asking() => 0,
            a if a.failed() => 1,
            _ => 2,
        });
        self.more = order.len().saturating_sub(STACK);
        let end = self.stack(&order, EDGE, 0);
        self.stack_end = end;
        match order.len() {
            0 if self.latest().is_none() => 50.0,
            0 => EDGE + AVATAR * 2.0,
            _ if self.more > 0 => end + MORE_W,
            _ => end,
        }
    }

    /// 旁邊那句話。做什麼一律不寫，只說還在忙、要找你，或結束了。
    pub(super) fn status(&self) -> (&'static str, Color32) {
        let skin = &self.skin;
        let actors = &self.stage.actors;
        let ended = |failed| (result(failed), if failed { skin.red } else { skin.green });
        if self.act.is_some() {
            ("", skin.body)
        } else if actors.iter().any(Actor::asking) {
            ("想問你", skin.yellow)
        } else if !self.covered && actors.iter().any(|a| a.exit.is_none()) {
            (BUSY, skin.body)
        } else if actors.iter().any(Actor::failed) {
            ended(true)
        } else {
            self.latest().map_or(("", skin.body), |r| ended(r.failed))
        }
    }

    pub(super) fn pill_size(&self) -> Vec2 {
        Vec2::new(self.pill_w.target, PILL_H)
    }

    pub(super) fn paint_pill(&mut self, c: &Card) {
        self.paint_chip(c, MID);
        let mut end = self.stack_end;
        if self.stage.actors.is_empty() {
            if self.latest().is_none() {
                // 一直沒有人工作，而使用者又選擇不隱藏。
                if !self.player.showing(self.t) {
                    c.circle(self.pill_w.pos / 2.0, MID, 3.0, c.skin.dim);
                }
                return;
            }
            self.paint_result(c);
            end = EDGE + AVATAR * 2.0;
        }
        self.paint_heads(c);
        self.paint_deliveries(c);
        if self.more > 0 {
            c.centered_text(end + 6.0, MID, &format!("+{}", self.more), 11.5, W::Semibold, c.skin.gray, H::Left);
            end += MORE_W;
        }
        let line = &self.line;
        // 頭像要滑過來時，字得先讓開。
        let k = ease_in_out((self.t - line.at) / if line.now.is_empty() { 0.12 } else { 0.36 });
        for (text, fade, dy) in [(line.before, 1.0 - k * 1.6, -9.0 * k), (line.now, k * 1.6 - 0.6, 9.0 * (1.0 - k))] {
            if fade > 0.0 && !text.is_empty() {
                c.faded(fade).centered_text(end + 10.0, MID + dy, text, 12.0, W::Semibold, line.color, H::Left);
            }
        }
    }

    /// 由後往前畫，前面的人蓋住後面的人。
    fn paint_heads(&mut self, c: &Card) {
        let mut order: Vec<usize> = (0..self.stage.actors.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.stage.actors[i].depth));
        for i in order {
            let a = &self.stage.actors[i];
            let r = radius(a) * a.here() * a.seat.pos.clamp(0.0, 1.1);
            if r < 1.5 {
                continue;
            }
            let (agent, mood, exit, x) = (a.agent.clone(), a.mood(), a.exit, a.slot.pos);
            let hop = self.act.iter().flat_map(|act| self.deliveries(act)).filter(|(_, to, _)| *to == agent.who.id).map(|(.., age)| relay::hop(age)).fold(0.0, f32::max);
            self.paint_head(c, &agent, mood, exit, (x, MID - 2.5 * hop, r));
        }
    }

    fn paint_head(&mut self, c: &Card, agent: &Agent, mood: Mood, exit: Option<Exit>, (x, y, r): (f32, f32, f32)) {
        let t = self.t;
        let accent = self.stage.look(&agent.who).accent;
        let ring = r + 1.4;
        // 疊在別人上面時，用底色隔出一圈空隙
        c.circle(x, y, ring + 2.0, c.skin.base);
        let waiting = agent.status == Status::Waiting && exit.is_none();
        self.act(&agent.who, View::Pill, mood, c.pos(x, y), |p, lib| {
            c.circle(x, y, r, mix(accent, c.skin.base, 0.62));
            let tint = if waiting { Color32::from_gray(150) } else { Color32::WHITE };
            p.draw_avatar(&c.painter, lib, c.pos(x, y), r, AVATAR, tint);
        });
        match (exit, &agent.status) {
            (Some(Exit { at, failed: Some(failed), .. }), _) => {
                let k = ease_out_cubic((t - at) / 0.5);
                let color = if failed { theme::RED } else { theme::GREEN };
                c.arc(x, y, ring, -PI / 2.0, -PI / 2.0 + TAU * k, 2.0, color);
                c.circle(x, y, r, Color32::from_black_alpha((130.0 * k) as u8));
                if failed {
                    c.centered_text(x, y, "!", 14.0, W::Bold, color, H::Center);
                } else {
                    check(c, x, y, r * 1.1, (t - at - 0.2) / 0.4, 2.2, Color32::WHITE);
                }
            }
            (None, Status::Asking) => c.ring_centered(x, y, ring + 0.6 * (t * 5.0).sin(), 2.0, c.skin.yellow),
            _ => c.ring_centered(x, y, ring, 1.2, alpha(accent, 0.35)),
        }
    }

    fn paint_deliveries(&self, c: &Card) {
        let Some(act) = &self.act else { return };
        for (from, to, age) in self.deliveries(act) {
            let (Some(from), Some(to)) = (self.stage.find(from), self.stage.find(to)) else { continue };
            let dir = (to.slot.pos - from.slot.pos).signum();
            // 從頭像邊緣出發，落在對方頭像邊緣
            let start = from.slot.pos + dir * (radius(from) + 5.0);
            let end = to.slot.pos - dir * (radius(to) + 3.0);
            relay::sheets(c, (start, MID + 4.0), (end, MID + 4.0), 9.0, 13.0, age);
        }
    }

    /// 都做完了：剛收工的人和結果再留幾秒。
    fn paint_result(&mut self, c: &Card) {
        let Some(last) = self.latest() else { return };
        let (who, failed) = (last.who.clone(), last.failed);
        let (x, accent) = (EDGE + AVATAR, self.stage.look(&who).accent);
        self.act(&who, View::Pill, Mood::Listen, c.pos(x, MID), |p, lib| {
            c.circle(x, MID, AVATAR, mix(accent, c.skin.base, 0.62));
            p.draw_avatar(&c.painter, lib, c.pos(x, MID), AVATAR, AVATAR, Color32::WHITE);
        });
        c.ring_centered(x, MID, AVATAR + 1.4, 2.0, if failed { c.skin.red } else { c.skin.green });
    }
}
