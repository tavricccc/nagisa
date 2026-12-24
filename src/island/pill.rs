//! 收合時的膠囊。同時有好幾組人在忙時，其他組會像水滴一樣從主膠囊分裂出去；
//! 換動作的那一滴會短暫撐開，把話說完再縮回來。
use super::*;
use crate::upstream::anim::{ease_in_out, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};
use std::ops::Range;

pub(super) const PILL_H: f32 = 36.0;
const AVATAR: f32 = 13.0;
const HELPER: f32 = 10.0;
/// 主膠囊、水滴裡最多各放幾顆頭像
const MAIN_MAX: usize = 6;
const DROP_MAX: usize = 3;
/// 分裂出去的水滴數上限，其餘收進最後一滴的「+n」
const DROPS: usize = 4;
/// 完全分開後的間距；小於它時兩邊之間還連著水
const APART: f32 = 17.0;
/// 換動作後，水滴撐開說話的秒數
const SPEAK: f32 = 2.8;
/// 多人輪流播報的間隔
const TURN: f32 = 3.5;

/// 從主膠囊分裂出去的一組人。
pub(super) struct Droplet {
    /// 主導者的 id
    key: String,
    right: bool,
    w: Spring,
    /// 0 = 還融在主膠囊裡，1 = 完全分開
    pub split: Spring,
    wanted: bool,
}

/// 主膠囊上的一行字，換行時舊的往上、新的從下面進來。
#[derive(Default)]
pub(super) struct Line {
    now: String,
    before: String,
    pub at: f32,
    color: Color32,
}

struct Seat {
    index: usize,
    x: f32,
    r: f32,
}

/// 頭像列寬度、每顆頭像的位置，以及放不下的人數。
fn seats(actors: &[Actor], range: Range<usize>, max: usize) -> (f32, Vec<Seat>, usize) {
    let mut x = 7.0;
    let mut out = Vec::new();
    let hidden = range.len().saturating_sub(max);
    for i in range.take(max) {
        let a = &actors[i];
        let r = if a.helper { HELPER } else { AVATAR };
        let gap = if out.is_empty() { 0.0 } else { 3.0 };
        let here = a.here();
        x += (gap + r * 2.0) * here;
        out.push(Seat { index: i, x: x - r * here, r: r * here });
    }
    (x, out, hidden)
}

fn result(failed: bool) -> &'static str {
    if failed { "沒有做成" } else { "完成了" }
}

/// 中文字寬固定、英數約六成，不需要字型就能估寬，實際繪製再依寬度截斷。
pub(super) fn text_width(text: &str) -> f32 {
    text.chars().map(|c| if c.is_ascii() { 6.4 } else { 12.2 }).sum()
}

impl Island {
    /// 主膠囊站哪一組：有人要問你就換她，否則是最早開工的。
    fn main_group(&self) -> Option<Range<usize>> {
        let groups = self.stage.groups();
        let asking = |g: &Range<usize>| self.stage.actors[g.clone()].iter().any(Actor::asking);
        groups.iter().find(|g| asking(g)).or(groups.first()).cloned()
    }

    /// 這一組現在輪到誰說話。
    fn speaker(&self, group: Range<usize>) -> Option<usize> {
        let actors = &self.stage.actors;
        if let Some(i) = group.clone().find(|&i| actors[i].asking()) {
            return Some(i);
        }
        let busy: Vec<usize> = group.clone().filter(|&i| actors[i].working()).collect();
        if busy.is_empty() { group.clone().next() } else { Some(busy[(self.t / TURN) as usize % busy.len()]) }
    }

