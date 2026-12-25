//! 其他電腦上的 T3 Code：透過本機 T3 已建立的「連結環境」唯讀查詢，整理成島上看得到的人與事件。
//!
//! 平常只連本機的 T3 伺服器，由它轉問其他電腦。只有申請授權時會經過 T3 Connect 的網址，
//! 由使用者在瀏覽器同意，範圍只有讀取。

use crate::feed::{self, family_order, millis, tidy, Activity, Item, Update, Wait};
use crate::model::*;
use crate::{chara::puppet::Mood, win};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

mod access;
mod mcp;

use mcp::{Client, Error};

const POLL: Duration = Duration::from_secs(3);
/// 其他電腦好一陣子沒人工作時，隔久一點再問；每問一次對方也要動起來
const POLL_QUIET: Duration = Duration::from_secs(6);
const QUIET_ROUNDS: u32 = 20;
/// 每隔幾輪重新確認有哪些電腦連著
const LINKS_EVERY: u32 = 10;
/// 連續幾輪問不到才當作離線，網路抖一下不會整組人消失又出現
const PATIENCE: u32 = 4;

/// 目前能不能看到其他電腦。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Off,
    On,
    /// 授權過期或被撤銷，要重新同意
    Expired,
}

pub enum Report {
    Update(Box<Update>),
    Access(Access),
}

/// 控制背景連線；放掉它就會停止。
pub struct Remote {
    orders: Sender<Order>,
}

enum Order {
    Connect,
    Forget,
}

impl Remote {
    pub fn start(send: impl Fn(Report) + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        std::thread::Builder::new().name("t3-remote".into()).spawn(move || work(&inbox, &send)).expect("無法建立遠端執行緒");
        Self { orders }
    }

    /// 開啟瀏覽器請使用者同意。
    pub fn connect(&self) {
        // 背景執行緒只會跟著程式一起結束。
        let _ = self.orders.send(Order::Connect);
    }

    pub fn forget(&self) {
        let _ = self.orders.send(Order::Forget);
    }
}

