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
/// 膠囊上演一段的長度；面板上還要留時間讀泡泡
const PLAY: f32 = 2.4;
pub(super) const CHAT_END: f32 = 4.4;
/// 同一批派工（交件）、面板上前後兩段的間隔；膠囊上則一段演完才換下一段
const CREW_GAP: f32 = 0.25;
const PANEL_GAP: f32 = 0.7;
/// 要排隊超過這麼久的就不演了，只留紀錄
const BACKLOG: f32 = 7.0;
const KEPT: usize = 60;

/// 給出去的一份東西。
pub(super) struct Chat {
    pub from: Persona,
    pub to: Persona,
    pub kind: TalkKind,
    pub text: String,
    pub at: f32,
    /// 要不要演出來
    pub live: bool,
    /// 同一批派工（交件）屬於同一幕
    act: u32,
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
        let crew = crew_of(&from, &to, kind);
        let gap = if self.view == View::Panel { PANEL_GAP } else { PLAY };
        let (act, at) = match self.log.iter().rev().find(|c| c.live) {
            Some(last) if crew.is_some() && crew_of(&last.from, &last.to, last.kind) == crew && self.t - last.at < LAND => (last.act, self.t.max(last.at + CREW_GAP)),
            Some(last) => (last.act + 1, self.t.max(last.at + gap)),
            None => (0, self.t),
        };
        let live = at - self.t < BACKLOG;
        if live {
            for who in [&from, &to] {
                self.stage.invite(who, self.t);
            }
        }
        if let TalkKind::Report | TalkKind::Setback = kind {
            self.stage.bow(&from.id, kind == TalkKind::Setback, &text, false);
        }
        self.log.push_back(Chat { from, to, kind, text, at: if live { at } else { self.t }, live, act });
        if self.log.len() > KEPT {
            self.log.pop_front();
        }
    }

    /// 還在演或等著演的。
    fn running(&self) -> impl Iterator<Item = &Chat> {
        let length = if self.view == View::Panel { CHAT_END } else { PLAY };
        self.log.iter().filter(move |c| c.live && self.t - c.at < length)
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

    /// 膠囊現在該演哪一幕。有人在等使用者回覆時不演，黃圈不能被蓋掉。
    pub(super) fn act_on_pill(&self) -> Option<Act> {
        if self.stage.actors.iter().any(Actor::asking) {
            return None;
        }
        let id = self.running().filter(|c| c.at <= self.t).map(|c| c.act).min()?;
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