    pub(super) fn step_pill(&mut self) {
        let groups = self.stage.groups();
        let main = self.main_group();
        let speaker = main.clone().and_then(|g| self.speaker(g));
        for (i, a) in self.stage.actors.iter_mut().enumerate() {
            a.spot.target = f32::from(speaker == Some(i));
        }
        let (text, color) = match speaker.map(|i| &self.stage.actors[i]) {
            Some(a) if a.exit.is_some_and(|e| e.failed == Some(false)) => ("完成了".to_owned(), self.skin.green),
            Some(a) if a.asking() => (a.agent.doing.clone(), self.skin.yellow),
            Some(a) => (a.agent.doing.clone(), Color32::PLACEHOLDER),
            None => (String::new(), self.skin.text),
        };
        let accent = speaker.map(|i| self.stage.actors[i].agent.who.clone()).map_or(Color32::WHITE, |who| self.stage.look(&who).accent);
        self.line.color = if color == Color32::PLACEHOLDER { self.skin.soft(mix(accent, self.skin.text, 0.3)) } else { color };
        if text != self.line.now {
            self.line.before = std::mem::replace(&mut self.line.now, text);
            self.line.at = self.t;
        }

        // 島縮回膠囊大小之後才分裂，展開前先收回來。
        let calm = self.view == View::Pill && self.h.pos < PILL_H + 14.0 && self.shown.pos > 0.6;
        for d in &mut self.drops {
            d.wanted = false;
        }
        for g in groups.iter().filter(|g| Some(*g) != main.as_ref()).take(DROPS) {
            let key = &self.stage.actors[g.start].agent.who.id;
            if !self.drops.iter().any(|d| d.key == *key) {
                let rights = self.drops.iter().filter(|d| d.right).count();
                let right = rights * 2 <= self.drops.len();
                self.drops.push(Droplet { key: key.clone(), right, w: Spring::new(PILL_H, 260.0, 0.78), split: Spring::new(0.0, 120.0, 0.66), wanted: true });
            }
            self.drops.iter_mut().find(|d| d.key == *key).expect("剛確認過").wanted = true;
        }
        // 一次只讓一滴說話，才不會整排一起伸縮。
        let voice = self.drops.iter().filter_map(|d| Some((d.key.clone(), self.voice(&d.key)?.1))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0);
        for i in 0..self.drops.len() {
            let width = self.drop_width(&self.drops[i].key, voice.as_deref() == Some(&self.drops[i].key));
            let d = &mut self.drops[i];
            if let Some(width) = width {
                d.w.target = width;
            }
            let out = calm && d.wanted;
            d.split.target = f32::from(out);
            // 分出去慢一點、有彈性；收回來要趕在面板展開前。
            if out { d.split.tune(120.0, 0.66) } else { d.split.tune(520.0, 1.0) }
            d.w.step(self.dt);
            d.split.step(self.dt);
        }
        self.drops.retain(|d| d.wanted || d.split.pos > 0.01);
        self.talking = voice;
    }

    fn drop_group(&self, key: &str) -> Option<Range<usize>> {
        self.stage.groups().into_iter().find(|g| self.stage.actors[g.start].agent.who.id == key)
    }

