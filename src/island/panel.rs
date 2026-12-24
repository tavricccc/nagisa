//! 展開的面板：每人一張卡。滑鼠停在誰身上，誰的卡就攤開，看得到她在想什麼、說了什麼、待辦與跟誰說過話；
//! 面板開著時，代理之間的對話直接在卡片之間飛。
use super::*;
use crate::ambience;
use crate::emote;
use crate::skin::legible;
use crate::upstream::anim::{ease_in_out, ease_out_back, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, check, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

const CARD_W: f32 = 138.0;
const CARD_H: f32 = 200.0;
const HELPER_W: f32 = 120.0;
/// 卡片攤開後多出來的寬度
const DETAIL_W: f32 = 236.0;
const GAP: f32 = 8.0;
/// 同一組人站在同一塊底座上：底座比卡片大一圈，和別組離遠一點
const TRAY: f32 = 6.0;
const TRAY_GAP: f32 = 20.0;
/// 清單一行的高度
const ROW: f32 = 23.0;
/// 思考與說的話：一行的高度、兩段之間的空隙
const LINE: f32 = 16.0;
const BREAK: f32 = 5.0;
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
    todos: Vec<Todo>,
    words: Vec<Words>,
    action: Option<String>,
    focus: f32,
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
        let (cards, detail) = actors.fold((0.0, 0.0), |(c, d), a| (c + base(a.helper), d + DETAIL_W * a.open.target));
        let gaps: f32 = self.gaps().iter().sum();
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
                todos: a.agent.todos.clone(),
                words: a.agent.words.clone(),
                action: a.agent.action.clone(),
                focus: a.focus.pos,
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
                mood: Mood::Listen,
                doing: format!("{}前完成", elapsed(((self.t - at) * 1000.0) as i64)),
                before: String::new(),
                changed: f32::NEG_INFINITY,
                clock: String::new(),
                todos: Vec::new(),
                words: Vec::new(),
                action: None,
                focus: 0.0,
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
        let width = |(a, gap): (&Actor, f32)| (base(a.helper) * pick(&self.squeeze) + DETAIL_W * pick(&a.open) + gap) * pick(&a.presence);
        self.stage.actors.iter().zip(self.gaps()).map(width).sum()
    }

    /// 每張卡右邊的間距；最後一張是 0。
    fn gaps(&self) -> Vec<f32> {
        let actors = &self.stage.actors;
        let team = |i: usize| actors[i].helper || actors.get(i + 1).is_some_and(|n| n.helper);
        (0..actors.len())
            .map(|i| match actors.get(i + 1) {
                None => 0.0,
                Some(next) if next.helper => TRAY,
                Some(_) if team(i) || team(i + 1) => TRAY_GAP,
                Some(_) => GAP,
            })
            .collect()
    }

    pub(super) fn panel_size(&self, goal: bool) -> Vec2 {
        if self.stage.actors.is_empty() && self.recent.is_empty() {
            return Vec2::new(PANEL_MIN, 64.0);
        }
        let w = (self.row_width(goal) + PAD * 2.0).clamp(self.floor.max(PANEL_MIN), PANEL_MAX);
        Vec2::new(w, PAD + CARD_H + PAD)
    }

    pub(super) fn paint_panel(&mut self, c: &Card) {
        let tiles = self.tiles();
        let size = self.panel_size(false);
        self.spots.clear();
        if tiles.is_empty() {
            c.centered_text(size.x / 2.0, size.y / 2.0, "沒有人在工作", 14.0, W::Semibold, c.skin.body, H::Center);
            return;
        }
        let row = self.row_width(false);
        let room = size.x - PAD * 2.0;
        let overflow = (row - room).max(0.0);
        let mut x = PAD + (room - row).max(0.0) / 2.0 - self.scroll.pos.clamp(0.0, overflow);
        let squeeze = self.squeeze.pos;
        let floor = PAD + CARD_H;
        let mut reveal = None;
        let gaps = if self.stage.actors.is_empty() { vec![GAP; tiles.len()] } else { self.gaps() };
        // 依序升起；新來的人從下面冒出來，離開的人沉下去。
        let rise = |i: usize| ease_out_cubic(((self.blend * 1.5) - i as f32 * 0.09).clamp(0.0, 1.0)) * tiles[i].here.min(1.0);
        let slots: Vec<(f32, f32)> = tiles
            .iter()
            .zip(&gaps)
            .map(|(tile, gap)| {
                let (left, w) = (x, (base(tile.helper) * squeeze + DETAIL_W * tile.open) * tile.here);
                x += w + gap * tile.here;
                (left, w)
            })
            .collect();
        let rises: Vec<f32> = (0..tiles.len()).map(rise).collect();
        self.paint_trays(c, &tiles, &slots, &rises);
        for (i, tile) in tiles.iter().enumerate() {
            let card = base(tile.helper) * squeeze;
            let w = card + DETAIL_W * tile.open;
            let (left, slot) = slots[i];
            let mid = left + slot / 2.0;
            let y = floor - CARD_H + (1.0 - rises[i]) * 30.0;
            let tc = c.faded(rises[i]).scaled(mid, y + CARD_H, 0.82 + 0.18 * tile.here.min(1.04));
            let face = self.paint_tile(&tc, tile, mid - w / 2.0, y, w, CARD_H, card);
            self.spots.push(Spot { id: tile.who.id.clone(), rect: c.rect(left, y, slot, CARD_H), face });
            if tile.open > 0.2 {
                reveal = Some((left + self.scroll.pos, left + self.scroll.pos + w));
            }
        }
        self.scroll.target = self.scroll.target.clamp(0.0, overflow);
        if overflow > 1.0 {
            // 攤開的卡要整張看得到
            if let Some((left, right)) = reveal {
                let (least, most) = (right - PAD - room, left - PAD);
                self.scroll.target = self.scroll.target.clamp(least.min(most), most).clamp(0.0, overflow);
            }
            let night = c.skin.raised;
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

    /// 主導者與她的隊友共用一塊底座；彼此說話時亮一點。
    fn paint_trays(&self, c: &Card, tiles: &[Tile], slots: &[(f32, f32)], rises: &[f32]) {
        for group in self.stage.groups().into_iter().filter(|g| g.len() > 1) {
            let talk = group.clone().filter_map(|i| self.partner(&tiles[i].who.id)).map(|(_, _, age)| smoothstep(0.0, 0.3, age) * smoothstep(CHAT_END, CHAT_END - 1.5, age)).fold(0.0, f32::max);
            let (first, last) = (group.start, group.end - 1);
            let left = slots[first].0 - TRAY;
            let right = slots[last].0 + slots[last].1 + TRAY;
            // 只剩主導者時底座跟著隊友一起退場
            let here = group.clone().skip(1).map(|i| tiles[i].here.min(1.0)).fold(0.0, f32::max);
            let top = PAD + PEEK - TRAY;
            let accent = tiles[first].look.accent;
            c.faded(rises[first] * here).fill(left, top, right - left, CARD_H - PEEK + TRAY * 2.0, 16.0 + TRAY, mix(c.skin.raised, accent, 0.17 + 0.13 * talk));
        }
    }

    /// 回傳臉在畫面上的位置。`card` 是人物那一側的寬度，其餘是攤開的細節。
    #[allow(clippy::too_many_arguments)]
    fn paint_tile(&mut self, c: &Card, tile: &Tile, x: f32, y: f32, w: f32, h: f32, card: f32) -> Pos2 {
        let t = self.t;
        let accent = if tile.asking { theme::YELLOW } else { tile.look.accent };
        let hover = self.hovered(c, x, y, w, h);
        let lift = c.painter.ctx().animate_bool_with_time(egui::Id::new(("tile", &tile.who.id)), hover, 0.14);
        let night = c.skin.raised;
        let top = y + PEEK;
        let mask = Mask { rect: c.rect(x, y, w, h), radius: 16.0 * c.s };
        // 卡面：上半留給角色，頭可以探出卡片上緣。
        c.vgrad(x, top, w, h - PEEK, 16.0, mix(night, accent, 0.40 + 0.10 * lift), mix(night, accent, 0.10));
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
        let cut = Mask { rect: c.rect(x, y, card.min(w), h), radius: 16.0 * c.s };
        // 攤開時人物右側淡出，頭髮和裙襬才不會壓到旁邊的字。
        let fade = (tile.open > 0.02).then(|| (c.pos(x + card - 14.0, 0.0).x, c.pos(x + card + 4.0, 0.0).x));
        let stand = Stand { face, scale: scale * c.s, bake: 0.36, tint: Color32::WHITE, mask: cut, fade };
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
        let title = bottom - 30.0 - (lines.len() as f32 - 1.0) * 15.0;
        scrim(c, x, title - 62.0, w, title - 16.0, bottom, alpha(c.skin.card(accent), 0.93), mask);
        // 換動作時一道光掃過卡面
        let sweep = ambience::sheen(c, Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, h - PEEK)), (t - tile.changed) / 0.75, alpha(mix(accent, Color32::WHITE, 0.6), 0.20));
        c.painter.add(egui::Shape::mesh(mask.apply(&sweep)));

        // 頭旁的小符號：換動作時彈一下
        let pop = ease_out_back((t - tile.changed) / 0.4);
        let (ex, ey) = (x + card - 20.0, y + 30.0);
        if tile.exit.is_none_or(|e| e.failed.is_none()) {
            emote::draw(&c.scaled(ex, ey, 0.4 + 0.6 * pop), ex, ey, tile.mood, t, accent);
        }

        let soft = c.skin.soft(accent);
        let model = model_name(&tile.who.model);
        c.text(x + 10.0, title - 15.0, &c.fit(&model, 10.0, W::Semibold, inner), 10.0, W::Semibold, soft, H::Left);
        for (i, line) in lines.iter().enumerate() {
            c.text(x + 10.0, title + i as f32 * 15.0, line, 12.0, W::Semibold, c.skin.text, H::Left);
        }
        let line_y = bottom - 13.0;
        // 縮窄時時間先讓位給動作；攤開後仍看得到。
        let clock = if inner > 92.0 { c.text(x + card - 10.0, line_y, &tile.clock, 10.5, W::Regular, c.skin.dim, H::Right) } else { 0.0 };
        let k = ease_in_out((t - tile.changed) / 0.36);
        for (text, show, dy) in [(&tile.before, 1.0 - 1.6 * k, -8.0 * k), (&tile.doing, 1.6 * k - 0.6, 8.0 * (1.0 - k))] {
            if show > 0.0 && !text.is_empty() {
                let text = c.fit(text, 11.0, W::Regular, inner - clock - 6.0);
                c.faded(show).text(x + 10.0, line_y + dy, &text, 11.0, W::Regular, soft, H::Left);
            }
        }
        if tile.open > 0.05 {
            let detail = c.clipped(x, y, w, h).faded(smoothstep(0.35, 0.95, tile.open)).shifted((1.0 - tile.open.min(1.0)) * 16.0, 0.0);
            self.paint_detail(&detail, tile, x + card + 10.0, top, DETAIL_W - 24.0, h - PEEK);
        }
        if let Some(Exit { at, failed: Some(failed) }) = tile.exit {
            self.paint_exit(c, (ex, ey), t - at, failed);
        }
        if tile.asking {
            let beat = 0.5 + 0.5 * (t * 4.0).sin();
            c.stroke(x, top, w, h - PEEK, 16.0, 1.6, alpha(theme::YELLOW, 0.55 + 0.45 * beat));
        }
        if hover && self.clicked {
            self.open(&tile.who);
        }
        face
    }

    /// 攤開後的右半邊：她的思考與說的話、自己列的待辦（沒有就放最近一個動作），底下是最近跟誰說過話。
    fn paint_detail(&mut self, c: &Card, tile: &Tile, x: f32, y: f32, w: f32, h: f32) {
        // 哪個專案、在哪台電腦
        let place = [Some(tile.project.as_str()), tile.who.home.as_ref().map(|h| h.name.as_str())];
        let place = place.into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("・");
        let on = mix(c.skin.raised, tile.look.accent, 0.40);
        let quiet = legible(c.skin.gray, on);
        let done = tile.todos.iter().filter(|t| t.state == Progress::Done).count();
        let count = if tile.todos.is_empty() { 0.0 } else { c.text(x + w, y + 21.0, &format!("{done}/{}", tile.todos.len()), 11.0, W::Semibold, quiet, H::Right) + 8.0 };
        c.text(x, y + 21.0, &c.fit(&place, 11.0, W::Regular, w - count), 11.0, W::Regular, quiet, H::Left);

        let mut bottom = y + h - 8.0;
        let chats: Vec<(Persona, bool, String, f32)> = self
            .log
            .iter()
            .rev()
            .filter(|m| m.at <= self.t && (m.from.id == tile.who.id || m.to.id == tile.who.id))
            .take(if tile.todos.is_empty() { 2 } else { 1 })
            .map(|m| {
                let out = m.from.id == tile.who.id;
                (if out { m.to.clone() } else { m.from.clone() }, out, if m.text.is_empty() { m.to.title.clone() } else { m.text.clone() }, m.at)
            })
            .collect();
        for (who, out, text, at) in chats {
            bottom -= ROW;
            self.paint_note(c, &who, out, &text, at, (x, bottom, w));
        }
        let area = Rect::from_min_max(Pos2::new(x, y + 30.0), Pos2::new(x + w, bottom));
        if tile.todos.is_empty() {
            let mut room = area;
            if let Some(action) = &tile.action {
                room.max.y -= ROW;
                let live = *action == tile.doing;
                if live {
                    highlight(c, area, room.max.y, tile.look.accent);
                }
                self.paint_row(c, area.left(), room.max.y, area.width(), action, if live { Progress::Doing } else { Progress::Done }, 1.0, tile.look.accent);
            }
            self.paint_words(c, tile, room, usize::MAX);
        } else {
            let mut rest = area;
            rest.min.y = self.paint_words(c, tile, area, 2);
            self.paint_todos(c, tile, rest);
        }
    }

    /// 說過的一句話：頭像、方向、內容。
    fn paint_note(&mut self, c: &Card, who: &Persona, out: bool, text: &str, at: f32, (x, y, w): (f32, f32, f32)) {
        // 剛說的話從旁邊滑進來
        let k = ease_out_cubic((self.t - at) / 0.4);
        let c = &c.faded(k).shifted((1.0 - k) * if out { 14.0 } else { -14.0 }, 0.0);
        let look = self.stage.look(who);
        let cy = y + ROW / 2.0;
        c.circle(x + 7.0, cy, 8.0, mix(look.accent, c.skin.base, 0.55));
        Puppet::new(look.figure, look.variant, look.accent, seed(&who.id)).draw_avatar(&c.painter, &mut self.library, c.pos(x + 7.0, cy), 7.5 * c.s, 13.0, Color32::WHITE);
        // 箭頭指向聽的人
        let dir = if out { -1.0 } else { 1.0 };
        let ax = x + 22.0;
        c.path(&[(ax - 2.0 * dir, cy - 3.0), (ax + 1.5 * dir, cy), (ax - 2.0 * dir, cy + 3.0)], 1.5, c.skin.soft(look.accent));
        c.centered_text(x + 30.0, cy, &c.fit(text, 11.0, W::Regular, w - 30.0), 11.0, W::Regular, c.skin.body, H::Left);
    }

    /// 待辦清單：做完的打勾退後，正在做的整行亮起來；清單太長時跟著進度捲動。
    fn paint_todos(&self, c: &Card, tile: &Tile, area: Rect) {
        let all = tile.todos.len();
        let room = (area.height() / ROW).floor().max(1.0);
        let current = stage::focus(&tile.todos);
        let top = (tile.focus - 1.0).clamp(0.0, (all as f32 - room).max(0.0));
        let at = |i: f32| area.top() + (i - top) * ROW;
        let c = &c.clipped(area.left() - 8.0, area.top(), area.width() + 16.0, room * ROW);
        if current < all {
            highlight(c, area, at(tile.focus.min(all as f32 - 1.0)), tile.look.accent);
        }
        for (i, todo) in tile.todos.iter().enumerate() {
            let y = at(i as f32);
            // 捲到邊緣的淡掉，不會切半個字
            let seen = smoothstep(-ROW, 0.0, y - area.top()) * smoothstep(room * ROW, (room - 1.0) * ROW, y - area.top());
            if seen < 0.02 {
                continue;
            }
            let state = if i == current { Progress::Doing } else { todo.state };
            // 剛完成的那一項，勾是現在才畫上去的
            let fresh = if i + 1 == current { (self.t - tile.ticked) / 0.45 } else { 1.0 };
            self.paint_row(&c.faded(seen), area.left(), y, area.width(), &todo.text, state, fresh, tile.look.accent);
        }
    }

    /// 最近的思考與說的話，新的在上面；說出口的亮、心裡想的淡。最多 `most` 行，回傳畫到哪個高度。
    fn paint_words(&self, c: &Card, tile: &Tile, area: Rect, most: usize) -> f32 {
        let on = mix(c.skin.raised, tile.look.accent, 0.3);
        let (mut y, mut left) = (area.top(), most);
        for words in &tile.words {
            let room = (((area.bottom() - y) / LINE).max(0.0) as usize).min(left);
            if room == 0 {
                break;
            }
            let color = if words.thought { legible(c.skin.gray, on) } else { c.skin.text };
            let lines = c.wrap(&words.text, 11.5, W::Regular, area.width(), room);
            for line in lines.iter() {
                c.centered_text(area.left(), y + LINE / 2.0, line, 11.5, W::Regular, color, H::Left);
                y += LINE;
            }
            left -= lines.len().min(left);
            y += BREAK;
        }
        y
    }

    /// 清單的一行。`fresh` 0..1 是打勾畫到哪裡。
    #[allow(clippy::too_many_arguments)]
    fn paint_row(&self, c: &Card, x: f32, y: f32, w: f32, text: &str, state: Progress, fresh: f32, accent: Color32) {
        let (ix, cy) = (x + 6.0, y + ROW / 2.0);
        let on = mix(c.skin.raised, accent, 0.3);
        let (weight, color) = match state {
            Progress::Done => {
                let pop = 1.0 + 0.5 * (fresh.clamp(0.0, 1.0) * PI).sin();
                c.circle(ix, cy, 6.5 * pop, mix(on, accent, 0.55));
                check(c, ix, cy, 7.5, fresh, 1.6, legible(c.skin.text, mix(on, accent, 0.55)));
                (W::Regular, legible(c.skin.gray, on))
            }
            Progress::Doing => {
                let a = self.t * 4.0;
                c.ring_centered(ix, cy, 5.6, 1.8, alpha(c.skin.text, 0.22));
                c.arc(ix, cy, 5.6, a, a + 1.9, 1.8, c.skin.text);
                (W::Semibold, c.skin.text)
            }
            Progress::Waiting => {
                c.ring_centered(ix, cy, 5.6, 1.3, alpha(c.skin.text, 0.4));
                (W::Regular, legible(c.skin.body, on))
            }
        };
        c.centered_text(x + 20.0, cy, &c.fit(text, 11.5, weight, w - 20.0), 11.5, weight, color, H::Left);
    }

    /// 調主題時左邊那張預覽卡：有人在場就用她。
    pub(super) fn paint_sample(&mut self, c: &Card) {
        let mut tiles = self.tiles();
        let mut tile = if tiles.is_empty() { sample() } else { tiles.swap_remove(0) };
        (tile.look, tile.open, tile.here, tile.helper, tile.exit) = (self.stage.look(&tile.who), 0.0, 1.0, false, None);
        let c = &c.ghost();
        self.paint_tile(c, &tile, 20.0, PAD, CARD_W, CARD_H, CARD_W);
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
            let tint = self.stage.look(&chat.from).accent;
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
            let paper = c.skin.paper;
            b.poly(&[(from.x - 6.0, by + 2.0), (from.x, by - 8.0), (from.x + 6.0, by + 2.0)], paper);
            b.fill(bx, by, wide, tall, 12.0, paper);
            type_out(&b, bx + 11.0, by + 17.0, &lines, 11.5, 16.0, c.skin.ink, age - 0.15);
        }
    }
}

/// 正在進行的那一行的底色。
fn highlight(c: &Card, area: Rect, y: f32, accent: Color32) {
    c.fill(area.left() - 7.0, y, area.width() + 13.0, ROW, 9.0, alpha(mix(accent, c.skin.text, 0.35), 0.24));
}

/// 沒有人在場時，預覽卡上的樣本。
fn sample() -> Tile {
    let who = Persona { id: "sample".into(), title: "預覽".into(), model: "claude-opus-5-6".into(), ..Default::default() };
    Tile {
        look: Look { figure: figure_of(&who), variant: 0, accent: figure_of(&who).theme },
        who,
        project: String::new(),
        mood: Mood::Write,
        doing: "寫程式".into(),
        before: String::new(),
        changed: f32::NEG_INFINITY,
        clock: String::new(),
        todos: Vec::new(),
        words: Vec::new(),
        action: None,
        focus: 0.0,
        ticked: f32::NEG_INFINITY,
        exit: None,
        asking: false,
        helper: false,
        here: 1.0,
        open: 0.0,
    }
}
