//! 從 T3 Code 的本機資料庫唯讀取得 agent 狀態，並把前後差異整理成事件。
//!
//! 只開唯讀連線，不寫入、不呼叫任何 T3 指令。資料沒變時只花一次 `data_version` 查詢。

use crate::chara::puppet::Mood;
use crate::model::*;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

#[allow(clippy::large_enum_variant)] // 一次只有幾筆，不值得多一層配置
pub enum Update {
    State(Snapshot),
    Event(Event),
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("T3CODE_HOME").map(PathBuf::from);
    home.unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".t3")).join("userdata")
}

/// 開啟對話用的環境代號。
pub fn environment_id() -> Option<String> {
    let id = std::fs::read_to_string(data_dir().join("environment-id")).ok()?;
    Some(id.trim().to_owned()).filter(|id| !id.is_empty())
}

/// 在背景持續監看，有變化才呼叫 `send`；`send` 回傳 false 時結束。
pub fn watch(send: impl Fn(Update) -> bool + Send + 'static) {
    std::thread::Builder::new()
        .name("t3-feed".into())
        .spawn(move || {
            crate::win::economy(true);
            let mut feed: Option<Feed> = None;
            let mut last: Option<Snapshot> = None;
            loop {
                let mut updates = Vec::new();
                if server().is_none() {
                    feed = None;
                    updates.push(Update::State(Snapshot::default()));
                } else {
                    if feed.is_none() {
                        feed = Feed::open(&data_dir().join("statev2.sqlite")).ok();
                    }
                    if let Some(f) = &mut feed {
                        match f.poll() {
                            Ok(found) => updates = found,
                            // T3 正在更新資料庫結構或重開：丟掉連線，下一輪重來。
                            Err(error) => {
                                eprintln!("讀取 T3 狀態失敗：{error}");
                                feed = None;
                            }
                        }
                    }
                }
                for update in updates {
                    if let Update::State(s) = &update {
                        if last.as_ref() == Some(s) {
                            continue;
                        }
                        last = Some(s.clone());
                    }
                    if !send(update) {
                        return;
                    }
                }
                // 沒有人在工作時，晚半秒發現新的人看不出差別。
                let quiet = last.as_ref().is_none_or(|s| s.agents.is_empty());
                std::thread::sleep(Duration::from_millis(match feed {
                    None => 2500,
                    Some(_) if quiet => 1000,
                    Some(_) => 450,
                }));
            }
        })
        .expect("無法建立監看執行緒");
}

/// 執行中的 T3 伺服器位址。
/// T3 被強制結束時，資料庫裡會留著「執行中」的殘影，所以要確認伺服器真的活著。
pub fn server() -> Option<String> {
    let text = std::fs::read_to_string(data_dir().join("server-runtime.json")).ok()?;
    let info: Value = serde_json::from_str(&text).ok()?;
    let alive = info["pid"].as_u64().is_some_and(|pid| crate::win::process_alive(pid as u32));
    alive.then(|| info["origin"].as_str().unwrap_or_default().to_owned())
}

const ACTIVE: &str = "('queued','preparing','starting','running','waiting')";
const T: &str = "orchestration_v2_projection_";

pub struct Feed {
    db: Connection,
    version: Option<i64>,
    /// 上一輪在場的人
    present: HashMap<String, Seen>,
    /// 已經報過的提問、完成與訊息
    told: HashSet<String>,
    message_row: i64,
    run_row: i64,
    transfer_row: i64,
    primed: bool,
}

struct Seen {
    who: Persona,
    run: String,
}

/// 一位在場者與其目前回合。
struct Entry {
    agent: Agent,
    run: String,
}