    /// 這一滴裡剛換動作的人與時間。
    fn voice(&self, key: &str) -> Option<(usize, f32)> {
        let group = self.drop_group(key)?;
        group.map(|i| (i, self.stage.actors[i].changed)).max_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, at)| self.t - at < SPEAK)
    }

    /// 畫面上還有幾組人沒位置。
    fn crowd(&self) -> usize {
        self.stage.groups().len().saturating_sub(1 + DROPS)
    }

    fn is_last(&self, key: &str) -> bool {
        self.drops.iter().rfind(|d| d.wanted).is_some_and(|d| d.key == key)
    }

    fn drop_width(&self, key: &str, speaking: bool) -> Option<f32> {
        let (end, _, hidden) = seats(&self.stage.actors, self.drop_group(key)?, DROP_MAX);
        let more = hidden + if self.is_last(key) { self.crowd() } else { 0 };
        let mut w = end + 7.0 + if more > 0 { 20.0 } else { 0.0 };
        if let Some((i, _)) = self.voice(key).filter(|_| speaking) {
            w += text_width(&self.stage.actors[i].agent.doing).min(130.0) + 12.0;
        }
        Some(w)
    }

    pub(super) fn pill_size(&self) -> Vec2 {
        let Some(group) = self.main_group() else {
            let w = self.recent.front().map_or(64.0, |r| 7.0 + AVATAR * 2.0 + 10.0 + text_width(result(r.failed)) + 16.0);
            return Vec2::new(w, PILL_H);
        };
        let (end, _, hidden) = seats(&self.stage.actors, group, MAIN_MAX);
        let extra = if hidden > 0 { 24.0 } else { 0.0 };
        Vec2::new(end + extra + 10.0 + text_width(&self.line.now).min(190.0) + 16.0, PILL_H)
    }

    /// 每滴目前的範圍（畫布座標）與離鄰居的距離；由內而外。
    fn drop_rects(&self) -> Vec<(usize, Rect, f32)> {
        let main = self.rect();
        let mut out = Vec::new();
        for right in [false, true] {
            let mut edge = if right { main.right() } else { main.left() };
            for (i, d) in self.drops.iter().enumerate().filter(|(_, d)| d.right == right) {
                let (w, split) = (d.w.pos.max(PILL_H * 0.8), d.split.pos);
                let gap = lerp(-w, APART, split);
                let height = main.height().min(PILL_H) - 2.0 * (1.0 - split.clamp(0.0, 1.0));
                let left = if right { edge + gap } else { edge - gap - w };
                out.push((i, Rect::from_min_size(Pos2::new(left, main.top()), Vec2::new(w, height)), gap));
                edge = if right { edge.max(left + w) } else { edge.min(left) };
            }
        }
        out
    }

    /// 主膠囊與所有水滴合起來的範圍，滑鼠碰到都算。
    pub fn hull(&self) -> Rect {
        self.drop_rects().into_iter().fold(self.rect(), |all, (_, r, _)| all.union(r))
    }

    pub(super) fn drops_moving(&self) -> bool {
        self.drops.iter().any(|d| !d.split.settled(1.0) || !d.w.settled(60.0))
    }

    /// 水滴的身體與水橋；畫在主膠囊之前，看起來才像從裡面擠出來。
    pub(super) fn paint_drop_bodies(&self, painter: &egui::Painter, feather: f32) {
        let rects = self.drop_rects();
        let body = self.skin.base;
        for (_, r, _) in &rects {
            shape::shadow(painter, *r, 6.0, 8.0, r.height() * 0.5, 0.55);
        }
        for (i, r, gap) in &rects {
            shape::fill(painter, *r, 6.0, 8.0, r.height() * 0.5, body, feather);
            if (0.0..APART).contains(gap) {
                let inner = if self.drops[*i].right { r.left() - gap } else { r.right() };
                bridge(painter, inner, *gap, r.top(), r.height(), body);
            }
        }
    }

    pub(super) fn paint_drops(&mut self, ui: &egui::Ui) {
        for (i, r, _) in self.drop_rects() {
            let key = self.drops[i].key.clone();
            let clear = smoothstep(0.45, 0.95, self.drops[i].split.pos);
            let Some(group) = self.drop_group(&key).filter(|_| clear > 0.01) else { continue };
            let c = Card::new(ui, r.min, r, self.skin).faded(clear);
            let (end, seats, hidden) = seats(&self.stage.actors, group, DROP_MAX);
            let y = PILL_H / 2.0 - 1.0;
            self.paint_seats(&c, &seats, y);
            let mut x = end;
            let more = hidden + if self.is_last(&key) { self.crowd() } else { 0 };
            if more > 0 {
                c.centered_text(x + 5.0, y, &format!("+{more}"), 11.0, W::Semibold, c.skin.gray, H::Left);
                x += 20.0;
            }
            if let Some((index, at)) = self.voice(&key).filter(|_| self.talking.as_deref() == Some(&key)) {
                let who = self.stage.actors[index].agent.who.clone();
                let accent = self.stage.look(&who).accent;
                let age = self.t - at;
                let show = smoothstep(0.1, 0.4, age) * smoothstep(SPEAK, SPEAK - 0.35, age);
                let text = c.fit(&self.stage.actors[index].agent.doing, 11.5, W::Semibold, 134.0);
                c.faded(show).centered_text(x + 8.0, y + (1.0 - show) * 4.0, &text, 11.5, W::Semibold, c.skin.soft(accent), H::Left);
            }
        }
    }

    fn paint_seats(&mut self, c: &Card, seats: &[Seat], y: f32) {
        let t = self.t;
        // 同組的人站在同一塊底色上，一眼看出誰帶著誰。
        if let [first, .., last] = seats {
            let who = self.stage.actors[first.index].agent.who.clone();
            let accent = self.stage.look(&who).accent;
            let (left, right) = (first.x - first.r - 3.0, last.x + last.r + 3.5);
            c.fill(left, y - AVATAR - 3.0, right - left, AVATAR * 2.0 + 6.0, AVATAR + 3.0, alpha(accent, 0.17));
        }
        for (i, seat) in seats.iter().enumerate() {
            let actor = &self.stage.actors[seat.index];
            let (agent, mood, exit) = (actor.agent.clone(), actor.mood(), actor.exit);
            let (spot, changed, helper, solo) = (actor.spot.pos, actor.changed, actor.helper, seats.len() < 2);
            let (x, r) = (seat.x, seat.r);
            if r < 1.5 {
                continue;
            }
            let accent = self.stage.look(&agent.who).accent;
            // 主導者 → 隊友的小光點
            if helper && i > 0 {
                let k = (t * 1.1 + i as f32 * 0.3).fract();
                let from = &seats[0];
                c.circle(lerp(from.x + from.r * 0.7, x - r * 0.7, k), y + AVATAR + 1.0 - 2.0 * (k * PI).sin(), 1.4, alpha(accent, (k * PI).sin()));
            }
            // 說話的人微微放大，其他人稍微退後。
            let r = r * if solo { 1.0 } else { lerp(0.93, 1.04, spot) };
            let waiting = agent.status == Status::Waiting;
            self.act(&agent.who, View::Pill, mood, c.pos(x, y), |p, lib| {
                c.circle(x, y, r, mix(accent, c.skin.base, 0.62));
                let tint = if waiting { Color32::from_gray(150) } else { Color32::WHITE };
                p.draw_avatar(&c.painter, lib, c.pos(x, y), r, AVATAR, tint);
            });
            // 換動作時往外盪開一圈
            let ripple = (t - changed) / 0.7;
            if ripple < 1.0 {
                c.ring_centered(x, y, r + 1.5 + 6.0 * ease_out_cubic(ripple), 1.4, alpha(accent, 0.8 * (1.0 - ripple)));
            }
            let ring = r + 1.4;
            if let Some(Exit { at, failed: Some(failed) }) = exit {
                let k = ease_out_cubic((t - at) / 0.5);
                let color = if failed { theme::RED } else { theme::GREEN };
                c.arc(x, y, ring, -PI / 2.0, -PI / 2.0 + TAU * k, 2.0, color);
                c.circle(x, y, r, Color32::from_black_alpha((130.0 * k) as u8));
                if failed {
                    c.centered_text(x, y, "!", 14.0, W::Bold, color, H::Center);
                } else {
                    check(c, x, y, r * 1.1, (t - at - 0.2) / 0.4, 2.2, Color32::WHITE);
                }
                continue;
            }
            match agent.status {
                Status::Asking => c.ring_centered(x, y, ring + 0.6 * (t * 5.0).sin(), 2.0, c.skin.yellow),
                Status::Waiting => c.ring_centered(x, y, ring, 1.2, alpha(accent, 0.35)),
                _ => {
                    let a = t * 3.4 + i as f32;
                    let sweep = 1.5 + 0.7 * (t * 1.7 + i as f32).sin();
                    c.ring_centered(x, y, ring, 1.4, alpha(accent, 0.18));
                    c.arc(x, y, ring, a, a + sweep, 1.8, accent);
                }
            }
        }
    }

    /// 都做完了：剛收工的人和結果再留幾秒。
    fn paint_result(&mut self, c: &Card) {
        let Some(last) = self.recent.front() else { return };
        let (who, failed) = (last.who.clone(), last.failed);
        let (x, y) = (7.0 + AVATAR, PILL_H / 2.0 - 1.0);
        let accent = self.stage.look(&who).accent;
        self.act(&who, View::Pill, Mood::Listen, c.pos(x, y), |p, lib| {
            c.circle(x, y, AVATAR, mix(accent, c.skin.base, 0.62));
            p.draw_avatar(&c.painter, lib, c.pos(x, y), AVATAR, AVATAR, Color32::WHITE);
        });
        let color = if failed { c.skin.red } else { c.skin.green };
        c.ring_centered(x, y, AVATAR + 1.4, 2.0, color);
        c.centered_text(x + AVATAR + 10.0, y, result(failed), 12.0, W::Semibold, color, H::Left);
    }

    /// 一直沒有人工作，而使用者又選擇不隱藏。
    fn paint_nobody(&self, c: &Card) {
        c.circle(32.0, PILL_H / 2.0 - 1.0, 3.0, c.skin.dim);
    }

    pub(super) fn paint_pill(&mut self, c: &Card) {
        let t = self.t;
        let Some(group) = self.main_group() else {
            if self.recent.is_empty() { self.paint_nobody(c) } else { self.paint_result(c) }
            return;
        };
        let (end, seats, hidden) = seats(&self.stage.actors, group, MAIN_MAX);
        let y = PILL_H / 2.0 - 1.0;
        self.paint_seats(c, &seats, y);
        let mut x = end + 10.0;
        if hidden > 0 {
            c.centered_text(x - 3.0, y, &format!("+{hidden}"), 11.5, W::Semibold, c.skin.gray, H::Left);
            x += 24.0;
        }
        let line = &self.line;
        let k = ease_in_out((t - line.at) / 0.36);
        for (text, fade, dy) in [(&line.before, 1.0 - k * 1.6, -9.0 * k), (&line.now, k * 1.6 - 0.6, 9.0 * (1.0 - k))] {
            if fade > 0.0 && !text.is_empty() {
                let text = c.fit(text, 12.0, W::Semibold, 194.0);
                c.faded(fade).centered_text(x, y + dy, &text, 12.0, W::Semibold, line.color, H::Left);
            }
        }
    }
}

