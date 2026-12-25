//! 島的身體：音樂在左、AI 在右，各是一塊。只有一邊有事時，另一塊縮在它底下，看起來就是一座島；
//! AI 那塊展開說話時，音樂也先縮進去，展開的留在正中央。
//! 兩邊都有事時從底下滑出來，中間拉出一段脖子再斷開，像水滴分成兩滴。
use super::*;
use crate::upstream::anim::lerp;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    Music,
    Crew,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Music, Side::Crew];

    pub fn other(self) -> Self {
        if self == Side::Music { Side::Crew } else { Side::Music }
    }
}

/// 兩塊分開後的距離
const GAP: f32 = 14.0;
/// 縮在另一塊底下時的大小；要小一點才不會露出來
const TUCKED: Vec2 = Vec2::new(36.0, 35.5);
/// 分開與合起來帶一點彈性
const SPLIT: (f32, f32) = (170.0, 0.72);
/// 內容淡入淡出的速度
const SHOW: f32 = 9.0;
const HIDE: f32 = 30.0;

pub(super) struct Body {
    /// 中心離畫布中央多遠
    pub x: Spring,
    pub w: Spring,
    pub h: Spring,
    /// 有自己的事要顯示，不是縮在另一塊底下
    pub out: bool,
    /// 膠囊內容露出來的程度
    pub here: f32,
    goal: f32,
}

impl Body {
    pub fn new(out: bool) -> Self {
        Self { x: Spring::new(0.0, CLOSE.0, CLOSE.1), w: Spring::new(90.0, CLOSE.0, CLOSE.1), h: Spring::new(34.0, CLOSE.0, CLOSE.1), out, here: f32::from(out), goal: f32::from(out) }
    }

    fn springs(&mut self) -> [&mut Spring; 3] {
        [&mut self.x, &mut self.w, &mut self.h]
    }

    fn aim(&mut self, x: f32, size: Vec2) {
        (self.x.target, self.w.target, self.h.target) = (x, size.x, size.y);
    }

    pub fn settled(&self) -> bool {
        [&self.x, &self.w, &self.h].iter().all(|s| s.settled(100.0)) && self.here == self.goal
    }
}

impl Island {
    pub(super) fn body(&self, side: Side) -> &Body {
        &self.bodies[side as usize]
    }

    /// 兩塊都露在外面。
    pub(super) fn split(&self) -> bool {
        self.bodies.iter().all(|b| b.out)
    }

    /// 疊在上面的那一塊。
    pub(super) fn front(&self) -> Side {
        if self.view != View::Pill || self.blend < 1.0 {
            self.opener
        } else if self.body(Side::Music).out && self.peek.k().max(self.peek.pair()) < 0.02 {
            Side::Music
        } else {
            Side::Crew
        }
    }

    pub(super) fn body_rect(&self, side: Side) -> Rect {
        let b = self.body(side);
        let (w, h) = (b.w.pos.max(20.0), b.h.pos.max(10.0));
        let y = (self.shown.pos.min(1.0) - 1.0) * (h + 14.0);
        Rect::from_min_size(Pos2::new(CANVAS.x / 2.0 + b.x.pos - w / 2.0, y), Vec2::new(w, h))
    }

    /// 滑鼠碰得到的範圍；兩塊之間的空隙仍可點到後面的視窗。
    pub fn areas(&self) -> [Rect; 2] {
        Side::BOTH.map(|s| if self.concealed() { Rect::ZERO } else { self.body_rect(s) })
    }

    /// 滑鼠碰到哪一塊。展開之後只算展開的那一塊。
    pub(super) fn touched(&self, at: Pos2) -> Option<Side> {
        let front = self.front();
        let sides = [Some(front), Some(front.other()).filter(|s| self.view == View::Pill && self.body(*s).out && !self.peek.on())];
        sides.into_iter().flatten().find(|s| self.body_rect(*s).expand2(Vec2::new(4.0, 3.0)).contains(at))
    }

