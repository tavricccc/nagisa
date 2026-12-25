//! 自動展開：AI 那一塊移到正中央長大，演一件事，幾秒後自己收回去。
//! 一種是一個人說兩三行；一種是兩邊的人同框，紙從中間飛過去。
//! 事情一件一件排隊，只有要問你的可以插隊。
use super::*;
use crate::upstream::anim::{ease_out_cubic, lerp};
use crate::upstream::paint::H;
use crate::upstream::theme::W;
use pill::{AVATAR, EDGE, MID};
use status::{Signal, State};

/// 一個人時的高度、邊距、頭像直徑、字離圖多遠；內容有第二行時多高
const TALL: f32 = 56.0;
const PAD: f32 = 10.0;
pub(super) const PICTURE: f32 = 36.0;
const TEXT: f32 = PAD + PICTURE + 11.0;
const END: f32 = 18.0;
const LINE: f32 = 16.0;
const WIDEST: f32 = 340.0;
const NARROWEST: f32 = 150.0;
const TITLE: f32 = 13.0;
const DETAIL: f32 = 11.5;

/// 兩邊同框：頭像的中線、離邊緣多遠、紙飛過的空間；一邊有好幾位時小一點、排開
pub(super) const DUO_MID: f32 = 28.0;
const DUO_TALL: f32 = 74.0;
const SIDE: f32 = 34.0;
const FLIGHT: f32 = 130.0;
pub(super) const BIG: f32 = 18.0;
pub(super) const SMALL: f32 = 14.0;
const STEP: f32 = 24.0;
const MOST: usize = 5;
const CAPTION: f32 = 12.0;

/// 長大與縮回的手感
const GROW: (f32, f32) = (230.0, 0.78);
/// 最多排幾件，太舊的就不演了
const WAITING: usize = 6;

