//! 音樂：收合時一張小封面與歌名，面板底下一整列播放器。進度條是 Material 3 Expressive 的波浪。
use super::*;
use crate::skin::legible;
use crate::upstream::anim::{ease_in_out, lerp};
use crate::upstream::paint::{alpha, H};
use crate::upstream::theme::W;
use egui::{TextureHandle, TextureOptions};
use std::f32::consts::TAU;

/// 面板上那一列：高度，以及只有音樂時的寬度
pub(super) const ROW_H: f32 = 64.0;
pub(super) const ROW_W: f32 = 400.0;
/// 收合時的小封面：邊長、圓角、離邊緣多遠，以及旁邊的歌名
const THUMB: f32 = 24.0;
const THUMB_R: f32 = 7.0;
const INSET: f32 = 7.0;
const TITLE_GAP: f32 = 8.0;
const TITLE_END: f32 = 13.0;
const TITLE: f32 = 12.0;
/// 歌名最寬多少
const TITLE_MAX: f32 = 104.0;
/// 暫停之後在膠囊上再留幾秒，方便馬上按回來
const LINGER: f32 = 5.0;
/// 換歌、換封面的淡入時間
const FADE: f32 = 0.45;

// Material 3 Expressive 的尺寸：線粗、波高、波長、已播與未播之間的空隙。
const THICK: f32 = 4.0;
const SWING: f32 = 3.0;
const WAVE: f32 = 40.0;
const SPLIT: f32 = 4.0;
/// 一秒前進幾個波長
const SPEED: f32 = 0.8;

/// 一張封面與它的代表色；沒有封面時畫音符。
#[derive(Default)]
struct Art {
    cover: Option<Cover>,
    tint: Color32,
    texture: Option<TextureHandle>,
}

impl Art {
    fn new(track: &Track) -> Self {
        let [r, g, b] = match &track.cover {
            Some(cover) => Fluid::tint_from_image(&cover.image),
            None => Fluid::tint_from_title(&track.title),
        }
        .map(|v| (v * 255.0) as u8);
        Self { cover: track.cover.clone(), tint: Color32::from_rgb(r, g, b), texture: None }
    }

    fn paint(&mut self, c: &Card, x: f32, y: f32, side: f32, radius: f32) {
        let Some(cover) = &self.cover else {
            c.fill(x, y, side, side, radius, mix(self.tint, Color32::BLACK, 0.55));
            return note(c, x + side / 2.0, y + side / 2.0, side / 64.0, mix(self.tint, Color32::WHITE, 0.5));
        };
        let texture = self.texture.get_or_insert_with(|| {
            let options = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
            c.ui.ctx().load_texture("cover", cover.image.clone(), options)
        });
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        c.painter.add(egui::epaint::RectShape::filled(c.rect(x, y, side, side), radius * c.s, Color32::WHITE).with_texture(texture.id(), uv));
    }
}

pub(super) struct Player {
    /// 播放器關掉之後仍留著，讓它好好淡出
    track: Option<Track>,
    here: bool,
    muted: bool,
    art: Art,
    old_art: Art,
    art_at: f32,
    /// 換歌的時間與上一首的歌名、歌手
    changed: f32,
    /// 換了歌，還沒說
    fresh: bool,
    before: (String, String),
    /// 上次還在播的時間
    heard: f32,
    /// 正在播的程度：波浪起伏、播放鍵的形狀都跟著它
    live: Spring,
    /// 波浪走到哪裡（幾個波長）
    phase: f32,
    /// 歌名的寬度：先估計，畫過一次之後是實際量到的
    title_w: f32,
    /// 收合時的寬度
    pub wide: Spring,
    /// 面板上那一列打開的程度
    pub room: Spring,
    /// 正拖著進度條，拖到哪裡（0..1）
    grip: Option<f32>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            track: None,
            here: false,
            muted: false,
            art: Art::default(),
            old_art: Art::default(),
            art_at: f32::NEG_INFINITY,
            changed: f32::NEG_INFINITY,
            fresh: false,
            before: Default::default(),
            heard: f32::NEG_INFINITY,
            live: Spring::new(0.0, 160.0, 0.9),
            phase: 0.0,
            title_w: 0.0,
            wide: Spring::new(90.0, CLOSE.0, CLOSE.1),
            room: Spring::new(0.0, 290.0, 0.9),
            grip: None,
        }
    }
}

