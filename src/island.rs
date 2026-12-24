//! 島本體：決定現在該長什麼樣子（膠囊、面板、提示、對話小劇場），並用彈簧在形狀之間變形。

use crate::chara::puppet::{Library, Mood, Puppet, Stand};
use crate::chara::roster::{self, Figure};
use crate::mask::Mask;
use crate::memo::memo;
use crate::model::*;
use crate::skin::{Skin, Theme};
use crate::upstream::anim::{approach, smoothstep, Spring};
use crate::upstream::fluid::Fluid;
use crate::upstream::paint::{mix, Card};
use crate::upstream::{shape, theme};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

mod panel;
mod pill;
mod popup;
mod stage;
mod studio;
mod theatre;
mod words;

use panel::{Chat, Spot};
use pill::{Droplet, Line};
use stage::{Actor, Exit, Look, Stage};
use studio::Studio;
use theatre::Member;
use words::{elapsed, model_name, paragraph, scrim, type_out};

/// 視窗畫布（邏輯點）。島永遠在頂端置中，其餘部分透明且滑鼠可穿透。
pub const CANVAS: Vec2 = Vec2::new(960.0, 290.0);

// 展開有一點回彈，收起乾淨俐落（沿用岛仔的手感）。
const OPEN_W: (f32, f32) = (330.0, 0.70);
const OPEN_H: (f32, f32) = (290.0, 0.74);
const CLOSE: (f32, f32) = (620.0, 1.0);
const HOVER_DELAY: f32 = 0.09;
const LEAVE_DELAY: f32 = 0.22;
/// 提示停留秒數；滑鼠停在上面時不倒數。
const DONE_STAY: f32 = 7.0;
const ASK_STAY: f32 = 14.0;
const TALK_STAY: f32 = 4.8;
/// 團體場面每多一位隊友多留的時間
const MEMBER_STAY: f32 = 0.7;
/// 團體場面裡，前後兩位隊友登場的間隔
const MEMBER_GAP: f32 = 0.32;
/// 同一位主導者的派工（交件）在這段時間內接連發生，就併成一幕
const JOIN: f32 = 3.2;
/// 滑鼠停下這麼久之後，展開的畫面才放慢
const STIR: f32 = 0.7;
/// 提示的出場演完、字也打完的時間
const SETTLE: f32 = 4.0;
/// 有人做完之後，膠囊再留幾秒才收起來
const IDLE_STAY: f32 = 5.0;
const RECENT_KEEP: usize = 3;

pub enum Popup {
    Done { who: Persona, text: String, failed: bool, took: Option<String> },
    Ask { who: Persona, question: Question },
    /// 工作途中說的一段話
    Say { who: Persona, text: String },
    /// `left` 有值時是同兩個人接著聊：她繼續站左邊，不重新進場
    Talk { from: Persona, to: Persona, kind: TalkKind, text: String, left: Option<String> },
    /// 一位主導者同時對好幾位隊友；`kind` 只會是派工或交件
    Squad { lead: Persona, members: Vec<Member>, kind: TalkKind },
}

/// 正在演的提示。
struct Playing {
    what: Popup,
    /// 還要停留多久；滑鼠停在上面時不倒數
    left: f32,
    /// 已經演了多久
    since: f32,
}

impl Popup {
    fn stay(&self, crowded: bool) -> f32 {
        match self {
            Popup::Done { .. } => DONE_STAY,
            Popup::Ask { .. } => ASK_STAY,
            // 話越長留越久，讀得完
            Popup::Say { text, .. } => (3.0 + 0.05 * text.chars().count() as f32).min(7.0),
            Popup::Talk { .. } if crowded => 3.1,
            Popup::Talk { .. } => TALK_STAY,
            Popup::Squad { members, .. } => TALK_STAY + MEMBER_STAY * members.len() as f32,
        }
    }

