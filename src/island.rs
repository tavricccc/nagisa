//! 島本體：決定現在該長什麼樣子（膠囊、面板、提示、對話小劇場），並用彈簧在形狀之間變形。

use crate::chara::puppet::{Library, Mood, Puppet, Stand};
use crate::chara::roster::{self, Figure};
use crate::mask::Mask;
use crate::model::*;
use crate::upstream::anim::{approach, smoothstep, Spring};
use crate::upstream::fluid::Fluid;
use crate::upstream::paint::{mix, Card};
use crate::upstream::{shape, theme};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

mod views;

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
const TALK_STAY: f32 = 4.6;
const RECENT_KEEP: usize = 3;

pub enum Popup {
    Done { who: Persona, text: String, failed: bool },
    Ask { who: Persona, question: Question },
    Talk { from: Persona, to: Persona, kind: TalkKind, text: String },
}

impl Popup {
    fn stay(&self, crowded: bool) -> f32 {
        match self {
            Popup::Done { .. } => DONE_STAY,
            Popup::Ask { .. } => ASK_STAY,
            Popup::Talk { .. } if crowded => 2.9,
            Popup::Talk { .. } => TALK_STAY,
        }
    }

    /// 越大越先出現。
    fn rank(&self) -> u8 {
        match self {
            Popup::Ask { .. } => 2,
            Popup::Done { .. } => 1,
            Popup::Talk { .. } => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Pill,
    Panel,
    Popup,
}

/// 使用者在島上做的事，由外殼執行。
#[derive(Debug, PartialEq)]
pub enum Action {
    Open(String),
    Chime(Tone),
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
}

pub struct Island {
    pub snapshot: Snapshot,
    pub recent: VecDeque<Rested>,
    pub library: Library,
    /// 沒有人工作時整座島收起來
    pub hide_when_idle: bool,
    cast: HashMap<(String, View), Puppet>,
    queue: VecDeque<Popup>,
    popup: Option<(Popup, f32)>,
    /// 已經彈過提示的提問
    asked: HashMap<String, Question>,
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
    clicked: bool,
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
            cast: HashMap::new(),
            queue: VecDeque::new(),
            popup: None,
            asked: HashMap::new(),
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
            clicked: false,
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
        if self.popup.as_ref().is_some_and(|(p, _)| answered(p)) {
            self.popup = None;
        }
        for agent in &snapshot.agents {
            if let Some(question) = &agent.question {
                if self.asked.insert(agent.who.id.clone(), question.clone()).as_ref() != Some(question) {
                    self.queue.push_back(Popup::Ask { who: agent.who.clone(), question: question.clone() });
                }
            }
        }
        self.recent.retain(|r| !snapshot.agents.iter().any(|a| a.who.id == r.who.id));
        self.snapshot = snapshot;
    }

    pub fn push_event(&mut self, event: Event) {
        match event {
            Event::Finished { who, text, failed } => {
                self.recent.retain(|r| r.who.id != who.id);
                self.recent.push_front(Rested { who: who.clone(), at: self.t });
                self.recent.truncate(RECENT_KEEP);
                self.queue.push_back(Popup::Done { who, text, failed });
            }
            Event::Talk { from, to, kind, text } => {
                // 一口氣來太多對話時，只演最近幾段，提示不能被擠到後面。
                while self.queue.iter().filter(|p| p.rank() == 0).count() >= 3 {
                    let oldest = self.queue.iter().position(|p| p.rank() == 0).expect("剛數過至少有三段");
                    self.queue.remove(oldest);
                }
                self.queue.push_back(Popup::Talk { from, to, kind, text });
            }
        }
    }

    // ---------- 每幀 ----------

    /// 推進動畫。回傳這段時間產生的動作。
    pub fn step(&mut self, t: f32, dt: f32, pointer: Pointer) -> Vec<Action> {
        self.t = t;
        self.dt = dt;
        let rect = self.rect();
        let inside = pointer.at.is_some_and(|p| rect.expand2(Vec2::new(4.0, 3.0)).contains(p));
        self.cursor = pointer.at.filter(|_| inside);
        self.clicked = pointer.clicked && inside;
        self.step_popup(inside);
        self.step_view(inside);
        if self.view == View::Panel && inside {
            self.scroll.target -= pointer.scroll;
        }

        let size = match self.view {
            View::Pill => self.pill_size(),
            View::Panel => self.panel_size(),
            View::Popup => self.popup_size(),
        };
        (self.w.target, self.h.target) = (size.x, size.y);
        let hidden = !self.snapshot.online && self.popup.is_none() || self.hide_when_idle && self.view == View::Pill && self.snapshot.agents.is_empty();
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
        let now = self.popup.as_ref().map(|(p, _)| p.rank());
        let crowded = !self.queue.is_empty();
        if let Some((popup, left)) = &mut self.popup {
            if !(inside && self.view == View::Popup) {
                *left -= self.dt * if crowded { popup.stay(false) / popup.stay(true) } else { 1.0 };
            } else {
                // 移開後至少再留一下，不會手一抖就消失。
                *left = left.max(1.2);
            }
            if *left <= 0.0 || (popup.rank() == 0 && waiting > now) {
                self.popup = None;
            }
        }
        // 正在看面板時不打斷，等滑鼠離開再演；需要回覆的例外。
        let reading = self.view == View::Panel;
        if self.popup.is_none() && waiting.is_some_and(|rank| !reading || rank == 2) {
            let next = (0..self.queue.len()).max_by_key(|&i| (self.queue[i].rank(), std::cmp::Reverse(i))).expect("佇列不是空的");
            let popup = self.queue.remove(next).expect("索引剛算出來");
            match &popup {
                Popup::Done { failed, .. } => self.actions.push(Action::Chime(if *failed { Tone::Fail } else { Tone::Done })),
                Popup::Ask { .. } => self.actions.push(Action::Chime(Tone::Ask)),
                Popup::Talk { .. } => {}
            }
            let stay = popup.stay(false);
            self.cast.retain(|(_, view), _| *view != View::Popup);
            self.popup = Some((popup, stay));
            if self.view == View::Popup {
                // 接連兩則提示：同一形狀內換內容。
                self.previous = View::Popup;
                self.blend = 0.0;
            }
        }
    }

    fn step_view(&mut self, inside: bool) {
        let mut next = self.view;
        if self.popup.is_some() {
            next = View::Popup;
            self.hover_since = None;
        } else if inside {
            self.leave_since = None;
            let since = *self.hover_since.get_or_insert(self.t);
            // 提示剛結束、滑鼠還在原地時也一樣要停一下才展開。
            if self.t - since >= HOVER_DELAY {
                next = View::Panel;
            } else if self.view == View::Popup {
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

    /// 還需要連續更新畫面嗎？
    pub fn lively(&self) -> bool {
        self.view != View::Pill
            || self.blend < 1.0
            || [&self.w, &self.h].iter().any(|s| !s.settled(100.0))
            || !self.shown.settled(1.0)
            || self.fluid.animating()
            || self.cursor.is_some()
    }

    pub fn idle(&self) -> bool {
        self.snapshot.agents.is_empty()
    }

    pub fn concealed(&self) -> bool {
        self.shown.target == 0.0 && self.shown.settled(1.0)
    }

    fn leading_color(&self) -> Color32 {
        match &self.popup {
            Some((Popup::Ask { .. }, _)) => theme::YELLOW,
            Some((Popup::Done { failed: true, .. }, _)) => theme::RED,
            Some((Popup::Done { who, .. }, _)) => figure_of(who).theme,
            Some((Popup::Talk { from, .. }, _)) => figure_of(from).theme,
            None if self.snapshot.agents.iter().any(|a| a.status == Status::Asking) => theme::YELLOW,
            None => self.snapshot.agents.first().map_or(Color32::from_rgb(110, 116, 140), |a| figure_of(&a.who).theme),
        }
    }

    /// 取得某個場景裡的演員，推進動作後交給 `draw` 畫。
    fn puppet(&mut self, who: &Persona, view: View, mood: Mood, face: Pos2, draw: impl FnOnce(&mut Puppet, &mut Library)) {
        let figure = figure_of(who);
        self.act(&who.id, figure, view, mood, face, draw);
    }

    fn act(&mut self, id: &str, figure: &'static Figure, view: View, mood: Mood, face: Pos2, draw: impl FnOnce(&mut Puppet, &mut Library)) {
        let puppet = self.cast.entry((id.to_owned(), view)).or_insert_with(|| Puppet::new(figure, seed(id)));
        puppet.figure = figure;
        let look = self.cursor.filter(|_| view != View::Pill).map(|c| c - face);
        puppet.step(self.t, self.dt, mood, face.x, look);
        draw(puppet, &mut self.library);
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
        shape::shadow(painter, rect, flare, flare_h, radius, 0.55 + 0.45 * open);
        // 深色底 + 代表色淡彩與游標光暈（岛仔的 Fluid）。
        let alarm = matches!(self.popup, Some((Popup::Ask { .. }, _))) || self.snapshot.agents.iter().any(|a| a.status == Status::Asking);
        let pulse = if alarm { 0.5 + 0.5 * (self.t * 4.0).sin() } else { 0.0 };
        let glow = self.fluid.tint_color(0.0);
        let shade = |x: f32, y: f32| {
            let over = self.fluid.compose(x - rect.left(), y - rect.top(), rect.width(), rect.height(), open);
            let v = ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            let base = mix(Color32::from_rgb(9, 9, 12), Color32::from_rgb(19, 19, 25), v * open);
            let tinted = mix(base, Color32::from_rgb(over.r(), over.g(), over.b()), 0.34 * open);
            mix(tinted, glow, v * v * (0.10 * open + 0.16 * pulse))
        };
        let mesh = shape::shade_mesh(rect, shape::sections(rect, flare, flare_h, radius), feather, &shade);
        painter.add(egui::Shape::mesh(mesh));

        // 內容固定以目標尺寸排版、置中，島體變形時像從後面露出來。
        let clip = Rect::from_min_max(Pos2::new(rect.left() + 1.0, rect.top()), rect.max - Vec2::new(1.0, 1.0));
        let (old, new) = (1.0 - smoothstep(0.0, 0.4, self.blend), smoothstep(0.25, 0.95, self.blend));
        if self.previous != self.view && old > 0.01 {
            self.paint_view(ui, self.previous, rect, clip, old, false);
        }
        self.paint_view(ui, self.view, rect, clip, new, true);
        self.cast_cleanup();
    }

    fn paint_view(&mut self, ui: &egui::Ui, view: View, rect: Rect, clip: Rect, opacity: f32, live: bool) {
        let size = match view {
            View::Pill => self.pill_size(),
            View::Panel => self.panel_size(),
            View::Popup => self.popup_size(),
        };
        let origin = Pos2::new(rect.center().x - size.x / 2.0, rect.top());
        let mut card = Card::new(ui, origin, clip).faded(opacity);
        card.live = live && opacity > 0.6;
        match view {
            View::Pill => self.paint_pill(&card),
            View::Panel => self.paint_panel(&card),
            View::Popup => self.paint_popup(&card),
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

fn seed(id: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    h.finish() >> 8
}

#[cfg(test)]
mod tests;