impl Player {
    pub fn playing(&self) -> bool {
        self.here && self.track.as_ref().is_some_and(|t| t.playing)
    }

    /// 有歌可以操作，不論是否暫停。
    pub fn ready(&self) -> bool {
        self.here
    }

    /// 該不該出現在膠囊上；全螢幕時一律不出現。
    pub fn showing(&self, t: f32) -> bool {
        self.here && !self.muted && t - self.heard < LINGER
    }

    pub fn held(&self) -> bool {
        self.grip.is_some()
    }

    /// 那之後還放過音樂。
    pub fn heard_since(&self, t: f32) -> bool {
        self.heard > t
    }

    /// 面板正要打開，`wanted` 是這次要不要有播放器；直接就位，不從上次的樣子慢慢變。
    pub fn enter(&mut self, wanted: bool) {
        self.room.snap(f32::from(self.here && wanted));
    }

    pub fn moving(&self, t: f32) -> bool {
        self.held() || t - self.changed.max(self.art_at) < FADE || [&self.live, &self.room].iter().any(|s| !s.settled(1.0)) || !self.wide.settled(100.0)
    }
}

impl Island {
    pub fn set_track(&mut self, track: Option<Track>) {
        let p = &mut self.player;
        p.here = track.is_some();
        let Some(track) = track else {
            p.grip = None;
            if let Some(last) = &mut p.track {
                (last.position, last.playing) = (last.now(now_ms()), false);
            }
            return;
        };
        let old = p.track.replace(track.clone());
        if !old.as_ref().is_some_and(|o| o.same_song(&track)) {
            p.before = old.as_ref().map(|o| (o.title.clone(), o.artist.clone())).unwrap_or_default();
            (p.changed, p.grip, p.fresh) = (self.t, None, true);
            p.title_w = guess(&track.title).min(TITLE_MAX);
        }
        if old.is_none_or(|o| o.cover != track.cover || track.cover.is_none() && !o.same_song(&track)) {
            p.old_art = std::mem::replace(&mut p.art, Art::new(&track));
            p.art_at = self.t;
        }
    }

    pub(super) fn step_player(&mut self) {
        let playing = self.player.playing();
        let p = &mut self.player;
        p.muted = self.covered;
        if playing {
            p.heard = self.t;
        }
        // 有些播放器換歌時會先停一下，真的播了才說。
        let news = playing && std::mem::take(&mut p.fresh);
        p.live.target = f32::from(playing);
        if !p.here && self.only == Some(Side::Music) {
            // 音樂沒了，這一塊改看 AI。
            self.only = None;
        }
        p.room.target = f32::from(p.here && self.only != Some(Side::Crew));
        p.wide.target = INSET + THUMB + if p.title_w > 0.0 { TITLE_GAP + p.title_w + TITLE_END } else { INSET };
        for s in [&mut p.live, &mut p.wide, &mut p.room] {
            s.step(self.dt);
        }
        if news {
            self.announce_song();
        }
        let p = &mut self.player;
        // 波高與速度一起降，停下來時不會突然定格。
        p.phase = (p.phase + self.dt * SPEED * p.live.pos.clamp(0.0, 1.0)).fract();
        if !self.down {
            if let Some((at, track)) = p.grip.take().zip(p.track.as_mut()) {
                let at = at * track.length;
                (track.position, track.at) = (at, now_ms());
                self.actions.push(Action::Music(Control::Seek(at)));
            }
        }
    }

    /// 主題有指定主色就用它，否則用封面的顏色。
    fn player_accent(&self, on: Color32) -> Color32 {
        let k = smoothstep(0.0, FADE, self.t - self.player.art_at);
        legible(self.theme.accent.map_or(mix(self.player.old_art.tint, self.player.art.tint, k), Color32::from), on)
    }

