//! 收合時的膠囊：所有人的頭像疊成一排，旁邊只寫一句目前的狀態；
//! 代理之間有東西要給時，雙方往兩邊讓開，紙從中間飛過去，再疊回來。
use super::*;
use crate::upstream::anim::{ease_in_out, ease_out_cubic};
use crate::skin::legible;
use crate::upstream::paint::{alpha, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

pub(super) const PILL_H: f32 = 36.0;
/// 頭像的中線
pub(super) const MID: f32 = PILL_H / 2.0 - 1.0;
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
/// 還有人在忙時，剛結束的消息說幾秒
const FRESH: f32 = 2.6;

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
        let state = self.status();
        self.signal.set(state, self.t);
        if state != State::Quiet {
            width += 10.0 + self.signal.width() + 3.0;
        }
        let crew = self.latest().is_some() || self.stage.actors.iter().any(|a| a.presence.target > 0.0);
        self.part(self.player.showing(self.t), crew);
        self.pill_w.target = width + EDGE;
        self.pill_w.step(self.dt);
    }

    /// 膠囊上還要交代的上一個結果；放過音樂就只多留幾秒，不會陪著整首歌。
    fn latest(&self) -> Option<&Rested> {
        self.recent.front().filter(|r| self.t - r.at < RESULT_STAY || !self.player.heard_since(r.at))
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
        // 要你處理的人站最前面，其餘剛有變化的在前。
        let mut order = here;
        order.sort_by(|&a, &b| self.stage.actors[a].place.cmp(&self.stage.actors[b].place));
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

    /// 旁邊那個詞。做什麼一律不寫，只說還在忙、要找你，或結束了。
    pub(super) fn status(&self) -> State {
        let actors = &self.stage.actors;
        // 自己開的對話剛結束：就算還有人在忙也先說一聲。
        let fresh = |a: &&Actor| a.agent.who.parent.is_none() && self.t - a.exit.map_or(f32::NEG_INFINITY, |e| e.at) < FRESH;
        let ended = actors.iter().filter(fresh).filter_map(|a| a.exit?.failed).max();
        if self.act.is_some() {
            State::Quiet
        } else if actors.iter().any(Actor::asking) {
            State::Asking
        } else if let Some(failed) = ended {
            State::ended(failed)
        } else if !self.covered && actors.iter().any(|a| a.exit.is_none()) {
            State::Busy
        } else if actors.iter().any(Actor::failed) {
            State::Failed
        } else {
            self.latest().map_or(State::Quiet, |r| State::ended(r.failed))
        }
    }

    pub(super) fn pill_size(&self) -> Vec2 {
        Vec2::new(self.pill_w.target, PILL_H)
    }

    pub(super) fn paint_pill(&mut self, c: &Card) {
        let mut end = self.stack_end;
        if self.stage.actors.is_empty() {
            if self.latest().is_none() {
                // 一直沒有人工作，而使用者又選擇不隱藏。
                c.circle(self.pill_w.pos / 2.0, MID, 3.0, c.skin.dim);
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
        let accent = match self.stage.actors.iter().min_by(|a, b| a.place.cmp(&b.place)).map(|a| a.agent.who.clone()) {
            Some(who) => legible(self.stage.look(&who).accent, c.skin.base),
            None => c.skin.body,
        };
        self.signal.paint(c, end + 10.0, self.pill_w.pos - EDGE - 3.0, MID, accent, self.t);
    }

    /// 由後往前畫，前面的人蓋住後面的人。
    fn paint_heads(&mut self, c: &Card) {
        let mut order: Vec<usize> = (0..self.stage.actors.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.stage.actors[i].depth));
        for i in order {
            let a = &self.stage.actors[i];
            let r = radius(a) * a.here() * a.seat.pos.clamp(0.0, 1.1) * status::bounce(self.t - a.turned);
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
                let age = t - at;
                let state = State::ended(failed);
                let color = if failed { c.skin.red } else { c.skin.green };
                let wave = ease_out_cubic((age - 0.3) / 0.6);
                if wave > 0.0 && wave < 1.0 {
                    c.ring_centered(x, y, ring + 6.0 * wave, 2.0 * (1.0 - wave) + 0.1, alpha(color, 0.7 * (1.0 - wave)));
                }
                c.arc(x, y, ring, -PI / 2.0, -PI / 2.0 + TAU * ease_in_out(age / 0.45), 1.8, color);
                status::badge(c, (x + r * 0.72, y + r * 0.72), state, age - 0.3);
            }
            (None, Status::Asking) => c.ring_centered(x, y, ring + 0.5 * (t * 4.4).sin(), 1.8, c.skin.yellow),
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
        c.ring_centered(x, MID, AVATAR + 1.4, 1.8, if failed { c.skin.red } else { c.skin.green });
        status::badge(c, (x + AVATAR * 0.72, MID + AVATAR * 0.72), State::ended(failed), f32::MAX);
    }
}
