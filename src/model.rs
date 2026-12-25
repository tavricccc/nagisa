//! 島上看得到的資料。
use crate::chara::puppet::Mood;
use eframe::egui::ColorImage;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Working,
    /// 自己的回合結束，但派出去的隊友還沒回來
    Waiting,
    /// 停下來等使用者
    Asking,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
}

/// 事件裡提到的人；對方可能已經下線，所以自帶顯示需要的資訊。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Persona {
    /// 角色身分：T3 對話 id
    pub id: String,
    pub title: String,
    pub model: String,
    pub driver: String,
    pub parent: Option<String>,
    /// 在別台電腦上工作；`None` 是這台
    pub home: Option<Home>,
}

/// 另一台執行 T3 Code 的電腦。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Home {
    /// T3 的環境代號
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Done,
    Doing,
    Waiting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    pub text: String,
    pub state: Progress,
}

/// 沒有更具體的可說時，畫面上寫的字。
pub const BUSY: &str = "正在處理";
pub const ASKING: &str = "待回應";

#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub who: Persona,
    pub project: String,
    pub status: Status,
    pub mood: Mood,
    /// 正在讀寫哪個檔案；其他動作一律是「正在處理」
    pub doing: String,
    /// 開工時間（Unix 毫秒）
    pub since: i64,
    /// 她自己列的待辦清單
    pub todos: Vec<Todo>,
    /// 最近說的話，新的在前
    pub words: Vec<String>,
    pub question: Option<Question>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalkKind {
    /// 派工給新的隊友
    Spawn,
    /// 互傳訊息
    Message,
    /// 隊友交回成果
    Report,
    /// 隊友回報沒做成
    Setback,
    /// 換另一個模型接手
    Handoff,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Finished { who: Persona, text: String, failed: bool },
    Talk { from: Persona, to: Persona, kind: TalkKind, text: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// T3 Code 是否在執行
    pub online: bool,
    pub agents: Vec<Agent>,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 專輯封面；`id` 相同就是同一張圖。
#[derive(Clone, Debug)]
pub struct Cover {
    pub id: u64,
    pub image: Arc<ColorImage>,
}

impl PartialEq for Cover {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// 正在播（或暫停著）的一首歌。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub cover: Option<Cover>,
    pub playing: bool,
    /// 在 `at`（Unix 毫秒）那一刻播到第幾秒
    pub position: f32,
    pub at: i64,
    /// 總長（秒）；0 代表直播或播放器沒說
    pub length: f32,
    pub rate: f32,
    /// 播放器接受哪些操作
    pub toggle: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
}

impl Track {
    /// 現在播到第幾秒。
    pub fn now(&self, now: i64) -> f32 {
        let passed = if self.playing { (now - self.at) as f32 / 1000.0 * self.rate } else { 0.0 };
        let at = (self.position + passed).max(0.0);
        if self.length > 0.0 { at.min(self.length) } else { at }
    }

    pub fn same_song(&self, other: &Self) -> bool {
        (&self.title, &self.artist) == (&other.title, &other.artist)
    }
}

/// 使用者對音樂做的操作。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Toggle,
    Next,
    Previous,
    /// 跳到第幾秒
    Seek(f32),
}
