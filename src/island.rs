//! 島本體：決定現在該長什麼樣子（膠囊、面板、調主題），並用彈簧在形狀之間變形。

use crate::chara::puppet::{Library, Mood, Puppet, Stand};
use crate::chara::roster::{self, Figure};
use crate::mask::Mask;
use crate::model::*;
use crate::skin::{Skin, Theme};
use crate::upstream::anim::{approach, smoothstep, Spring};
use crate::upstream::fluid::Fluid;
use crate::upstream::paint::{mix, Card};
use crate::upstream::shape;
#[cfg(test)]
use crate::upstream::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

mod body;
mod panel;
mod peek;
mod pill;
mod player;
mod relay;
mod stage;
mod status;
mod studio;
mod words;

use body::{Body, Side};
use panel::Spot;
use peek::{Note, Peek};
use player::Player;
use relay::{Act, Chat};
use stage::{Actor, Exit, Look, Stage};
use status::{Signal, State};
use studio::Studio;
use words::{elapsed, model_name, type_out};

/// 視窗畫布（邏輯點）。島永遠在頂端置中，其餘部分透明且滑鼠可穿透。
pub const CANVAS: Vec2 = Vec2::new(960.0, 366.0);

// 展開有一點回彈，收起乾淨俐落（沿用岛仔的手感）。
const OPEN_W: (f32, f32) = (330.0, 0.70);
const OPEN_H: (f32, f32) = (290.0, 0.74);
const CLOSE: (f32, f32) = (620.0, 1.0);
const HOVER_DELAY: f32 = 0.09;
const LEAVE_DELAY: f32 = 0.22;
/// 滑鼠停下這麼久之後，展開的畫面才放慢
const STIR: f32 = 0.7;
/// 有人做完之後，膠囊再留幾秒才收起來
const IDLE_STAY: f32 = 5.0;
/// 全螢幕時，做完或失敗的人露面幾秒
const URGENT_STAY: f32 = 6.0;
const RECENT_KEEP: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Pill,
    Panel,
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
    /// 播放、暫停、換歌或跳到別處
    Music(Control),
    /// 主題換了，要存起來
    Restyle { theme: Theme, mine: Option<Theme> },
    /// 想看有哪些字型，由外殼呼叫 `show_fonts`
    ListFonts,
    /// 換字型；`None` 是預設的
    Font(Option<String>),
}

/// 越後面越要緊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tone {
    Done,
    Fail,
    Ask,
}

/// 剛收工的人，面板上再陪一會兒。
pub struct Rested {
    pub who: Persona,
    pub at: f32,
    pub failed: bool,
    /// 最後說的話
    pub text: String,
    /// 面板上攤開看細節的程度
    open: Spring,
}

