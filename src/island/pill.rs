//! 收合時的膠囊：所有人的頭像疊成一排，狀態是頭像右下角的小徽章；
//! 代理之間有東西要給時整塊展開，雙方站到兩邊，紙從中間飛過去，再疊回來。
use super::*;
use crate::upstream::anim::lerp;
use crate::upstream::paint::H;
use crate::upstream::theme::W;

pub(super) const PILL_H: f32 = 36.0;
/// 頭像的中線
pub(super) const MID: f32 = PILL_H / 2.0 - 1.0;
pub(super) const AVATAR: f32 = 13.0;
const HELPER: f32 = 10.0;
/// 頭像離膠囊邊緣的距離
pub(super) const EDGE: f32 = 7.0;
/// 一疊最多幾顆，其餘寫成「+n」
const STACK: usize = 5;
const MORE_W: f32 = 20.0;
/// 有音樂接著時，做完的結果留幾秒
const RESULT_STAY: f32 = 8.0;

pub(super) fn radius(a: &Actor) -> f32 {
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
        let width = self.arrange();
        let crew = self.peek.on() || self.latest().is_some() || self.stage.actors.iter().any(|a| a.presence.target > 0.0);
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
                return self.face_off(&left, &right) - EDGE;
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

    pub(super) fn pill_size(&self) -> Vec2 {
        Vec2::new(self.pill_w.target, PILL_H)
    }

    pub(super) fn paint_pill(&mut self, c: &Card) {
        // 精簡版展開時，其他人先退場，說話的那位另外畫
        let rest = &c.faded(1.0 - 2.5 * self.peek.k());
        let speaker = self.peek.note.as_ref().filter(|_| self.peek.k() > 0.01).map(|n| n.who.id.clone());
        if self.stage.actors.is_empty() {
            match self.latest().map(|r| (r.who.clone(), r.failed)) {
                Some((who, _)) if speaker.as_ref() == Some(&who.id) => {}
                // 都做完了：剛收工的人再留幾秒
                Some((who, failed)) => self.paint_head(rest, &who, Mood::Listen, Signal::still(State::ended(failed)), false, (EDGE + AVATAR, MID, AVATAR)),
                // 一直沒有人工作，而使用者又選擇不隱藏
                None => rest.circle(self.pill_w.pos / 2.0, MID, 3.0, c.skin.dim),
            }
        }
        self.paint_heads(rest, speaker.as_deref());
        self.paint_deliveries(&rest.faded(self.peek.pair()));
        if self.more > 0 {
            rest.centered_text(self.stack_end + 6.0, MID, &format!("+{}", self.more), 11.5, W::Semibold, c.skin.gray, H::Left);
        }
        self.paint_caption(c);
        self.paint_note(c);
    }

    /// 由後往前畫，前面的人蓋住後面的人。
    fn paint_heads(&mut self, c: &Card, skip: Option<&str>) {
        let mut order: Vec<usize> = (0..self.stage.actors.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.stage.actors[i].depth));
        let k = self.peek.pair();
        for i in order {
            let a = &self.stage.actors[i];
            let r = lerp(radius(a), self.peek.radius(&a.agent.who.id), k) * a.here() * a.seat.pos.clamp(0.0, 1.1);
            if r < 1.5 || skip == Some(a.agent.who.id.as_str()) {
                continue;
            }
            let (who, mood, signal, x) = (a.agent.who.clone(), a.mood(), a.signal, a.slot.pos);
            let idle = a.agent.status == Status::Waiting && a.exit.is_none();
            let hop = self.act.iter().flat_map(|act| self.deliveries(act)).filter(|(_, to, _)| *to == who.id).map(|(.., age)| relay::hop(age)).fold(0.0, f32::max);
            self.paint_head(c, &who, mood, signal, idle, (x, lerp(MID, peek::DUO_MID, k) - (2.5 + 3.0 * k) * hop, r));
        }
    }

    /// 一顆頭像與右下角的徽章。`idle` 是在等別人，退後一點。
    pub(super) fn paint_head(&mut self, c: &Card, who: &Persona, mood: Mood, signal: Signal, idle: bool, (x, y, r): (f32, f32, f32)) {
        let accent = self.stage.look(who).accent;
        // 疊在別人上面時，用底色隔出一點距離
        c.circle(x, y, r + 2.0, c.skin.base);
        // 貼圖照最後的大小準備，長大的途中不必一直重算
        let bake = if r > AVATAR { peek::PICTURE / 2.0 } else { AVATAR };
        self.act(who, View::Pill, mood, c.pos(x, y), |p, lib| {
            c.circle(x, y, r, mix(accent, c.skin.base, 0.62));
            let tint = if idle { Color32::from_gray(150) } else { Color32::WHITE };
            p.draw_avatar(&c.painter, lib, c.pos(x, y), r, bake, tint);
        });
        signal.paint(c, (x + r * 0.72, y + r * 0.72), 2.4 + r * 0.24, c.skin.base, self.t);
    }

    fn paint_deliveries(&self, c: &Card) {
        let Some(act) = &self.act else { return };
        for (from, to, age) in self.deliveries(act) {
            let (Some(from), Some(to)) = (self.stage.find(from), self.stage.find(to)) else { continue };
            let dir = (to.slot.pos - from.slot.pos).signum();
            // 從頭像邊緣出發，落在對方頭像邊緣
            let start = from.slot.pos + dir * (self.peek.radius(&from.agent.who.id) + 7.0);
            let end = to.slot.pos - dir * (self.peek.radius(&to.agent.who.id) + 5.0);
            let y = peek::DUO_MID + 5.0;
            relay::sheets(c, (start, y), (end, y), 12.0, 17.0, age);
        }
    }
}