impl Feed {
    pub fn open(path: &std::path::Path) -> rusqlite::Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(Duration::from_millis(400))?;
        Ok(Self {
            db,
            version: None,
            present: HashMap::new(),
            told: HashSet::new(),
            message_row: 0,
            run_row: 0,
            transfer_row: 0,
            primed: false,
        })
    }

    pub fn poll(&mut self) -> rusqlite::Result<Vec<Update>> {
        let version: i64 = self.db.query_row("PRAGMA data_version", [], |r| r.get(0))?;
        if self.version == Some(version) {
            return Ok(Vec::new());
        }
        // 同一個讀取交易內完成，畫面不會出現半新半舊的狀態。
        self.db.execute_batch("BEGIN")?;
        let result = self.read();
        let _ = self.db.execute_batch("COMMIT");
        let updates = result?;
        self.version = Some(version);
        Ok(updates)
    }

    fn read(&mut self) -> rusqlite::Result<Vec<Update>> {
        let entries = self.entries()?;
        let mut events = Vec::new();
        if self.primed {
            self.departures(&entries, &mut events)?;
            self.quick_runs(&entries, &mut events)?;
            self.arrivals(&entries, &mut events)?;
            self.messages(&mut events)?;
            self.handoffs(&mut events)?;
        }
        self.message_row = self.last_row("messages")?;
        self.run_row = self.last_row("runs")?;
        self.transfer_row = self.last_row("context_transfers")?;
        self.present = entries.iter().map(|e| (e.agent.who.id.clone(), Seen { who: e.agent.who.clone(), run: e.run.clone() })).collect();
        self.primed = true;
        let agents = entries.into_iter().map(|e| e.agent).collect();
        let mut updates = vec![Update::State(Snapshot { online: true, agents })];
        updates.extend(events.into_iter().map(Update::Event));
        Ok(updates)
    }

    fn last_row(&self, table: &str) -> rusqlite::Result<i64> {
        self.db.query_row(&format!("SELECT COALESCE(MAX(rowid),0) FROM {T}{table}"), [], |r| r.get(0))
    }

    // ---------- 在場的人 ----------

    fn entries(&self) -> rusqlite::Result<Vec<Entry>> {
        let mut out: Vec<Entry> = Vec::new();
        let mut rows = self.db.prepare_cached(&format!(
            "SELECT thread_id, run_id, status, requested_at, provider, json_extract(payload_json,'$.modelSelection.model')
             FROM {T}runs WHERE status IN {ACTIVE} ORDER BY requested_at"
        ))?;
        let runs: Vec<(String, String, String, String, String, Option<String>)> = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (thread, run, status, at, driver, model) in runs {
            if status == "queued" && out.iter().any(|e| e.agent.who.id == thread) {
                continue;
            }
            let Some((mut who, project)) = self.persona(&thread)? else { continue };
            who.driver = driver;
            who.model = model.unwrap_or(who.model);
            let Activity { mood, doing, words, action } = self.activity("run_id", &run)?;
            let todos = self.todos(&run)?;
            let agent = Agent { who, project, status: Status::Working, mood, doing, since: millis(&at), todos, words, action, question: None };
            // 同一對話有多個回合時，以最新的為準。
            out.retain(|e| e.agent.who.id != thread);
            out.push(Entry { agent, run });
        }
        self.add_native_helpers(&mut out)?;
        self.add_waiting_leads(&mut out)?;
        self.add_questions(&mut out)?;
        Ok(family_order(out, |e| &e.agent.who))
    }

    /// 提供者自己開的 subagent（例如 Claude 的 Agent 工具）沒有獨立回合，要另外補上。
    fn add_native_helpers(&self, out: &mut Vec<Entry>) -> rusqlite::Result<()> {
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT thread_id, COALESCE(child_thread_id, subagent_id), provider, started_at,
                    json_extract(payload_json,'$.title'), json_extract(payload_json,'$.model'), substr(json_extract(payload_json,'$.prompt'),1,120)
             FROM {T}subagents WHERE status IN ('pending','starting','running','waiting')"
        ))?;
        type Helper = (String, String, String, Option<String>, Option<String>, Option<String>, Option<String>);
        let helpers: Vec<Helper> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (parent, id, driver, at, title, model, prompt) in helpers {
            if out.iter().any(|e| e.agent.who.id == id) {
                continue;
            }
            let Some((lead, project)) = self.persona(&parent)? else { continue };
            let title = title.filter(|t| !t.trim().is_empty()).or(prompt).unwrap_or_else(|| "協助處理".into());
            let Activity { mood, doing, words, action } = self.activity("thread_id", &id)?;
            let who = Persona { id, title: tidy(&title, 60), model: model.unwrap_or(lead.model), driver, parent: Some(parent), home: None };
            let since = at.as_deref().map_or(0, millis);
            out.push(Entry { agent: Agent { who, project, status: Status::Working, mood, doing, since, todos: Vec::new(), words, action, question: None }, run: String::new() });
        }
        Ok(())
    }

    /// 主導者的回合已結束、隊友還在忙：留在島上等，不算完成。
    fn add_waiting_leads(&self, out: &mut Vec<Entry>) -> rusqlite::Result<()> {
        let leads: Vec<(String, i64)> = out.iter().filter_map(|e| Some((e.agent.who.parent.clone()?, e.agent.since))).collect();
        for (lead, since) in leads {
            if out.iter().any(|e| e.agent.who.id == lead) {
                continue;
            }
            // 只補真的在等回報的；單純「以前派過」不算。
            let pending: bool = self.db.prepare_cached(&format!(
                "SELECT EXISTS(SELECT 1 FROM {T}subagents WHERE thread_id=?1 AND status IN ('pending','starting','running','waiting'))"
            ))?.query_row([&lead], |r| r.get(0))?;
            let Some((who, project)) = self.persona(&lead)?.filter(|_| pending) else { continue };
            let Activity { words, action, .. } = match self.last_run(&lead)? {
                Some(run) => self.activity("run_id", &run)?,
                None => Activity::default(),
            };
            let doing = "等隊友回報".into();
            let agent = Agent { who, project, status: Status::Waiting, mood: Mood::Wait, doing, since, todos: Vec::new(), words, action, question: None };
            out.push(Entry { agent, run: String::new() });
        }
        Ok(())
    }

    fn add_questions(&self, out: &mut Vec<Entry>) -> rusqlite::Result<()> {
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT q.thread_id, q.kind, q.created_at,
                    (SELECT json_extract(i.payload_json,'$.questions') FROM {T}turn_items i WHERE i.node_id=q.node_id AND i.type='user_input_request' LIMIT 1),
                    (SELECT COALESCE(json_extract(i.payload_json,'$.title'), substr(json_extract(i.payload_json,'$.input'),1,200)) FROM {T}turn_items i WHERE i.node_id=q.node_id LIMIT 1)
             FROM {T}runtime_requests q WHERE q.status='pending' ORDER BY q.created_at"
        ))?;
        type Pending = (String, String, String, Option<String>, Option<String>);
        let mut pending: Vec<(String, String, Question)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<Vec<Pending>>>()?
            .into_iter()
            .map(|(thread, kind, at, questions, detail)| (thread, at, question(&kind, questions.as_deref(), detail.as_deref())))
            .collect();
        for entry in out.iter() {
            pending.extend(self.secret(&entry.agent.who.id)?.map(|(at, q)| (entry.agent.who.id.clone(), at, q)));
        }
        for (thread, at, question) in pending {
            let index = match out.iter().position(|e| e.agent.who.id == thread) {
                Some(i) => i,
                None => {
                    // 回合結束後才等答案的提問（Codex 會這樣）。
                    let Some((who, project)) = self.persona(&thread)? else { continue };
                    let agent = Agent {
                        who,
                        project,
                        status: Status::Asking,
                        mood: Mood::Ask,
                        doing: String::new(),
                        since: millis(&at),
                        todos: Vec::new(),
                        words: Vec::new(),
                        action: None,
                        question: None,
                    };
                    out.push(Entry { agent, run: String::new() });
                    out.len() - 1
                }
            };
            let agent = &mut out[index].agent;
            agent.status = Status::Asking;
            agent.mood = Mood::Ask;
            agent.doing = "等你回覆".into();
            agent.question = Some(question);
        }
        Ok(())
    }

    /// 要求輸入密碼、金鑰的卡片。
    fn secret(&self, thread: &str) -> rusqlite::Result<Option<(String, Question)>> {
        self.db
            .prepare_cached(&format!(
                "SELECT updated_at, json_extract(payload_json,'$.label') FROM {T}turn_items
                 WHERE thread_id=?1 AND type='secret_request' AND status IN ('pending','running','waiting') LIMIT 1"
            ))?
            .query_row([thread], |r| {
                let label: Option<String> = r.get(1)?;
                let text = format!("需要你輸入：{}", tidy(&label.unwrap_or_else(|| "密碼或金鑰".into()), 80));
                Ok((r.get(0)?, Question { text, options: vec![] }))
            })
            .optional()
    }

    fn persona(&self, thread: &str) -> rusqlite::Result<Option<(Persona, String)>> {
        self.db
            .prepare_cached(&format!(
                "SELECT t.thread_id, t.title, json_extract(t.payload_json,'$.modelSelection.model'), t.default_provider,
                        json_extract(t.payload_json,'$.lineage.parentThreadId'), json_extract(t.payload_json,'$.lineage.relationshipToParent'), p.title
                 FROM {T}threads t LEFT JOIN projection_projects p ON p.project_id=t.project_id WHERE t.thread_id=?1 AND t.deleted_at IS NULL"
            ))?
            .query_row([thread], |r| {
                let (parent, relation): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
                let who = Persona {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    model: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    driver: r.get(3)?,
                    parent: parent.filter(|_| relation.as_deref() == Some("subagent")),
                    home: None,
                };
                Ok((who, r.get::<_, Option<String>>(6)?.unwrap_or_default()))
            })
            .optional()
    }

    /// 目前動作、最近的思考與說的話。`column` 是 `run_id` 或 `thread_id`。
    fn activity(&self, column: &str, id: &str) -> rusqlite::Result<Activity> {
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT type, status, json_extract(payload_json,'$.toolName'), substr(json_extract(payload_json,'$.input'),1,600), json_extract(payload_json,'$.fileName')
             FROM {T}turn_items WHERE {column}=?1 ORDER BY ordinal DESC LIMIT 30"
        ))?;
        let items: Vec<Item> = stmt.query_map([id], Item::read)?.collect::<rusqlite::Result<_>>()?;
        // 一段話之後可能接著做很多事，不能只從最近的項目裡找。
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT type, substr(json_extract(payload_json,'$.text'),1,600) FROM {T}turn_items
             WHERE {column}=?1 AND type IN ('assistant_message','reasoning') AND trim(COALESCE(json_extract(payload_json,'$.text'),''))<>''
             ORDER BY ordinal DESC LIMIT {}",
            Words::KEPT
        ))?;
        let said: Vec<(String, String)> = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(Activity::of(&items, said.iter().filter_map(|(kind, text)| Words::of(kind, text))))
    }

    fn todos(&self, run: &str) -> rusqlite::Result<Vec<Todo>> {
        let steps: Option<Option<String>> = self
            .db
            .prepare_cached(&format!("SELECT json_extract(payload_json,'$.steps') FROM {T}plans WHERE run_id=?1 AND kind='todo_list' ORDER BY rowid DESC LIMIT 1"))?
            .query_row([run], |r| r.get(0))
            .optional()?;
        let steps: Vec<Value> = steps.flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Ok(steps.iter().filter_map(|s| Some(todo(s["status"].as_str()?, s["text"].as_str()?))).collect())
    }

    // ---------- 前後差異 → 事件 ----------

    fn departures(&mut self, now: &[Entry], events: &mut Vec<Event>) -> rusqlite::Result<()> {
        let gone: Vec<(Persona, String)> = self
            .present
            .values()
            .filter(|seen| !now.iter().any(|e| e.agent.who.id == seen.who.id))
            .map(|seen| (seen.who.clone(), seen.run.clone()))
            .collect();
        for (who, run) in gone {
            self.finish(who, &run, events)?;
        }
        Ok(())
    }

    /// 兩次查詢之間就開始又結束的短回合。
    fn quick_runs(&mut self, now: &[Entry], events: &mut Vec<Event>) -> rusqlite::Result<()> {
        let rows: Vec<(String, String)> = self
            .db
            .prepare_cached(&format!("SELECT run_id, thread_id FROM {T}runs WHERE rowid>?1 AND status IN ('completed','failed')"))?
            .query_map([self.run_row], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (run, thread) in rows {
            if now.iter().any(|e| e.agent.who.id == thread) {
                continue;
            }
            if let Some((who, _)) = self.persona(&thread)? {
                self.finish(who, &run, events)?;
            }
        }
        Ok(())
    }

    fn finish(&mut self, who: Persona, run: &str, events: &mut Vec<Event>) -> rusqlite::Result<()> {
        // 等隊友的主導者與提供者內建的 subagent 沒有自己的回合，改看該對話最後一個回合。
        let latest = if run.is_empty() && who.parent.is_none() { self.last_run(&who.id)? } else { None };
        let run = latest.as_deref().unwrap_or(run);
        let status: String = if run.is_empty() {
            self.db
                .prepare_cached(&format!("SELECT status FROM {T}subagents WHERE child_thread_id=?1 OR subagent_id=?1 ORDER BY rowid DESC LIMIT 1"))?
                .query_row([&who.id], |r| r.get(0))
                .optional()?
                .unwrap_or_default()
        } else {
            self.db.prepare_cached(&format!("SELECT status FROM {T}runs WHERE run_id=?1"))?.query_row([run], |r| r.get(0)).optional()?.unwrap_or_default()
        };
        // 使用者自己按停、取消或回溯的不用再提醒一次。
        let failed = match status.as_str() {
            "completed" | "idle" => false,
            "failed" => true,
            _ => return Ok(()),
        };
        let key = format!("done:{}:{run}", who.id);
        if !self.told.insert(key) {
            return Ok(());
        }
        let text = self.last_words(&who.id, run, failed)?;
        match self.lead(&who)? {
            Some(lead) => events.push(Event::Talk { from: who, to: lead, kind: if failed { TalkKind::Setback } else { TalkKind::Report }, text }),
            None => events.push(Event::Finished { who, text, failed }),
        }
        Ok(())
    }

    fn last_run(&self, thread: &str) -> rusqlite::Result<Option<String>> {
        self.db
            .prepare_cached(&format!("SELECT run_id FROM {T}runs WHERE thread_id=?1 ORDER BY ordinal DESC LIMIT 1"))?
            .query_row([thread], |r| r.get(0))
            .optional()
    }

    fn lead(&self, who: &Persona) -> rusqlite::Result<Option<Persona>> {
        Ok(match &who.parent {
            Some(parent) => self.persona(parent)?.map(|(p, _)| p),
            None => None,
        })
    }

    fn last_words(&self, thread: &str, run: &str, failed: bool) -> rusqlite::Result<String> {
        if failed {
            let error: Option<Option<String>> = self
                .db
                .prepare_cached(&format!(
                    "SELECT COALESCE(json_extract(payload_json,'$.message'), json_extract(payload_json,'$.failure.message'), json_extract(payload_json,'$.text'))
                     FROM {T}turn_items WHERE run_id=?1 AND type='error' ORDER BY ordinal DESC LIMIT 1"
                ))?
                .query_row([run], |r| r.get(0))
                .optional()?;
            return Ok(error.flatten().map_or_else(|| "中途發生錯誤，點這裡看詳情".into(), |e| tidy(&e, 160)));
        }
        let (column, id) = if run.is_empty() { ("thread_id", thread) } else { ("run_id", run) };
        let text: Option<Option<String>> = self
            .db
            .prepare_cached(&format!(
                "SELECT substr(json_extract(payload_json,'$.text'),1,600) FROM {T}messages WHERE {column}=?1 AND role='assistant' ORDER BY created_at DESC, rowid DESC LIMIT 1"
            ))?
            .query_row([id], |r| r.get(0))
            .optional()?;
        Ok(tidy(&text.flatten().unwrap_or_default(), 160))
    }

    fn arrivals(&mut self, now: &[Entry], events: &mut Vec<Event>) -> rusqlite::Result<()> {
        for e in now {
            let who = &e.agent.who;
            // 只有第一次登場算派工；之後再被叫起來由訊息事件呈現。
            if who.parent.is_none() || self.present.contains_key(&who.id) || !self.told.insert(format!("spawn:{}", who.id)) || self.old_thread(&who.id)? {
                continue;
            }
            if let Some(lead) = self.lead(who)? {
                events.push(Event::Talk { from: lead, to: who.clone(), kind: TalkKind::Spawn, text: who.title.clone() });
            }
        }
        Ok(())
    }

    /// 建立超過兩分鐘的對話不是剛派出來的。
    fn old_thread(&self, thread: &str) -> rusqlite::Result<bool> {
        let at: Option<String> =
            self.db.prepare_cached(&format!("SELECT created_at FROM {T}threads WHERE thread_id=?1"))?.query_row([thread], |r| r.get(0)).optional()?;
        Ok(at.is_some_and(|at| chrono::Utc::now().timestamp_millis() - millis(&at) > 120_000))
    }

    fn messages(&mut self, events: &mut Vec<Event>) -> rusqlite::Result<()> {
        let rows: Vec<(String, String, String, Option<String>)> = self
            .db
            .prepare_cached(&format!(
                "SELECT message_id, thread_id, json_extract(payload_json,'$.senderThreadId'), substr(json_extract(payload_json,'$.text'),1,600)
                 FROM {T}messages WHERE rowid>?1 AND role='user' AND json_extract(payload_json,'$.senderThreadId') IS NOT NULL ORDER BY rowid"
            ))?
            .query_map([self.message_row], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, to, from, text) in rows {
            // 派工時附的第一則訊息已經由派工事件呈現。
            if from == to || id.starts_with("message:delegated-task:") || !self.told.insert(format!("message:{id}")) {
                continue;
            }
            if let (Some((from, _)), Some((to, _))) = (self.persona(&from)?, self.persona(&to)?) {
                events.push(Event::Talk { from, to, kind: TalkKind::Message, text: tidy(&text.unwrap_or_default(), 160) });
            }
        }
        Ok(())
    }

    fn handoffs(&mut self, events: &mut Vec<Event>) -> rusqlite::Result<()> {
        type Transfer = (String, String, Option<String>, Option<String>);
        let rows: Vec<Transfer> = self
            .db
            .prepare_cached(&format!(
                "SELECT source_thread_id, target_thread_id, json_extract(payload_json,'$.sourceProviderInstanceId'), json_extract(payload_json,'$.targetProviderInstanceId')
                 FROM {T}context_transfers WHERE rowid>?1 AND type='provider_handoff' ORDER BY rowid"
            ))?
            .query_map(params![self.transfer_row], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (from, to, before, after) in rows {
            let (Some((mut from, _)), Some((mut to, _))) = (self.persona(&from)?, self.persona(&to)?) else { continue };
            if before == after {
                continue;
            }
            // 同一個對話換人：交棒者用原本的提供者決定長相。
            if from.id == to.id {
                from.model = before.clone().unwrap_or_default();
                from.id = format!("{}#{}", from.id, from.model);
            }
            from.driver = before.unwrap_or(from.driver);
            to.driver = after.unwrap_or(to.driver);
            let text = to.title.clone();
            events.push(Event::Talk { from, to, kind: TalkKind::Handoff, text });
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Activity {
    pub mood: Mood,
    pub doing: String,
    pub words: Vec<Words>,
    pub action: Option<String>,
}

impl Words {
    /// 最多留幾段。
    const KEPT: usize = 4;

    pub(crate) fn of(kind: &str, text: &str) -> Option<Self> {
        let thought = match kind {
            "reasoning" => true,
            "assistant_message" => false,
            _ => return None,
        };
        let text = tidy(text, 160);
        (!text.is_empty()).then_some(Self { thought, text })
    }
}

impl Default for Activity {
    fn default() -> Self {
        Self { mood: Mood::Think, doing: "思考中".into(), words: Vec::new(), action: None }
    }
}

impl Activity {
    /// `items` 與 `words` 都是新的在前。
    pub fn of(items: &[Item], words: impl Iterator<Item = Words>) -> Self {
        let mut out = Self { words: words.take(Words::KEPT).collect(), ..Self::default() };
        // 正在跑的步驟優先；都結束了就是在想下一步。
        let running = items.iter().filter(|i| matches!(i.status.as_str(), "running" | "pending" | "waiting")).find_map(Item::describe);
        let speaking = || items.iter().find(|i| i.describe().is_some()).filter(|i| i.kind == "assistant_message").and_then(Item::describe);
        if let Some((mood, doing)) = running.or_else(speaking) {
            (out.mood, out.doing) = (mood, doing);
        }
        out.action = items.iter().filter_map(Item::describe).find(|(mood, _)| !matches!(mood, Mood::Think | Mood::Talk)).map(|(_, text)| text);
        out
    }
}

/// 對話裡的一個步驟。
pub(crate) struct Item {
    pub kind: String,
    pub status: String,
    pub tool: Option<String>,
    pub input: Option<String>,
    pub file: Option<String>,
}

impl Item {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        // input 可能是文字，也可能是物件；都以文字處理。
        Ok(Self { kind: r.get(0)?, status: r.get(1)?, tool: r.get(2)?, input: r.get(3)?, file: r.get(4)? })
    }

    /// 這個步驟的動作與說明；不值得顯示的回傳 `None`。
    fn describe(&self) -> Option<(Mood, String)> {
        let input = self.input.as_deref().unwrap_or_default();
        Some(match self.kind.as_str() {
            "command_execution" => (Mood::Run, command(input)),
            "file_change" => (Mood::Write, file_name(self.file.as_deref().unwrap_or_default()).map_or("改檔案".into(), |f| format!("改 {f}"))),
            "file_search" => (Mood::Search, "找檔案".into()),
            "web_search" => (Mood::Search, "上網查資料".into()),
            "reasoning" => (Mood::Think, "思考中".into()),
            "todo_list" => (Mood::Think, "安排步驟".into()),
            "assistant_message" => (Mood::Talk, "回覆中".into()),
            "compaction" => (Mood::Read, "整理記憶".into()),
            "subagent" => (Mood::Delegate, "和隊友合作".into()),
            "dynamic_tool" => tool(self.tool.as_deref().unwrap_or_default(), input),
            _ => return None,
        })
    }
}

fn tool(name: &str, input: &str) -> (Mood, String) {
    let short = name.rsplit("__").next().unwrap_or(name).rsplit('.').next().unwrap_or(name).to_lowercase();
    let path = ["file_path", "path", "notebook_path"].iter().find_map(|k| file_name(&text_field(input, k)?));
    let has = |keys: &[&str]| keys.iter().any(|k| short.contains(k));
    if has(&["delegate_task", "spawn_agent"]) || short == "agent" || short == "task" {
        (Mood::Delegate, "派工給隊友".into())
    } else if has(&["thread_send", "send_message", "sendmessage"]) {
        (Mood::Delegate, "傳訊息給隊友".into())
    } else if has(&["wait"]) {
        (Mood::Wait, "等背景工作".into())
    } else if short == "read" || has(&["view_image", "thread_read", "read_file"]) {
        (Mood::Read, path.map_or("讀資料".into(), |f| format!("讀 {f}")))
    } else if has(&["edit", "write"]) {
        (Mood::Write, path.map_or("改檔案".into(), |f| format!("改 {f}")))
    } else if has(&["grep", "glob", "search", "list"]) {
        (Mood::Search, "找資料".into())
    } else if has(&["preview", "browser", "html"]) {
        (Mood::Read, "看畫面".into())
    } else if has(&["pull_request", "issue"]) {
        (Mood::Read, "處理 GitHub".into())
    } else if has(&["run", "powershell", "bash", "exec", "shell"]) {
        (Mood::Run, command(&["command", "cmd", "cmds"].iter().find_map(|k| text_field(input, k)).unwrap_or_default()))
    } else {
        (Mood::Run, if short.is_empty() { "使用工具".into() } else { short })
    }
}

/// 從 JSON 取一段文字；是清單就取第一個。
/// 內容只取了開頭，不一定是完整 JSON，所以直接找欄位。
fn text_field(json: &str, key: &str) -> Option<String> {
    let rest = json.split_once(&format!("\"{key}\":"))?.1.trim_start().trim_start_matches('[').trim_start().strip_prefix('"')?;
    let mut escaped = false;
    let end = rest.find(|c| {
        let end = c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        end
    });
    let raw = &rest[..end.unwrap_or(rest.len())];
    Some(serde_json::from_str(&format!("\"{raw}\"")).unwrap_or_else(|_| raw.to_owned()))
}

/// 指令照原文，壓成一行。只去掉外層的 PowerShell 與開頭的切換資料夾，否則一行裡看不到真正的指令。
fn command(input: &str) -> String {
    let mut text = input.trim();
    if let Some((shell, inner)) = text.split_once(" -Command ") {
        if shell.trim_end_matches('"').to_lowercase().ends_with("pwsh.exe") || shell.trim_end_matches('"').to_lowercase().ends_with("powershell.exe") {
            let inner = inner.trim();
            text = ['"', '\''].iter().find_map(|&q| inner.strip_prefix(q).map(|i| i.strip_suffix(q).unwrap_or(i))).unwrap_or(inner).trim();
        }
    }
    while text.starts_with("cd ") || text.starts_with("Set-Location ") {
        let Some(end) = text.find(['\n', ';', '&']) else { break };
        let rest = text[end..].trim_start_matches(['\n', '\r', ';', '&', ' ']);
        if rest.is_empty() {
            break;
        }
        text = rest;
    }
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() { "執行指令".into() } else { line.chars().take(120).collect() }
}

fn file_name(path: &str) -> Option<String> {
    path.rsplit(['/', '\\']).next().filter(|f| !f.is_empty()).map(str::to_owned)
}

pub(crate) fn question(kind: &str, questions: Option<&str>, detail: Option<&str>) -> Question {
    let parsed: Value = questions.and_then(|q| serde_json::from_str(q).ok()).unwrap_or(Value::Null);
    if let Some(first) = parsed.as_array().and_then(|q| q.first()) {
        let more = parsed.as_array().map_or(0, |q| q.len() - 1);
        let text = first["question"].as_str().or(first["header"].as_str()).unwrap_or("有問題想問你");
        let options = first["options"].as_array().map(|o| o.iter().filter_map(|o| o["label"].as_str().map(|l| tidy(l, 40))).collect()).unwrap_or_default();
        let tail = if more > 0 { format!("（還有 {more} 題）") } else { String::new() };
        return Question { text: tidy(text, 180) + &tail, options };
    }
    let text = match (kind, detail) {
        ("user_input", _) => "有問題想問你".into(),
        (_, Some(d)) => format!("想請你同意：{}", tidy(d, 140)),
        _ => "想請你同意下一步".into(),
    };
    Question { text, options: vec![] }
}

pub(crate) fn todo(status: &str, text: &str) -> Todo {
    let state = match status {
        "completed" => Progress::Done,
        "running" => Progress::Doing,
        _ => Progress::Waiting,
    };
    Todo { text: tidy(text, 60), state }
}

/// 隊友緊跟在派出它的人後面，其餘維持原本順序。
pub(crate) fn family_order<T>(people: Vec<T>, who: impl Fn(&T) -> &Persona) -> Vec<T> {
    let ids: HashSet<String> = people.iter().map(|p| who(p).id.clone()).collect();
    let (mut next, mut helpers): (Vec<T>, Vec<T>) = people.into_iter().partition(|p| who(p).parent.as_ref().is_none_or(|id| !ids.contains(id)));
    next.reverse();
    let mut out = Vec::with_capacity(ids.len());
    while let Some(one) = next.pop() {
        let (mut mine, rest): (Vec<T>, Vec<T>) = helpers.into_iter().partition(|p| who(p).parent.as_ref() == Some(&who(&one).id));
        helpers = rest;
        out.push(one);
        mine.reverse();
        next.extend(mine);
    }
    out
}

/// 收掉 Markdown 記號與換行，壓成一段好讀的短文。
pub fn tidy(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let line = line.trim_start_matches(['#', '>', '-', '*', ' ']).replace("**", "").replace('`', "");
        if fenced || line.is_empty() || line.chars().all(|c| "|-: ".contains(c)) {
            continue;
        }
        if !out.is_empty() {
            out.push(if out.ends_with(['。', '！', '？', '：', '，', '.', ':']) { ' ' } else { '　' });
        }
        out.push_str(&unlink(&line));
        if out.chars().count() > max {
            break;
        }
    }
    if out.chars().count() > max {
        out = out.chars().take(max).collect::<String>() + "…";
    }
    out
}

/// `[文字](網址)` → 文字
fn unlink(line: &str) -> String {
    let (mut out, mut rest) = (String::new(), line);
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](").map(|i| i + open) else { break };
        let Some(end) = rest[mid..].find(')').map(|i| i + mid) else { break };
        out.push_str(rest[..open].trim_end_matches('!'));
        out.push_str(&rest[open + 1..mid]);
        rest = &rest[end + 1..];
    }
    out + rest
}

pub(crate) fn millis(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(at).map_or(0, |t| t.timestamp_millis())
}

#[cfg(test)]
mod tests;