    /// 越大越先出現。
    fn rank(&self) -> u8 {
        match self {
            Popup::Ask { .. } => 2,
            Popup::Done { .. } => 1,
            Popup::Say { .. } | Popup::Talk { .. } | Popup::Squad { .. } => 0,
        }
    }

    /// 派工或交件的場面屬於哪位主導者；其他提示回傳 `None`。
    fn crew(&self) -> Option<(&str, bool)> {
        match self {
            Popup::Squad { lead, kind, .. } => Some((&lead.id, *kind == TalkKind::Spawn)),
            Popup::Talk { from, to, kind, .. } => crew_of(from, to, *kind),
            _ => None,
        }
    }

    /// 多一位隊友加入；兩人對話會改成團體場面。`since` 是這一幕已經演了多久。
    fn enlist(&mut self, mut member: Member, since: f32) {
        if let Popup::Talk { from, to, kind, text, .. } = self {
            let spawn = *kind == TalkKind::Spawn;
            let (lead, who) = if spawn { (from.clone(), to.clone()) } else { (to.clone(), from.clone()) };
            // 已經演過的那位直接在場。
            let first = Member { who, text: std::mem::take(text), failed: *kind == TalkKind::Setback, at: if since > 0.0 { since - 1.4 } else { 0.0 } };
            *self = Popup::Squad { lead, members: vec![first], kind: if spawn { TalkKind::Spawn } else { TalkKind::Report } };
        }
        let Popup::Squad { members, .. } = self else { return };
        if members.iter().any(|m| m.who.id == member.who.id) {
            return;
        }
        member.at = members.iter().map(|m| m.at + MEMBER_GAP).fold(since, f32::max);
        members.push(member);
    }
}

fn crew_of<'a>(from: &'a Persona, to: &'a Persona, kind: TalkKind) -> Option<(&'a str, bool)> {
    match kind {
        TalkKind::Spawn => Some((&from.id, true)),
        TalkKind::Report | TalkKind::Setback => Some((&to.id, false)),
        TalkKind::Message | TalkKind::Handoff => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Pill,
    Panel,
    Popup,
    /// 調主題
    Studio,
}

/// 畫面現在需要更新得多勤；越後面越勤。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Pace {
    /// 整座島收起來了，不必畫
    Gone,
    /// 膠囊上沒有人在工作
    Doze,
    /// 膠囊上有人在忙
    Work,
    /// 展開著，但沒有東西在移動
    Calm,
    /// 有東西正在變形、飛行，或滑鼠在動
    Full,
}