    fn paint_cover(&mut self, c: &Card, x: f32, y: f32, side: f32, radius: f32) {
        let k = smoothstep(0.0, FADE, self.t - self.player.art_at);
        if k < 1.0 {
            self.player.old_art.paint(&c.faded(1.0 - k * k), x, y, side, radius);
        }
        self.player.art.paint(&c.faded(k), x, y, side, radius);
    }

    // ---------- 膠囊 ----------

    pub(super) fn chip_size(&self) -> Vec2 {
        Vec2::new(self.player.wide.target, pill::PILL_H)
    }

    pub(super) fn paint_chip(&mut self, c: &Card) {
        let Some(track) = self.player.track.clone() else { return };
        let k = self.peek(Side::Music).k();
        // 暫停時整塊退後
        let c = &c.faded(0.5 + 0.5 * self.player.live.pos.clamp(0.0, 1.0));
        let side = lerp(THUMB, peek::PICTURE, k);
        self.paint_cover(c, lerp(INSET, peek::PAD, k), lerp(pill::MID, peek::TALL / 2.0, k) - side / 2.0, side, lerp(THUMB_R, 11.0, k));
        if k > 0.01 {
            self.peeks[Side::Music as usize].paint_lines(c, &track.title, ("", c.skin.gray), &track.artist, self.t);
        }
        let left = INSET + THUMB + TITLE_GAP;
        let fit = |title: &str| c.fit(title, TITLE, W::Semibold, TITLE_MAX);
        self.player.title_w = if track.title.is_empty() { 0.0 } else { c.text_w(&fit(&track.title), TITLE, W::Semibold) };
        // 換歌：舊的往上淡出，新的從下面進來
        let turn = ease_in_out((self.t - self.player.changed) / FADE);
        for (title, show, dy) in [(&self.player.before.0, 1.0 - 1.6 * turn, -9.0 * turn), (&track.title, 1.6 * turn - 0.6, 9.0 * (1.0 - turn))] {
            let show = show * (1.0 - 2.5 * k);
            if show > 0.0 && !title.is_empty() {
                c.faded(show).centered_text(left, pill::MID + dy, &fit(title), TITLE, W::Semibold, c.skin.text, H::Left);
            }
        }
    }

    // ---------- 面板 ----------

    /// `y` 是這一列的上緣，`x` 到 `x + w` 是能用的寬度。
    pub(super) fn paint_player(&mut self, c: &Card, x: f32, y: f32, w: f32) {
        let open = self.player.room.pos.clamp(0.0, 1.0);
        let Some(track) = self.player.track.clone().filter(|_| open > 0.02) else { return };
        let mut c = c.faded(smoothstep(0.3, 1.0, open));
        c.live &= self.player.here;
        let c = &c;
        let t = self.t;
        let accent = self.player_accent(c.skin.raised);
        self.paint_cover(c, x, y, ROW_H, 14.0);

        let (left, right) = (x + ROW_H + 14.0, x + w);
        // 沒有長度就沒有進度條，歌名往中間靠。
        let timed = track.length > 0.0;
        let top = y + if timed { 0.0 } else { 13.0 };
        let live = self.player.live.pos.clamp(0.0, 1.0);
        let (small, big) = (28.0, 34.0);
        let cy = top + 18.0;
        // 圖示的右緣對齊底下的時間，不是按鈕的底
        let mut bx = right - small + 7.0;
        if self.button(c, "next", (bx, cy, small), track.next, |c| skip(c, bx + small / 2.0, cy, 1.0, c.skin.text)) {
            self.command(Control::Next);
        }
        bx -= big + 4.0;
        // 播放中是圓角方形，暫停時變圓。
        let round = lerp(big / 2.0, 11.0, live);
        let ink = legible(c.skin.base, accent);
        if self.button(c, "toggle", (bx, cy, big), track.toggle, |c| {
            c.fill(bx, cy - big / 2.0, big, big, round, accent);
            toggle(c, bx + big / 2.0, cy, track.playing, ink);
        }) {
            self.command(Control::Toggle);
        }
        bx -= small + 4.0;
        if self.button(c, "previous", (bx, cy, small), track.previous, |c| skip(c, bx + small / 2.0, cy, -1.0, c.skin.text)) {
            self.command(Control::Previous);
        }

        // 換歌：舊的往上淡出，新的從下面進來
        let k = ease_in_out((t - self.player.changed) / FADE);
        let room = bx - left - 10.0;
        let (old, old_by) = &self.player.before;
        for (title, artist, show, dy) in [(old, old_by, 1.0 - 1.6 * k, -7.0 * k), (&track.title, &track.artist, 1.6 * k - 0.6, 7.0 * (1.0 - k))] {
            if show <= 0.0 || title.is_empty() {
                continue;
            }
            let c = c.faded(show);
            let line = top + dy + if artist.is_empty() { 18.0 } else { 9.0 };
            c.centered_text(left, line, &c.fit(title, 14.0, W::Semibold, room), 14.0, W::Semibold, c.skin.text, H::Left);
            c.centered_text(left, top + 28.0 + dy, &c.fit(artist, 12.0, W::Regular, room), 12.0, W::Regular, c.skin.gray, H::Left);
        }
        if timed {
            self.paint_progress(c, &track, (left, right, y + ROW_H - 10.0), accent);
        }
    }

