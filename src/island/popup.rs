//! 自動彈出的提示：做完、出錯、有問題要問你、工作途中說的話。
use super::*;
use crate::emote;
use crate::upstream::anim::{ease_out_back, ease_out_cubic};
use crate::upstream::paint::{alpha, H};
use crate::upstream::theme::W;

const ALERT: Vec2 = Vec2::new(500.0, 172.0);
/// 文字欄的左緣
const TEXT_X: f32 = 176.0;
const TEXT_W: f32 = ALERT.x - TEXT_X - 24.0;

/// 說話的提示：比其他提示小，高度跟著行數走
const SAY_W: f32 = 430.0;
const SAY_X: f32 = 112.0;
const SAY_TEXT: f32 = SAY_W - SAY_X - 22.0;
const SAY_LINES: usize = 4;

fn say_height(text: &str) -> f32 {
    // 沒有畫布可以排版時先估行數，寧可多一行；`text_width` 是以 12 級字估的。
    let lines = (pill::text_width(text) * 1.1 / SAY_TEXT).ceil().clamp(2.0, SAY_LINES as f32);
    52.0 + lines * 18.5 + 8.0
}

impl Island {
    pub(super) fn popup_size(&self) -> Vec2 {
        match self.popup.as_ref().map(|p| &p.what) {
            Some(Popup::Talk { .. }) => theatre::TALK,
            Some(Popup::Squad { members, .. }) => theatre::squad_size(members.len()),
            Some(Popup::Ask { question, .. }) if !question.options.is_empty() => ALERT + Vec2::new(0.0, 26.0),
            Some(Popup::Say { text, .. }) => Vec2::new(SAY_W, say_height(text)),
            // 收起途中內容已經換掉，尺寸不再重要。
            _ => ALERT,
        }
    }

    pub(super) fn paint_popup(&mut self, c: &Card) {
        let Some(playing) = self.popup.take() else { return };
        let since = playing.since;
        let click = c.live && self.clicked;
        let target = match &playing.what {
            Popup::Done { who, text, failed, took } => {
                let (label, color, mood) = if *failed { ("出錯了", c.skin.red, Mood::Fail) } else { ("完成了", c.skin.green, Mood::Done) };
                self.paint_alert(c, &playing.what, who, label, took.as_deref(), color, mood, since);
                let text = if text.is_empty() { "點這裡回到對話" } else { text };
                paragraph(c, TEXT_X, 91.0, text, TEXT_W, 4, since);
                if !failed {
                    let accent = self.stage.look(who).accent;
                    emote::confetti(c, ALERT.x, ALERT.y, since, accent);
                }
                who
            }
            Popup::Ask { who, question } => {
                self.paint_alert(c, &playing.what, who, "想問你", None, c.skin.yellow, Mood::Ask, since);
                paragraph(c, TEXT_X, 91.0, &question.text, TEXT_W, 4, since);
                self.paint_options(c, &question.options, since);
                who
            }
            Popup::Say { who, text } => {
                self.paint_say(c, who, text, since);
                who
            }
            Popup::Talk { from, to, kind, text, left } => {
                self.paint_talk(c, from, to, *kind, text, left.as_deref(), since);
                to
            }
            Popup::Squad { lead, members, kind } => self.paint_squad(c, lead, members, *kind, since),
        };
        let target = target.clone();
        self.popup = Some(playing);
        if click {
            self.open(&target);
        }
    }

