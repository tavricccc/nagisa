//! 小劇場：兩個人對話，或一位主導者同時派工、收件的團體場面。
use super::*;
use crate::ambience;
use crate::emote;
use crate::upstream::anim::{ease_in_out, ease_out_back, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::PI;

pub(super) const TALK: Vec2 = Vec2::new(560.0, 190.0);
/// 對話：包裹起飛與落地
const LIFT: f32 = 0.55;
const LAND: f32 = 1.35;

/// 團體場面：第一位隊友的左緣、每人的寬度、最多畫幾位
const CREW_X: f32 = 262.0;
const CREW_W: f32 = 116.0;
const CREW_MAX: usize = 5;
/// 每位隊友登記後，包裹起飛與落地
const CREW_LIFT: f32 = 0.35;
const CREW_LAND: f32 = 1.05;

/// 團體場面的一位隊友。
pub struct Member {
    pub who: Persona,
    pub text: String,
    pub failed: bool,
    /// 相對這一幕開始的秒數
    pub at: f32,
}

pub(super) fn squad_size(members: usize) -> Vec2 {
    let more = if members > CREW_MAX { 34.0 } else { 0.0 };
    Vec2::new(CREW_X + members.min(CREW_MAX) as f32 * CREW_W + 8.0 + more, 196.0)
}

impl Island {
    /// `left` 指定誰站左邊：同兩個人接著聊時不換位置，也不重新進場。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_talk(&mut self, c: &Card, from: &Persona, to: &Persona, kind: TalkKind, text: &str, left: Option<&str>, since: f32) {
        // 主導者固定站左邊，同一組人每次出場位置一致。
        let going_on = left.is_some();
        let sender_left = left.map_or(!(matches!(kind, TalkKind::Report | TalkKind::Setback) || from.parent.as_ref() == Some(&to.id)), |id| id == from.id);
        let (left, right) = if sender_left { (from, to) } else { (to, from) };
        let (send_x, receive_x) = if sender_left { (84.0, TALK.x - 84.0) } else { (TALK.x - 84.0, 84.0) };
        let enter = if going_on { 1.0 } else { ease_out_cubic(since / 0.55) };
        let flight = ((since - LIFT) / (LAND - LIFT)).clamp(0.0, 1.0);
        let landed = flight >= 1.0;
        let tint = self.stage.look(from).accent;

        for (who, x, dir) in [(left, 84.0, -1.0), (right, TALK.x - 84.0, 1.0)] {
            let speaking = who.id == from.id;
            let mood = match (speaking, kind) {
                (true, TalkKind::Spawn) => Mood::Delegate,
                (true, TalkKind::Report) if landed => Mood::Done,
                (true, TalkKind::Setback) => Mood::Fail,
                (true, _) => Mood::Talk,
                (false, TalkKind::Report) if landed => Mood::Done,
                (false, _) => Mood::Listen,
            };
            // 新隊友是「蹦」出來的，其他人從兩側走進來。
            let pop = kind == TalkKind::Spawn && !speaking;
            let (dx, dy) = if pop { (0.0, (1.0 - ease_out_back((since - 0.9) / 0.5)) * 170.0) } else { ((1.0 - enter) * 90.0 * dir, 0.0) };
            let accent = self.stage.look(who).accent;
            c.glow(x, 118.0, 100.0, alpha(accent, if speaking { 0.36 } else { 0.22 }));
            let side = Rect::from_min_size(Pos2::new(x - 84.0, 0.0), Vec2::new(168.0, TALK.y - 40.0));
            ambience::draw(c, side, (x, 82.0), if speaking { mood } else { Mood::Listen }, self.t, accent, seed(&who.id));
            let face = c.pos(x + dx, 82.0 + dy);
            let dim = if speaking || landed { Color32::WHITE } else { Color32::from_gray(176) };
            // 剛接到東西時驚喜地跳一下。
            let caught = !speaking && landed && since - self.dt < LAND;
            let stand = Stand { face, scale: 0.42, bake: 0.46, tint: dim, mask: self.frame, fade: None };
            self.act(who, View::Popup, mood, face, |p, lib| {
                if caught {
                    p.poke();
                }
                p.draw(&c.painter, lib, stand);
            });
        }
        // 名牌：壓在立繪下緣，漸層橫跨整座島才不會有接縫
        scrim(c, 0.0, TALK.y - 64.0, TALK.x, TALK.y - 20.0, TALK.y, Color32::from_rgba_unmultiplied(13, 13, 18, 225), self.frame);
        for (who, x) in [(left, 84.0), (right, TALK.x - 84.0)] {
            self.nameplate(&c.faded(enter), who, x, TALK.y - 26.0, 148.0);
        }

        // 對話泡泡
        let grow = ease_out_back((since - 0.2) / 0.4);
        let bubble = c.faded(grow).scaled(if sender_left { 168.0 } else { TALK.x - 168.0 }, 92.0, 0.7 + 0.3 * grow);
        let (bx, bw) = (170.0, TALK.x - 340.0);
        let label = match kind {
            TalkKind::Spawn => "這件事交給你",
            TalkKind::Message => "跟你說一聲",
            TalkKind::Report => "我做好了",
            TalkKind::Setback => "這次沒做成",
            TalkKind::Handoff => "接下來換你",
        };
        let body = if text.is_empty() { from.title.as_str() } else { text };
        let lines = bubble.wrap(body, 12.0, W::Regular, bw - 28.0, 4);
        let bh = 36.0 + lines.len() as f32 * 17.0;
        let by = 92.0 - bh / 2.0;
        let paper = Color32::from_rgb(250, 249, 255);
        let tail = if sender_left { (bx + 2.0, bx - 11.0) } else { (bx + bw - 2.0, bx + bw + 11.0) };
        bubble.poly(&[(tail.0, 82.0), (tail.1, 91.0), (tail.0, 98.0)], paper);
        bubble.fill(bx, by, bw, bh, 15.0, paper);
        let ink = Color32::from_rgb(44, 40, 58);
        bubble.text(bx + 14.0, by + 20.0, label, 11.5, W::Bold, mix(tint, ink, 0.38), H::Left);
        type_out(&bubble, bx + 14.0, by + 38.0, &lines, 12.0, 17.0, ink, since - 0.35);

        // 東西沿拋物線飛過去，落地時冒愛心或星星。
        if flight > 0.0 && !landed {
            fly(c, (send_x, 96.0), (receive_x, 96.0), 70.0, flight, kind, tint);
        } else if landed {
            emote::burst(c, receive_x, 84.0, (since - LAND) / 1.1, kind);
        }
    }

    /// 一群人的場面。回傳點擊時要打開誰的對話。
    pub(super) fn paint_squad<'a>(&mut self, c: &Card, lead: &'a Persona, members: &'a [Member], kind: TalkKind, since: f32) -> &'a Persona {
        let size = squad_size(members.len());
        let spawn = kind == TalkKind::Spawn;
        let accent = self.stage.look(lead).accent;
        let enter = ease_out_cubic(since / 0.55);
        let landed = |m: &Member| since - m.at >= CREW_LAND;
        let arrived = members.iter().filter(|m| landed(m)).count();
        let done = arrived == members.len();

        c.glow(88.0, 118.0, 110.0, alpha(accent, 0.38));
        let mood = if spawn { Mood::Delegate } else if done { Mood::Done } else { Mood::Listen };
        ambience::draw(c, Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, size.y - 40.0)), (88.0, 84.0), mood, self.t, accent, seed(&lead.id));
        let face = c.pos(88.0 - (1.0 - enter) * 90.0, 84.0);
        let caught = !spawn && members.iter().any(|m| landed(m) && since - self.dt - m.at < CREW_LAND);
        let fade = Some((c.pos(172.0, 0.0).x, c.pos(222.0, 0.0).x));
        let stand = Stand { face, scale: 0.43, bake: 0.46, tint: Color32::WHITE, mask: self.frame, fade };
        self.act(lead, View::Popup, mood, face, |p, lib| {
            if caught {
                p.poke();
            }
            p.draw(&c.painter, lib, stand);
        });
        scrim(c, 0.0, size.y - 66.0, size.x, size.y - 20.0, size.y, Color32::from_rgba_unmultiplied(13, 13, 18, 225), self.frame);
        self.nameplate(&c.faded(enter), lead, 88.0, size.y - 26.0, 156.0);

        let mut target = lead;
        for (i, m) in members.iter().take(CREW_MAX).enumerate() {
            let x = CREW_X + i as f32 * CREW_W;
            if self.paint_member(c, m, x, size.y, spawn, since - m.at) {
                target = &m.who;
            }
        }
        if members.len() > CREW_MAX {
            c.centered_text(size.x - 26.0, size.y / 2.0, &format!("+{}", members.len() - CREW_MAX), 14.0, W::Bold, theme::GRAY, H::Center);
        }

        let say = if spawn { "分頭進行！".to_owned() } else { format!("收到 {arrived}/{}", members.len()) };
        let grow = ease_out_back((since - 0.15) / 0.4);
        let w = c.text_w(&say, 12.5, W::Bold) + 24.0;
        let b = c.faded(grow).scaled(150.0, 44.0, 0.6 + 0.4 * grow);
        let paper = Color32::from_rgb(250, 249, 255);
        b.poly(&[(164.0, 44.0), (148.0, 52.0), (176.0, 50.0)], paper);
        b.fill(158.0, 22.0, w, 28.0, 14.0, paper);
        b.centered_text(158.0 + w / 2.0, 36.0, &say, 12.5, W::Bold, mix(accent, Color32::from_rgb(44, 40, 58), 0.45), H::Center);

        // 包裹最後畫，飛過卡片上方
        for (i, m) in members.iter().take(CREW_MAX).enumerate() {
            let x = CREW_X + i as f32 * CREW_W + (CREW_W - 8.0) / 2.0;
            let (a, b) = ((104.0, 104.0), (x, 88.0));
            let (from, to) = if spawn { (a, b) } else { (b, a) };
            let flight = (since - m.at - CREW_LIFT) / (CREW_LAND - CREW_LIFT);
            let tint = if spawn { accent } else { self.stage.look(&m.who).accent };
            let kind = if m.failed { TalkKind::Setback } else { kind };
            if (0.0..1.0).contains(&flight) {
                fly(c, from, to, 54.0, flight, kind, tint);
            } else if flight >= 1.0 {
                emote::burst(c, to.0, to.1 - 14.0, (since - m.at - CREW_LAND) / 0.9, kind);
            }
        }
        target
    }

    /// 團體場面裡的一位隊友；回傳滑鼠是否停在她身上。
    fn paint_member(&mut self, c: &Card, m: &Member, x: f32, height: f32, spawn: bool, age: f32) -> bool {
        let look = self.stage.look(&m.who);
        // 派工：包裹落地才蹦出來。交件：先站好再把東西丟出去。
        let k = ease_out_back(if spawn { (age - CREW_LAND + 0.12) / 0.45 } else { age / 0.4 });
        let landed = age >= CREW_LAND;
        let (y, w, h) = (12.0, CREW_W - 8.0, height - 24.0);
        let mid = x + w / 2.0;
        if k <= 0.01 {
            // 等著被填滿的空位
            c.faded(smoothstep(0.0, 0.3, age)).dashed(x, y + 14.0, w, h - 14.0, 16.0, 1.4, alpha(look.accent, 0.45), self.t * 14.0);
            return false;
        }
        let hover = self.hovered(c, x, y, w, h);
        let c = &c.faded(k * 1.4).scaled(mid, y + h, 0.7 + 0.3 * k);
        let night = Color32::from_rgb(17, 17, 23);
        let color = if m.failed && landed { theme::RED } else { look.accent };
        c.vgrad(x, y + 14.0, w, h - 14.0, 16.0, mix(night, color, if hover { 0.56 } else { 0.44 }), mix(night, color, 0.10));
        let mood = match (spawn, m.failed, landed) {
            (true, ..) => Mood::Listen,
            (_, true, _) => Mood::Fail,
            (_, _, true) => Mood::Done,
            _ => Mood::Talk,
        };
        let local = (mid, y + (look.figure.face.y * 0.3).clamp(44.0, 62.0));
        ambience::draw(c, Rect::from_min_size(Pos2::new(x + 3.0, y + 17.0), Vec2::new(w - 6.0, h - 70.0)), local, mood, self.t, color, seed(&m.who.id));
        let mask = Mask { rect: c.rect(x, y, w, h), radius: 16.0 * c.s };
        let face = c.pos(local.0, local.1);
        let stand = Stand { face, scale: 0.30 * c.s, bake: 0.30, tint: Color32::WHITE, mask, fade: None };
        self.act(&m.who, View::Popup, mood, face, |p, lib| p.draw(&c.painter, lib, stand));
        scrim(c, x, y + h - 98.0, w, y + h - 54.0, y + h, alpha(mix(night, color, 0.12), 0.93), mask);
        let soft = mix(color, Color32::WHITE, 0.45);
        let short = spawn || m.text.is_empty();
        c.text(x + 8.0, y + h - if short { 43.0 } else { 55.0 }, &c.fit(&model_name(&m.who.model), 10.0, W::Semibold, w - 14.0), 10.0, W::Semibold, soft, H::Left);
        // 派工看任務全名，交件則一行任務、一行成果。
        if short {
            for (i, line) in c.wrap(&m.who.title, 11.5, W::Semibold, w - 14.0, 2).iter().enumerate() {
                c.text(x + 8.0, y + h - 27.0 + i as f32 * 15.0, line, 11.5, W::Semibold, theme::WHITE, H::Left);
            }
        } else {
            c.text(x + 8.0, y + h - 40.0, &c.fit(&m.who.title, 11.5, W::Semibold, w - 14.0), 11.5, W::Semibold, theme::WHITE, H::Left);
            for (i, line) in c.wrap(&m.text, 10.5, W::Regular, w - 14.0, 2).iter().enumerate() {
                c.text(x + 8.0, y + h - 24.0 + i as f32 * 14.0, line, 10.5, W::Regular, Color32::from_rgb(206, 206, 216), H::Left);
            }
        }
        if !spawn && landed {
            let k = ease_out_back((age - CREW_LAND) / 0.4);
            let (bx, by) = (x + w - 16.0, y + 28.0);
            let c = &c.scaled(bx, by, k.max(0.01));
            c.circle(bx, by, 10.0, if m.failed { theme::RED } else { theme::GREEN });
            if m.failed {
                c.centered_text(bx, by, "!", 13.0, W::Bold, Color32::WHITE, H::Center);
            } else {
                check(c, bx, by, 10.0, (age - CREW_LAND - 0.1) / 0.35, 2.2, Color32::WHITE);
            }
        }
        hover
    }

    /// 任務名稱與底下的模型、所在電腦。`y` 是名稱的基線。
    fn nameplate(&self, c: &Card, who: &Persona, x: f32, y: f32, w: f32) {
        c.text(x, y, &c.fit(&who.title, 11.5, W::Semibold, w), 11.5, W::Semibold, theme::WHITE, H::Center);
        let model = model_name(&who.model);
        let place = who.home.as_ref().map_or(model.clone(), |h| format!("{model}・{}", h.name));
        c.text(x, y + 15.0, &c.fit(&place, 10.5, W::Regular, w), 10.5, W::Regular, theme::GRAY, H::Center);
    }
}

/// 包裹沿拋物線飛行，後面拖著星星。
fn fly(c: &Card, from: (f32, f32), to: (f32, f32), height: f32, flight: f32, kind: TalkKind, tint: Color32) {
    let k = ease_in_out(flight);
    let arc = |k: f32| (lerp(from.0, to.0, k), lerp(from.1, to.1, k) - height * (k * PI).sin());
    for i in 1..9 {
        let p = arc((k - i as f32 * 0.022).max(0.0));
        emote::star(c, p.0, p.1 + 3.0, 5.2 - i as f32 * 0.55, alpha(tint, 0.85 - i as f32 * 0.09));
    }
    let p = arc(k);
    c.glow(p.0, p.1, 26.0, alpha(tint, 0.55));
    // 出手與接住的瞬間壓扁一點，飛行中微微翻轉
    let squash = 1.15 + 0.12 * (flight * PI).sin();
    emote::parcel(&c.scaled(p.0, p.1, squash), p.0, p.1, kind, tint);
}