    /// 兩塊合起來，以畫布中央為準的寬度。
    pub(super) fn span(&self) -> f32 {
        let reach = |s: &Side| self.body(*s).x.pos.abs() + self.body(*s).w.pos / 2.0;
        Side::BOTH.iter().filter(|s| self.body(**s).out).map(reach).fold(0.0, f32::max) * 2.0
    }

    pub(super) fn tune(&mut self, x: (f32, f32), h: (f32, f32)) {
        for b in &mut self.bodies {
            b.x.tune(x.0, x.1);
            b.w.tune(x.0, x.1);
            b.h.tune(h.0, h.1);
        }
    }

    /// 決定誰該露在外面。`music`、`crew` 是兩邊各自有沒有事；都沒有就維持原樣退場。
    pub(super) fn part(&mut self, music: bool, crew: bool) {
        let leaving = self.hide_when_idle || !self.snapshot.online;
        if !music && !crew && leaving {
            return;
        }
        let out = [music, crew || !music];
        if self.bodies.iter().zip(out).any(|(b, o)| b.out != o) {
            if self.view == View::Pill {
                self.tune(SPLIT, SPLIT);
            }
            for (b, o) in self.bodies.iter_mut().zip(out) {
                b.out = o;
            }
        }
    }

    pub(super) fn step_bodies(&mut self) {
        let sizes = [self.chip_size(), if self.peek.on() { self.peek.size() } else { self.pill_size() }];
        let size = |s: Side| sizes[s as usize];
        let peeking = self.peek.on();
        let split = self.split() && !peeking;
        let (front, open) = match self.view {
            View::Pill => (if self.body(Side::Music).out && !peeking { Side::Music } else { Side::Crew }, None),
            View::Panel => (self.opener, Some(self.panel_size(true))),
            View::Studio => (self.opener, Some(studio::STUDIO)),
        };
        let back = front.other();
        let (front_at, back_at) = match open {
            Some(open) => ((0.0, open), (0.0, TUCKED)),
            None if split => {
                let (m, c) = (size(Side::Music), size(Side::Crew));
                let total = m.x + GAP + c.x;
                (((m.x - total) / 2.0, m), ((total - c.x) / 2.0, c))
            }
            None => {
                // 縮在會滑出來的那一端
                let end = (size(front).x - TUCKED.x) / 2.0 - 1.0;
                ((0.0, size(front)), (if back == Side::Crew { end } else { -end }, TUCKED))
            }
        };
        self.bodies[front as usize].aim(front_at.0, front_at.1);
        self.bodies[back as usize].aim(back_at.0, back_at.1);
        let hidden = self.concealed();
        for (b, side) in self.bodies.iter_mut().zip(Side::BOTH) {
            for s in b.springs() {
                if hidden { s.snap(s.target) } else { s.step(self.dt) }
            }
            let goal = f32::from(b.out && !(peeking && side == Side::Music));
            b.goal = goal;
            b.here = if hidden { goal } else { approach(b.here, goal, if goal > b.here { SHOW } else { HIDE }, self.dt) };
            if (b.here - goal).abs() < 0.005 {
                b.here = goal;
            }
        }
    }

    /// 兩塊剛要分開（或快要碰到）時，中間那段脖子的形狀：由左到右每個 x 往下垂到哪裡。
    pub(super) fn neck(&self) -> Vec<(f32, f32)> {
        const STEPS: usize = 24;
        let (l, r) = (self.body_rect(Side::Music), self.body_rect(Side::Crew));
        let gap = r.left() - l.right();
        let tall = l.height().min(r.height());
        // 完全縮在底下的時候不必畫
        let corner = tall / 2.0;
        if gap >= GAP - 0.4 || gap < -corner * 2.0 {
            return Vec::new();
        }
        let top = l.top().max(r.top());
        let deep = tall * (1.0 - smoothstep(0.0, GAP, gap));
        let (x0, x1) = (l.right() - corner, r.left() + corner);
        if x1 <= x0 {
            return Vec::new();
        }
        (0..=STEPS)
            .map(|i| {
                let u = i as f32 / STEPS as f32;
                (lerp(x0, x1, u), top + lerp(deep, tall, (u * 2.0 - 1.0).abs().powi(2)))
            })
            .collect()
    }
}
