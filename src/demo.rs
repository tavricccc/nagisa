//! 示範資料：給截圖工具與系統匣的「看示範」使用，不會碰到 T3 Code。
use crate::chara::puppet::Mood;
use crate::island::Island;
use crate::model::*;

pub struct Scene {
    pub name: &'static str,
    /// 要截圖的秒數
    pub at: &'static [f32],
    /// 滑鼠位置（相對頂端中央）
    pub hover: Option<(f32, f32)>,
    pub setup: fn(&mut Island),
}

pub static SCENES: [Scene; 10] = [
    Scene { name: "pill", at: &[1.5], hover: None, setup: |i| i.set_snapshot(team()) },
    Scene { name: "solo", at: &[1.5], hover: None, setup: |i| i.set_snapshot(Snapshot { online: true, agents: team().agents.into_iter().take(1).collect() }) },
    Scene { name: "rest", at: &[1.5], hover: None, setup: |i| i.set_snapshot(Snapshot { online: true, agents: vec![] }) },
    Scene { name: "rest-panel", at: &[2.0], hover: Some((0.0, 8.0)), setup: |i| i.set_snapshot(Snapshot { online: true, agents: vec![] }) },
    Scene { name: "panel", at: &[0.75, 2.6], hover: Some((-100.0, 110.0)), setup: |i| i.set_snapshot(team()) },
    Scene { name: "done", at: &[0.45, 1.2, 2.4], hover: None, setup: |i| { i.set_snapshot(team()); i.push_event(finished(false)); } },
    Scene { name: "fail", at: &[1.6], hover: None, setup: |i| { i.set_snapshot(team()); i.push_event(finished(true)); } },
    Scene { name: "ask", at: &[1.6], hover: None, setup: |i| i.set_snapshot(asking()) },
    Scene { name: "talk", at: &[0.35, 0.95, 1.7], hover: None, setup: |i| { i.set_snapshot(team()); i.push_event(talk(TalkKind::Message)); } },
    Scene { name: "spawn", at: &[1.0, 1.8], hover: None, setup: |i| { i.set_snapshot(team()); i.push_event(talk(TalkKind::Spawn)); } },
];

fn who(id: &str, title: &str, model: &str, parent: Option<&str>) -> Persona {
    Persona { id: format!("demo-{id}"), title: title.into(), model: model.into(), driver: String::new(), parent: parent.map(|p| format!("demo-{p}")) }
}

fn agent(who: Persona, mood: Mood, doing: &str, minutes: i64, plan: Option<(u32, u32)>) -> Agent {
    let since = chrono::Utc::now().timestamp_millis() - minutes * 60_000;
    Agent { who, project: "island".into(), status: Status::Working, mood, doing: doing.into(), since, plan, question: None }
}

fn lead() -> Persona {
    who("lead", "把首頁改成新的版型", "claude-opus-5-6", None)
}

fn helper() -> Persona {
    who("helper", "整理各家定價資料", "gemini-4-neon", Some("lead"))
}

pub fn team() -> Snapshot {
    Snapshot {
        online: true,
        agents: vec![
            agent(lead(), Mood::Write, "改 index.html", 12, Some((3, 5))),
            agent(helper(), Mood::Search, "上網查資料", 3, None),
            agent(who("test", "跑完整測試並修掉失敗的項目", "deepseek-v4.1-flash", Some("lead")), Mood::Run, "執行 cargo", 1, None),
            agent(who("review", "審查登入流程", "gpt-6.3-astra", None), Mood::Think, "思考中", 26, Some((1, 4))),
        ],
    }
}

pub fn asking() -> Snapshot {
    let mut s = team();
    let a = &mut s.agents[3];
    a.status = Status::Asking;
    a.mood = Mood::Ask;
    a.doing = "等你回覆".into();
    a.question = Some(Question {
        text: "登入失敗五次後要怎麼處理？我建議鎖定十分鐘，對一般使用者影響最小。".into(),
        options: vec!["鎖定十分鐘".into(), "要求驗證碼".into(), "寄信通知".into(), "維持現狀".into()],
    });
    s
}

pub fn finished(failed: bool) -> Event {
    let text = if failed { "連線中斷，最後一個檔案沒有寫完。" } else { "新版型已經上線到測試站，手機和桌面都檢查過了。圖片載入比原本快一倍，另外修掉兩個跑版的地方。" };
    Event::Finished { who: lead(), text: text.into(), failed }
}

pub fn talk(kind: TalkKind) -> Event {
    let (from, to, text) = match kind {
        TalkKind::Spawn => (lead(), helper(), "整理各家定價資料"),
        TalkKind::Message => (lead(), helper(), "定價頁先做三欄就好，企業方案那欄等法務確認。"),
        TalkKind::Report => (helper(), lead(), "六家的定價都整理成表格了，放在 docs/pricing.md。"),
        TalkKind::Handoff => (who("old", "審查登入流程", "gpt-6.3-astra", None), who("new", "審查登入流程", "kimi-k3", None), "審查登入流程"),
    };
    Event::Talk { from, to, kind, text: text.into() }
}

/// 系統匣的「看示範」：依序演一遍主要場面。
pub struct Show {
    pub island: Island,
    start: f32,
    next: usize,
}

type Cue = (f32, fn(&mut Island));
static CUES: [Cue; 6] = [
    (0.0, |i| i.set_snapshot(team())),
    (1.2, |i| i.push_event(talk(TalkKind::Spawn))),
    (6.4, |i| i.push_event(talk(TalkKind::Report))),
    (11.6, |i| i.set_snapshot(asking())),
    (17.5, |i| i.set_snapshot(team())),
    (18.0, |i| i.push_event(finished(false))),
];
const SHOW_LENGTH: f32 = 26.5;

impl Show {
    pub fn new(now: f32) -> Self {
        Self { island: Island::default(), start: now, next: 0 }
    }

    /// 時間到了就上下一段。
    pub fn direct(&mut self, now: f32) {
        while let Some((_, cue)) = CUES.get(self.next).filter(|(at, _)| now - self.start >= *at) {
            cue(&mut self.island);
            self.next += 1;
        }
    }

    pub fn over(&self, now: f32) -> bool {
        now - self.start > SHOW_LENGTH
    }
}
