//! 展開的面板：每人一張卡。滑鼠停在誰身上，誰的卡就攤開，看得到待辦、最近步驟與跟誰說過話；
//! 面板開著時，代理之間的對話直接在卡片之間飛。
use super::*;
use crate::ambience;
use crate::emote;
use crate::upstream::anim::{ease_in_out, ease_out_back, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

const CARD_W: f32 = 138.0;
const CARD_H: f32 = 200.0;
const HELPER_W: f32 = 120.0;
const HELPER_H: f32 = 178.0;
/// 卡片攤開後多出來的寬度
const DETAIL_W: f32 = 188.0;
const GAP: f32 = 8.0;
const PAD: f32 = 14.0;
/// 頭可以探出卡面上緣的高度
const PEEK: f32 = 14.0;
const PANEL_MIN: f32 = 230.0;
const PANEL_MAX: f32 = CANVAS.x - 50.0;
/// 人多時卡片最窄縮到幾成，再多就改用捲動
const TIGHT: f32 = 0.7;
/// 滑鼠停多久才攤開，快速掃過時不會整排亂動
const DWELL: f32 = 0.16;
/// 面板上一段對話：起飛、落地、泡泡收掉的時間
const LIFT: f32 = 0.35;
const LAND: f32 = 1.15;
const CHAT_END: f32 = 4.4;
/// 連續幾段對話錯開的間隔
const CHAT_GAP: f32 = 0.7;

/// 上一次畫面裡每張卡的位置，給滑鼠判定與對話動畫用。
pub(super) struct Spot {
    pub id: String,
    pub rect: Rect,
    pub face: Pos2,
}

/// 說過的一段話。
pub(super) struct Chat {
    pub from: Persona,
    pub to: Persona,
    pub kind: TalkKind,
    pub text: String,
    pub at: f32,
    /// 要不要在面板上演出來（其他的由小劇場演過了，只留紀錄）
    pub live: bool,
}

/// 一張卡要畫的東西；在場的人與剛收工的人共用。
struct Tile {
    who: Persona,
    look: Look,
    project: String,
    mood: Mood,
    doing: String,
    before: String,
    changed: f32,
    clock: String,
    plan: Option<(u32, u32)>,
    todo: Option<String>,
    steps: Vec<Step>,
    progress: f32,
    ticked: f32,
    exit: Option<Exit>,
    asking: bool,
    helper: bool,
    here: f32,
    open: f32,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn base(helper: bool) -> f32 {
    if helper { HELPER_W } else { CARD_W }
}

impl Island {
    pub(super) fn step_panel(&mut self) {
        // 停在哪張卡上
        let ready = self.view == View::Panel && self.blend > 0.9;
        let over = self.cursor.filter(|_| ready).and_then(|p| self.spots.iter().find(|s| s.rect.contains(p))).map(|s| s.id.clone());
        if over != self.over.0 {
            self.over = (over, self.t);
        }
        let chosen = self.over.0.clone().filter(|_| self.t - self.over.1 >= DWELL);
        for a in &mut self.stage.actors {
            a.open.target = f32::from(a.exit.is_none() && chosen.as_ref() == Some(&a.agent.who.id));
        }
        // 人多就把卡片縮窄，攤開的那張也算進去。
        let actors = self.stage.actors.iter().filter(|a| a.presence.target > 0.0);
        let (cards, gaps, detail) = actors.fold((0.0, -GAP, 0.0), |(c, g, d), a| (c + base(a.helper), g + GAP, d + DETAIL_W * a.open.target));
        self.squeeze.target = ((PANEL_MAX - PAD * 2.0 - gaps - detail) / f32::max(cards, 1.0)).clamp(TIGHT, 1.0);
        self.squeeze.step(self.dt);

        // 包裹落地的那一刻，收到的人嚇一跳。
        for chat in self.log.iter().filter(|c| c.live) {
            let age = self.t - chat.at;
            if (LAND..LAND + self.dt).contains(&age) {
                if let Some(p) = self.cast.get_mut(&(chat.to.id.clone(), View::Panel)) {
                    p.poke();
                }
            }
        }
    }

    /// 面板開著、兩個人都在場：直接在卡片之間演。
    pub(super) fn chat_on_panel(&self, from: &str, to: &str) -> bool {
        self.view == View::Panel && self.popup.is_none() && self.stage.find(from).is_some() && self.stage.find(to).is_some()
    }

    pub(super) fn remember(&mut self, from: &Persona, to: &Persona, kind: TalkKind, text: &str, live: bool) {
        let last = self.log.iter().filter(|c| c.live).map(|c| c.at + CHAT_GAP).fold(self.t, f32::max);
        let at = if live { last } else { self.t };
        self.log.push_back(Chat { from: from.clone(), to: to.clone(), kind, text: text.to_owned(), at, live });
        if self.log.len() > 60 {
            self.log.pop_front();
        }
    }

    pub(super) fn chatting(&self) -> bool {
        self.log.iter().any(|c| c.live && self.t - c.at < CHAT_END)
    }

    /// 面板上話還沒說完的人。
    pub(super) fn speaking(&self) -> Vec<String> {
        self.log.iter().filter(|c| c.live && self.t - c.at < CHAT_END).map(|c| c.from.id.clone()).collect()
    }

    /// 正在跟誰說話：（對方 id, 是不是說的那一方, 經過秒數）
    fn partner(&self, id: &str) -> Option<(&str, bool, f32)> {
        self.log.iter().rev().filter(|c| c.live && (0.0..CHAT_END).contains(&(self.t - c.at))).find_map(|c| match id {
            _ if c.from.id == id => Some((c.to.id.as_str(), true, self.t - c.at)),
            _ if c.to.id == id => Some((c.from.id.as_str(), false, self.t - c.at)),
            _ => None,
        })
    }

    fn tiles(&mut self) -> Vec<Tile> {
        let now = now_ms();
        let looks: Vec<Look> = self.stage.actors.iter().map(|a| a.agent.who.clone()).collect::<Vec<_>>().iter().map(|w| self.stage.look(w)).collect();
        let tiles: Vec<Tile> = self
            .stage
            .actors
            .iter()
            .zip(looks)
            .map(|(a, look)| Tile {
                who: a.agent.who.clone(),
                look,
                project: a.agent.project.clone(),
                mood: a.mood(),
                doing: match a.exit {
                    Some(Exit { failed: Some(true), .. }) => "沒有做成".into(),
                    Some(Exit { failed: Some(false), .. }) => "完成了".into(),
                    _ => a.agent.doing.clone(),
                },
                before: a.before.clone(),
                changed: a.exit.map_or(a.changed, |e| e.at),
                clock: if a.agent.since > 0 { elapsed(now - a.agent.since) } else { String::new() },
                plan: a.agent.plan,
                todo: a.agent.todo.clone(),
                steps: a.agent.steps.clone(),
                progress: a.progress.pos,
                ticked: a.ticked,
                exit: a.exit,
                asking: a.asking(),
                helper: a.helper,
                here: a.here(),
                open: a.open.pos.clamp(0.0, 1.1),
            })
            .collect();
        if !tiles.is_empty() {
            return tiles;
        }
        let recent: Vec<(Persona, f32)> = self.recent.iter().map(|r| (r.who.clone(), r.at)).collect();
        recent
            .into_iter()
            .map(|(who, at)| Tile {
                look: self.stage.look(&who),
                who,
                project: String::new(),
                mood: Mood::Sleep,
                doing: format!("{}前完成", elapsed(((self.t - at) * 1000.0) as i64)),
                before: String::new(),
                changed: f32::NEG_INFINITY,
                clock: String::new(),
                plan: None,
                todo: None,
                steps: Vec::new(),
                progress: 0.0,
                ticked: f32::NEG_INFINITY,
                exit: None,
                asking: false,
                helper: false,
                here: 1.0,
                open: 0.0,
            })
            .collect()
    }

    /// 卡片總寬；`goal` 為真時算動畫結束後的寬度。
    fn row_width(&self, goal: bool) -> f32 {
        if self.stage.actors.is_empty() {
            return self.recent.len() as f32 * (CARD_W + GAP) - GAP;
        }
        let pick = |s: &Spring| if goal { s.target } else { s.pos.max(0.0) };
        let width = |a: &Actor| (base(a.helper) * pick(&self.squeeze) + DETAIL_W * pick(&a.open) + GAP) * pick(&a.presence);
        self.stage.actors.iter().map(width).sum::<f32>() - GAP
    }

    /// 連線佔的高度；隊友又派人時多一層。
    fn link_height(&self) -> f32 {
        match self.stage.actors.iter().map(|a| a.level).max() {
            None | Some(0) => 0.0,
            Some(1) => 16.0,
            _ => 24.0,
        }
    }

    pub(super) fn panel_size(&self, goal: bool) -> Vec2 {
        if self.stage.actors.is_empty() && self.recent.is_empty() {
            return Vec2::new(300.0, 128.0);
        }
        let w = (self.row_width(goal) + PAD * 2.0).clamp(self.floor.max(PANEL_MIN), PANEL_MAX);
        Vec2::new(w, PAD + CARD_H + self.link_height() + PAD)
    }

    pub(super) fn paint_panel(&mut self, c: &Card) {
        let tiles = self.tiles();
        let size = self.panel_size(false);
        self.spots.clear();
        if tiles.is_empty() {
            ambience::draw(c, Rect::from_min_size(Pos2::ZERO, egui::vec2(size.x, size.y)), (74.0, 74.0), Mood::Sleep, self.t, theme::WHITE, 7);
            let face = c.pos(74.0, 74.0);
            let stand = Stand { face, scale: 0.40, bake: 0.40, tint: Color32::WHITE, mask: self.frame, fade: None };
            self.act_idle(View::Panel, face, |p, lib| p.draw(&c.painter, lib, stand));
            emote::draw(c, 118.0, 34.0, Mood::Sleep, self.t, theme::WHITE);
            c.text(142.0, 70.0, "大家都在休息", 15.0, W::Bold, theme::WHITE, H::Left);
            return;
        }
        let row = self.row_width(false);
        let room = size.x - PAD * 2.0;
        let overflow = (row - room).max(0.0);
        let mut x = PAD + (room - row).max(0.0) / 2.0 - self.scroll.pos.clamp(0.0, overflow);
        let squeeze = self.squeeze.pos;
        let floor = PAD + CARD_H;
        let mut reveal = None;
        // 連線畫在卡片後面，所以先記位置。
        let mut centers: Vec<(f32, f32)> = Vec::new();
        for (i, tile) in tiles.iter().enumerate() {
            let card = base(tile.helper) * squeeze;
            let w = card + DETAIL_W * tile.open;
            let h = if tile.helper { HELPER_H } else { CARD_H };
            // 依序升起；新來的人從下面冒出來，離開的人沉下去。
            let rise = ease_out_cubic(((self.blend * 1.5) - i as f32 * 0.09).clamp(0.0, 1.0)) * tile.here.min(1.0);
            let y = floor - h + (1.0 - rise) * 30.0;
            let slot = (w + GAP) * tile.here;
            let mid = x + (slot - GAP * tile.here) / 2.0;
            let tc = c.faded(rise).scaled(mid, y + h, 0.82 + 0.18 * tile.here.min(1.04));
            let face = self.paint_tile(&tc, tile, mid - w / 2.0, y, w, h, card);
            self.spots.push(Spot { id: tile.who.id.clone(), rect: c.rect(x, y, slot - GAP * tile.here, h), face });
            if tile.open > 0.2 {
                reveal = Some((x + self.scroll.pos, x + self.scroll.pos + w));
            }
            centers.push((mid - w / 2.0 + card / 2.0, rise));
            x += slot;
        }
        self.paint_links(c, &tiles, &centers, floor + 2.0);
        self.scroll.target = self.scroll.target.clamp(0.0, overflow);
        if overflow > 1.0 {
            // 攤開的卡要整張看得到
            if let Some((left, right)) = reveal {
                let (least, most) = (right - PAD - room, left - PAD);
                self.scroll.target = self.scroll.target.clamp(least.min(most), most).clamp(0.0, overflow);
            }
            let night = Color32::from_rgb(14, 14, 18);
            for (hidden, edge, inner) in [(self.scroll.pos, 0.0, 34.0), (overflow - self.scroll.pos, size.x, size.x - 34.0)] {
                let k = smoothstep(0.0, 24.0, hidden);
                let (x0, x1) = (c.pos(edge, 0.0).x, c.pos(inner, 0.0).x);
                let mut fade = egui::Mesh::default();
                for y in [c.pos(0.0, 0.0).y, c.pos(0.0, size.y).y] {
                    fade.colored_vertex(Pos2::new(x0, y), alpha(night, 0.95 * k));
                    fade.colored_vertex(Pos2::new(x1, y), Color32::TRANSPARENT);
                }
                fade.add_triangle(0, 1, 2);
                fade.add_triangle(1, 3, 2);
                c.painter.add(egui::Shape::mesh(self.frame.apply(&fade)));
            }
        }
        self.paint_chats(c, size);
    }

    /// 主導者 → 隊友的連線：同一位主導者共用一條主幹，光點沿線流動；有對話時整條亮起來。
    fn paint_links(&mut self, c: &Card, tiles: &[Tile], centers: &[(f32, f32)], y: f32) {
        let levels: Vec<u8> = self.stage.actors.iter().map(|a| a.level).collect();
        let deepest = levels.iter().copied().max().unwrap_or(0);
        for (i, lead) in tiles.iter().enumerate() {
            let depth = 11.0 + 8.0 * (deepest.saturating_sub(levels.get(i).copied().unwrap_or(0) + 1)) as f32;
            let mut from = centers[i].0;
            let mut first = true;
            for (j, kid) in tiles.iter().enumerate().filter(|(_, t)| t.helper && t.who.parent.as_ref() == Some(&lead.who.id)) {
                let (to, rise) = centers[j];
                let c = &c.faded(rise * centers[i].1);
                let (a, b) = (lead.look.accent, kid.look.accent);
                let talk = self.partner(&kid.who.id).filter(|(id, ..)| *id == lead.who.id);
                let hot = talk.map_or(0.0, |(_, _, age)| smoothstep(0.0, 0.3, age) * smoothstep(CHAT_END, CHAT_END - 1.5, age));
                let idle = kid.exit.is_some();
                // 第一位從主導者身上拉線，後面的接在主幹上，重疊處才不會越疊越亮。
                let trunk = elbow(from, to, y, depth, first);
                c.path(&trunk, 1.6 + 0.8 * hot, alpha(mix(a, b, 0.6), if idle { 0.25 } else { 0.5 + 0.5 * hot }));
                c.circle(to, y, 2.4, alpha(b, 0.9));
                (from, first) = (to, false);
                // 光點走完整條路；隊友回話時反過來跑。
                let whole = elbow(centers[i].0, to, y, depth, true);
                let back = talk.is_some_and(|(_, speaking, _)| speaking);
                if !idle {
                    for n in 0..2 {
                        let k = (self.t * (0.38 + 0.5 * hot) + n as f32 / 2.0 + j as f32 * 0.21).fract();
                        let p = along(&whole, if back { 1.0 - k } else { k });
                        let fade = (k * PI).sin();
                        c.glow(p.0, p.1, 6.0 + 3.0 * hot, alpha(mix(a, b, k), 0.6 * fade));
                        c.circle(p.0, p.1, 1.8, alpha(Color32::WHITE, fade));
                    }
                }
            }
            if !first {
                c.faded(centers[i].1).circle(centers[i].0, y, 2.8, lead.look.accent);
            }
        }
    }

    /// 回傳臉在畫面上的位置。`card` 是人物那一側的寬度，其餘是攤開的細節。
    #[allow(clippy::too_many_arguments)]
    fn paint_tile(&mut self, c: &Card, tile: &Tile, x: f32, y: f32, w: f32, h: f32, card: f32) -> Pos2 {
        let t = self.t;
        let accent = if tile.asking { theme::YELLOW } else { tile.look.accent };
        let hover = self.hovered(c, x, y, w, h);
        let lift = c.painter.ctx().animate_bool_with_time(egui::Id::new(("tile", &tile.who.id)), hover, 0.14);
        let resting = tile.mood == Mood::Sleep;
        let night = Color32::from_rgb(17, 17, 23);
        let top = y + PEEK;
        let mask = Mask { rect: c.rect(x, y, w, h), radius: 16.0 * c.s };
        // 卡面：上半留給角色，頭可以探出卡片上緣。
        c.vgrad(x, top, w, h - PEEK, 16.0, mix(night, accent, 0.44 + 0.10 * lift), mix(night, accent, 0.10));
        let mid = x + card / 2.0;
        // 帽子、耳朵高的角色臉要放低一點，頭頂才不會被島的上緣切掉。
        let scale = if tile.helper { 0.31 } else { 0.36 };
        let reach = (tile.look.figure.face.y * scale).min(66.0);
        let local = (mid, y + reach.max(46.0) + 4.0);
        // 背景跟著滑鼠往反方向挪一點，有前後距離感。
        let sway = self.cursor.filter(|_| hover).map_or(0.0, |p| ((p.x - c.pos(mid, 0.0).x) / 90.0).clamp(-1.0, 1.0) * -5.0);
        c.glow(mid + sway, y + 74.0, card * 0.48, alpha(accent, 0.30));
        let seed = seed(&tile.who.id);
        let sky = Rect::from_min_size(Pos2::new(x + 3.0, top + 3.0), Vec2::new(card - 6.0, h - PEEK - 60.0));
        ambience::draw(&c.shifted(sway, 0.0), sky, local, tile.mood, t + (seed % 97) as f32, accent, seed);

        let face = c.pos(local.0, local.1);
        let tint = if resting { Color32::from_gray(190) } else { Color32::WHITE };
        let cut = Mask { rect: c.rect(x, y, card.min(w), h), radius: 16.0 * c.s };
        // 攤開時人物右側淡出，頭髮和裙襬才不會壓到旁邊的字。
        let fade = (tile.open > 0.02).then(|| (c.pos(x + card - 14.0, 0.0).x, c.pos(x + card + 4.0, 0.0).x));
        let stand = Stand { face, scale: scale * c.s, bake: 0.36, tint, mask: cut, fade };
        let mood = match self.partner(&tile.who.id) {
            Some((_, true, age)) if age < 2.6 => Mood::Talk,
            Some((_, false, age)) if (LAND..2.6).contains(&age) => Mood::Listen,
            _ => tile.mood,
        };
        self.act(&tile.who, View::Panel, mood, face, |p, lib| p.draw(&c.painter, lib, stand));

        // 文字底：由透明漸暗，疊在立繪下緣。
        let inner = card - 20.0;
        let lines = c.wrap(&tile.who.title, 12.0, W::Semibold, inner, 2);
        let bottom = y + h;
        let title = bottom - 31.0 - (lines.len() as f32 - 1.0) * 15.0;
        scrim(c, x, title - 62.0, w, title - 16.0, bottom, alpha(mix(night, accent, 0.12), 0.93), mask);
        // 換動作時一道光掃過卡面
        let sweep = ambience::sheen(c, Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, h - PEEK)), (t - tile.changed) / 0.75, alpha(mix(accent, Color32::WHITE, 0.6), 0.20));
        c.painter.add(egui::Shape::mesh(mask.apply(&sweep)));

        // 頭旁的小符號：換動作時彈一下
        let pop = ease_out_back((t - tile.changed) / 0.4);
        let (ex, ey) = (x + card - 20.0, y + 30.0);
        if tile.exit.is_none_or(|e| e.failed.is_none()) {
            emote::draw(&c.scaled(ex, ey, 0.4 + 0.6 * pop), ex, ey, tile.mood, t, accent);
        }

        let soft = mix(accent, Color32::WHITE, 0.45);
        let model = model_name(&tile.who.model);
        c.text(x + 10.0, title - 15.0, &c.fit(&model, 10.0, W::Semibold, inner), 10.0, W::Semibold, soft, H::Left);
        for (i, line) in lines.iter().enumerate() {
            c.text(x + 10.0, title + i as f32 * 15.0, line, 12.0, W::Semibold, theme::WHITE, H::Left);
        }
        let line_y = bottom - 13.0;
        // 縮窄時時間先讓位給動作；攤開後仍看得到。
        let clock = if inner > 92.0 { c.text(x + card - 10.0, line_y, &tile.clock, 10.5, W::Regular, theme::DIM, H::Right) } else { 0.0 };
        let k = ease_in_out((t - tile.changed) / 0.36);
        for (text, show, dy) in [(&tile.before, 1.0 - 1.6 * k, -8.0 * k), (&tile.doing, 1.6 * k - 0.6, 8.0 * (1.0 - k))] {
            if show > 0.0 && !text.is_empty() {
                let text = c.fit(text, 11.0, W::Regular, inner - clock - 6.0);
                c.faded(show).text(x + 10.0, line_y + dy, &text, 11.0, W::Regular, soft, H::Left);
            }
        }
        if let Some(plan) = tile.plan {
            progress(c, x + 10.0, bottom - 7.0, inner, plan, tile.progress, accent, t, tile.ticked);
        }
        if tile.open > 0.05 {
            let detail = c.clipped(x, y, w, h).faded(smoothstep(0.35, 0.95, tile.open)).shifted((1.0 - tile.open.min(1.0)) * 16.0, 0.0);
            self.paint_detail(&detail, tile, x + card + 8.0, top, DETAIL_W - 20.0, h - PEEK);
        }
        if let Some(Exit { at, failed: Some(failed) }) = tile.exit {
            self.paint_exit(c, (ex, ey), t - at, failed);
        }
        if tile.asking {
            let beat = 0.5 + 0.5 * (t * 4.0).sin();
            c.stroke(x, top, w, h - PEEK, 16.0, 1.6, alpha(theme::YELLOW, 0.55 + 0.45 * beat));
        } else if lift > 0.01 {
            c.stroke(x + 0.5, top + 0.5, w - 1.0, h - PEEK - 1.0, 15.5, 1.0, alpha(soft, 0.45 * lift));
        }
        if hover && self.clicked {
            self.open(&tile.who);
        }
        face
    }

    /// 攤開後的右半邊：現在的待辦，下面接著說過的話與做過的步驟。
    fn paint_detail(&mut self, c: &Card, tile: &Tile, x: f32, y: f32, w: f32, h: f32) {
        let accent = tile.look.accent;
        let soft = mix(accent, Color32::WHITE, 0.45);
        // 哪個專案、在哪台電腦
        let place = [Some(tile.project.as_str()), tile.who.home.as_ref().map(|h| h.name.as_str())];
        let place = place.into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("・");
        c.text(x, y + 20.0, &c.fit(&place, 10.5, W::Regular, w), 10.5, W::Regular, theme::GRAY, H::Left);
        let mut row = y + 39.0;
        if let Some(todo) = tile.todo.as_ref().filter(|_| tile.exit.is_none()) {
            for line in c.wrap(todo, 12.0, W::Semibold, w, 2) {
                c.text(x, row, &line, 12.0, W::Semibold, theme::WHITE, H::Left);
                row += 16.0;
            }
            row += 5.0;
        }

        const ROW: f32 = 18.5;
        let last = y + h - 10.0;
        let chats: Vec<(Persona, bool, String, f32)> = self
            .log
            .iter()
            .rev()
            .filter(|m| m.at <= self.t && (m.from.id == tile.who.id || m.to.id == tile.who.id))
            .take(2)
            .map(|m| {
                let out = m.from.id == tile.who.id;
                (if out { m.to.clone() } else { m.from.clone() }, out, if m.text.is_empty() { m.to.title.clone() } else { m.text.clone() }, m.at)
            })
            .collect();
        for (who, out, text, at) in chats {
            // 剛說的話從旁邊滑進來
            let k = ease_out_cubic((self.t - at) / 0.4);
            let c = &c.faded(k).shifted((1.0 - k) * if out { 14.0 } else { -14.0 }, 0.0);
            let look = self.stage.look(&who);
            let cy = row - 4.0;
            c.circle(x + 7.0, cy, 7.5, mix(look.accent, Color32::from_rgb(20, 20, 26), 0.55));
            Puppet::new(look.figure, look.variant, look.accent, seed(&who.id)).draw_avatar(&c.painter, &mut self.library, c.pos(x + 7.0, cy), 7.0, 13.0, Color32::WHITE);
            // 箭頭指向聽的人
            let dir = if out { -1.0 } else { 1.0 };
            let ax = x + 21.0;
            c.path(&[(ax - 2.0 * dir, cy - 3.0), (ax + 1.5 * dir, cy), (ax - 2.0 * dir, cy + 3.0)], 1.5, look.accent);
            c.text(x + 29.0, row, &c.fit(&text, 11.0, W::Regular, w - 29.0), 11.0, W::Regular, Color32::from_rgb(226, 226, 234), H::Left);
            row += ROW;
        }
        // 步驟時間軸：最上面是最新的
        let steps: Vec<&Step> = tile.steps.iter().take(((last - row) / ROW + 1.0).max(0.0) as usize).collect();
        for (i, step) in steps.iter().enumerate() {
            let cy = row - 4.0;
            let live = i == 0 && step.text == tile.doing;
            if i + 1 < steps.len() {
                c.seg((x + 7.0, cy + 5.0), (x + 7.0, cy + ROW - 5.0), 1.2, alpha(accent, 0.35));
            }
            if live {
                c.circle(x + 7.0, cy, 3.4 + 3.0 * (self.t * 1.2).fract(), alpha(accent, 0.45 * (1.0 - (self.t * 1.2).fract())));
            }
            c.circle(x + 7.0, cy, if live { 3.4 } else { 2.4 }, alpha(accent, if live { 1.0 } else { 0.6 }));
            let times = if step.times > 1 { c.text(x + w, row, &format!("×{}", step.times), 10.0, W::Regular, theme::DIM, H::Right) + 6.0 } else { 0.0 };
            let color = if live { soft } else { mix(Color32::from_rgb(214, 214, 222), theme::GRAY, i as f32 / 4.0) };
            c.text(x + 18.0, row, &c.fit(&step.text, 11.0, W::Regular, w - 18.0 - times), 11.0, W::Regular, color, H::Left);
            row += ROW;
        }
    }

    /// 下台：成功打勾、失敗打叉，外圈盪開。
    fn paint_exit(&self, c: &Card, (x, y): (f32, f32), age: f32, failed: bool) {
        let color = if failed { theme::RED } else { theme::GREEN };
        let k = ease_out_back(age / 0.45);
        let wave = ease_out_cubic(age / 0.9);
        c.ring_centered(x, y, 12.0 + 40.0 * wave, 3.0 * (1.0 - wave) + 0.1, alpha(color, 0.9 * (1.0 - wave)));
        let c = &c.scaled(x, y, k.max(0.01));
        c.circle(x, y, 12.0, color);
        if failed {
            for s in [-1.0, 1.0] {
                c.seg((x - 4.0, y - 4.0 * s), (x + 4.0, y + 4.0 * s), 2.6, Color32::WHITE);
            }
            return;
        }
        check(c, x, y, 12.0, (age - 0.22) / 0.4, 2.6, Color32::WHITE);
        for i in 0..8 {
            let a = i as f32 / 8.0 * TAU + 0.3;
            let d = 15.0 + 24.0 * wave;
            emote::star(c, x + a.cos() * d, y + a.sin() * d, 6.0 * (1.0 - wave), Color32::from_rgb(255, 226, 140));
        }
    }

    /// 卡片之間正在進行的對話。
    fn paint_chats(&mut self, c: &Card, size: Vec2) {
        let t = self.t;
        let mut shown: Vec<Rect> = Vec::new();
        for chat in self.log.iter().rev().filter(|m| m.live && (0.0..CHAT_END).contains(&(t - m.at))) {
            let place = |id: &str| self.spots.iter().find(|s| s.id == id).map(|s| (c.to_local(s.face), c.to_local(s.rect.center())));
            let (Some((from, _)), Some((to, _))) = (place(&chat.from.id), place(&chat.to.id)) else { continue };
            let age = t - chat.at;
            let look = |who: &Persona| self.stage.actors.iter().find(|a| a.agent.who.id == who.id).map(|_| figure_of(who).theme);
            let tint = look(&chat.from).unwrap_or(Color32::WHITE);
            let flight = ((age - LIFT) / (LAND - LIFT)).clamp(0.0, 1.0);
            let arc = |k: f32| (lerp(from.x, to.x, k), lerp(from.y, to.y, k) - 44.0 * (k * PI).sin());
            if flight > 0.0 && flight < 1.0 {
                let k = ease_in_out(flight);
                for i in 1..8 {
                    let p = arc((k - i as f32 * 0.028).max(0.0));
                    emote::star(c, p.0, p.1 + 2.0, 4.4 - i as f32 * 0.5, alpha(tint, 0.85 - i as f32 * 0.1));
                }
                let p = arc(k);
                c.glow(p.0, p.1, 24.0, alpha(tint, 0.6));
                emote::parcel(c, p.0, p.1, chat.kind, tint);
            } else if flight >= 1.0 {
                emote::burst(c, to.x, to.y, (age - LAND) / 0.9, chat.kind);
            }
            // 說的話掛在說話的人下面；同時好幾段時不互相蓋住。
            let grow = ease_out_back(age / 0.35);
            let show = smoothstep(0.0, 0.15, age) * smoothstep(CHAT_END, CHAT_END - 0.4, age);
            let text = if chat.text.is_empty() { &chat.to.title } else { &chat.text };
            const BW: f32 = 164.0;
            let lines = c.wrap(text, 11.5, W::Regular, BW - 22.0, 3);
            let wide = lines.iter().map(|l| c.text_w(l, 11.5, W::Regular)).fold(0.0, f32::max) + 22.0;
            let tall = lines.len() as f32 * 16.0 + 13.0;
            let bx = (from.x - wide / 2.0).clamp(8.0, size.x - wide - 8.0);
            let by = from.y + 38.0;
            let area = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(wide, tall));
            if shown.iter().any(|r| r.expand(3.0).intersects(area)) {
                continue;
            }
            shown.push(area);
            let b = c.faded(show).scaled(from.x, by, 0.6 + 0.4 * grow);
            let paper = Color32::from_rgb(250, 249, 255);
            b.poly(&[(from.x - 6.0, by + 2.0), (from.x, by - 8.0), (from.x + 6.0, by + 2.0)], paper);
            b.fill(bx, by, wide, tall, 12.0, paper);
            type_out(&b, bx + 11.0, by + 17.0, &lines, 11.5, 16.0, Color32::from_rgb(44, 40, 58), age - 0.15);
        }
    }
}

