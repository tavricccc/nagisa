//! 回合已經結束、對話卻還在等的人：背景工作、PR 檢查，或等使用者親自操作。
use super::*;
use std::time::Instant;

/// 等到之後，T3 要一點時間才會叫醒對話；這段時間不算做完。
const WAKE: Duration = Duration::from_secs(5);

/// 還在等什麼。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wait {
    Work(String),
    /// 只有使用者能完成，例如登入
    User(Question),
}

impl Wait {
    /// `tasks` 是 T3 的 `pendingBackgroundTasks`；沒有標明要等的（例如開著的伺服器）不算。
    pub fn of_tasks(tasks: &Value) -> Option<Self> {
        let awaited: Vec<&Value> = tasks.as_array()?.iter().filter(|t| t["awaited"] == true).collect();
        let name = |t: &Value| ["description", "command"].iter().find_map(|k| t[k].as_str()).map(|s| tidy(s, 80)).filter(|s| !s.is_empty());
        if let Some(task) = awaited.iter().find(|t| t["needsUserAction"] == true) {
            let text = name(task).map_or("需要你親自操作".into(), |n| format!("需要你操作：{n}"));
            return Some(Self::User(Question { text, options: vec![] }));
        }
        let first = awaited.first()?;
        Some(Self::Work(name(first).map_or("等背景工作".into(), |n| format!("等 {n}"))))
    }

    /// `links` 是對話連著的 PR；只有檢查還在跑的才算在等。
    fn of_pulls(links: &Value) -> Option<Self> {
        let pull = links.as_array()?.iter().find(|p| p["watch"]["checksPending"] == true)?;
        Some(Self::Work(format!("等 PR #{} 的檢查", pull["number"])))
    }

    pub fn apply(self, agent: &mut Agent) {
        (agent.status, agent.mood, agent.doing, agent.question) = match self {
            Self::Work(doing) => (Status::Waiting, Mood::Wait, doing, None),
            Self::User(question) => (Status::Asking, Mood::Ask, ASKING.into(), Some(question)),
        };
    }
}

/// 上次看到還在等的人。
pub(super) struct Held {
    agent: Agent,
    run: Option<String>,
    /// 什麼時候等到的
    ended: Option<Instant>,
}

impl Held {
    pub fn expired(&self) -> bool {
        self.ended.is_some_and(|at| at.elapsed() >= WAKE)
    }
}

impl Feed {
    pub(super) fn add_waits(&mut self, out: &mut Vec<Entry>) -> rusqlite::Result<()> {
        for (thread, wait) in self.waits()? {
            if out.iter().any(|e| e.agent.who.id == thread) {
                continue;
            }
            let Some((who, project)) = self.persona(&thread)? else { continue };
            let run = self.last_run(&thread)?;
            let (words, since) = match &run {
                Some(run) => (self.activity("run_id", run)?.words, self.ended_at(run)?),
                None => (Vec::new(), 0),
            };
            let mut agent = Agent { who, project, status: Status::Waiting, mood: Mood::Wait, doing: String::new(), since, todos: Vec::new(), words, question: None };
            wait.apply(&mut agent);
            self.held.insert(thread, Held { agent: agent.clone(), run: run.clone(), ended: None });
            out.push(Entry { agent, run: String::new() });
        }
        self.keep_until_woken(out)
    }

    /// 剛等到、還沒被叫醒的人先留著，免得誤報完成。
    fn keep_until_woken(&mut self, out: &mut Vec<Entry>) -> rusqlite::Result<()> {
        let mut held = std::mem::take(&mut self.held);
        for (thread, h) in &mut held {
            if out.iter().any(|e| e.agent.who.id == *thread) {
                continue;
            }
            h.ended.get_or_insert_with(Instant::now);
            if !h.expired() && self.last_run(thread)? == h.run && self.persona(thread)?.is_some() {
                let mut agent = h.agent.clone();
                (agent.status, agent.mood, agent.question) = (Status::Waiting, Mood::Wait, None);
                out.push(Entry { agent, run: String::new() });
            } else {
                h.run = None;
            }
        }
        // 已經在做別的事、或真的離開的，不必再記。
        held.retain(|thread, h| h.run.is_some() && out.iter().any(|e| e.agent.who.id == *thread && e.run.is_empty()));
        self.held = held;
        Ok(())
    }

    fn waits(&self) -> rusqlite::Result<Vec<(String, Wait)>> {
        // 先用文字比對篩掉絕大多數對話，不必每筆都解析。
        let tasks = format!(
            "SELECT t.thread_id, json_extract(p.payload_json,'$.pendingBackgroundTasks') FROM {T}provider_threads p
             JOIN {T}threads t ON t.thread_id=p.thread_id AND json_extract(t.payload_json,'$.activeProviderThreadId')=p.provider_thread_id
             WHERE p.payload_json LIKE '%\"awaited\":true%'"
        );
        let pulls = format!(
            "SELECT thread_id, json_extract(payload_json,'$.pullRequests') FROM {T}threads
             WHERE payload_json LIKE '%\"checksPending\":true%' AND json_extract(payload_json,'$.archivedAt') IS NULL
               AND json_extract(payload_json,'$.settledAt') IS NULL"
        );
        let mut found = Vec::new();
        for (sql, read) in [(tasks, Wait::of_tasks as fn(&Value) -> Option<Wait>), (pulls, Wait::of_pulls)] {
            let mut stmt = self.db.prepare_cached(&sql)?;
            let rows: Vec<(String, Option<String>)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            found.extend(rows.into_iter().filter_map(|(thread, json)| Some((thread, read(&serde_json::from_str(&json?).ok()?)?))));
        }
        Ok(found)
    }

    fn ended_at(&self, run: &str) -> rusqlite::Result<i64> {
        let at: Option<String> = self
            .db
            .prepare_cached(&format!("SELECT COALESCE(json_extract(payload_json,'$.completedAt'), requested_at) FROM {T}runs WHERE run_id=?1"))?
            .query_row([run], |r| r.get(0))
            .optional()?;
        Ok(at.as_deref().map_or(0, millis))
    }
}