/// 兩滴之間還沒斷開的水：中間最細，越拉越薄。
fn bridge(painter: &egui::Painter, x: f32, gap: f32, top: f32, height: f32, color: Color32) {
    let near = 1.0 - gap / APART;
    let waist = height * 0.86 * near.powf(1.6);
    let edge = lerp(waist, height * 0.8, near.sqrt());
    // 往兩側身體裡多伸一點，蓋住圓角之間的縫。
    let reach = height * 0.3;
    let (from, to) = (x - reach, x + gap + reach);
    let mut mesh = egui::Mesh::default();
    const N: u32 = 40;
    for i in 0..=N {
        let u = i as f32 / N as f32;
        let px = lerp(from, to, u);
        // 只在兩滴之間的空隙裡收腰
        let side = ((px - x - gap / 2.0).abs() / (gap / 2.0).max(0.1)).min(1.0);
        let y = top + lerp(waist, edge, side.powf(2.6));
        mesh.colored_vertex(Pos2::new(px, top), color);
        mesh.colored_vertex(Pos2::new(px, y), color);
        mesh.colored_vertex(Pos2::new(px, y + 0.7), Color32::TRANSPARENT);
        if i > 0 {
            let n = i * 3;
            for k in 0..2 {
                mesh.add_triangle(n + k - 3, n + k - 2, n + k);
                mesh.add_triangle(n + k - 2, n + k + 1, n + k);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}
