//! 代理之間傳話、派工、交件：記住誰把東西給了誰，並安排何時演出。
//! 演法像舊版 Windows 的複製動畫，幾張紙一張接一張飛過去；膠囊與面板共用。
use super::*;
use crate::emote;
use crate::upstream::anim::{ease_in_out, lerp};
use std::f32::consts::PI;

/// 第一張紙起飛、每張飛多久、總共幾張、前後兩張的間隔
const LIFT: f32 = 0.45;
const FLY: f32 = 0.6;
const SHEETS: usize = 4;
const STAGGER: f32 = 0.22;
/// 第一張紙落地的時間
pub(super) const LAND: f32 = LIFT + FLY;
pub(super) const CHAT_END: f32 = 4.4;
/// 同一批派工前後兩張的間隔；面板上前後兩段的間隔
const CREW_GAP: f32 = 0.25;
const PANEL_GAP: f32 = 0.7;
/// 面板上要排隊超過這麼久的就不演了，只留紀錄
const BACKLOG: f32 = 7.0;
const KEPT: usize = 60;
/// 同一幕裡最多幾份等著演，再多就放掉較早的
const PENDING: usize = 3;

/// 給出去的一份東西。
pub(super) struct Chat {
    pub from: Persona,
    pub to: Persona,
    pub kind: TalkKind,
    pub text: String,
    /// 什麼時候開始演；還在排隊時是無限遠
    pub at: f32,
    /// 要不要演出來
    pub live: bool,
    /// 同一批派工（交件）屬於同一幕
    act: u32,
}

impl Chat {
    /// 膠囊上演完並讀完要多久。
    fn length(&self) -> f32 {
        LAND + 1.6 + peek::reading(self.line())
    }

    /// 接在這份後面的，隔多久開始。
    fn gap(&self) -> f32 {
        // 派工是一起派出去的，其他要讓人讀完
        if self.kind == TalkKind::Spawn { CREW_GAP } else { self.length() }
    }

    fn line(&self) -> &str {
        if self.text.is_empty() { &self.to.title } else { &self.text }
    }

    /// 同一幕的依據：同一批派工、交件給同一人、同樣兩個人你一言我一語。
    fn joins(&self, next: &Chat) -> bool {
        let pair = |c: &Chat| if c.from.id < c.to.id { (c.from.id.clone(), c.to.id.clone()) } else { (c.to.id.clone(), c.from.id.clone()) };
        match (crew_of(&self.from, &self.to, self.kind), crew_of(&next.from, &next.to, next.kind)) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self.kind == TalkKind::Message && next.kind == TalkKind::Message && pair(self) == pair(next),
            _ => false,
        }
    }
}

/// 膠囊上的一幕：誰站左邊、誰站右邊。
pub(super) struct Act {
    pub left: Vec<String>,
    pub right: Vec<String>,
    id: u32,
}

/// 派工或交件屬於哪位主導者，以及是不是派工；其他回傳 `None`。
fn crew_of<'a>(from: &'a Persona, to: &'a Persona, kind: TalkKind) -> Option<(&'a str, bool)> {
    match kind {
        TalkKind::Spawn => Some((&from.id, true)),
        TalkKind::Report | TalkKind::Setback => Some((&to.id, false)),
        TalkKind::Message | TalkKind::Handoff => None,
    }
}

impl Island {
    pub(super) fn talk(&mut self, from: Persona, to: Persona, kind: TalkKind, text: String) {
        let mut chat = Chat { from, to, kind, text, at: self.t, live: true, act: 0 };
        let mut fresh = None;
        if self.view == View::Pill {
            chat.live = !self.covered;
            // 接得上的就在同一幕裡演完，不必收起來再展開
            let last = self.log.iter().rev().find(|c| c.live && self.peek.holds(c.act) && c.joins(&chat));
            match last {
                Some(last) => {
                    chat.act = last.act;
                    chat.at = (last.at + last.gap()).max(self.t);
                }
                None => {
                    chat.act = self.log.iter().map(|c| c.act).max().map_or(0, |n| n + 1);
                    if chat.live {
                        (chat.at, fresh) = (f32::INFINITY, Some(chat.act));
                    }
                }
            }
        } else if let Some(last) = self.log.iter().rev().find(|c| c.live && c.at.is_finite()) {
            let together = crew_of(&chat.from, &chat.to, kind).is_some() && last.joins(&chat) && self.t - last.at < LAND;
            chat.at = self.t.max(last.at + if together { CREW_GAP } else { PANEL_GAP });
            chat.act = last.act + u32::from(!together);
            chat.live = chat.at - self.t < BACKLOG;
        }
        if chat.live {
            for who in [&chat.from, &chat.to] {
                self.stage.invite(who, self.t);
            }
        } else {
            chat.at = self.t;
        }
        if let TalkKind::Report | TalkKind::Setback = kind {
            self.stage.bow(&chat.from.id, kind == TalkKind::Setback, &chat.text, false);
        }
        let act = chat.act;
        self.log.push_back(chat);
        if self.view == View::Pill {
            self.thin(act);
        }
        if let Some(id) = fresh {
            self.perform_act(id);
        }
        if self.log.len() > KEPT {
            self.log.pop_front();
        }
    }

    /// 說得太快時放掉較早的幾份，剩下的往前補上。
    fn thin(&mut self, act: u32) {
        let t = self.t;
        let waits = |c: &Chat| c.kind != TalkKind::Spawn && c.at > t;
        let extra = self.scene(act).filter(|c| waits(c)).count().saturating_sub(PENDING);
        self.scene(act).filter(|c| waits(c)).take(extra).for_each(|c| (c.at, c.live) = (t, false));
        if extra > 0 && self.peek.act() == Some(act) {
            let mut free = t;
            for chat in self.scene(act) {
                if chat.at > t {
                    chat.at = free;
                }
                free = free.max(chat.at + chat.gap());
            }
        }
    }

