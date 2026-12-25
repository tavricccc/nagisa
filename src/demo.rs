//! 示範資料：給截圖工具與系統匣的「看示範」使用，不會碰到 T3 Code。
use crate::chara::puppet::Mood;
use crate::island::Island;
use crate::model::*;
use crate::skin::PRESETS;
use eframe::egui::{Color32, ColorImage};
use std::sync::Arc;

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

pub static SCENES: [Scene; 53] = [
    scene("pill", &[1.5], None, &[(0.0, |i| i.set_snapshot(first(3)))]),
    scene("solo", &[1.5], None, &[(0.0, |i| i.set_snapshot(first(1)))]),
    scene("stack", &[2.4], None, &[(0.0, |i| i.set_snapshot(sessions()))]),
    scene("stack-crowd", &[2.4], None, &[(0.0, |i| i.set_snapshot(crowd()))]),
    scene("rest", &[1.5], None, &[(0.0, |i| i.set_snapshot(state(vec![])))]),
    scene("result", &[7.0], None, &[(0.0, |i| { i.set_snapshot(first(1)); i.set_snapshot(state(vec![])); i.push_event(finished(false)); })]),
    scene("result-panel", &[8.0], Some((-60.0, 110.0)), &[(0.0, |i| { i.set_snapshot(first(1)); i.set_snapshot(state(vec![])); i.push_event(finished(false)); })]),
    scene("rest-panel", &[2.0], Some((0.0, 8.0)), &[(0.0, |i| i.set_snapshot(state(vec![])))]),
    scene("panel", &[0.75, 2.6], Some((0.0, 8.0)), &[(0.0, |i| i.set_snapshot(team()))]),
    scene("panel-open", &[1.3, 3.0], Some((-200.0, 110.0)), &[(0.0, |i| i.set_snapshot(team()))]),
    scene("panel-words", &[3.0], Some((0.0, 110.0)), &[(0.0, |i| i.set_snapshot(state(sessions().agents.split_off(4))))]),
    scene("panel-tick", &[2.75, 3.1, 4.0], Some((-200.0, 110.0)), &[(0.0, |i| i.set_snapshot(team())), (2.6, |i| i.set_snapshot(ticked(team())))]),
    scene("studio", &[1.5], None, &[(0.0, |i| i.set_snapshot(team())), (0.5, Island::open_studio)]),
    scene("studio-font", &[1.5], None, &[(0.0, |i| i.set_snapshot(team())), (0.5, |i| { i.font = Some("Noto Sans TC".into()); i.open_studio(); })]),
    scene("studio-fonts", &[1.5], None, &[(0.0, |i| i.set_snapshot(team())), (0.5, |i| { i.font = Some("Noto Sans TC".into()); i.open_studio(); i.open_fonts(); i.show_fonts(crate::fonts::families()); })]),
    scene("cloud", &[3.0], Some((-200.0, 110.0)), &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(team()); })]),
    scene("cloud-talk", &[1.2, 1.5], None, &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(team()); i.push_event(talk(TalkKind::Message)); })]),
    scene("panel-doubles", &[3.0], Some((-300.0, 110.0)), &[(0.0, |i| i.set_snapshot(sessions()))]),
    scene("panel-crowd", &[3.0], Some((40.0, 110.0)), &[(0.0, |i| i.set_snapshot(crowd()))]),
    scene("panel-chat", &[2.6, 2.9, 3.2, 4.0], Some((0.0, 6.0)), &[(0.0, |i| i.set_snapshot(team())), (1.8, |i| i.push_event(talk(TalkKind::Message)))]),
    scene("panel-leave", &[2.8, 4.2], Some((0.0, 6.0)), &[(0.0, |i| i.set_snapshot(team())), (1.8, |i| { i.set_snapshot(without(team(), "helper")); i.push_event(talk(TalkKind::Report)); })]),
    scene("done", &[1.4, 1.75, 2.2, 5.5], None, &[(0.0, |i| i.set_snapshot(sessions())), (1.0, |i| { i.set_snapshot(without(sessions(), "s2")); i.push_event(Event::Finished { who: sessions().agents[3].who.clone(), text: "修好了。".into(), failed: false }); })]),
    scene("fail", &[1.6, 6.0], None, &[(0.0, |i| fail(i))]),
    scene("fail-panel", &[3.0], Some((-240.0, 110.0)), &[(0.0, |i| fail(i))]),
    scene("ask", &[1.8], None, &[(0.0, |i| i.set_snapshot(asking()))]),
    scene("ask-panel", &[3.0], Some((0.0, 6.0)), &[(0.0, |i| i.set_snapshot(asking()))]),
    scene("talk", &[1.3, 1.6, 1.9, 2.2, 2.6, 2.9, 4.2], None, &[(0.0, |i| i.set_snapshot(team())), (1.0, |i| i.push_event(talk(TalkKind::Message)))]),
    scene("squad", &[1.6, 1.9, 2.3, 4.6], None, &[(0.0, |i| i.set_snapshot(sessions())), (1.0, |i| { i.set_snapshot(crowd()); dispatch(i); })]),
    scene("squad-report", &[1.0, 1.4], None, &[(0.0, |i| { i.set_snapshot(crowd()); i.set_snapshot(sessions_only()); collect(i); })]),
    scene("music", &[1.5], None, &[(0.0, |i| i.set_track(Some(song())))]),
    scene("music-stack", &[2.4], None, &[(0.0, |i| { i.set_snapshot(sessions()); i.set_track(Some(song())); })]),
    scene("split", &[1.52, 1.58, 1.64, 1.7, 1.8, 2.4, 6.5], None, &[(0.0, |i| { i.set_snapshot(state(vec![])); i.set_track(Some(song())); }), (1.5, |i| i.set_snapshot(first(2)))]),
    scene("peek", &[1.4, 1.56, 1.62, 1.75, 2.2, 7.6, 7.68, 7.76, 8.6], None, &[(0.0, |i| { i.set_snapshot(team()); i.set_track(Some(song())); }), (0.1, |i| i.set_track(Some(song()))), (1.5, |i| i.set_snapshot(asking()))]),
    scene("peek-done", &[1.6, 2.2, 6.5], None, &[(0.0, |i| i.set_snapshot(first(1))), (1.5, |i| { i.set_snapshot(state(vec![])); i.push_event(finished(false)); })]),
    scene("peek-fail", &[2.2], None, &[(0.0, |i| i.set_theme(PRESETS[1].1)), (1.5, |i| fail(i))]),
    scene("next-song", &[1.6, 1.7, 1.8, 2.3], None, &[(0.0, |i| { i.set_snapshot(first(2)); i.set_track(Some(song())); }), (1.5, |i| i.set_track(Some(Track { title: "雨停之前".into(), artist: "小行星".into(), ..song() })))]),
    scene("follow", &[2.2], None, &[(0.0, |i| i.set_snapshot(first(3))), (1.5, |i| { let mut s = first(3); s.agents[1].words = vec!["折扣條件核對完了，接著整理成表格。".into()]; i.set_snapshot(s); })]),
    scene("duo", &[1.7, 2.2, 2.6, 6.6], None, &[(0.0, |i| { i.set_snapshot(team()); i.set_track(Some(song())); }), (1.5, |i| i.push_event(talk(TalkKind::Message))), (1.6, |i| i.push_event(hand(helper(), lead(), TalkKind::Message, "收到，那我先把另外兩欄補齊。")))]),
    scene("duo-squad", &[1.75, 2.3, 2.9], None, &[(0.0, |i| i.set_snapshot(first(1))), (1.5, |i| { i.set_snapshot(first(3)); dispatch(i); })]),
    scene("duo-collect", &[2.6, 5.8, 9.0], None, &[(0.0, |i| i.set_snapshot(first(3))), (1.5, |i| { i.set_snapshot(first(1)); collect(i); })]),
    scene("duo-report", &[2.6], None, &[(0.0, |i| i.set_snapshot(team())), (1.5, |i| { i.set_snapshot(without(team(), "helper")); i.push_event(talk(TalkKind::Report)); })]),
    scene("duo-setback", &[2.6], None, &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(team()); }), (1.5, |i| { i.set_snapshot(without(team(), "test")); i.push_event(talk(TalkKind::Setback)); })]),
    scene("turn", &[1.45, 1.6, 1.72, 1.85, 2.05, 2.5], None, &[(0.0, |i| { i.set_track(Some(song())); i.set_snapshot(team()); }), (1.5, |i| i.set_snapshot(asking()))]),
    scene("split-panel", &[1.5], Some((80.0, 8.0)), &[(0.0, |i| { i.set_snapshot(first(2)); i.set_track(Some(song())); })]),
    scene("split-cloud", &[2.0], None, &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(asking()); i.set_track(Some(Track { title: "一個名字非常非常長的直播節目".into(), ..song() })); })]),
    scene("turn-panel", &[4.0], Some((60.0, 8.0)), &[(0.0, |i| i.set_snapshot(asking()))]),
    scene("music-panel", &[0.7, 2.0], Some((0.0, 8.0)), &[(0.0, |i| i.set_track(Some(song())))]),
    scene("music-seek", &[2.0], Some((40.0, 68.0)), &[(0.0, |i| i.set_track(Some(song())))]),
    scene("music-paused", &[3.0], Some((0.0, 8.0)), &[(0.0, |i| i.set_track(Some(song()))), (1.0, |i| i.set_track(Some(Track { playing: false, ..song() })))]),
    scene("music-plain", &[2.0], Some((0.0, 8.0)), &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_track(Some(Track { cover: None, length: 0.0, next: false, title: "一個名字非常非常長、長到一行根本放不下的直播節目".into(), ..song() })); })]),
    scene("music-team", &[2.6], Some((-80.0, 8.0)), &[(0.0, |i| { i.set_snapshot(team()); i.set_track(Some(song())); })]),
    scene("music-solo", &[2.6], Some((0.0, 8.0)), &[(0.0, |i| { i.set_theme(PRESETS[1].1); i.set_snapshot(first(1)); i.set_track(Some(song())); })]),
    scene("handoff", &[1.2, 3.5], None, &[(0.0, |i| { i.set_snapshot(state(vec![agent(who("new", "審查登入流程", "kimi-k3", None), Mood::Think, 1, (0, &[]), (BUSY, &[]))])); i.push_event(talk(TalkKind::Handoff)); })]),
];