/// 使用者在島上做的事，由外殼執行。
#[derive(Debug, PartialEq)]
pub enum Action {
    /// 打開這個人的對話
    Open(Persona),
    Chime(Tone),
    /// 主題換了，要存起來
    Restyle { theme: Theme, mine: Option<Theme> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Done,
    Ask,
    Fail,
}

/// 剛收工的人，面板上再陪一會兒。
pub struct Rested {
    pub who: Persona,
    pub at: f32,
    pub failed: bool,
}

pub struct Island {
    pub snapshot: Snapshot,
    pub recent: VecDeque<Rested>,
    pub library: Library,
    /// 沒有人工作時整座島收起來
    pub hide_when_idle: bool,
    /// 上次還有事情可看的時間
    busy_at: f32,
    theme: Theme,
    /// 使用者自己調過的主題
    pub mine: Option<Theme>,
    /// 目前畫面上的配色；換主題時從 `skin_from` 漸變過去
    skin: Skin,
    skin_from: Skin,
    skin_at: f32,
    studio: Option<Studio>,
    cast: HashMap<(String, View), Puppet>,
    queue: VecDeque<Popup>,
    popup: Option<Playing>,
    stage: Stage,
    log: VecDeque<Chat>,
    spots: Vec<Spot>,
    /// 滑鼠停在哪張卡上、從什麼時候開始
    over: (Option<String>, f32),
    squeeze: Spring,
    /// 面板至少多寬：不能比展開前滑鼠碰得到的範圍窄，否則會一開一關閃個不停
    floor: f32,
    line: Line,
    drops: Vec<Droplet>,
    /// 目前撐開說話的水滴
    talking: Option<String>,
    /// 已經彈過提示的提問
    asked: HashMap<String, Question>,
    /// 每個人最近說過的話，用來認出新的一段
    said: HashMap<String, String>,
    view: View,
    previous: View,
    /// 內容交叉淡入進度
    blend: f32,
    hover_since: Option<f32>,
    leave_since: Option<f32>,
    w: Spring,
    h: Spring,
    /// 0 = 完全收進螢幕上緣
    shown: Spring,
    scroll: Spring,
    fluid: Fluid,
    cursor: Option<Pos2>,
    /// 滑鼠上次在島上有動作的時間
    stirred: f32,
    clicked: bool,
    /// 按鍵是否按著、是不是這一刻才按下去
    down: bool,
    pressed: bool,
    /// 目前島體的圓角輪廓，立繪貼邊時用來裁切
    frame: Mask,
    actions: Vec<Action>,
    t: f32,
    dt: f32,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            snapshot: Snapshot::default(),
            recent: VecDeque::new(),
            library: Library::default(),
            hide_when_idle: false,
            busy_at: 0.0,
            theme: Theme::default(),
            mine: None,
            skin: Skin::default(),
            skin_from: Skin::default(),
            skin_at: f32::NEG_INFINITY,
            studio: None,
            cast: HashMap::new(),
            queue: VecDeque::new(),
            popup: None,
            stage: Stage::default(),
            log: VecDeque::new(),
            spots: Vec::new(),
            over: (None, 0.0),
            squeeze: Spring::new(1.0, 230.0, 0.9),
            floor: 0.0,
            line: Line::default(),
            drops: Vec::new(),
            talking: None,
            asked: HashMap::new(),
            said: HashMap::new(),
            view: View::Pill,
            previous: View::Pill,
            blend: 1.0,
            hover_since: None,
            leave_since: None,
            w: Spring::new(90.0, CLOSE.0, CLOSE.1),
            h: Spring::new(34.0, CLOSE.0, CLOSE.1),
            shown: Spring::new(0.0, 210.0, 0.8),
            scroll: Spring::new(0.0, 260.0, 1.0),
            fluid: Fluid::new(),
            cursor: None,
            stirred: f32::NEG_INFINITY,
            clicked: false,
            down: false,
            pressed: false,
            frame: Mask { rect: Rect::NOTHING, radius: 0.0 },
            actions: Vec::new(),
            t: 0.0,
            dt: 0.0,
        }
    }
}

/// 滑鼠目前的狀態（畫布座標）。
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub at: Option<Pos2>,
    pub clicked: bool,
    /// 按著不放
    pub down: bool,
    pub scroll: f32,
}

pub fn figure_of(who: &Persona) -> &'static Figure {
    roster::cast(&who.model, &who.driver, who.parent.is_some())
}

