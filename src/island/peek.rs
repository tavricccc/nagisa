//! 自動展開的精簡版：有人狀態變了、或換了歌，那一塊長大一點說兩行，幾秒後自己收回去。
use super::*;
use crate::upstream::anim::{ease_out_cubic, lerp};
use crate::upstream::paint::H;
use crate::upstream::theme::W;
use pill::{AVATAR, EDGE, MID};
use status::{Signal, State};

/// 精簡版的高度、邊距、頭像（封面）的邊長、字離圖多遠
pub(super) const TALL: f32 = 56.0;
pub(super) const PAD: f32 = 10.0;
pub(super) const PICTURE: f32 = 36.0;
const TEXT: f32 = PAD + PICTURE + 11.0;
const END: f32 = 18.0;
const WIDEST: f32 = 300.0;
const NARROWEST: f32 = 150.0;
const TITLE: f32 = 13.0;
const DETAIL: f32 = 11.5;
/// 長大與縮回的手感
const GROW: (f32, f32) = (230.0, 0.78);
const SONG: f32 = 3.2;
/// 同時很多人有變化時，最多排幾則
const WAITING: usize = 3;

/// 要說的一件事：誰、變成怎樣、一句補充。
pub(super) struct Note {
    pub who: Persona,
    pub state: State,
    pub text: String,
}

impl Note {
    fn stay(&self) -> f32 {
        match self.state {
            State::Asking => 6.0,
            State::Failed => 5.0,
            State::Done => 4.0,
            _ => 2.4,
        }
    }
}

pub(super) struct Peek {
    /// 打開的程度
    pub open: Spring,
    /// 什麼時候該收，以及這一則是什麼時候開始的
    until: f32,
    since: f32,
    /// 要多寬：先估計，畫過之後是實際量到的
    wide: f32,
    /// 正在說（或正在收起）的那件事；音樂不用，直接看目前的歌
    pub note: Option<Note>,
    queue: VecDeque<Note>,
}

impl Default for Peek {
    fn default() -> Self {
        Self { open: Spring::new(0.0, GROW.0, GROW.1), until: f32::NEG_INFINITY, since: f32::NEG_INFINITY, wide: NARROWEST, note: None, queue: VecDeque::new() }
    }
}

impl Peek {
    /// 正展開著。
    pub fn on(&self) -> bool {
        self.open.target > 0.0
    }

    /// 0..1，給版面用。
    pub fn k(&self) -> f32 {
        self.open.pos.clamp(0.0, 1.0)
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.wide, TALL)
    }

    fn show(&mut self, t: f32, stay: f32) {
        (self.since, self.until, self.open.target) = (t, t + stay, 1.0);
    }

    fn step(&mut self, t: f32, dt: f32) {
        if t >= self.until {
            if let Some(next) = self.queue.pop_front() {
                self.show(t, next.stay());
                self.note = Some(next);
            } else {
                self.open.target = 0.0;
            }
        }
        self.open.step(dt);
    }

    fn drop_all(&mut self) {
        self.queue.clear();
        (self.until, self.open.target) = (f32::NEG_INFINITY, 0.0);
    }

    /// 兩行字。回傳後記下實際需要的寬度。
    pub fn paint_lines(&mut self, c: &Card, title: &str, (word, color): (&str, Color32), detail: &str, t: f32) {
        // 同一塊接著說下一件事時，字從下面進來
        let turn = ease_out_cubic((t - self.since) / 0.3);
        let c = &c.faded(smoothstep(0.35, 1.0, self.k()) * turn).shifted(0.0, 5.0 * (1.0 - turn));
        let room = WIDEST - TEXT - END;
        let lone = word.is_empty() && detail.is_empty();
        let title = c.fit(title, TITLE, W::Semibold, room);
        c.centered_text(TEXT, if lone { TALL / 2.0 } else { 19.5 }, &title, TITLE, W::Semibold, c.skin.text, H::Left);
        let mut x = TEXT;
        if !word.is_empty() {
            c.centered_text(x, 37.0, word, DETAIL, W::Semibold, color, H::Left);
            x += c.text_w(word, DETAIL, W::Semibold) + 7.0;
        }
        let detail = c.fit(detail, DETAIL, W::Regular, TEXT + room - x);
        c.centered_text(x, 37.0, &detail, DETAIL, W::Regular, c.skin.gray, H::Left);
        let k = c.s;
        let right = (x + c.text_w(&detail, DETAIL, W::Regular) / k).max(TEXT + c.text_w(&title, TITLE, W::Semibold) / k);
        self.wide = (right + END).clamp(NARROWEST, WIDEST);
    }
}

impl Island {
    pub(super) fn peek(&self, side: Side) -> &Peek {
        &self.peeks[side as usize]
    }

    /// 換歌了。
    pub(super) fn announce_song(&mut self) {
        if self.view == View::Pill && !self.covered {
            self.peeks[Side::Music as usize].show(self.t, SONG);
        }
    }

    /// 有人狀態變了。全螢幕時只說要緊的；面板開著就不必說。
    pub(super) fn announce(&mut self, note: Note) {
        let minor = note.state == State::Busy;
        if self.view != View::Pill || minor && (self.covered || note.who.parent.is_some()) {
            return;
        }
        let t = self.t;
        let peek = &mut self.peeks[Side::Crew as usize];
        // 同一個人只說最新的
        peek.queue.retain(|n| n.who.id != note.who.id);
        let same = peek.note.as_ref().is_some_and(|n| n.who.id == note.who.id);
        // 誰開始工作是小事，讓位給要緊的
        let yields = peek.note.as_ref().is_some_and(|n| n.state == State::Busy && !minor);
        if !peek.on() || same || yields {
            peek.show(t, note.stay());
            peek.note = Some(note);
        } else {
            peek.queue.push_back(note);
            if peek.queue.len() > WAITING {
                let at = peek.queue.iter().position(|n| n.state == State::Busy).unwrap_or(0);
                peek.queue.remove(at);
            }
        }
    }

    pub(super) fn step_peeks(&mut self) {
        let was = self.peeks.each_ref().map(Peek::on);
        for peek in &mut self.peeks {
            if self.view != View::Pill {
                peek.drop_all();
            }
            peek.step(self.t, self.dt);
        }
        if !self.player.showing(self.t) {
            self.peeks[Side::Music as usize].drop_all();
        }
        if self.view == View::Pill && was != self.peeks.each_ref().map(Peek::on) {
            self.tune(GROW, GROW);
        }
    }

    /// 說話的人：從膠囊上的位置長大，換到左邊。
    pub(super) fn paint_note(&mut self, c: &Card) {
        let k = self.peek(Side::Crew).k();
        let Some(note) = self.peek(Side::Crew).note.as_ref().filter(|_| k > 0.01) else { return };
        let (who, state, text) = (note.who.clone(), note.state, note.text.clone());
        let seat = self.stage.find(&who.id).filter(|a| a.seat.target > 0.0);
        let (x, r) = seat.map_or((EDGE + AVATAR, AVATAR), |a| (a.slot.pos, pill::radius(a)));
        let signal = seat.map(|a| a.signal).filter(|s| s.now == state).unwrap_or(Signal::still(state));
        let big = PICTURE / 2.0;
        let at = (lerp(x, PAD + big, k), lerp(MID, TALL / 2.0, k), lerp(r, big, k));
        let mood = seat.map_or(Mood::Listen, Actor::mood);
        self.paint_head(c, &who, mood, signal, false, at);
        let color = state.color(&c.skin);
        self.peeks[Side::Crew as usize].paint_lines(c, &who.title, (state.word(), color), &text, self.t);
    }
}