fn who(id: &str, title: &str, model: &str, parent: Option<&str>) -> Persona {
    Persona { id: format!("demo-{id}"), title: title.into(), model: model.into(), driver: String::new(), parent: parent.map(|p| format!("demo-{p}")), home: None }
}

fn away(mut who: Persona) -> Persona {
    who.home = Some(Home { id: "demo".into(), name: "書房電腦".into() });
    who
}

fn agent(who: Persona, mood: Mood, minutes: i64, todos: (usize, &[&str]), (doing, words): (&str, &[&str])) -> Agent {
    let since = chrono::Utc::now().timestamp_millis() - minutes * 60_000;
    Agent {
        who,
        project: "island".into(),
        status: Status::Working,
        mood,
        doing: doing.into(),
        since,
        todos: todos.1.iter().enumerate().map(|(i, text)| Todo { text: (*text).into(), state: progress(i, todos.0) }).collect(),
        words: words.iter().map(|w| (*w).into()).collect(),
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

pub fn team() -> Snapshot {
    use Mood::*;
    state(vec![
        agent(lead(), Write, 12, (3, &["讀現在的首頁", "拆出共用版型", "換上新的主視覺", "把價格表接到新的版型", "檢查手機畫面"]), ("修改 index.html", &["共用版型拆好了，現在把價格表接上去。"])),
        agent(helper(), Search, 3, (0, &[]), (BUSY, &["官網價格都找到了，正在核對折扣條件。"])),
        agent(tester(), Run, 1, (1, &["跑單元測試", "跑整合測試", "修掉失敗的項目"]), (BUSY, &["單元測試都過了，接著跑整合測試。"])),
        agent(who("review", "審查登入流程", "gpt-6.3-astra", None), Think, 26, (1, &["看登入流程", "檢查密碼重設", "檢查鎖定規則", "整理建議"]), (BUSY, &[])),
    ])
}

/// 同一家模型同時開好幾個對話，其中一個在別台電腦。
fn sessions() -> Snapshot {
    use Mood::*;
    let mut agents = first(3).agents;
    agents.extend([
        agent(who("s2", "修正登入後跳錯頁", "claude-opus-5-6", None), Run, 7, (2, &["看錯誤紀錄", "找出跳轉的地方", "重現問題", "修正", "補測試", "寫說明"]), (BUSY, &[])),
        agent(away(who("s3", "整理相簿備份", "claude-haiku-5-5", None)), Read, 41, (0, &[]), ("讀取 backup.log", &["備份在第三個資料夾中斷了，我先看當時的紀錄。", "先確認上次備份停在哪裡。"])),
    ]);
    state(agents)
}

/// 換到下一步。
fn moved(mut s: Snapshot) -> Snapshot {
    let a = &mut s.agents[3];
    (a.mood, a.doing) = (Mood::Write, "修改 router.ts".into());
    s
}

/// 主導者出錯停下，其他人還在忙。
fn fail(i: &mut Island) {
    i.set_snapshot(team());
    i.set_snapshot(without(team(), "lead"));
    i.push_event(finished(true));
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
    s.agents.insert(3, agent(painter(), Write, 2, (0, &[]), ("修改 hero.svg", &[])));
    s.agents.insert(4, agent(who("sub", "把插圖壓小", "claude-haiku-5-5", Some("paint")), Run, 1, (0, &[]), (BUSY, &[])));
    s.agents.extend([
        agent(who("k", "翻譯說明文件", "kimi-k3", None), Write, 4, (1, &["第一章", "第二章", "第三章"]), ("修改 guide.md", &[])),
        agent(who("q", "整理發票", "qwen4-35b", None), Search, 9, (0, &[]), (BUSY, &[])),
        agent(who("g", "查當機原因", "grok-5", None), Think, 15, (0, &[]), (BUSY, &[])),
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
    a.doing = ASKING.into();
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

fn song() -> Track {
    let paint = |i: usize| {
        let (x, y) = ((i % 64) as f32 / 63.0, (i / 64) as f32 / 63.0);
        let sun = ((x - 0.62).hypot(y - 0.42) < 0.2) as u8 as f32;
        let sea = if y > 0.64 { 0.55 } else { 1.0 };
        let mix = |a: f32, b: f32| ((a + (b - a) * y + 60.0 * sun) * sea).min(255.0) as u8;
        Color32::from_rgb(mix(94.0, 250.0), mix(72.0, 150.0), mix(160.0, 120.0))
    };
    Track {
        title: "海邊的末班車".into(),
        artist: "晚風電台".into(),
        cover: Some(Cover { id: 1, image: Arc::new(ColorImage { size: [64, 64], pixels: (0..64 * 64).map(paint).collect() }) }),
        playing: true,
        position: 83.0,
        at: now_ms(),
        length: 227.0,
        rate: 1.0,
        toggle: true,
        next: true,
        previous: true,
        seek: true,
    }
}

/// 系統匣的「看示範」：依序演一遍主要場面。
pub struct Show {
    pub island: Island,
    start: f32,
    next: usize,
}

static CUES: [Cue; 12] = [
    (0.0, |i| i.set_snapshot(first(1))),
    (2.0, |i| { i.set_snapshot(crowd()); dispatch(i); }),
    (7.0, |i| i.set_snapshot(moved(crowd()))),
    (7.5, |i| i.set_track(Some(song()))),
    (9.0, |i| i.push_event(talk(TalkKind::Message))),
    (9.1, |i| i.push_event(hand(helper(), lead(), TalkKind::Message, "收到，那我先把另外兩欄補齊。"))),
    (16.0, |i| i.set_snapshot(asking())),
    (21.0, |i| i.set_snapshot(crowd())),
    (23.0, |i| { i.set_snapshot(sessions_only()); collect(i); }),
    (29.0, |i| { i.set_snapshot(without(sessions_only(), "lead")); i.push_event(finished(false)); }),
    (34.0, |i| i.set_snapshot(first(0))),
    (36.0, |i| i.set_track(None)),
];
const SHOW_LENGTH: f32 = 38.0;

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