    fn paint_say(&mut self, c: &Card, who: &Persona, text: &str, since: f32) {
        let accent = self.stage.look(who).accent;
        let enter = ease_out_cubic(since / 0.5);
        c.glow(58.0, 60.0, 80.0, alpha(accent, 0.30));
        let face = c.pos(58.0, 58.0 + (1.0 - enter) * 60.0);
        let fade = Some((c.pos(92.0, 0.0).x, c.pos(110.0, 0.0).x));
        let stand = Stand { face, scale: 0.34, bake: 0.36, tint: Color32::WHITE, mask: self.frame, fade };
        self.act(who, View::Popup, Mood::Talk, face, |p, lib| p.draw(&c.painter, lib, stand));
        let title = c.fit(&who.title, 11.5, W::Semibold, SAY_TEXT);
        c.faded(enter).text(SAY_X, 32.0, &title, 11.5, W::Semibold, c.skin.soft(accent), H::Left);
        paragraph(c, SAY_X, 55.0, text, SAY_TEXT, SAY_LINES, since);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_alert(&mut self, c: &Card, what: &Popup, who: &Persona, label: &str, took: Option<&str>, color: Color32, mood: Mood, since: f32) {
        let look = self.stage.look(who);
        let h = self.alert_height(what);
        let enter = ease_out_cubic(since / 0.5);
        c.glow(88.0, h * 0.6, 120.0, alpha(look.accent, 0.34));
        // 出場的一圈衝擊波
        let wave = ease_out_cubic(since / 1.1);
        for lag in [0.0, 0.16] {
            let k = (wave - lag).max(0.0);
            c.ring_centered(88.0, h * 0.55, 30.0 + 210.0 * k, 2.6 * (1.0 - wave) + 0.1, alpha(color, 0.55 * (1.0 - wave)));
        }
        crate::ambience::draw(c, Rect::from_min_size(Pos2::ZERO, Vec2::new(168.0, h)), (88.0, 80.0), mood, self.t, color, seed(&who.id));
        // 角色從下方探頭上來，探出一點點超過文字區。
        let face = c.pos(88.0, 80.0 + (1.0 - enter) * 90.0);
        let fade = Some((c.pos(142.0, 0.0).x, c.pos(172.0, 0.0).x));
        let stand = Stand { face, scale: 0.46, bake: 0.46, tint: Color32::WHITE, mask: self.frame, fade };
        self.act(who, View::Popup, mood, face, |p, lib| p.draw(&c.painter, lib, stand));
        let pop = ease_out_back((since - 0.25) / 0.4);
        if pop > 0.01 {
            emote::draw(&c.scaled(146.0, 34.0, pop), 146.0, 34.0, mood, self.t, color);
        }
        let text = c.faded(smoothstep(0.12, 0.4, since)).shifted((1.0 - enter) * 14.0, 0.0);
        let end = TEXT_X + text.text(TEXT_X, 40.0, label, 12.5, W::Bold, color, H::Left);
        let mut facts = vec![model_name(&who.model)];
        facts.extend(took.map(|t| format!("花了 {t}")));
        facts.extend(who.home.as_ref().map(|h| h.name.clone()));
        let facts = text.fit(&facts.join("・"), 11.0, W::Regular, ALERT.x - 24.0 - end - 10.0);
        text.text(end + 10.0, 40.0, &facts, 11.0, W::Regular, c.skin.dim, H::Left);
        let title = text.fit(&who.title, 16.0, W::Bold, TEXT_W);
        text.text(TEXT_X, 63.0, &title, 16.0, W::Bold, c.skin.text, H::Left);
    }

    fn alert_height(&self, what: &Popup) -> f32 {
        ALERT.y + if matches!(what, Popup::Ask { question, .. } if !question.options.is_empty()) { 26.0 } else { 0.0 }
    }

    /// 選項只是預覽，點了會到 T3 Code 裡作答。
    fn paint_options(&self, c: &Card, options: &[String], since: f32) {
        let mut x = TEXT_X;
        let y = ALERT.y - 12.0;
        for (i, option) in options.iter().enumerate() {
            let room = ALERT.x - 22.0 - x;
            let rest = options.len() - i;
            let keep = if rest > 1 { 28.0 } else { 0.0 };
            let text = c.fit(option, 11.5, W::Regular, 130.0);
            let w = c.text_w(&text, 11.5, W::Regular) + 22.0;
            // 一個接一個彈出來
            let k = ease_out_back((since - 0.45 - i as f32 * 0.09) / 0.35);
            let c = &c.faded(k * 1.5).scaled(x + w / 2.0, y + 12.0, 0.6 + 0.4 * k);
            if i > 0 && w > room - keep {
                c.centered_text(x + 2.0, y + 12.0, &format!("+{rest}"), 11.0, W::Regular, c.skin.gray, H::Left);
                break;
            }
            c.fill(x, y, w, 24.0, 12.0, alpha(theme::YELLOW, 0.16));
            c.centered_text(x + w / 2.0, y + 12.0, &text, 11.5, W::Regular, c.skin.soft(theme::YELLOW), H::Center);
            x += w + 6.0;
        }
    }
}