    fn command(&mut self, control: Control) {
        // 先照著變，不等播放器回報，按下去才有感覺。
        if let Some(track) = self.player.track.as_mut().filter(|_| control == Control::Toggle) {
            (track.position, track.at) = (track.now(now_ms()), now_ms());
            track.playing = !track.playing;
        }
        self.actions.push(Action::Music(control));
        self.clicked = false;
    }

    /// 還沒展開時直接點音樂那一塊。
    pub(super) fn toggle_music(&mut self) {
        if self.player.here && self.player.track.as_ref().is_some_and(|t| t.toggle) {
            self.command(Control::Toggle);
        }
    }

    /// 按鈕：滑過有底色、按著縮小。回傳這一刻有沒有被按下。
    fn button(&self, c: &Card, id: &str, (x, cy, side): (f32, f32, f32), able: bool, icon: impl FnOnce(&Card)) -> bool {
        let y = cy - side / 2.0;
        let hover = able && !self.player.held() && self.hovered(c, x, y, side, side);
        let ease = |name, on, time| c.ui.ctx().animate_bool_with_time(egui::Id::new(("player", id, name)), on, time);
        let (lift, push) = (ease("hover", hover, 0.14), ease("press", hover && self.down, 0.07));
        let c = c.scaled(x + side / 2.0, cy, 1.0 - 0.1 * push);
        let ring = 2.0 * lift;
        c.fill(x - ring, y - ring, side + ring * 2.0, side + ring * 2.0, side / 2.0, alpha(c.skin.text, 0.12 * lift + 0.08 * push));
        icon(&if able { c } else { c.faded(0.3) });
        hover && self.clicked
    }