fn work(inbox: &Receiver<Order>, send: &dyn Fn(Report)) {
    win::economy(true);
    let mut token = access::load();
    let mut watcher = Watcher::default();
    send(Report::Access(if token.is_some() { Access::On } else { Access::Off }));
    loop {
        let order = match &token {
            Some(_) => inbox.recv_timeout(watcher.patience()),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::Connect) => match access::request() {
                Ok(new) => {
                    access::save(&new);
                    token = Some(new);
                    watcher = Watcher::default();
                    send(Report::Access(Access::On));
                    if let Some(text) = watcher.first_look(token.as_deref().unwrap_or_default()) {
                        win::notice(&text);
                    }
                }
                Err(why) => win::alert(&why),
            },
            Ok(Order::Forget) => {
                if let Some(old) = token.take() {
                    access::revoke(&old);
                }
                access::clear();
                send(Report::Access(Access::Off));
                send(Report::Update(Box::new(Update::State(Snapshot::default()))));
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let Some(known) = &token else { continue };
                match watcher.poll(known) {
                    Ok(updates) => updates.into_iter().for_each(|u| send(Report::Update(Box::new(u)))),
                    Err(Error::Unauthorized) => {
                        token = None;
                        access::clear();
                        send(Report::Access(Access::Expired));
                        send(Report::Update(Box::new(Update::State(Snapshot::default()))));
                    }
                    // T3 重開或網路中斷：下一輪重新連線。
                    Err(Error::Failed(why)) => {
                        eprintln!("讀取其他電腦失敗：{why}");
                        watcher.client = None;
                        if feed::server().is_none() {
                            watcher = Watcher::default();
                            send(Report::Update(Box::new(Update::State(Snapshot::default()))));
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct Watcher {
    client: Option<Client>,
    round: u32,
    machines: Vec<Machine>,
    last: Vec<Agent>,
    /// 連續幾輪沒有人在工作
    quiet: u32,
}

/// 一台連著的電腦。
struct Machine {
    home: Home,
    projects: HashMap<String, String>,
    /// 對話 id →（更新時間, 讀到的細節），沒變就不重讀
    details: HashMap<String, (String, Detail)>,
    present: Vec<Agent>,
    /// 第一次讀取不補報舊事件
    primed: bool,
    missed: u32,
}

#[derive(Clone, Debug, Default)]
struct Detail {
    activity: Activity,
    since: i64,
    todos: Vec<Todo>,
    question: Option<Question>,
}

/// 能查詢 T3 的東西；測試時換成假的。
trait Ask {
    fn ask(&mut self, tool: &str, args: Value) -> Result<Value, Error>;
}

impl Watcher {
    fn patience(&self) -> Duration {
        if self.quiet >= QUIET_ROUNDS { POLL_QUIET } else { POLL }
    }

    fn poll(&mut self, token: &str) -> Result<Vec<Update>, Error> {
        let mut client = match self.client.take() {
            Some(c) => c,
            None => {
                let origin = feed::server().ok_or_else(|| Error::Failed("T3 Code 沒有在執行".into()))?;
                Client::open(&origin, token)?
            }
        };
        let updates = self.look(&mut client);
        if updates.is_ok() {
            self.client = Some(client);
        }
        updates
    }

    /// 剛授權完看一眼；沒有其他電腦時告訴使用者下一步。
    fn first_look(&mut self, token: &str) -> Option<String> {
        match self.poll(token) {
            Ok(_) if self.machines.is_empty() => {
                Some("已經同意了，但 T3 Code 還沒有連結其他電腦。\n\n請到 T3 Code 的設定 → Environments，按「Link an environment」選擇電腦。連上後島會自動顯示。".into())
            }
            Ok(_) => None,
            Err(Error::Unauthorized) => Some("T3 Code 沒有接受這次授權，請再試一次。".into()),
            Err(Error::Failed(why)) => Some(format!("已經同意了，但暫時讀不到其他電腦：{why}\n\n島會自動繼續嘗試。")),
        }
    }

    fn look(&mut self, t3: &mut dyn Ask) -> Result<Vec<Update>, Error> {
        if self.round.is_multiple_of(LINKS_EVERY) {
            self.links(t3)?;
        }
        self.round = self.round.wrapping_add(1);
        let mut events = Vec::new();
        for machine in &mut self.machines {
            match machine.look(t3) {
                Ok(found) => {
                    machine.missed = 0;
                    events.extend(found);
                }
                Err(Error::Unauthorized) => return Err(Error::Unauthorized),
                Err(Error::Failed(why)) => {
                    eprintln!("{} 沒有回應：{why}", machine.home.name);
                    machine.missed += 1;
                    if machine.missed == PATIENCE {
                        // 離線期間發生的事不補報。
                        (machine.present, machine.primed) = (Vec::new(), false);
                    }
                }
            }
        }
        let agents: Vec<Agent> = self.machines.iter().flat_map(|m| m.present.iter().cloned()).collect();
        self.quiet = if agents.is_empty() { self.quiet.saturating_add(1) } else { 0 };
        let mut updates = Vec::new();
        if agents != self.last {
            self.last.clone_from(&agents);
            updates.push(Update::State(Snapshot { online: true, agents }));
        }
        updates.extend(events.into_iter().map(Update::Event));
        Ok(updates)
    }

    fn links(&mut self, t3: &mut dyn Ask) -> Result<(), Error> {
        let found = t3.ask("t3_environment_links", json!({}))?;
        let homes: Vec<Home> = list(&found["links"])
            .iter()
            .filter_map(|l| {
                // 連到自己的不算，這台已經直接讀了。
                let id = l["environmentId"].as_str().filter(|id| found["environmentId"] != *id)?.to_owned();
                let name = l["label"].as_str().or(l["name"].as_str()).unwrap_or("其他電腦").to_owned();
                Some(Home { id, name })
            })
            .collect();
        self.machines.retain(|m| homes.contains(&m.home));
        for home in homes {
            if !self.machines.iter().any(|m| m.home == home) {
                self.machines.push(Machine { home, projects: HashMap::new(), details: HashMap::new(), present: Vec::new(), primed: false, missed: 0 });
            }
        }
        Ok(())
    }
}

impl Machine {
    fn look(&mut self, t3: &mut dyn Ask) -> Result<Vec<Event>, Error> {
        let args = json!({
            "environmentId": self.home.id, "allProjects": true, "includeSubagents": true, "limit": 50,
            "statuses": ["preparing", "queued", "starting", "running", "waiting"],
        });
        let threads = t3.ask("t3_thread_list", args)?;
        let threads = list(&threads["threads"]);
        let mut agents = Vec::new();
        // 清單新的在前；島上先開工的在前。
        for thread in threads.iter().rev() {
            agents.extend(self.agent(t3, thread)?);
        }
        let now: HashSet<String> = agents.iter().map(|a| a.who.id.clone()).collect();
        // 主導者的回合結束了、隊友還在忙：留在島上等。
        for old in &self.present {
            if !now.contains(&old.who.id) && agents.iter().any(|a| a.who.parent.as_ref() == Some(&old.who.id)) {
                let mut lead = old.clone();
                (lead.status, lead.mood, lead.question) = (Status::Waiting, Mood::Wait, None);
                lead.doing = "等隊友回報".into();
                agents.push(lead);
            }
        }
        let agents = family_order(agents, |a| &a.who);
        let events = if self.primed { self.changes(t3, &agents)? } else { Vec::new() };
        self.details.retain(|id, _| agents.iter().any(|a| a.who.id == *id));
        self.present = agents;
        self.primed = true;
        Ok(events)
    }

    fn agent(&mut self, t3: &mut dyn Ask, thread: &Value) -> Result<Option<Agent>, Error> {
        let Some(id) = thread["threadId"].as_str() else { return Ok(None) };
        let updated = thread["updatedAt"].as_str().unwrap_or_default();
        let detail = match self.details.get(id) {
            Some((at, detail)) if at == updated => detail.clone(),
            _ => {
                let args = json!({ "environmentId": self.home.id, "threadId": id, "view": "activity", "limit": 30, "maxCharsPerItem": 900 });
                let detail = Detail::of(&t3.ask("t3_thread_read", args)?);
                self.details.insert(id.to_owned(), (updated.to_owned(), detail.clone()));
                detail
            }
        };
        let helper = thread["relationshipToParent"] == "subagent";
        let who = Persona {
            id: id.to_owned(),
            title: thread["title"].as_str().unwrap_or_default().to_owned(),
            model: thread["model"].as_str().unwrap_or_default().to_owned(),
            driver: thread["providerInstanceId"].as_str().unwrap_or_default().to_owned(),
            parent: thread["parentThreadId"].as_str().filter(|_| helper).map(str::to_owned),
            home: Some(self.home.clone()),
        };
        let project = self.project(t3, thread["projectId"].as_str().unwrap_or_default())?;
        let asking = thread["waitingForInput"] == true;
        let Activity { mood, doing, words } = detail.activity;
        let wait = Wait::of_tasks(&thread["pendingBackgroundTasks"]).filter(|_| thread["status"] == "waiting");
        let mut agent = Agent {
            who,
            project,
            status: if asking { Status::Asking } else { Status::Working },
            mood: if asking { Mood::Ask } else { mood },
            doing: if asking { ASKING.into() } else { doing },
            since: detail.since,
            todos: detail.todos,
            words,
            question: asking.then(|| detail.question.unwrap_or(Question { text: "需要你回應".into(), options: vec![] })),
        };
        if let Some(wait) = wait.filter(|_| !asking) {
            wait.apply(&mut agent);
        }
        Ok(Some(agent))
    }

    fn project(&mut self, t3: &mut dyn Ask, id: &str) -> Result<String, Error> {
        if !self.projects.contains_key(id) {
            let found = t3.ask("t3_project_list", json!({ "environmentId": self.home.id, "limit": 100 }))?;
            for p in list(&found["projects"]) {
                if let (Some(id), Some(title)) = (p["id"].as_str(), p["title"].as_str()) {
                    self.projects.insert(id.to_owned(), title.to_owned());
                }
            }
            // 查不到的也記著，不用每輪重問。
            self.projects.entry(id.to_owned()).or_default();
        }
        Ok(self.projects[id].clone())
    }

    /// 和上一輪比，誰剛被派出來、誰離開了。
    fn changes(&self, t3: &mut dyn Ask, now: &[Agent]) -> Result<Vec<Event>, Error> {
        let mut events = Vec::new();
        let known = |id: &str| now.iter().chain(&self.present).find(|a| a.who.id == id).map(|a| a.who.clone());
        for a in now.iter().filter(|a| !self.present.iter().any(|b| b.who.id == a.who.id)) {
            if let Some(lead) = a.who.parent.as_deref().and_then(known) {
                events.push(Event::Talk { from: lead, to: a.who.clone(), kind: TalkKind::Spawn, text: a.who.title.clone() });
            }
        }
        for gone in self.present.iter().filter(|a| !now.iter().any(|b| b.who.id == a.who.id)).map(|a| &a.who) {
            let (status, text) = self.ending(t3, gone)?;
            let failed = match status.as_str() {
                "completed" | "idle" => false,
                "failed" => true,
                // 使用者自己按停的不用再提醒一次。
                _ => continue,
            };
            events.push(match gone.parent.as_deref().and_then(known) {
                Some(lead) => Event::Talk { from: gone.clone(), to: lead, kind: if failed { TalkKind::Setback } else { TalkKind::Report }, text },
                None => Event::Finished { who: gone.clone(), text, failed },
            });
        }
        Ok(events)
    }

    /// 結束時的狀態與最後說的話。
    fn ending(&self, t3: &mut dyn Ask, who: &Persona) -> Result<(String, String), Error> {
        if who.parent.is_some() {
            // 讀取隊友的成果會被 T3 當成「主導者已收到」，所以只看清單上的狀態，不讀內容。
            let found = t3.ask("t3_thread_list", json!({ "environmentId": self.home.id, "allProjects": true, "includeSubagents": true, "limit": 50 }))?;
            let thread = list(&found["threads"]).iter().find(|t| t["threadId"] == who.id.as_str());
            return Ok((thread.and_then(|t| t["status"].as_str()).unwrap_or_default().to_owned(), String::new()));
        }
        let found = t3.ask("t3_thread_read", json!({ "environmentId": self.home.id, "threadId": who.id, "limit": 4, "maxCharsPerItem": 600 }))?;
        let last = list(&found["items"]).iter().rev().find(|i| i["type"] == "assistant_message");
        let text = last.and_then(|i| i["text"].as_str()).map(|t| tidy(t, 160)).unwrap_or_default();
        Ok((found["thread"]["status"].as_str().unwrap_or_default().to_owned(), text))
    }
}

impl Detail {
    fn of(read: &Value) -> Self {
        let run = read["thread"]["activeRunId"].as_str();
        // 只看這一回合；新的在前。
        let items: Vec<&Value> = list(&read["items"]).iter().rev().filter(|i| run.is_none() || i["runId"].as_str() == run).collect();
        let text = |i: &Value| i["text"].as_str().unwrap_or_default().to_owned();
        let of_kind = |kind: &str| items.iter().find(|i| i["type"] == kind).map(|i| text(i));
        let todos = of_kind("todo_list").map(|t| todos(&t)).unwrap_or_default();
        let runs = list(&read["recentRuns"]);
        let active = runs.iter().find(|r| r["runId"].as_str() == run).or(runs.first());
        let steps: Vec<Item> = items
            .iter()
            .map(|i| {
                let text = text(i);
                Item {
                    kind: i["type"].as_str().unwrap_or_default().to_owned(),
                    status: i["status"].as_str().unwrap_or_default().to_owned(),
                    tool: field(&text, "toolName"),
                    file: text.lines().next().map(str::to_owned),
                    input: Some(i["commandInput"].as_str().map_or(text, str::to_owned)),
                }
            })
            .collect();
        Self {
            activity: Activity::of(&steps, items.iter().filter(|i| i["type"] == "assistant_message").filter_map(|i| i["text"].as_str())),
            since: active.and_then(|r| r["requestedAt"].as_str()).map_or(0, millis),
            todos,
            question: items.iter().find(|i| i["type"] == "user_input_request" && i["status"] != "completed").map(|i| feed::question("user_input", Some(&text(i)), None)),
        }
    }
}

/// 待辦清單的純文字：每行 `[狀態] 內容`。
fn todos(text: &str) -> Vec<Todo> {
    text.lines().filter_map(|l| l.strip_prefix('[')?.split_once("] ")).map(|(status, text)| feed::todo(status, text)).collect()
}

/// 內容可能被截斷，不一定是完整 JSON，直接找欄位。
fn field(text: &str, key: &str) -> Option<String> {
    let rest = text.split_once(&format!("\"{key}\":\""))?.1;
    rest.split('"').next().map(str::to_owned)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests;