/// 待辦進度：項目不多時一格一格畫，完成的那格會亮一下。
#[allow(clippy::too_many_arguments)]
fn progress(c: &Card, x: f32, y: f32, w: f32, (done, all): (u32, u32), k: f32, color: Color32, t: f32, ticked: f32) {
    let flash = 1.0 - ease_out_cubic((t - ticked) / 0.9);
    let cells = if all <= 10 { all.max(1) } else { 1 };
    let gap = 2.5;
    let cell = (w - gap * (cells - 1) as f32) / cells as f32;
    for i in 0..cells {
        let cx = x + i as f32 * (cell + gap);
        let full = (k * cells as f32 - i as f32).clamp(0.0, 1.0);
        c.fill(cx, y, cell, 2.6, 1.3, alpha(Color32::WHITE, 0.14));
        if full > 0.01 {
            c.fill(cx, y, (cell * full).max(2.6), 2.6, 1.3, color);
        }
        // 正在做的那格輕輕呼吸
        if cells > 1 && i == done {
            c.fill(cx, y, cell, 2.6, 1.3, alpha(color, 0.25 + 0.25 * (t * 3.0).sin()));
        }
    }
    if flash > 0.01 && done > 0 {
        let end = x + w * done as f32 / all.max(1) as f32;
        c.glow(end - 3.0, y + 1.3, 20.0, alpha(mix(color, Color32::WHITE, 0.5), flash));
        emote::star(c, end - 3.0, y + 1.3, 10.0 * flash, Color32::WHITE);
    }
}