    fn paint_progress(&mut self, c: &Card, track: &Track, (left, right, cy): (f32, f32, f32), accent: Color32) {
        const REACH: f32 = 9.0;
        // 時間的寬度固定，秒數跳動時進度條不會跟著伸縮。
        let clock = |at: f32| stamp(at, track.length >= 3600.0);
        let side = c.text_w(&clock(track.length).replace(|ch: char| ch.is_ascii_digit(), "0"), 10.5, W::Regular) + 9.0;
        let (x0, x1) = (left + side + THICK / 2.0, right - side - THICK / 2.0);
        let hover = track.seek && self.hovered(c, x0 - 4.0, cy - REACH, x1 - x0 + 8.0, REACH * 2.0);
        if hover && self.pressed {
            self.player.grip = Some(0.0);
        }
        if let (Some(at), Some(p)) = (&mut self.player.grip, self.cursor) {
            *at = ((c.to_local(p).x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        }
        let held = self.player.held();
        let done = self.player.grip.unwrap_or_else(|| track.now(now_ms()) / track.length);
        c.centered_text(left, cy, &clock(done * track.length), 10.5, W::Regular, if held { c.skin.text } else { c.skin.gray }, H::Left);
        c.centered_text(right, cy, &clock(track.length), 10.5, W::Regular, c.skin.gray, H::Right);

        let ease = |name, on| c.ui.ctx().animate_bool_with_time(egui::Id::new(("progress", name)), on, 0.16);
        let (grab, still) = (ease("grab", hover || held), ease("still", held));
        let x = lerp(x0, x1, done);
        // 握把出現時，兩邊各讓開一點。
        let split = lerp(SPLIT / 2.0 + THICK / 2.0, 6.0 + THICK / 2.0, grab);
        let rest = mix(c.skin.raised, accent, 0.28);
        if x + split < x1 {
            stick(c, &[(x + split, cy), (x1, cy)], rest);
            c.circle(x1, cy, THICK / 2.0, accent);
        }
        let end = x - split;
        if end > x0 {
            // 剛開始時從平的慢慢揚起來；暫停或拖著時攤平。
            let swing = SWING * self.player.live.pos.clamp(0.0, 1.0) * (1.0 - still) * smoothstep(0.0, WAVE, end - x0);
            let count = if swing < 0.05 { 1 } else { ((end - x0) / 1.5).ceil() as usize };
            let line: Vec<(f32, f32)> = (0..=count)
                .map(|i| {
                    let px = lerp(x0, end, i as f32 / count as f32);
                    (px, cy + swing * (((px - x0) / WAVE - self.player.phase) * TAU).sin())
                })
                .collect();
            stick(c, &line, accent);
        } else {
            c.circle(x0, cy, THICK / 2.0, accent);
        }
        if grab > 0.01 {
            let h = 18.0 * grab;
            c.fill(x - 2.0, cy - h / 2.0, 4.0, h, 2.0, accent);
        }
    }
}

/// 還沒有字型可量時估計歌名多寬。
fn guess(title: &str) -> f32 {
    title.chars().map(|ch| if ch.is_ascii() { 6.6 } else { 12.2 }).sum()
}

/// 兩端圓頭的線。
fn stick(c: &Card, line: &[(f32, f32)], color: Color32) {
    c.path(line, THICK, color);
    for &(x, y) in [&line[0], &line[line.len() - 1]] {
        c.circle(x, y, THICK / 2.0, color);
    }
}

/// `3:07`、`1:02:45`
fn stamp(seconds: f32, long: bool) -> String {
    let s = seconds.max(0.0) as u32;
    if long { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// 稍微磨圓角的三角形，尖端朝 `dir`。
fn triangle(c: &Card, x: f32, y: f32, r: f32, dir: f32, color: Color32) {
    let points = [(x - 0.72 * r * dir, y - r), (x + r * dir, y), (x - 0.72 * r * dir, y + r)].map(|(x, y)| c.pos(x, y)).to_vec();
    c.painter.add(egui::Shape::convex_polygon(points, color, egui::Stroke::new(1.4 * c.s, color)));
}

fn toggle(c: &Card, x: f32, y: f32, playing: bool, color: Color32) {
    if playing {
        for dx in [-5.0, 1.5] {
            c.fill(x + dx, y - 6.0, 3.5, 12.0, 1.4, color);
        }
    } else {
        triangle(c, x, y, 6.0, 1.0, color);
    }
}

fn skip(c: &Card, x: f32, y: f32, dir: f32, color: Color32) {
    triangle(c, x - 1.5 * dir, y, 5.0, dir, color);
    c.fill(x + 5.0 * dir - 1.2, y - 5.5, 2.4, 11.0, 1.2, color);
}

/// 沒有封面時的八分音符。
fn note(c: &Card, x: f32, y: f32, k: f32, color: Color32) {
    let c = &c.scaled(x, y, k);
    c.circle(x - 5.0, y + 10.0, 6.0, color);
    c.path(&[(x - 0.8, y + 10.0), (x - 0.8, y - 13.0), (x + 9.0, y - 8.0)], 3.4, color);
}

#[cfg(test)]
mod tests {
    use super::stamp;

    #[test]
    fn song_times_read_naturally() {
        assert_eq!(stamp(187.9, false), "3:07");
        assert_eq!(stamp(0.0, false), "0:00");
        assert_eq!(stamp(3765.0, true), "1:02:45");
        assert_eq!(stamp(65.0, true), "0:01:05");
    }
}