/// 讀完一段話大約要多久。
pub(super) fn reading(text: &str) -> f32 {
    (text.chars().count() as f32 * 0.06).min(3.6)
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 要說的一件事：誰、變成怎樣、說了什麼。
pub(super) struct Note {
    pub who: Persona,
    pub state: State,
    pub text: String,
}

impl Note {
    pub fn new(who: &Persona, state: State, text: &str) -> Self {
        Self { who: who.clone(), state, text: flat(text) }
    }

    fn stay(&self) -> f32 {
        let least = match self.state {
            State::Asking => 5.0,
            State::Failed => 4.0,
            State::Done => 3.0,
            _ => 2.4,
        };
        least + reading(&self.text)
    }

    /// 只是過程，全螢幕時不必說。
    fn minor(&self) -> bool {
        self.state == State::Busy
    }
}

/// 排隊的一件事；傳紙的內容在 `Island::log`，這裡只記是哪一幕。
pub(super) enum Scene {
    Note(Note),
    Act(u32),
}

impl Scene {
    fn note(&self) -> Option<&Note> {
        if let Scene::Note(n) = self { Some(n) } else { None }
    }

    fn asks(&self) -> bool {
        self.note().is_some_and(|n| n.state == State::Asking)
    }
}

pub(super) struct Peek {
    now: Option<Scene>,
    queue: VecDeque<Scene>,
    /// 說話、同框各自打開的程度
    open: Spring,
    duo: Spring,
    /// 說話的那則什麼時候該收、內容什麼時候換的、從什麼時候開始說這個人
    until: f32,
    since: f32,
    met: f32,
    /// 正在說（或正在收起）的那則
    pub note: Option<Note>,
    size: Vec2,
    /// 同框時要多大、底下的字與換字的時間、縮小排開的人
    duo_size: Vec2,
    caption: String,
    turned: f32,
    small: Vec<String>,
}

impl Default for Peek {
    fn default() -> Self {
        let spring = || Spring::new(0.0, GROW.0, GROW.1);
        let never = f32::NEG_INFINITY;
        Self {
            now: None,
            queue: VecDeque::new(),
            open: spring(),
            duo: spring(),
            until: never,
            since: never,
            met: never,
            note: None,
            size: Vec2::new(NARROWEST, TALL),
            duo_size: Vec2::new(SIDE * 2.0 + FLIGHT, DUO_TALL),
            caption: String::new(),
            turned: never,
            small: Vec::new(),
        }
    }
}

impl Peek {
    /// 正展開著。
    pub fn on(&self) -> bool {
        self.now.is_some()
    }

    /// 正在演的那一幕傳紙。
    pub fn act(&self) -> Option<u32> {
        if let Some(Scene::Act(id)) = self.now { Some(id) } else { None }
    }

    /// 那一幕還在排隊，或正在演。
    pub fn holds(&self, act: u32) -> bool {
        self.now.iter().chain(&self.queue).any(|s| matches!(s, Scene::Act(id) if *id == act))
    }

    /// 一個人說話打開的程度，0..1。
    pub fn k(&self) -> f32 {
        self.open.pos.clamp(0.0, 1.0)
    }

    /// 兩邊同框打開的程度，0..1。
    pub fn pair(&self) -> f32 {
        self.duo.pos.clamp(0.0, 1.0)
    }

    pub fn moving(&self, t: f32) -> bool {
        !self.open.settled(1.0) || !self.duo.settled(1.0) || self.on() && t - self.since.max(self.turned) < 0.4
    }

    pub fn size(&self) -> Vec2 {
        if self.act().is_some() { self.duo_size } else { self.size }
    }

    /// 同框時這個人的頭像多大。
    pub fn radius(&self, id: &str) -> f32 {
        if self.small.iter().any(|s| s == id) { SMALL } else { BIG }
    }

    fn about(&self, id: &str) -> bool {
        self.now.as_ref().and_then(Scene::note).is_some_and(|n| n.who.id == id)
    }

    fn say(&mut self, note: Note, t: f32) {
        let same = self.about(&note.who.id);
        // 話還在一個字一個字長出來，不必每次都重新進場
        let growing = same && self.note.as_ref().is_some_and(|n| n.state == note.state && !n.text.is_empty() && note.text.starts_with(&n.text));
        if !same {
            self.met = t;
        }
        if !growing {
            self.since = t;
        }
        self.until = t + note.stay();
        self.note = Some(Note { who: note.who.clone(), state: note.state, text: note.text.clone() });
        self.now = Some(Scene::Note(note));
    }

    fn paint_lines(&mut self, c: &Card, title: &str, (word, color): (&str, Color32), detail: &str, t: f32) {
        // 換人時整塊、同一個人說下一句時只有內容，從下面進來
        let shown = c.faded(smoothstep(0.35, 1.0, self.k()));
        let enter = |since: f32| {
            let turn = ease_out_cubic((t - since) / 0.3);
            shown.faded(turn).shifted(0.0, 5.0 * (1.0 - turn))
        };
        let (head, body) = (&enter(self.met), &enter(self.since));
        let room = WIDEST - TEXT - END;
        let lines = c.wrap(detail, DETAIL, W::Regular, room, 2);
        let tall = TALL + LINE * (lines.len().max(1) - 1) as f32;
        let wide = |text: &str, size, w| if text.is_empty() { 0.0 } else { c.text_w(text, size, w) };
        let word_w = wide(word, DETAIL, W::Semibold);
        // 沒有內容時，狀態自己佔第二行
        let beside = if detail.is_empty() || word.is_empty() { 0.0 } else { word_w + 8.0 };
        let title = c.fit(title, TITLE, W::Semibold, room - beside);
        let title_w = c.text_w(&title, TITLE, W::Semibold);
        head.centered_text(TEXT, 19.5, &title, TITLE, W::Semibold, c.skin.text, H::Left);
        let at = if beside > 0.0 { (TEXT + title_w + 8.0, 19.5) } else { (TEXT, 37.0) };
        body.centered_text(at.0, at.1, word, DETAIL, W::Semibold, color, H::Left);
        let mut right = (title_w + beside).max(if beside > 0.0 { 0.0 } else { word_w });
        for (i, line) in lines.iter().enumerate() {
            body.centered_text(TEXT, 37.0 + LINE * i as f32, line, DETAIL, W::Regular, c.skin.body, H::Left);
            right = right.max(wide(line, DETAIL, W::Regular));
        }
        self.size = Vec2::new((TEXT + right + END).clamp(NARROWEST, WIDEST), tall);
    }
}

impl Island {
    /// 有人狀態變了，或說了一句話。全螢幕時只說要緊的；面板開著就不必說。
    pub(super) fn announce(&mut self, note: Note) {
        if self.view != View::Pill || self.covered && note.minor() {
            return;
        }
        let t = self.t;
        let peek = &mut self.peek;
        let asks = note.state == State::Asking;
        if peek.about(&note.who.id) {
            return peek.say(note, t);
        }
        // 同一個人排著的，換成最新的就好
        let waiting = peek.queue.iter().position(|s| s.note().is_some_and(|n| n.who.id == note.who.id));
        if let Some(i) = waiting {
            peek.queue.remove(i);
        }
        if asks && !peek.now.as_ref().is_some_and(Scene::asks) {
            // 插隊：被打斷的回到最前面，等一下重演
            let cut = peek.now.take().filter(|s| !s.note().is_some_and(Note::minor));
            if let Some(Scene::Act(id)) = cut {
                self.rewind(id);
            }
            let peek = &mut self.peek;
            if let Some(cut) = cut {
                peek.queue.push_front(cut);
            }
            return peek.say(note, t);
        }
        let at = if asks { peek.queue.iter().position(|s| !s.asks()).unwrap_or(peek.queue.len()) } else { waiting.unwrap_or(peek.queue.len()) };
        peek.queue.insert(at.min(peek.queue.len()), Scene::Note(note));
        self.trim();
    }

    /// 有一幕傳紙要演。
    pub(super) fn perform_act(&mut self, id: u32) {
        self.peek.queue.push_back(Scene::Act(id));
        self.trim();
    }

    /// 排太長時先放掉過程，再放掉最舊的。
    fn trim(&mut self) {
        while self.peek.queue.len() > WAITING {
            let queue = &mut self.peek.queue;
            let at = queue.iter().position(|s| s.note().is_some_and(Note::minor)).or_else(|| queue.iter().position(|s| !s.asks())).unwrap_or(0);
            if let Some(Scene::Act(id)) = queue.remove(at) {
                self.skip(id);
            }
        }
    }

    fn drop_scenes(&mut self, gone: impl Fn(&Scene) -> bool) {
        let scenes = self.peek.now.take_if(|s| gone(s));
        let (out, kept): (Vec<_>, VecDeque<_>) = {
            let mut out = Vec::new();
            let mut kept = VecDeque::new();
            for s in self.peek.queue.drain(..) {
                if gone(&s) { out.push(s) } else { kept.push_back(s) }
            }
            (out, kept)
        };
        self.peek.queue = kept;
        for scene in scenes.into_iter().chain(out) {
            if let Scene::Act(id) = scene {
                self.skip(id);
            }
        }
    }

    pub(super) fn step_peek(&mut self) {
        let (was, t) = (self.peek.on(), self.t);
        if self.view != View::Pill {
            self.drop_scenes(|_| true);
        } else if self.covered {
            self.drop_scenes(|s| s.note().is_none_or(Note::minor));
        }
        let over = match self.peek.now {
            Some(Scene::Act(id)) => t >= self.curtain(id),
            Some(Scene::Note(_)) => t >= self.peek.until,
            None => true,
        };
        if over {
            self.peek.now = None;
            match self.peek.queue.pop_front() {
                Some(Scene::Note(note)) => self.peek.say(note, t),
                Some(Scene::Act(id)) => {
                    self.raise(id);
                    self.peek.now = Some(Scene::Act(id));
                }
                None => {}
            }
        }
        let peek = &mut self.peek;
        peek.duo.target = f32::from(peek.act().is_some());
        peek.open.target = f32::from(peek.on() && peek.act().is_none());
        peek.open.step(self.dt);
        peek.duo.step(self.dt);
        if self.view == View::Pill && was != self.peek.on() {
            self.tune(GROW, GROW);
        }
    }

    /// 兩邊的人各就各位；回傳整塊多寬。
    pub(super) fn face_off(&mut self, left: &[usize], right: &[usize]) -> f32 {
        let crowd = right.len().min(MOST);
        let least = SIDE * 2.0 + FLIGHT + STEP * (crowd - 1) as f32;
        let wide = self.peek.duo_size.x.max(least);
        self.peek.duo_size.x = wide;
        self.peek.small = if crowd > 1 { right.iter().map(|&i| self.stage.actors[i].agent.who.id.clone()).collect() } else { Vec::new() };
        for (n, &i) in left.iter().enumerate() {
            self.stage.actors[i].sit(SIDE, n == 0, n);
        }
        for (n, &i) in right.iter().enumerate() {
            let back = crowd - 1 - n.min(crowd - 1);
            self.stage.actors[i].sit(wide - SIDE - STEP * back as f32, n < crowd, MOST + n);
        }
        wide
    }

    /// 同框時底下那句話。
    pub(super) fn paint_caption(&mut self, c: &Card) {
        let k = self.peek.pair();
        if k < 0.01 {
            return;
        }
        if let Some(text) = self.peek.act().and_then(|id| self.line_of(id)).map(|s| flat(&s)) {
            if text != self.peek.caption {
                (self.peek.caption, self.peek.turned) = (text, self.t);
            }
        }
        let turn = ease_out_cubic((self.t - self.peek.turned) / 0.3);
        let lines = c.wrap(&self.peek.caption, CAPTION, W::Regular, WIDEST - 36.0, 2);
        let wide = lines.iter().map(|l| c.text_w(l, CAPTION, W::Regular)).fold(0.0, f32::max);
        let shown = c.faded(smoothstep(0.35, 1.0, k) * turn).shifted(0.0, 5.0 * (1.0 - turn));
        for (i, line) in lines.iter().enumerate() {
            shown.centered_text(self.pill_w.pos / 2.0, 59.0 + LINE * i as f32, line, CAPTION, W::Regular, c.skin.body, H::Center);
        }
        // 人排不下時由 `face_off` 再撐寬
        self.peek.duo_size = Vec2::new((wide + 36.0).clamp(SIDE * 2.0 + FLIGHT, WIDEST), DUO_TALL + LINE * (lines.len().max(1) - 1) as f32);
    }

    /// 說話的人：從膠囊上的位置長大，換到左邊。
    pub(super) fn paint_note(&mut self, c: &Card) {
        let k = self.peek.k();
        let Some(note) = self.peek.note.as_ref().filter(|_| k > 0.01) else { return };
        let (who, state, text) = (note.who.clone(), note.state, note.text.clone());
        let seat = self.stage.find(&who.id).filter(|a| a.seat.target > 0.0);
        let (x, r) = seat.map_or((EDGE + AVATAR, AVATAR), |a| (a.slot.pos, pill::radius(a)));
        let signal = seat.map(|a| a.signal).filter(|s| s.now == state).unwrap_or(Signal::still(state));
        let big = PICTURE / 2.0;
        let at = (lerp(x, PAD + big, k), lerp(MID, self.peek.size.y / 2.0, k), lerp(r, big, k));
        let mood = seat.map_or(Mood::Listen, Actor::mood);
        self.paint_head(c, &who, mood, signal, false, at);
        // 有話可說時，不必再寫「正在處理」
        let word = if state == State::Busy && !text.is_empty() { "" } else { state.word() };
        self.peek.paint_lines(c, &who.title, (word, state.color(&c.skin)), &text, self.t);
    }
}
