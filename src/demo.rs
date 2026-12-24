//! 示範資料：給截圖工具與系統匣的「看示範」使用，不會碰到 T3 Code。
use crate::chara::puppet::Mood;
use crate::island::Island;
use crate::model::*;
use crate::skin::PRESETS;

type Cue = (f32, fn(&mut Island));

pub struct Scene {
    pub name: &'static str,
    /// 要截圖的秒數
    pub at: &'static [f32],
    /// 滑鼠位置（相對頂端中央）
    pub hover: Option<(f32, f32)>,
    pub cues: &'static [Cue],
}

const fn scene(name: &'static str, at: &'static [f32], hover: Option<(f32, f32)>, cues: &'static [Cue]) -> Scene {
    Scene { name, at, hover, cues }
}

pub static SCENES: [Scene; 30] = [
    scene("pill", &[1.5], None, &[(0.0, |i| i.set_snapshot(lone_team()))]),
    scene("solo", &[1.5], None, &[(0.0, |i| i.set_snapshot(first(1)))]),
    scene("split", &[0.8, 0.95, 1.1, 1.3, 2.6], None, &[(0.0, |i| i.set_snapshot(lone_team())), (0.6, |i| i.set_snapshot(sessions()))]),
    scene("split-speak", &[2.5, 3.2], None, &[(0.0, |i| i.set_snapshot(sessions())), (2.4, |i| i.set_snapshot(moved(sessions())))]),
    scene("split-crowd", &[2.4], None, &[(0.0, |i| i.set_snapshot(crowd()))]),
    scene("rest", &[1.5], None, &[(0.0, |i| i.set_snapshot(state(vec![])))]),
    scene("result", &[11.0], None, &[(0.0, |i| { i.set_snapshot(first(1)); i.set_snapshot(state(vec![])); i.push_event(finished(false)); })]),
    scene("rest-panel", &[2.0], Some((0.0, 8.0)), &[(0.0, |i| i.set_snapshot(state(vec![])))]),
    scene("panel", &[0.75, 2.6], Some((0.0, 8.0)), &[(0.0, |i| i.set_snapshot(team()))]),
    scene("panel-open", &[1.3, 3.0], Some((-200.0, 110.0)), &[(0.0, |i| i.set_snapshot(team()))]),
    scene("panel-words", &[3.0], Some((0.0, 110.0)), &[(0.0, |i| i.set_snapshot(state(sessions().agents.split_off(4))))]),
    scene("panel-tick", &[2.75, 3.1, 4.0], Some((-200.0, 110.0)), &[(0.0, |i| i.set_snapshot(team())), (2.6, |i| i.set_snapshot(ticked(team())))]),
    scene("studio", &[1.5], None, &[(0.0, |i| i.set_snapshot(team())), (0.5, Island::open_studio)]),
    scene("cloud", &[3.0], Some((-200.0, 110.0)), &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(team()); })]),
    scene("sakura-talk", &[1.7], None, &[(0.0, |i| { i.set_theme(PRESETS[3].1); i.set_snapshot(team()); i.push_event(talk(TalkKind::Message)); })]),
    scene("sea-studio", &[1.5], None, &[(0.0, |i| { i.set_theme(PRESETS[2].1); i.set_snapshot(team()); }), (0.5, Island::open_studio)]),
    scene("panel-doubles", &[3.0], Some((-300.0, 110.0)), &[(0.0, |i| i.set_snapshot(sessions()))]),
    scene("panel-crowd", &[3.0], Some((40.0, 110.0)), &[(0.0, |i| i.set_snapshot(crowd()))]),
    scene("panel-chat", &[2.3, 2.7, 3.2, 4.0], Some((0.0, 6.0)), &[(0.0, |i| i.set_snapshot(team())), (1.8, |i| i.push_event(talk(TalkKind::Message)))]),
    scene("panel-leave", &[2.3, 2.8, 4.2], Some((0.0, 6.0)), &[(0.0, |i| i.set_snapshot(team())), (1.8, |i| { i.set_snapshot(without(team(), "helper")); i.push_event(talk(TalkKind::Report)); })]),
    scene("done", &[0.45, 1.2, 2.4], None, &[(0.0, |i| { i.set_snapshot(team()); i.set_snapshot(without(team(), "lead")); i.push_event(finished(false)); })]),
    scene("fail", &[1.6], None, &[(0.0, |i| { i.set_snapshot(team()); i.push_event(finished(true)); })]),
    scene("say", &[1.4, 1.9, 3.0], None, &[(0.0, |i| i.set_snapshot(team())), (1.2, |i| i.set_snapshot(spoke("價格表接好了，手機上的欄寬也不擠了。接下來檢查每一頁在小螢幕的樣子，順便把首頁的圖片壓小一點，載入會快很多。")))]),
    scene("say-short", &[3.0], None, &[(0.0, |i| i.set_snapshot(team())), (1.2, |i| i.set_snapshot(spoke("我先看現在的首頁。")))]),
    scene("ask", &[0.7, 1.8], None, &[(0.0, |i| i.set_snapshot(asking()))]),
    scene("talk", &[0.35, 0.95, 1.7, 3.0], None, &[(0.0, |i| { i.set_snapshot(team()); i.push_event(talk(TalkKind::Message)); })]),
    scene("spawn", &[1.0, 1.8], None, &[(0.0, |i| { i.set_snapshot(team()); i.push_event(talk(TalkKind::Spawn)); })]),
    scene("squad", &[0.8, 1.3, 1.7, 3.4], None, &[(0.0, |i| { i.set_snapshot(crowd()); dispatch(i); })]),
    scene("squad-late", &[2.2, 3.4], None, &[(0.0, |i| { i.set_snapshot(team()); i.push_event(talk(TalkKind::Spawn)); }), (1.9, |i| i.push_event(hand(lead(), tester(), TalkKind::Spawn, "")))]),
    scene("squad-report", &[1.0, 1.6, 3.2], None, &[(0.0, |i| { i.set_snapshot(crowd()); collect(i); })]),
];