    fn scene(&mut self, act: u32) -> impl Iterator<Item = &mut Chat> {
        self.log.iter_mut().filter(move |c| c.live && c.act == act)
    }

    /// 開演：排好這一幕每一份的時間。
    pub(super) fn raise(&mut self, act: u32) {
        let mut at = self.t;
        for chat in self.scene(act) {
            chat.at = at;
            at += chat.gap();
        }
    }

    /// 被打斷了，等一下從頭演。
    pub(super) fn rewind(&mut self, act: u32) {
        self.scene(act).for_each(|c| c.at = f32::INFINITY);
    }

    /// 不演了，只留紀錄。
    pub(super) fn skip(&mut self, act: u32) {
        let t = self.t;
        self.scene(act).for_each(|c| (c.at, c.live) = (c.at.min(t), false));
    }

    /// 這一幕什麼時候演完。
    pub(super) fn curtain(&self, act: u32) -> f32 {
        self.log.iter().filter(|c| c.live && c.act == act).map(|c| c.at + c.length()).fold(f32::NEG_INFINITY, f32::max)
    }

    /// 這一幕現在底下該寫什麼。
    pub(super) fn line_of(&self, act: u32) -> Option<String> {
        let chats: Vec<&Chat> = self.log.iter().filter(|c| c.live && c.act == act).collect();
        if chats.len() > 1 && chats[0].kind == TalkKind::Spawn {
            return Some(format!("派給 {} 位", chats.len()));
        }
        let now = chats.iter().rev().find(|c| c.at <= self.t).or(chats.first())?;
        Some(now.line().to_owned())
    }

    /// 還在演或等著演的。
    fn running(&self) -> impl Iterator<Item = &Chat> {
        let open = self.view == View::Panel;
        self.log.iter().filter(move |c| c.live && self.t - c.at < if open { CHAT_END } else { c.length() })
    }

    pub(super) fn chatting(&self) -> bool {
        self.running().next().is_some()
    }

    /// 東西還沒給完的人，演完才下台。
    pub(super) fn speaking(&self) -> Vec<String> {
        self.running().flat_map(|c| [c.from.id.clone(), c.to.id.clone()]).collect()
    }

    /// 正在跟誰往來：（是不是給的那一方, 經過秒數）
    pub(super) fn partner(&self, id: &str) -> Option<(bool, f32)> {
        self.log.iter().rev().filter(|c| c.live && (0.0..CHAT_END).contains(&(self.t - c.at))).find_map(|c| match id {
            _ if c.from.id == id => Some((true, self.t - c.at)),
            _ if c.to.id == id => Some((false, self.t - c.at)),
            _ => None,
        })
    }

    /// 膠囊現在該演的那一幕，誰站哪邊。
    pub(super) fn act_on_pill(&self) -> Option<Act> {
        let id = self.peek.act()?;
        let mut chats = self.log.iter().filter(|c| c.live && c.act == id).peekable();
        let first = chats.peek()?;
        let mut act = Act { left: Vec::new(), right: Vec::new(), id };
        match crew_of(&first.from, &first.to, first.kind) {
            Some((lead, spawn)) => {
                act.left.push(lead.to_owned());
                for c in chats {
                    let who = if spawn { &c.to.id } else { &c.from.id };
                    if !act.right.contains(who) {
                        act.right.push(who.clone());
                    }
                }
            }
            None => {
                // 你一言我一語時，兩個人各自的位置不變。
                let place = |id: &str| self.stage.actors.iter().position(|a| a.agent.who.id == id);
                let swap = first.kind == TalkKind::Message && place(&first.to.id) < place(&first.from.id);
                let (left, right) = if swap { (&first.to, &first.from) } else { (&first.from, &first.to) };
                act.left.push(left.id.clone());
                act.right.push(right.id.clone());
            }
        }
        Some(act)
    }

    /// 這一幕裡每一份東西的 (給的人, 收的人, 經過秒數)。
    pub(super) fn deliveries<'a>(&'a self, act: &Act) -> impl Iterator<Item = (&'a str, &'a str, f32)> + 'a {
        let id = act.id;
        self.log.iter().filter(move |c| c.live && c.act == id).map(|c| (c.from.id.as_str(), c.to.id.as_str(), self.t - c.at))
    }
}

/// 收到第一張紙時跳一下，回傳跳多高（0..1）。
pub(super) fn hop(age: f32) -> f32 {
    let k = (age - LAND) / 0.36;
    if (0.0..1.0).contains(&k) { (k * PI).sin() } else { 0.0 }
}

/// 幾張紙沿弧線依序飛過去。`size` 是紙的高度。
pub(super) fn sheets(c: &Card, from: (f32, f32), to: (f32, f32), arch: f32, size: f32, age: f32) {
    let dir = (to.0 - from.0).signum();
    // 先出發的在前面，最後才畫
    for i in (0..SHEETS).rev() {
        let flight = (age - LIFT - i as f32 * STAGGER) / FLY;
        if !(0.0..1.0).contains(&flight) {
            continue;
        }
        let k = lerp(flight, ease_in_out(flight), 0.5);
        let (x, y) = (lerp(from.0, to.0, k), lerp(from.1, to.1, k) - arch * (k * PI).sin());
        let show = smoothstep(0.0, 0.14, flight) * smoothstep(1.0, 0.86, flight);
        // 往上時後仰、落下時前傾
        emote::sheet(&c.faded(show), x, y, size * (0.7 + 0.3 * show), dir * lerp(-0.45, 0.45, k));
    }
}