/// 由主導者往下、橫走、再往上接到隊友的圓角折線。`drop` 為假時從主幹中途開始。
fn elbow(from: f32, to: f32, y: f32, depth: f32, drop: bool) -> Vec<(f32, f32)> {
    let dir = (to - from).signum();
    let r = depth.min(9.0).min((to - from).abs() / 2.0);
    let low = y + depth;
    let mut out = Vec::new();
    if drop {
        out.push((from, y));
        out.extend((0..=8).map(|i| {
            let a = i as f32 / 8.0 * PI / 2.0;
            (from + dir * r * (1.0 - a.cos()), low - r + r * a.sin())
        }));
    } else {
        out.push((from - dir * r, low));
    }
    out.extend((0..=8).map(|i| {
        let a = i as f32 / 8.0 * PI / 2.0;
        (to - dir * r * (1.0 - a.sin()), low - r + r * a.cos())
    }));
    out.push((to, y));
    out
}

/// 折線上走到 `k` 比例的位置。
fn along(line: &[(f32, f32)], k: f32) -> (f32, f32) {
    let len = |w: &[(f32, f32)]| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
    let mut left = line.windows(2).map(len).sum::<f32>() * k;
    for w in line.windows(2) {
        let l = len(w);
        if left <= l && l > 0.0 {
            return (lerp(w[0].0, w[1].0, left / l), lerp(w[0].1, w[1].1, left / l));
        }
        left -= l;
    }
    *line.last().expect("折線不是空的")
}