fn who(id: &str, title: &str, model: &str, parent: Option<&str>) -> Persona {
    Persona { id: format!("demo-{id}"), title: title.into(), model: model.into(), driver: String::new(), parent: parent.map(|p| format!("demo-{p}")), home: None }
}

fn away(mut who: Persona) -> Persona {
    who.home = Some(Home { id: "demo".into(), name: "書房電腦".into() });
    who
}

fn agent(who: Persona, mood: Mood, minutes: i64, todos: (usize, &[&str]), (action, words): (&str, &[(bool, &str)])) -> Agent {
    let since = chrono::Utc::now().timestamp_millis() - minutes * 60_000;
    let doing = if mood == Mood::Think { "思考中".into() } else { action.to_owned() };
    Agent {
        who,
        project: "island".into(),
        status: Status::Working,
        mood,
        doing,
        since,
        todos: todos.1.iter().enumerate().map(|(i, text)| Todo { text: (*text).into(), state: progress(i, todos.0) }).collect(),
        words: words.iter().map(|(thought, text)| Words { thought: *thought, text: (*text).into() }).collect(),
        action: Some(action.into()),
        question: None,
    }
}

/// 前 `done` 項已完成，下一項正在做。
fn progress(i: usize, done: usize) -> Progress {
    match i.cmp(&done) {
        std::cmp::Ordering::Less => Progress::Done,
        std::cmp::Ordering::Equal => Progress::Doing,
        std::cmp::Ordering::Greater => Progress::Waiting,
    }
}

fn state(agents: Vec<Agent>) -> Snapshot {
    Snapshot { online: true, agents }
}

fn lead() -> Persona {
    who("lead", "把首頁改成新的版型", "claude-opus-5-6", None)
}

fn helper() -> Persona {
    who("helper", "整理各家定價資料", "gemini-4-neon", Some("lead"))
}

fn tester() -> Persona {
    who("test", "跑完整測試並修掉失敗的項目", "deepseek-v4.1-flash", Some("lead"))
}

fn painter() -> Persona {
    who("paint", "重畫三張插圖", "claude-sonnet-5-6", Some("lead"))
}

fn first(n: usize) -> Snapshot {
    state(team().agents.into_iter().take(n).collect())
}

/// 只有一組人：不需要分裂。
fn lone_team() -> Snapshot {
    first(3)
}

pub fn team() -> Snapshot {
    use Mood::*;
    state(vec![
        agent(lead(), Write, 12, (3, &["讀現在的首頁", "拆出共用版型", "換上新的主視覺", "把價格表接到新的版型", "檢查手機畫面"]), ("改 index.html", &[(false, "共用版型拆好了，現在把價格表接上去。"), (true, "價格表的欄寬在手機上會擠在一起，先看原本怎麼排。")])),
        agent(helper(), Search, 3, (0, &[]), ("上網查資料", &[(true, "三家的計費單位不一樣，要先換算成每百萬字再比較。"), (false, "官網價格都找到了，正在核對折扣條件。")])),
        agent(tester(), Run, 1, (1, &["跑單元測試", "跑整合測試", "修掉失敗的項目"]), ("cargo test --test flow", &[(false, "單元測試都過了，接著跑整合測試。")])),
        agent(who("review", "審查登入流程", "gpt-6.3-astra", None), Think, 26, (1, &["看登入流程", "檢查密碼重設", "檢查鎖定規則", "整理建議"]), ("讀 auth.ts", &[])),
    ])
}

