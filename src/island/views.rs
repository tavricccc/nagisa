//! 四種場景的版面：膠囊、面板、提示、對話小劇場。
use super::*;
use crate::emote;
use crate::upstream::anim::{ease_in_out, ease_out_cubic, lerp};
use crate::upstream::paint::{alpha, H};
use crate::upstream::theme::W;
use std::f32::consts::{PI, TAU};

const PILL_H: f32 = 36.0;
const AVATAR: f32 = 13.0;
const HELPER: f32 = 10.0;
const PILL_MAX: usize = 6;

const CARD_W: f32 = 138.0;
const CARD_H: f32 = 200.0;
const HELPER_W: f32 = 120.0;
const HELPER_H: f32 = 178.0;
const GAP: f32 = 8.0;
const PAD: f32 = 14.0;
/// 卡片下方留給隊友連線的高度
const LINK_H: f32 = 16.0;

const ALERT: Vec2 = Vec2::new(500.0, 172.0);
const TALK: Vec2 = Vec2::new(560.0, 190.0);

/// 面板上的一張卡。
struct Tile {
    who: Persona,
    project: String,
    mood: Mood,
    doing: String,
    clock: String,
    plan: Option<(u32, u32)>,
    asking: bool,
    helper: bool,
}

pub(super) fn elapsed(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    match s {
        0..60 => format!("{s} 秒"),
        60..3600 => format!("{} 分", s / 60),
        _ => format!("{} 小時 {} 分", s / 3600, s / 60 % 60),
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `claude-opus-5-6` → `Opus 5.6`，`bazaarlink/deepseek-v4.1-flash-1214:floor` → `Deepseek V4.1 Flash`
pub(super) fn model_name(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model).split(':').next().unwrap_or_default();
    let mut words: Vec<String> = Vec::new();
    for part in name.trim_start_matches("claude-").split(['-', '_', ' ']) {
        let digits = part.chars().all(|c| c.is_ascii_digit() || c == '.');
        if part.is_empty() || (digits && part.len() >= 4) {
            continue;
        }
        match words.last_mut() {
            // 連續的單獨數字是版號：5-6 → 5.6
            Some(last) if digits && last.chars().all(|c| c.is_ascii_digit()) => *last += &format!(".{part}"),
            _ if part.eq_ignore_ascii_case("gpt") => words.push("GPT".into()),
            _ => words.push(part[..1].to_uppercase() + &part[1..]),
        }
        if words.len() == 3 {
            break;
        }
    }
    words.join(" ")
}

impl Island {
    // ---------- 膠囊 ----------

    fn focus(&self) -> Option<&Agent> {
        let agents = &self.snapshot.agents;
        agents.iter().find(|a| a.status == Status::Asking).or_else(|| {
            // 多人同時忙時輪流播報。
            let busy: Vec<&Agent> = agents.iter().filter(|a| a.status == Status::Working).collect();
            if busy.is_empty() { agents.first() } else { Some(busy[(self.t / 3.5) as usize % busy.len()]) }
        })
    }

    fn pill_line(&self) -> String {
        self.focus().map(|a| a.doing.clone()).unwrap_or_default()
    }

    /// 頭像列寬度，與每顆頭像的（中心 x, 半徑）。
    fn pill_heads(&self) -> (f32, Vec<(f32, f32)>) {
        let mut x = 7.0;
        let mut heads = Vec::new();
        for (i, a) in self.snapshot.agents.iter().take(PILL_MAX).enumerate() {
            let r = if a.who.parent.is_some() { HELPER } else { AVATAR };
            if i > 0 {
                // 隊友貼著主導者站，不同組之間留空隙。
                x += if a.who.parent.is_some() { 2.0 } else { 7.0 };
            }
            heads.push((x + r, r));
            x += r * 2.0;
        }
        (x, heads)
    }

    pub(super) fn pill_size(&self) -> Vec2 {
        if self.snapshot.agents.is_empty() {
            return Vec2::new(64.0, 32.0);
        }
        // 中文字寬固定、英數約六成，不需要字型就能估寬，實際繪製再依寬度截斷。
        let text: f32 = self.pill_line().chars().map(|c| if c.is_ascii() { 6.4 } else { 12.2 }).sum();
        let extra = if self.snapshot.agents.len() > PILL_MAX { 24.0 } else { 0.0 };
        Vec2::new(self.pill_heads().0 + extra + 10.0 + text.min(190.0) + 16.0, PILL_H)
    }

    pub(super) fn paint_pill(&mut self, c: &Card) {
        let t = self.t;
        if self.snapshot.agents.is_empty() {
            let center = Pos2::new(20.0, 15.5);
            self.act("idle", &roster::SLEEPY, View::Pill, Mood::Sleep, c.pos(center.x, center.y), |p, lib| {
                c.circle(center.x, center.y, 12.0, Color32::from_rgb(70, 62, 58));
                p.draw_avatar(&c.painter, lib, c.pos(center.x, center.y), 12.0, 12.0, Color32::WHITE);
            });
            emote::draw(c, 45.0, 17.0, Mood::Sleep, t, theme::WHITE);
            return;
        }
        let (end, heads) = self.pill_heads();
        let y = PILL_H / 2.0 - 1.0;
        let agents: Vec<Agent> = self.snapshot.agents.iter().take(PILL_MAX).cloned().collect();
        for (i, (agent, &(x, r))) in agents.iter().zip(&heads).enumerate() {
            let color = figure_of(&agent.who).theme;
            // 隊友與前一位之間的小光點
            if agent.who.parent.is_some() && i > 0 {
                let k = (t * 1.1).fract();
                let from = heads[i - 1];
                c.circle(lerp(from.0 + from.1 * 0.7, x - r * 0.7, k), y + r + 1.5 - 2.0 * (k * PI).sin(), 1.4, alpha(color, (k * PI).sin()));
            }
            self.puppet(&agent.who, View::Pill, agent.mood, c.pos(x, y), |p, lib| {
                c.circle(x, y, r, mix(color, Color32::from_rgb(20, 20, 26), 0.62));
                let tint = if agent.status == Status::Waiting { Color32::from_gray(150) } else { Color32::WHITE };
                p.draw_avatar(&c.painter, lib, c.pos(x, y), r, AVATAR, tint);
            });
            let ring = r + 1.4;
            match (&agent.status, agent.plan) {
                (Status::Asking, _) => c.ring_centered(x, y, ring + 0.6 * (t * 5.0).sin(), 2.0, theme::YELLOW),
                (Status::Waiting, _) => c.ring_centered(x, y, ring, 1.2, alpha(color, 0.35)),
                // 有待辦清單就畫成進度環，沒有就轉圈。
                (_, Some((done, all))) => {
                    c.ring_centered(x, y, ring, 1.6, alpha(color, 0.25));
                    c.arc(x, y, ring, 0.0, TAU * (done as f32 / all as f32).max(0.04), 1.8, color);
                }
                _ => {
                    let a = t * 3.4 + i as f32;
                    c.ring_centered(x, y, ring, 1.4, alpha(color, 0.18));
                    c.arc(x, y, ring, a, a + 1.9, 1.8, color);
                }
            }
        }
        let mut x = end + 10.0;
        let more = self.snapshot.agents.len().saturating_sub(PILL_MAX);
        if more > 0 {
            c.centered_text(x - 3.0, y, &format!("+{more}"), 11.5, W::Semibold, theme::GRAY, H::Left);
            x += 24.0;
        }
        let Some(focus) = self.focus() else { return };
        let asking = focus.status == Status::Asking;
        // 換人播報時文字由下往上換行。
        let turn = (t % 3.5).min(1.0);
        let slide = if asking || self.snapshot.agents.len() < 2 { 1.0 } else { ease_out_cubic(turn * 4.0) };
        let color = if asking { theme::YELLOW } else { Color32::from_rgb(232, 232, 240) };
        let text = c.fit(&focus.doing, 12.0, W::Semibold, 194.0);
        c.faded(slide).centered_text(x, y + (1.0 - slide) * 7.0, &text, 12.0, W::Semibold, color, H::Left);
    }

    // ---------- 面板 ----------

    fn tiles(&self) -> Vec<Tile> {
        let now = now_ms();
        let agents = &self.snapshot.agents;
        let mut tiles: Vec<Tile> = agents
            .iter()
            .map(|a| Tile {
                who: a.who.clone(),
                project: a.project.clone(),
                mood: a.mood,
                doing: a.doing.clone(),
                clock: if a.since > 0 { elapsed(now - a.since) } else { String::new() },
                plan: a.plan,
                asking: a.status == Status::Asking,
                helper: a.who.parent.as_ref().is_some_and(|p| agents.iter().any(|b| b.who.id == *p)),
            })
            .collect();
        if tiles.is_empty() {
            tiles.extend(self.recent.iter().map(|r| Tile {
                who: r.who.clone(),
                project: String::new(),
                mood: Mood::Sleep,
                doing: format!("{}前完成", elapsed(((self.t - r.at) * 1000.0) as i64)),
                clock: String::new(),
                plan: None,
                asking: false,
                helper: false,
            }));
        }
        tiles
    }

    fn row_width(tiles: &[Tile]) -> f32 {
        tiles.iter().map(|t| if t.helper { HELPER_W } else { CARD_W } + GAP).sum::<f32>() - GAP
    }

    pub(super) fn panel_size(&self) -> Vec2 {
        let tiles = self.tiles();
        if tiles.is_empty() {
            return Vec2::new(300.0, 128.0);
        }
        let foot = if tiles.iter().any(|t| t.helper) { LINK_H } else { 0.0 };
        let w = (Self::row_width(&tiles) + PAD * 2.0).clamp(230.0, CANVAS.x - 50.0);
        Vec2::new(w, PAD + CARD_H + foot + PAD)
    }

    pub(super) fn paint_panel(&mut self, c: &Card) {
        let tiles = self.tiles();
        let size = self.panel_size();
        if tiles.is_empty() {
            let face = c.pos(74.0, 74.0);
            let stand = Stand { face, scale: 0.40, bake: 0.40, tint: Color32::WHITE, mask: self.frame, fade: None };
            self.act("idle", &roster::SLEEPY, View::Panel, Mood::Sleep, face, |p, lib| p.draw(&c.painter, lib, stand));
            emote::draw(c, 118.0, 34.0, Mood::Sleep, self.t, theme::WHITE);
            c.text(142.0, 70.0, "大家都在休息", 15.0, W::Bold, theme::WHITE, H::Left);
            return;
        }
        let row = Self::row_width(&tiles);
        let room = size.x - PAD * 2.0;
        let overflow = (row - room).max(0.0);
        self.scroll.target = self.scroll.target.clamp(0.0, overflow);
        let mut x = PAD + (room - row).max(0.0) / 2.0 - self.scroll.pos;
        let mut spots: Vec<(String, f32, Color32)> = Vec::new();
        for (i, tile) in tiles.iter().enumerate() {
            let (w, h) = if tile.helper { (HELPER_W, HELPER_H) } else { (CARD_W, CARD_H) };
            // 依序升起
            let rise = ease_out_cubic(((self.blend * 1.5) - i as f32 * 0.09).clamp(0.0, 1.0));
            let y = PAD + CARD_H - h + (1.0 - rise) * 26.0;
            self.paint_tile(&c.faded(rise), tile, x, y, w, h);
            let color = figure_of(&tile.who).theme;
            if let Some(lead) = tile.who.parent.as_ref().filter(|_| tile.helper).and_then(|p| spots.iter().find(|s| s.0 == *p)) {
                self.paint_link(&c.faded(rise), lead.1, x + w / 2.0, PAD + CARD_H + 2.0, lead.2, color);
            }
            spots.push((tile.who.id.clone(), x + w / 2.0, color));
            x += w + GAP;
        }
    }

    /// 主導者 → 隊友的連線，光點沿線流動。
    fn paint_link(&self, c: &Card, from: f32, to: f32, y: f32, a: Color32, b: Color32) {
        let depth = 11.0;
        let at = |k: f32| {
            // 圓角 ㄩ 形
            let y = y + depth * (1.0 - (2.0 * k - 1.0).abs().powi(6));
            (lerp(from, to, ease_in_out(k) * 0.12 + k * 0.88), y)
        };
        let points: Vec<_> = (0..=40).map(|i| at(i as f32 / 40.0)).collect();
        c.path(&points, 1.5, alpha(mix(a, b, 0.5), 0.45));
        for i in 0..3 {
            let k = (self.t * 0.42 + i as f32 / 3.0).fract();
            let p = at(k);
            c.glow(p.0, p.1, 6.0, alpha(mix(a, b, k), 0.55 * (k * PI).sin()));
            c.circle(p.0, p.1, 1.9, alpha(Color32::WHITE, (k * PI).sin()));
        }
    }

    fn paint_tile(&mut self, c: &Card, tile: &Tile, x: f32, y: f32, w: f32, h: f32) {
        let color = if tile.asking { theme::YELLOW } else { figure_of(&tile.who).theme };
        let hover = self.hovered(c, x, y, w, h);
        let lift = c.painter.ctx().animate_bool_with_time(egui::Id::new(("tile", &tile.who.id)), hover, 0.14);
        let resting = tile.mood == Mood::Sleep;
        let c = &c.scaled(x + w / 2.0, y + h, 1.0 + 0.018 * lift);
        let night = Color32::from_rgb(17, 17, 23);
        // 卡面：上半留給角色，頭可以探出卡片上緣。
        let top = 14.0;
        c.vgrad(x, y + top, w, h - top, 16.0, mix(night, color, 0.44 + 0.12 * lift), mix(night, color, 0.10));
        c.glow(x + w / 2.0, y + 74.0, w * 0.48, alpha(color, 0.30));

        let scale = if tile.helper { 0.31 } else { 0.36 };
        // 帽子、耳朵高的角色臉要放低一點，頭頂才不會被島的上緣切掉。
        let figure = figure_of(&tile.who);
        let reach = (figure.face.y * scale).min(66.0);
        let local = (x + w / 2.0, y + reach.max(46.0) + 4.0);
        let face = c.pos(local.0, local.1);
        let tint = if resting { Color32::from_gray(190) } else { Color32::WHITE };
        let mask = Mask { rect: c.rect(x, y, w, h), radius: 16.0 * c.s };
        let stand = Stand { face, scale: scale * c.s, bake: 0.36, tint, mask, fade: None };
        self.puppet(&tile.who, View::Panel, tile.mood, face, |p, lib| p.draw(&c.painter, lib, stand));

        // 文字底：由透明漸暗，疊在立繪下緣。
        let text_y = y + h - 66.0;
        let dark = mix(night, color, 0.12);
        scrim(c, x, text_y - 36.0, w, text_y - 2.0, y + h, alpha(dark, 0.93), mask);
        emote::draw(c, x + w - 20.0, y + 30.0, tile.mood, self.t, color);

        let inner = w - 20.0;
        let lines = c.wrap(&tile.who.title, 12.0, W::Semibold, inner, 2);
        for (i, line) in lines.iter().enumerate() {
            c.text(x + 10.0, text_y + 11.0 + i as f32 * 15.5, line, 12.0, W::Semibold, theme::WHITE, H::Left);
        }
        // 平常顯示動作，滑鼠移上去換成模型與專案。
        let base = y + h - 13.0;
        let soft = mix(color, Color32::WHITE, 0.45);
        let model = model_name(&tile.who.model);
        let detail = if tile.project.is_empty() { model } else { format!("{model}・{}", tile.project) };
        c.faded(lift).text(x + 10.0, base, &c.fit(&detail, 10.5, W::Regular, inner), 10.5, W::Regular, theme::GRAY, H::Left);
        let still = c.faded(1.0 - lift);
        let clock = still.text(x + w - 10.0, base, &tile.clock, 10.5, W::Regular, theme::DIM, H::Right);
        let doing = still.fit(&tile.doing, 11.0, W::Regular, inner - clock - 6.0);
        still.text(x + 10.0, base, &doing, 11.0, W::Regular, soft, H::Left);
        if let Some((done, all)) = tile.plan {
            let k = done as f32 / all as f32;
            c.fill(x + 10.0, y + h - 7.0, inner, 2.4, 1.2, alpha(Color32::WHITE, 0.14));
            c.fill(x + 10.0, y + h - 7.0, (inner * k).max(2.4), 2.4, 1.2, color);
        }
        if tile.asking {
            c.stroke(x, y + top, w, h - top, 16.0, 1.6, alpha(theme::YELLOW, 0.55 + 0.45 * (self.t * 4.0).sin()));
        }
        if hover && self.clicked {
            self.open(&tile.who.id);
        }
    }

    fn open(&mut self, id: &str) {
        // 交棒前的角色 id 帶有「#模型」尾碼。
        self.actions.push(Action::Open(id.split('#').next().unwrap_or(id).to_owned()));
        self.clicked = false;
        self.popup = None;
    }

    // ---------- 提示 ----------

    pub(super) fn popup_size(&self) -> Vec2 {
        match &self.popup {
            Some((Popup::Talk { .. }, _)) => TALK,
            Some((Popup::Ask { question, .. }, _)) if !question.options.is_empty() => ALERT + Vec2::new(0.0, 26.0),
            Some(_) => ALERT,
            // 收起途中內容已經換掉，尺寸不再重要。
            None => ALERT,
        }
    }

    pub(super) fn paint_popup(&mut self, c: &Card) {
        let Some((popup, left)) = self.popup.take() else { return };
        let since = popup.stay(false) - left;
        let click = c.live && self.clicked;
        let target = match &popup {
            Popup::Done { who, text, failed } => {
                let (label, color, mood) = if *failed { ("出錯了", theme::RED, Mood::Fail) } else { ("完成了", theme::GREEN, Mood::Done) };
                self.paint_alert(c, who, label, color, mood, since);
                let text = if text.is_empty() { "點這裡回到對話" } else { text };
                paragraph(c, 176.0, 91.0, text, ALERT.x - 176.0 - 24.0, 4);
                if !failed {
                    emote::confetti(c, ALERT.x, ALERT.y, since, figure_of(who).theme);
                }
                who
            }
            Popup::Ask { who, question } => {
                self.paint_alert(c, who, "想問你", theme::YELLOW, Mood::Ask, since);
                paragraph(c, 176.0, 91.0, &question.text, ALERT.x - 176.0 - 24.0, 4);
                self.paint_options(c, &question.options);
                who
            }
            Popup::Talk { from, to, kind, text } => {
                self.paint_talk(c, from, to, *kind, text, since);
                to
            }
        };
        let id = target.id.clone();
        self.popup = Some((popup, left));
        if click {
            self.open(&id);
        }
    }

    fn paint_alert(&mut self, c: &Card, who: &Persona, label: &str, color: Color32, mood: Mood, since: f32) {
        let figure = figure_of(who);
        let h = self.popup_size().y;
        let enter = ease_out_cubic(since / 0.5);
        c.glow(88.0, h * 0.6, 120.0, alpha(figure.theme, 0.34));
        // 角色從下方探頭上來，探出一點點超過文字區。
        let face = c.pos(88.0, 80.0 + (1.0 - enter) * 90.0);
        let fade = Some((c.pos(142.0, 0.0).x, c.pos(172.0, 0.0).x));
        let stand = Stand { face, scale: 0.46, bake: 0.46, tint: Color32::WHITE, mask: self.frame, fade };
        self.puppet(who, View::Popup, mood, face, |p, lib| p.draw(&c.painter, lib, stand));
        emote::draw(c, 146.0, 34.0, mood, self.t, color);
        let text = c.faded(smoothstep(0.12, 0.4, since)).shifted((1.0 - enter) * 14.0, 0.0);
        text.text(176.0, 40.0, label, 12.5, W::Bold, color, H::Left);
        let title = text.fit(&who.title, 16.0, W::Bold, ALERT.x - 176.0 - 24.0);
        text.text(176.0, 63.0, &title, 16.0, W::Bold, theme::WHITE, H::Left);
    }

    /// 選項只是預覽，點了會到 T3 Code 裡作答。
    fn paint_options(&self, c: &Card, options: &[String]) {
        let mut x = 176.0;
        let y = ALERT.y - 12.0;
        for (i, option) in options.iter().enumerate() {
            let room = ALERT.x - 22.0 - x;
            let rest = options.len() - i;
            let keep = if rest > 1 { 28.0 } else { 0.0 };
            let text = c.fit(option, 11.5, W::Regular, 130.0);
            let w = c.text_w(&text, 11.5, W::Regular) + 22.0;
            if i > 0 && w > room - keep {
                c.centered_text(x + 2.0, y + 12.0, &format!("+{rest}"), 11.0, W::Regular, theme::GRAY, H::Left);
                break;
            }
            c.fill(x, y, w, 24.0, 12.0, alpha(theme::YELLOW, 0.16));
            c.centered_text(x + w / 2.0, y + 12.0, &text, 11.5, W::Regular, mix(theme::YELLOW, Color32::WHITE, 0.5), H::Center);
            x += w + 6.0;
        }
    }

    // ---------- 對話小劇場 ----------

    fn paint_talk(&mut self, c: &Card, from: &Persona, to: &Persona, kind: TalkKind, text: &str, since: f32) {
        // 主導者固定站左邊，同一組人每次出場位置一致。
        let sender_left = !(kind == TalkKind::Report || from.parent.as_ref() == Some(&to.id));
        let (left, right) = if sender_left { (from, to) } else { (to, from) };
        let (send_x, receive_x) = if sender_left { (84.0, TALK.x - 84.0) } else { (TALK.x - 84.0, 84.0) };
        let enter = ease_out_cubic(since / 0.55);
        let flight = ((since - 0.55) / 0.8).clamp(0.0, 1.0);
        let landed = flight >= 1.0;
        let tint = figure_of(from).theme;

        for (who, x, dir) in [(left, 84.0, -1.0), (right, TALK.x - 84.0, 1.0)] {
            let speaking = who.id == from.id;
            let mood = match (speaking, kind) {
                (true, TalkKind::Spawn) => Mood::Delegate,
                (true, TalkKind::Report) if landed => Mood::Done,
                (true, _) => Mood::Talk,
                (false, TalkKind::Report) if landed => Mood::Done,
                (false, _) => Mood::Listen,
            };
            // 新隊友是「蹦」出來的，其他人從兩側走進來。
            let pop = kind == TalkKind::Spawn && !speaking;
            let (dx, dy) = if pop { (0.0, (1.0 - ease_out_cubic((since - 0.9) / 0.45)) * 170.0) } else { ((1.0 - enter) * 90.0 * dir, 0.0) };
            c.glow(x, 118.0, 100.0, alpha(figure_of(who).theme, if speaking { 0.36 } else { 0.22 }));
            let face = c.pos(x + dx, 82.0 + dy);
            let dim = if speaking || landed { Color32::WHITE } else { Color32::from_gray(176) };
            // 剛接到東西時驚喜地跳一下。
            let caught = !speaking && landed && since - self.dt < 1.35;
            let stand = Stand { face, scale: 0.42, bake: 0.46, tint: dim, mask: self.frame, fade: None };
            self.puppet(who, View::Popup, mood, face, |p, lib| {
                if caught {
                    p.poke();
                }
                p.draw(&c.painter, lib, stand);
            });
        }
        // 名牌：壓在立繪下緣，漸層橫跨整座島才不會有接縫
        scrim(c, 0.0, TALK.y - 50.0, TALK.x, TALK.y - 8.0, TALK.y, Color32::from_rgba_unmultiplied(13, 13, 18, 225), self.frame);
        for (who, x) in [(left, 84.0), (right, TALK.x - 84.0)] {
            let name = c.fit(&who.title, 11.0, W::Semibold, 144.0);
            c.faded(enter).text(x, TALK.y - 12.0, &name, 11.0, W::Semibold, theme::WHITE, H::Center);
        }

        // 對話泡泡
        let grow = ease_out_cubic((since - 0.2) / 0.35);
        let bubble = c.faded(grow).scaled(if sender_left { 168.0 } else { TALK.x - 168.0 }, 92.0, 0.8 + 0.2 * grow);
        let (bx, bw) = (170.0, TALK.x - 340.0);
        let label = match kind {
            TalkKind::Spawn => "這件事交給你",
            TalkKind::Message => "跟你說一聲",
            TalkKind::Report => "我做好了",
            TalkKind::Handoff => "接下來換你",
        };
        let body = if text.is_empty() { from.title.as_str() } else { text };
        let lines = bubble.wrap(body, 12.0, W::Regular, bw - 28.0, 4);
        let bh = 36.0 + lines.len() as f32 * 17.0;
        let by = 98.0 - bh / 2.0;
        let paper = Color32::from_rgb(250, 249, 255);
        let tail = if sender_left { (bx + 2.0, bx - 11.0) } else { (bx + bw - 2.0, bx + bw + 11.0) };
        bubble.poly(&[(tail.0, 86.0), (tail.1, 95.0), (tail.0, 102.0)], paper);
        bubble.fill(bx, by, bw, bh, 15.0, paper);
        let ink = Color32::from_rgb(44, 40, 58);
        bubble.text(bx + 14.0, by + 20.0, label, 11.5, W::Bold, mix(tint, ink, 0.38), H::Left);
        for (i, line) in lines.iter().enumerate() {
            bubble.text(bx + 14.0, by + 38.0 + i as f32 * 17.0, line, 12.0, W::Regular, ink, H::Left);
        }

        // 東西沿拋物線飛過去，落地時冒愛心或星星。
        if flight > 0.0 && !landed {
            let k = ease_in_out(flight);
            let arc = |k: f32| (lerp(send_x, receive_x, k), 96.0 - 70.0 * (k * PI).sin());
            for i in 1..7 {
                let trail = (k - i as f32 * 0.022).max(0.0);
                let p = arc(trail);
                emote::star(c, p.0, p.1 + 3.0, 4.6 - i as f32 * 0.6, alpha(tint, 0.8 - i as f32 * 0.11));
            }
            let p = arc(k);
            emote::parcel(&c.scaled(p.0, p.1, 1.15), p.0, p.1, kind, tint);
        } else if landed {
            let k = ((since - 1.35) / 1.1).clamp(0.0, 1.0);
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU + 0.4;
                let (x, y) = (receive_x + a.cos() * (26.0 + 34.0 * ease_out_cubic(k)), 84.0 + a.sin() * (20.0 + 26.0 * ease_out_cubic(k)));
                let fade = 1.0 - smoothstep(0.45, 1.0, k);
                if kind == TalkKind::Message {
                    emote::heart(c, x, y, 5.0, alpha(Color32::from_rgb(255, 120, 146), fade));
                } else {
                    emote::star(c, x, y, 7.0, alpha(Color32::from_rgb(255, 222, 120), fade));
                }
            }
        }
    }
}

fn paragraph(c: &Card, x: f32, y: f32, text: &str, w: f32, lines: usize) {
    for (i, line) in c.wrap(text, 12.5, W::Regular, w, lines).iter().enumerate() {
        c.text(x, y + i as f32 * 18.5, line, 12.5, W::Regular, Color32::from_rgb(206, 206, 216), H::Left);
    }
}

/// 疊在立繪下緣的漸層文字底：`top` 透明 → `full` 以下全深。
#[allow(clippy::too_many_arguments)]
fn scrim(c: &Card, x: f32, top: f32, w: f32, full: f32, bottom: f32, color: Color32, mask: Mask) {
    let at = |y: f32| c.pos(0.0, y).y;
    let stops = [(at(top), Color32::TRANSPARENT), (at(full), color), (at(bottom), color)];
    let mesh = crate::mask::gradient(c.pos(x, 0.0).x, c.pos(x + w, 0.0).x, &stops);
    c.painter.add(egui::Shape::mesh(mask.apply(&mesh)));
}