pub struct Island {
    pub snapshot: Snapshot,
    pub recent: VecDeque<Rested>,
    pub library: Library,
    /// 沒有人工作時整座島收起來
    pub hide_when_idle: bool,
    /// 螢幕上有全螢幕程式：整座島收起來，只有要緊的事才露面
    pub covered: bool,
    /// 上次還有事情可看的時間
    busy_at: f32,
    theme: Theme,
    /// 使用者自己調過的主題
    pub mine: Option<Theme>,
    /// 自選字型的名稱
    pub font: Option<String>,
    /// 可以挑的字型
    fonts: Vec<String>,
    /// 目前畫面上的配色；換主題時從 `skin_from` 漸變過去
    skin: Skin,
    skin_from: Skin,
    skin_at: f32,
    studio: Option<Studio>,
    cast: HashMap<(String, View), Puppet>,
    stage: Stage,
    log: VecDeque<Chat>,
    spots: Vec<Spot>,
    /// 滑鼠停在哪張卡上、從什麼時候開始
    over: (Option<String>, f32),
    squeeze: Spring,
    /// 面板至少多寬：不能比展開前滑鼠碰得到的範圍窄，否則會一開一關閃個不停
    floor: f32,
    peek: Peek,
    player: Player,
    /// 膠囊上正在演的一幕
    act: Option<Act>,
    /// 頭像疊到哪裡為止、還有幾個人放不下
    stack_end: f32,
    more: usize,
    pill_w: Spring,
    /// 已經提醒過的提問
    asked: HashMap<String, Question>,
    view: View,
    previous: View,
    /// 內容交叉淡入進度
    blend: f32,
    hover_since: Option<f32>,
    leave_since: Option<f32>,
    /// 音樂與 AI 各一塊
    bodies: [Body; 2],
    /// 從哪一塊展開的
    opener: Side,
    /// 展開時只看打開的那一邊；沒有人在工作時才什麼都看得到
    only: Option<Side>,
    /// 0 = 完全收進螢幕上緣
    shown: Spring,
    scroll: Spring,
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
            covered: false,
            busy_at: 0.0,
            theme: Theme::default(),
            mine: None,
            font: None,
            fonts: Vec::new(),
            skin: Skin::default(),
            skin_from: Skin::default(),
            skin_at: f32::NEG_INFINITY,
            studio: None,
            cast: HashMap::new(),
            stage: Stage::default(),
            log: VecDeque::new(),
            spots: Vec::new(),
            over: (None, 0.0),
            squeeze: Spring::new(1.0, 230.0, 0.9),
            floor: 0.0,
            peek: Peek::default(),
            player: Player::default(),
            act: None,
            stack_end: 0.0,
            more: 0,
            pill_w: Spring::new(90.0, CLOSE.0, CLOSE.1),
            asked: HashMap::new(),
            view: View::Pill,
            previous: View::Pill,
            blend: 1.0,
            hover_since: None,
            leave_since: None,
            bodies: [Body::new(false), Body::new(true)],
            opener: Side::Crew,
            only: None,
            shown: Spring::new(0.0, 210.0, 0.8),
            scroll: Spring::new(0.0, 260.0, 1.0),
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
        let still: HashMap<String, Question> =
            snapshot.agents.iter().filter_map(|a| Some((a.who.id.clone(), a.question.clone()?))).collect();
        if still.iter().any(|(id, q)| self.asked.get(id) != Some(q)) {
            self.chime(Tone::Ask);
        }
        self.asked = still;
        self.compare(&snapshot);
        self.recent.retain(|r| !snapshot.agents.iter().any(|a| a.who.id == r.who.id));
        self.stage.sync(&snapshot.agents, self.t);
        self.snapshot = snapshot;
    }

    /// 跟上一份比，看誰開始工作、要問你，或說了話。思考、讀寫檔案與換步驟不算。
    fn compare(&mut self, new: &Snapshot) {
        // 剛連上時大家都是「新的」，不必一個一個報
        let first = !self.snapshot.online;
        let old: HashMap<String, (Status, Option<String>)> = self.snapshot.agents.iter().map(|a| (a.who.id.clone(), (a.status.clone(), a.words.first().cloned()))).collect();
        for a in &new.agents {
            let old = old.get(&a.who.id);
            let was = old.map(|o| &o.0);
            let said = old.and_then(|o| a.words.first().filter(|w| !w.is_empty() && o.1.as_ref() != Some(w)));
            if a.status == Status::Asking {
                if was != Some(&Status::Asking) {
                    self.announce(Note::new(&a.who, State::Asking, a.question.as_ref().map_or("", |q| &q.text)));
                }
            } else if let Some(words) = said {
                self.announce(Note::new(&a.who, State::Busy, words));
            } else if !first && (was == Some(&Status::Asking) || was.is_none() && a.who.parent.is_none()) {
                // 隊友開工由派工那一幕呈現
                self.announce(Note::new(&a.who, State::Busy, ""));
            }
        }
    }

    pub fn push_event(&mut self, event: Event) {
        match event {
            Event::Finished { who, text, failed } => {
                self.chime(if failed { Tone::Fail } else { Tone::Done });
                self.stage.invite(&who, self.t);
                self.stage.bow(&who.id, failed, &text, failed);
                if who.parent.is_none() {
                    self.announce(Note::new(&who, State::ended(failed), &text));
                }
                self.recent.retain(|r| r.who.id != who.id);
                self.recent.push_front(Rested { who, at: self.t, failed, text, open: Spring::new(0.0, 230.0, 0.86) });
                self.recent.truncate(RECENT_KEEP);
            }
            Event::Talk { from, to, kind, text } => self.talk(from, to, kind, text),
        }
    }

    /// 同時有好幾件事時只響最要緊的一聲。
    fn chime(&mut self, tone: Tone) {
        let waiting = self.actions.iter_mut().find_map(|a| if let Action::Chime(t) = a { Some(t) } else { None });
        match waiting {
            Some(t) => *t = tone.max(*t),
            None => self.actions.push(Action::Chime(tone)),
        }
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
        let touched = pointer.at.and_then(|p| self.touched(p));
        let inside = touched.is_some();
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
        self.step_view(inside || self.player.held(), touched);
        // 還沒展開好就點下去：直接播放或暫停，不必等按鈕出來。
        let early = match self.view {
            View::Pill => touched,
            View::Panel if self.blend < 0.6 => Some(self.opener),
            _ => None,
        };
        if self.clicked && early == Some(Side::Music) {
            self.toggle_music();
        } else if self.clicked && early == Some(Side::Crew) && self.peek.k() > 0.5 {
            // 點正在說話的人，直接到她的對話
            if let Some(who) = self.peek.note.as_ref().map(|n| n.who.clone()) {
                self.open(&who);
            }
        }
        if inside && (self.view == View::Panel || self.listing()) {
            self.scroll.target -= pointer.scroll;
        }

        let speaking = self.speaking();
        self.stage.step(t, dt, &speaking);
        // 展開著時順序不動，正要點的卡片才不會跑掉。
        self.stage.sort(self.view == View::Pill && self.blend > 0.5);
        self.step_panel();
        self.step_player();
        self.step_peek();
        self.step_pill();
        self.step_bodies();
        let music = self.player.showing(t) || self.view == View::Panel && self.player.ready();
        if self.view != View::Pill || !self.stage.actors.is_empty() || music || self.peek.on() {
            self.busy_at = t;
        }
        // 有剛做完的成果才值得多留幾秒，否則直接收起來。
        let stay = if self.recent.is_empty() { 0.0 } else { IDLE_STAY };
        let hidden = !self.snapshot.online && self.studio.is_none() && !music || self.hide_when_idle && t - self.busy_at > stay || self.veiled();
        self.shown.target = if hidden { 0.0 } else { 1.0 };
        for s in [&mut self.shown, &mut self.scroll] {
            s.step(dt);
        }
        self.blend = approach(self.blend, 1.0, 9.0, dt).min(1.0);
        if self.blend > 0.995 {
            self.blend = 1.0;
        }
        std::mem::take(&mut self.actions)
    }

    fn step_view(&mut self, inside: bool, touched: Option<Side>) {
        let mut next = self.view;
        if self.studio.is_some() {
            next = View::Studio;
            self.hover_since = None;
        } else if inside {
            self.leave_since = None;
            let since = *self.hover_since.get_or_insert(self.t);
            if self.t - since >= HOVER_DELAY {
                next = View::Panel;
            } else if self.view == View::Studio {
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
            // 掃過去不算，面板完全打開過才當作看到了。
            if self.view == View::Panel && self.blend >= 1.0 && self.only != Some(Side::Music) {
                self.stage.seen();
            }
            self.floor = if next == View::Panel { self.span() } else { 0.0 };
            if self.view == View::Pill {
                self.opener = touched.unwrap_or_else(|| self.front());
                let idle = self.stage.actors.is_empty() && self.recent.is_empty();
                self.only = (self.opener == Side::Music || !idle).then_some(self.opener);
                self.player.enter(self.only != Some(Side::Crew));
            }
            self.previous = self.view;
            self.view = next;
            self.blend = 0.0;
            self.leave_since = None;
            if next == View::Pill {
                self.tune(CLOSE, CLOSE);
            } else {
                self.tune(OPEN_W, OPEN_H);
                self.scroll.snap(0.0);
            }
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// 主要那一塊目前的範圍（畫布座標）。
    pub fn rect(&self) -> Rect {
        self.body_rect(self.front())
    }

    /// 畫面現在需要更新得多勤。
    pub fn pace(&self) -> Pace {
        let turning = self.blend < 1.0
            || !self.scroll.settled(100.0)
            || self.bodies.iter().any(|b| !b.settled())
            || ![&self.shown, &self.squeeze].iter().all(|s| s.settled(1.0))
            || self.t - self.skin_at < 0.5
            || self.t - self.stirred < STIR
            || self.stage.moving(self.t)
            || self.player.moving(self.t)
            // 波浪一直在走，低更新率看得出來
            || self.view == View::Panel && self.only != Some(Side::Crew) && self.player.playing();
        match self.view {
            _ if self.concealed() => Pace::Gone,
            _ if turning || self.chatting() => Pace::Full,
            View::Pill if !self.pill_w.settled(100.0) || self.peek.moving(self.t) => Pace::Full,
            View::Pill if self.stage.actors.is_empty() => Pace::Doze,
            View::Pill => Pace::Work,
            _ => Pace::Calm,
        }
    }

    pub fn concealed(&self) -> bool {
        self.shown.target == 0.0 && self.shown.settled(1.0)
    }

    /// 全螢幕時也值得露面的人：在等你回答，或自己的工作剛做完、剛失敗。
    fn urgent(&self, a: &Actor) -> bool {
        let ended = a.exit.is_some_and(|e| e.failed.is_some() && self.t - e.at < URGENT_STAY);
        a.asking() || ended && a.agent.who.parent.is_none()
    }

    /// 正為了全螢幕讓開。滑鼠已經把面板打開時不收。
    fn veiled(&self) -> bool {
        self.covered && self.view == View::Pill && self.studio.is_none() && !self.stage.actors.iter().any(|a| self.urgent(a)) && !self.peek.on()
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
    }

    // ---------- 繪製 ----------

    pub fn paint(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        let feather = 1.0 / ctx.pixels_per_point();
        if self.concealed() {
            return;
        }
        let front = self.front();
        let back = front.other();
        let rect = self.body_rect(front);
        self.frame = Mask { rect: rect.shrink2(Vec2::new(0.6, 0.6)), radius: self.contour(front).3 };
        // 完全縮在底下的那一塊不必畫。
        let hidden = rect.contains_rect(self.body_rect(back));
        let bodies = [(!hidden).then_some(back), Some(front)];
        // 影子都先畫，才不會落在另一塊身上。
        for side in bodies.into_iter().flatten() {
            let (flare, flare_h, open, radius) = self.contour(side);
            shape::shadow(ui.painter(), self.body_rect(side), flare, flare_h, radius, 0.55 + 0.45 * open);
        }
        for side in bodies.into_iter().flatten() {
            self.paint_glass(ui, side, feather);
        }
        self.paint_neck(ui.painter(), feather);

        // 內容固定以目標尺寸排版，島體變形時像從後面露出來。
        let clip = |r: Rect| Rect::from_min_max(Pos2::new(r.left() + 1.0, r.top()), r.max - Vec2::new(1.0, 1.0));
        let (old, new) = (1.0 - smoothstep(0.0, 0.4, self.blend), smoothstep(0.25, 0.95, self.blend));
        if !hidden {
            // 還壓在底下的部分看不到
            let mut area = clip(self.body_rect(back));
            if back == Side::Crew {
                area.min.x = area.min.x.max(rect.right());
            } else {
                area.max.x = area.max.x.min(rect.left());
            }
            self.paint_capsule(ui, back, area, 1.0);
        }
        let clip = clip(rect);
        if self.previous != self.view && old > 0.01 {
            self.paint_view(ui, self.previous, rect, clip, old, false);
        }
        self.paint_view(ui, self.view, rect, clip, new, true);
        self.cast_cleanup();
    }

    /// 島體輪廓：上緣外翻的寬與高、展開程度、圓角。
    fn contour(&self, side: Side) -> (f32, f32, f32, f32) {
        let h = self.body(side).h.pos;
        let open = smoothstep(40.0, 120.0, h);
        (6.0 + 8.0 * open, 8.0 + 6.0 * open, open, (h * 0.5).min(17.0 + 11.0 * smoothstep(36.0, 84.0, h)))
    }

    fn paint_glass(&self, ui: &egui::Ui, side: Side, feather: f32) {
        let (flare, flare_h, _, radius) = self.contour(side);
        shape::fill(ui.painter(), self.body_rect(side), flare, flare_h, radius, self.skin.base, feather);
    }

    fn paint_neck(&self, painter: &egui::Painter, feather: f32) {
        let line = self.neck();
        let Some(&(_, tall)) = line.first() else { return };
        let (top, color) = (self.rect().top().min(tall), self.skin.base);
        let mut mesh = egui::Mesh::default();
        for (i, &(x, y)) in line.iter().enumerate() {
            for (y, color) in [(top, color), (y, color), (y + feather, Color32::TRANSPARENT)] {
                mesh.colored_vertex(Pos2::new(x, y), color);
            }
            if i > 0 {
                let n = i as u32 * 3;
                for (a, b) in [(n, n + 1), (n + 1, n + 2)] {
                    mesh.add_triangle(a - 3, a, b);
                    mesh.add_triangle(a - 3, b, b - 3);
                }
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    fn paint_view(&mut self, ui: &egui::Ui, view: View, rect: Rect, clip: Rect, opacity: f32, live: bool) {
        let size = match view {
            View::Pill => return self.paint_capsule(ui, self.front(), clip, opacity),
            View::Panel => self.panel_size(false),
            View::Studio => studio::STUDIO,
        };
        let origin = Pos2::new(rect.center().x - size.x / 2.0, rect.top());
        let mut card = Card::new(ui, origin, clip, self.skin).faded(opacity);
        card.live = live && opacity > 0.6;
        if view == View::Panel { self.paint_panel(&card) } else { self.paint_studio(&card) }
    }

    /// 收合時的內容。
    fn paint_capsule(&mut self, ui: &egui::Ui, side: Side, clip: Rect, opacity: f32) {
        let opacity = opacity * self.body(side).here;
        if opacity < 0.01 || !clip.is_positive() {
            return;
        }
        let rect = self.body_rect(side);
        // 跟著膠囊一起變寬，頭像才不會先跳一格。
        let wide = if side == Side::Music { self.player.wide.pos } else { self.pill_w.pos };
        // 精簡版的內容靠左排，不跟著置中
        let k = if side == Side::Crew { self.peek.k() } else { 0.0 };
        let slack = (rect.width() - wide) / 2.0 * (1.0 - k);
        let mut card = Card::new(ui, Pos2::new(rect.left() + slack, rect.top()), clip, self.skin).faded(opacity);
        card.live = false;
        if side == Side::Music { self.paint_chip(&card) } else { self.paint_pill(&card) }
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