/// 同一家模型同時開好幾個對話，其中一個在別台電腦。
fn sessions() -> Snapshot {
    use Mood::*;
    let mut agents = first(3).agents;
    agents.extend([
        agent(who("s2", "修正登入後跳錯頁", "claude-opus-5-6", None), Run, 7, (2, &["看錯誤紀錄", "找出跳轉的地方", "重現問題", "修正", "補測試", "寫說明"]), ("pnpm test router", &[(true, "登入後的網址少了原本的路徑，可能是轉址時被清掉。")])),
        agent(away(who("s3", "整理相簿備份", "claude-haiku-5-5", None)), Read, 41, (0, &[]), ("讀 backup.log", &[(false, "備份在第三個資料夾中斷了，我先看當時的紀錄。"), (true, "錯誤都出現在檔名很長的照片，可能是路徑長度超過上限。"), (false, "先確認上次備份停在哪裡。")])),
    ]);
    state(agents)
}

/// 換到下一步。
fn moved(mut s: Snapshot) -> Snapshot {
    let a = &mut s.agents[3];
    (a.mood, a.doing) = (Mood::Write, "改 router.ts".into());
    s
}

/// 工作途中說了一段新的話。
fn spoke(text: &str) -> Snapshot {
    let mut s = team();
    s.agents[0].words.insert(0, Words { thought: false, text: text.into() });
    s
}

/// 做完一項待辦。
fn ticked(mut s: Snapshot) -> Snapshot {
    for (i, todo) in s.agents[0].todos.iter_mut().enumerate() {
        todo.state = progress(i, 4);
    }
    s
}

fn crowd() -> Snapshot {
    use Mood::*;
    let mut s = sessions();
    s.agents.insert(3, agent(painter(), Write, 2, (0, &[]), ("改 hero.svg", &[])));
    s.agents.insert(4, agent(who("sub", "把插圖壓小", "claude-haiku-5-5", Some("paint")), Run, 1, (0, &[]), ("svgo -f assets --multipass", &[])));
    s.agents.extend([
        agent(who("k", "翻譯說明文件", "kimi-k3", None), Write, 4, (1, &["第一章", "第二章", "第三章"]), ("改 guide.md", &[])),
        agent(who("q", "整理發票", "qwen4-35b", None), Search, 9, (0, &[]), ("找資料", &[])),
        agent(who("g", "查當機原因", "grok-5", None), Think, 15, (0, &[]), ("讀 dump.log", &[])),
    ]);
    s
}

fn without(mut s: Snapshot, id: &str) -> Snapshot {
    s.agents.retain(|a| a.who.id != format!("demo-{id}"));
    s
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

fn hand(from: Persona, to: Persona, kind: TalkKind, text: &str) -> Event {
    Event::Talk { from, to, kind, text: text.into() }
}

fn dispatch(i: &mut Island) {
    for kid in [helper(), tester(), painter()] {
        i.push_event(hand(lead(), kid, TalkKind::Spawn, ""));
    }
}

fn collect(i: &mut Island) {
    i.push_event(hand(helper(), lead(), TalkKind::Report, "六家的定價都整理成表格了"));
    i.push_event(hand(tester(), lead(), TalkKind::Setback, "有兩項測試一直逾時"));
    i.push_event(hand(painter(), lead(), TalkKind::Report, "三張都換成向量圖"));
}

pub fn talk(kind: TalkKind) -> Event {
    let (from, to, text) = match kind {
        TalkKind::Spawn => (lead(), helper(), "整理各家定價資料"),
        TalkKind::Message => (lead(), helper(), "定價頁先做三欄就好，企業方案那欄等法務確認。"),
        TalkKind::Report => (helper(), lead(), "六家的定價都整理成表格了，放在 docs/pricing.md。"),
        TalkKind::Setback => (tester(), lead(), "有兩項測試一直逾時，需要換一台機器跑。"),
        TalkKind::Handoff => (who("old", "審查登入流程", "gpt-6.3-astra", None), who("new", "審查登入流程", "kimi-k3", None), "審查登入流程"),
    };
    hand(from, to, kind, text)
}

/// 系統匣的「看示範」：依序演一遍主要場面。
pub struct Show {
    pub island: Island,
    start: f32,
    next: usize,
}

static CUES: [Cue; 10] = [
    (0.0, |i| i.set_snapshot(first(1))),
    (1.6, |i| { i.set_snapshot(crowd()); dispatch(i); }),
    (9.6, |i| i.set_snapshot(moved(crowd()))),
    (13.6, |i| i.push_event(talk(TalkKind::Message))),
    (13.7, |i| i.push_event(hand(helper(), lead(), TalkKind::Message, "收到，那我先把另外兩欄補齊。"))),
    (22.0, |i| i.set_snapshot(asking())),
    (28.0, |i| i.set_snapshot(crowd())),
    (29.0, |i| { i.set_snapshot(sessions_only()); collect(i); }),
    (37.0, |i| { i.set_snapshot(without(sessions_only(), "lead")); i.push_event(finished(false)); }),
    (45.0, |i| i.set_snapshot(first(0))),
];
const SHOW_LENGTH: f32 = 48.0;

/// 隊友都交件之後，剩下各自開的對話。
fn sessions_only() -> Snapshot {
    let mut s = sessions();
    s.agents.retain(|a| a.who.parent.is_none());
    s
}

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