impl Island {
    // ---------- 資料進場 ----------

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        // 提問被回答後，對應的提示立刻收掉。
        let still: HashMap<String, Question> =
            snapshot.agents.iter().filter_map(|a| Some((a.who.id.clone(), a.question.clone()?))).collect();
        self.asked.retain(|id, q| still.get(id) == Some(q));
        let answered = |p: &Popup| matches!(p, Popup::Ask { who, question } if still.get(&who.id) != Some(question));
        self.queue.retain(|p| !answered(p));
        if self.popup.as_ref().is_some_and(|p| answered(&p.what)) {
            self.popup = None;
        }
        for agent in &snapshot.agents {
            if let Some(question) = &agent.question {
                if self.asked.insert(agent.who.id.clone(), question.clone()).as_ref() != Some(question) {
                    self.queue.push_back(Popup::Ask { who: agent.who.clone(), question: question.clone() });
                }
            }
        }
        self.hear(&snapshot.agents);
        self.recent.retain(|r| !snapshot.agents.iter().any(|a| a.who.id == r.who.id));
        self.stage.sync(&snapshot.agents, self.t);
        self.snapshot = snapshot;
    }

    /// 工作途中說了新的話就彈出來。隊友的話不彈，否則一整隊會彈個不停。
    fn hear(&mut self, agents: &[Agent]) {
        self.said.retain(|id, _| agents.iter().any(|a| a.who.id == *id));
        self.queue.retain(|p| !matches!(p, Popup::Say { who, .. } if !agents.iter().any(|a| a.who.id == who.id)));
        for agent in agents.iter().filter(|a| a.who.parent.is_none()) {
            let known = self.said.contains_key(&agent.who.id);
            let last = self.said.entry(agent.who.id.clone()).or_default();
            let Some(words) = agent.words.iter().find(|w| !w.thought).filter(|w| w.text != *last) else { continue };
            let text = words.text.clone();
            let growing = continues(last, &text);
            last.clone_from(&text);
            // 剛進場時已經說過的話不補報。
            if !known {
                continue;
            }
            let mine = |p: &Popup| matches!(p, Popup::Say { who, .. } if who.id == agent.who.id);
            if growing {
                // 話還沒說完：接著寫在同一則上，已經收掉的就不再彈。
                let showing = self.popup.as_mut().filter(|p| mine(&p.what)).map(|p| {
                    p.left = p.left.max(2.5);
                    &mut p.what
                });
                if let Some(Popup::Say { text: shown, .. }) = showing.or_else(|| self.queue.iter_mut().find(|p| mine(p))) {
                    *shown = text;
                }
                continue;
            }
            // 正在看面板就已經看得到；還在排隊的舊話也不必補演。
            self.queue.retain(|p| !mine(p));
            if self.view != View::Panel && agent.question.is_none() {
                self.queue.push_back(Popup::Say { who: agent.who.clone(), text });
            }
        }
    }

    pub fn push_event(&mut self, event: Event) {
        match event {
            Event::Finished { who, text, failed } => {
                self.recent.retain(|r| r.who.id != who.id);
                self.recent.push_front(Rested { who: who.clone(), at: self.t, failed });
                self.recent.truncate(RECENT_KEEP);
                let since = self.stage.find(&who.id).map_or(0, |a| a.agent.since);
                let took = (since > 0).then(|| elapsed(chrono::Utc::now().timestamp_millis() - since));
                self.stage.bow(&who.id, failed);
                self.queue.push_back(Popup::Done { who, text, failed, took });
            }
            Event::Talk { from, to, kind, text } => self.talk(from, to, kind, text),
        }
    }

    fn talk(&mut self, from: Persona, to: Persona, kind: TalkKind, text: String) {
        if let TalkKind::Report | TalkKind::Setback = kind {
            self.stage.bow(&from.id, kind == TalkKind::Setback);
        }
        let live = self.chat_on_panel(&from.id, &to.id);
        self.remember(&from, &to, kind, &text, live);
        if live {
            return;
        }
        // 同一位主導者一口氣派好幾個人（或好幾個人同時交件）：併成一幕團體場面。
        if let Some(crew) = crew_of(&from, &to, kind) {
            let member = || Member { who: if crew.1 { to.clone() } else { from.clone() }, text: text.clone(), failed: kind == TalkKind::Setback, at: 0.0 };
            if let Some(p) = self.popup.as_mut().filter(|p| p.what.crew() == Some(crew) && p.since < JOIN) {
                let alone = matches!(p.what, Popup::Talk { .. });
                p.what.enlist(member(), p.since);
                p.left = p.left.max(TALK_STAY);
                if alone {
                    self.previous = View::Popup;
                    self.blend = 0.0;
                }
                return;
            }
            if let Some(p) = self.queue.iter_mut().find(|p| p.crew() == Some(crew)) {
                p.enlist(member(), 0.0);
                return;
            }
        }
        // 一口氣來太多對話時，只演最近幾段，提示不能被擠到後面。
        while self.queue.iter().filter(|p| p.rank() == 0).count() >= 3 {
            let oldest = self.queue.iter().position(|p| p.rank() == 0).expect("剛數過至少有三段");
            self.queue.remove(oldest);
        }
        self.queue.push_back(Popup::Talk { from, to, kind, text, left: None });
    }

    pub fn set_theme(&mut self, theme: Theme) {
        (self.skin_from, self.skin_at) = (self.skin, self.t);
        self.stage.tint = theme.accent.map(Color32::from);
        self.theme = theme;
    }

    // ---------- 每幀 ----------

    /// 推進動畫。回傳這段時間產生的動作。
    pub fn step(&mut self, t: f32, dt: f32, pointer: Pointer) -> Vec<Action> {
        self.t = t;
        self.dt = dt;
        let rect = self.rect();
        let inside = pointer.at.is_some_and(|p| self.hull().expand2(Vec2::new(4.0, 3.0)).contains(p));
        let cursor = pointer.at.filter(|_| inside);
        if cursor != self.cursor || inside && (pointer.down || pointer.scroll != 0.0) {
            self.stirred = t;
        }
        self.cursor = cursor;
        self.clicked = pointer.clicked && inside;
        self.pressed = pointer.down && !self.down;
        self.down = pointer.down;
        self.skin = Skin::lerp(&self.skin_from, &Skin::of(&self.theme), smoothstep(0.0, 0.35, t - self.skin_at));
        self.step_studio(inside);
        // 調主題時提示先等著，不把畫面搶走。
        if self.studio.is_none() {
            self.step_popup(inside);
        }
        self.step_view(inside);
        if self.view == View::Panel && inside {
            self.scroll.target -= pointer.scroll;
        }

        let speaking = self.speaking();
        self.stage.step(t, dt, &speaking);
        self.step_panel();
        self.step_pill();
        let size = match self.view {
            View::Pill => self.pill_size(),
            View::Panel => self.panel_size(true),
            View::Popup => self.popup_size(),
            View::Studio => studio::STUDIO,
        };
        (self.w.target, self.h.target) = (size.x, size.y);
        if self.view != View::Pill || !self.stage.actors.is_empty() {
            self.busy_at = t;
        }
        // 有剛做完的成果才值得多留幾秒，否則直接收起來。
        let stay = if self.recent.is_empty() { 0.0 } else { IDLE_STAY };
        let hidden = !self.snapshot.online && self.popup.is_none() && self.studio.is_none() || self.hide_when_idle && t - self.busy_at > stay;
        self.shown.target = if hidden { 0.0 } else { 1.0 };
        for s in [&mut self.w, &mut self.h, &mut self.shown, &mut self.scroll] {
            s.step(dt);
        }
        self.blend = approach(self.blend, 1.0, 9.0, dt).min(1.0);
        if self.blend > 0.995 {
            self.blend = 1.0;
        }
        let tint = self.leading_color();
        self.fluid.set_tint([tint.r() as f32 / 255.0, tint.g() as f32 / 255.0, tint.b() as f32 / 255.0]);
        self.fluid.set_cursor(self.cursor.map(|p| (p.x - rect.left(), p.y - rect.top())));
        self.fluid.advance(t as f64, dt);
        std::mem::take(&mut self.actions)
    }

    fn step_popup(&mut self, inside: bool) {
        // 更重要的提示可以插隊到對話小劇場前面。
        let waiting = self.queue.iter().map(Popup::rank).max();
        let now = self.popup.as_ref().map(|p| p.what.rank());
        let crowded = !self.queue.is_empty();
        // 剛演完的是哪兩個人、誰站左邊
        let mut scene = None;
        if let Some(p) = &mut self.popup {
            p.since += self.dt;
            if !(inside && self.view == View::Popup) {
                p.left -= self.dt * if crowded { p.what.stay(false) / p.what.stay(true) } else { 1.0 };
            } else {
                // 移開後至少再留一下，不會手一抖就消失。
                p.left = p.left.max(1.2);
            }
            if p.left <= 0.0 || (p.what.rank() == 0 && waiting > now) {
                if let Some(Playing { what: Popup::Talk { from, to, kind, left, .. }, .. }) = self.popup.take() {
                    let answer = matches!(kind, TalkKind::Report | TalkKind::Setback) || from.parent.as_ref() == Some(&to.id);
                    let first = left.unwrap_or(if answer { to.id.clone() } else { from.id.clone() });
                    scene = Some(([from.id, to.id], first));
                }
            }
        }
        // 正在看面板時不打斷，等滑鼠離開再演；需要回覆的例外。
        let reading = self.view == View::Panel;
        if self.popup.is_none() && waiting.is_some_and(|rank| !reading || rank == 2) {
            let next = (0..self.queue.len()).max_by_key(|&i| (self.queue[i].rank(), std::cmp::Reverse(i))).expect("佇列不是空的");
            let mut popup = self.queue.remove(next).expect("索引剛算出來");
            match &popup {
                Popup::Done { failed, .. } => self.actions.push(Action::Chime(if *failed { Tone::Fail } else { Tone::Done })),
                Popup::Ask { .. } => self.actions.push(Action::Chime(Tone::Ask)),
                Popup::Say { .. } | Popup::Talk { .. } | Popup::Squad { .. } => {}
            }
            // 同兩個人接著聊：留在台上，只換台詞。
            let mut going_on = false;
            if let (Popup::Talk { from, to, kind: TalkKind::Message, left, .. }, Some((pair, first))) = (&mut popup, scene) {
                if pair.contains(&from.id) && pair.contains(&to.id) {
                    *left = Some(first);
                    going_on = true;
                }
            }
            if !going_on {
                self.cast.retain(|(_, view), _| *view != View::Popup);
            }
            self.popup = Some(Playing { left: popup.stay(false), what: popup, since: 0.0 });
            if self.view == View::Popup && !going_on {
                // 接連兩則提示：同一形狀內換內容。
                self.previous = View::Popup;
                self.blend = 0.0;
            }
        }
    }

    fn step_view(&mut self, inside: bool) {
        let mut next = self.view;
        if self.studio.is_some() {
            next = View::Studio;
            self.hover_since = None;
        } else if self.popup.is_some() {
            next = View::Popup;
            self.hover_since = None;
        } else if inside {
            self.leave_since = None;
            let since = *self.hover_since.get_or_insert(self.t);
            // 提示剛結束、滑鼠還在原地時也一樣要停一下才展開。
            if self.t - since >= HOVER_DELAY {
                next = View::Panel;
            } else if matches!(self.view, View::Popup | View::Studio) {
                next = View::Pill;
            }
        } else {
            self.hover_since = None;
            if self.view == View::Panel {
                let since = *self.leave_since.get_or_insert(self.t);
                if self.t - since >= LEAVE_DELAY {
                    next = View::Pill;
                }
            } else {
                next = View::Pill;
            }
        }
        if next != self.view {
            self.floor = if next == View::Panel { self.hull().width().max(self.rect().width()) } else { 0.0 };
            self.previous = self.view;
            self.view = next;
            self.blend = 0.0;
            self.leave_since = None;
            if next == View::Pill {
                self.w.tune(CLOSE.0, CLOSE.1);
                self.h.tune(CLOSE.0, CLOSE.1);
            } else {
                self.w.tune(OPEN_W.0, OPEN_W.1);
                self.h.tune(OPEN_H.0, OPEN_H.1);
                self.scroll.snap(0.0);
            }
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// 島體目前的範圍（畫布座標）。
    pub fn rect(&self) -> Rect {
        let (w, h) = (self.w.pos.max(40.0), self.h.pos.max(10.0));
        let y = (self.shown.pos.min(1.0) - 1.0) * (h + 14.0);
        Rect::from_min_size(Pos2::new((CANVAS.x - w) / 2.0, y), Vec2::new(w, h))
    }

    /// 畫面現在需要更新得多勤。
    pub fn pace(&self) -> Pace {
        let turning = self.blend < 1.0
            || [&self.w, &self.h, &self.scroll].iter().any(|s| !s.settled(100.0))
            || ![&self.shown, &self.squeeze].iter().all(|s| s.settled(1.0))
            || self.t - self.skin_at < 0.5
            || self.t - self.stirred < STIR
            || self.fluid.animating()
            || self.stage.moving(self.t);
        let playing = self.popup.as_ref().is_some_and(|p| p.since < SETTLE || matches!(p.what, Popup::Squad { .. }));
        match self.view {
            _ if self.concealed() => Pace::Gone,
            _ if turning || playing || self.chatting() => Pace::Full,
            View::Pill if self.drops_moving() || self.t - self.line.at < 0.6 => Pace::Full,
            View::Pill if self.stage.actors.is_empty() => Pace::Doze,
            View::Pill => Pace::Work,
            _ => Pace::Calm,
        }
    }

    pub fn concealed(&self) -> bool {
        self.shown.target == 0.0 && self.shown.settled(1.0)
    }

    fn leading_color(&mut self) -> Color32 {
        let who = match self.popup.as_ref().map(|p| &p.what) {
            Some(Popup::Ask { .. }) => return theme::YELLOW,
            Some(Popup::Done { failed: true, .. }) => return theme::RED,
            Some(Popup::Done { who, .. } | Popup::Say { who, .. }) => who.clone(),
            Some(Popup::Talk { from, .. }) => from.clone(),
            Some(Popup::Squad { lead, .. }) => lead.clone(),
            None if self.snapshot.agents.iter().any(|a| a.status == Status::Asking) => return theme::YELLOW,
            None => match self.snapshot.agents.first() {
                Some(a) => a.who.clone(),
                None => return Color32::from_rgb(110, 116, 140),
            },
        };
        self.stage.look(&who).accent
    }

    /// 讓某個場景裡的演員推進動作，再交給 `draw` 畫。
    fn act(&mut self, who: &Persona, view: View, mood: Mood, face: Pos2, draw: impl FnOnce(&mut Puppet, &mut Library)) {
        let look = self.stage.look(who);
        self.perform(&who.id, look, view, mood, face, draw);
    }

    fn perform(&mut self, id: &str, look: Look, view: View, mood: Mood, face: Pos2, draw: impl FnOnce(&mut Puppet, &mut Library)) {
        let puppet = self.cast.entry((id.to_owned(), view)).or_insert_with(|| Puppet::new(look.figure, look.variant, look.accent, seed(id)));
        (puppet.figure, puppet.variant, puppet.accent) = (look.figure, look.variant, look.accent);
        let gaze = self.cursor.filter(|_| view != View::Pill).map(|c| c - face);
        puppet.step(self.t, self.dt, mood, face.x, gaze);
        draw(puppet, &mut self.library);
    }

    fn open(&mut self, who: &Persona) {
        self.actions.push(Action::Open(who.clone()));
        self.clicked = false;
        self.popup = None;
    }

    // ---------- 繪製 ----------

    pub fn paint(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        let feather = 1.0 / ctx.pixels_per_point();
        let rect = self.rect();
        if self.concealed() {
            return;
        }
        let open = smoothstep(40.0, 120.0, rect.height());
        let radius = (rect.height() * 0.5).min(17.0 + 11.0 * open);
        let (flare, flare_h) = (6.0 + 8.0 * open, 8.0 + 6.0 * open);
        self.frame = Mask { rect: rect.shrink2(Vec2::new(0.6, 0.6)), radius };
        let painter = ui.painter();
        self.paint_drop_bodies(painter, feather);
        shape::shadow(painter, rect, flare, flare_h, radius, 0.55 + 0.45 * open);
        // 深色底 + 代表色淡彩與游標光暈（岛仔的 Fluid）。
        let alarm = matches!(self.popup, Some(Playing { what: Popup::Ask { .. }, .. })) || self.snapshot.agents.iter().any(|a| a.status == Status::Asking);
        let pulse = if alarm { 0.5 + 0.5 * (self.t * 4.0).sin() } else { 0.0 };
        let glow = self.fluid.tint_color(0.0);
        let skin = self.skin;
        let shade = |x: f32, y: f32| {
            let over = self.fluid.compose(x - rect.left(), y - rect.top(), rect.width(), rect.height(), open);
            let v = ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            let base = mix(skin.base, skin.raised, v * open);
            // 淺色主題不疊深色玻璃，否則整片發灰。
            let tinted = if skin.light() { base } else { mix(base, Color32::from_rgb(over.r(), over.g(), over.b()), 0.30 * open) };
            mix(tinted, glow, v * v * (0.10 * open + 0.16 * pulse))
        };
        // 只有展開的深色島有左右不同的光。
        let across = open > 0.0 && !skin.light();
        let place = [rect.left(), rect.top(), rect.right(), rect.bottom(), feather, pulse].map(f32::to_bits);
        let light = self.fluid.state().map(f32::to_bits);
        let key = ("glass", place, light, skin.base, skin.raised);
        let mesh = memo(&ctx, key, || std::sync::Arc::new(shape::shade_mesh(rect, shape::sections(rect, flare, flare_h, radius), feather, across, &shade)));
        painter.add(egui::Shape::Mesh(mesh));

        // 內容固定以目標尺寸排版、置中，島體變形時像從後面露出來。
        let clip = Rect::from_min_max(Pos2::new(rect.left() + 1.0, rect.top()), rect.max - Vec2::new(1.0, 1.0));
        let (old, new) = (1.0 - smoothstep(0.0, 0.4, self.blend), smoothstep(0.25, 0.95, self.blend));
        if self.previous != self.view && old > 0.01 {
            self.paint_view(ui, self.previous, rect, clip, old, false);
        }
        self.paint_view(ui, self.view, rect, clip, new, true);
        self.paint_drops(ui);
        self.cast_cleanup();
    }

    fn paint_view(&mut self, ui: &egui::Ui, view: View, rect: Rect, clip: Rect, opacity: f32, live: bool) {
        let size = match view {
            View::Pill => self.pill_size(),
            View::Panel => self.panel_size(false),
            View::Popup => self.popup_size(),
            View::Studio => studio::STUDIO,
        };
        let origin = Pos2::new(rect.center().x - size.x / 2.0, rect.top());
        let mut card = Card::new(ui, origin, clip, self.skin).faded(opacity);
        card.live = live && opacity > 0.6;
        match view {
            View::Pill => self.paint_pill(&card),
            View::Panel => self.paint_panel(&card),
            View::Popup => self.paint_popup(&card),
            View::Studio => self.paint_studio(&card),
        }
    }

    fn cast_cleanup(&mut self) {
        if self.cast.len() > 40 {
            let present: Vec<String> = self.snapshot.agents.iter().map(|a| a.who.id.clone()).collect();
            self.cast.retain(|(id, _), _| present.contains(id));
        }
    }

    fn hovered(&self, c: &Card, x: f32, y: f32, w: f32, h: f32) -> bool {
        c.live && self.cursor.is_some_and(|p| c.rect(x, y, w, h).contains(p))
    }
}

/// `now` 是不是 `before` 還沒說完的同一段話。
fn continues(before: &str, now: &str) -> bool {
    let same = before.chars().zip(now.chars()).take_while(|(a, b)| a == b).count();
    !before.is_empty() && same * 2 >= before.chars().count()
}

fn seed(id: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    h.finish() >> 8
}

#[cfg(test)]
mod tests;
