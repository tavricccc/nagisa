use super::*;

struct Lab {
    db: Connection,
    feed: Feed,
    path: PathBuf,
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl Lab {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("t3-island-{}-{name}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE projection_projects(project_id TEXT PRIMARY KEY, title TEXT);
             CREATE TABLE orchestration_v2_projection_threads(thread_id TEXT PRIMARY KEY, project_id TEXT, title TEXT, default_provider TEXT, created_at TEXT, deleted_at TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_runs(run_id TEXT PRIMARY KEY, thread_id TEXT, ordinal INTEGER, provider TEXT, status TEXT, requested_at TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_provider_threads(provider_thread_id TEXT PRIMARY KEY, thread_id TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_subagents(subagent_id TEXT PRIMARY KEY, thread_id TEXT, child_thread_id TEXT, provider TEXT, status TEXT, started_at TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_runtime_requests(runtime_request_id TEXT PRIMARY KEY, thread_id TEXT, node_id TEXT, kind TEXT, status TEXT, created_at TEXT);
             CREATE TABLE orchestration_v2_projection_turn_items(turn_item_id TEXT PRIMARY KEY, thread_id TEXT, run_id TEXT, node_id TEXT, ordinal INTEGER, type TEXT, status TEXT, updated_at TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_plans(plan_id TEXT PRIMARY KEY, run_id TEXT, kind TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_messages(message_id TEXT PRIMARY KEY, thread_id TEXT, run_id TEXT, role TEXT, created_at TEXT, payload_json TEXT);
             CREATE TABLE orchestration_v2_projection_context_transfers(context_transfer_id TEXT PRIMARY KEY, source_thread_id TEXT, target_thread_id TEXT, type TEXT, payload_json TEXT);
             INSERT INTO projection_projects VALUES('p','island');",
        )
        .unwrap();
        let feed = Feed::open(&path).unwrap();
        Self { db, feed, path }
    }

    fn thread(&self, id: &str, model: &str, parent: Option<&str>) {
        let lineage = parent.map_or("null".into(), |p| format!("{{\"parentThreadId\":\"{p}\",\"relationshipToParent\":\"subagent\"}}"));
        let payload = format!("{{\"activeProviderThreadId\":\"pt-{id}\",\"modelSelection\":{{\"model\":\"{model}\"}},\"lineage\":{lineage}}}");
        self.db.execute("INSERT INTO orchestration_v2_projection_threads VALUES(?1,'p',?2,'codex',?3,NULL,?4)", params![id, format!("{id} 的任務"), now(), payload]).unwrap();
    }

    fn run(&self, id: &str, thread: &str, status: &str) {
        let n: i64 = self.db.query_row("SELECT COUNT(*) FROM orchestration_v2_projection_runs", [], |r| r.get(0)).unwrap();
        self.db.execute("INSERT INTO orchestration_v2_projection_runs VALUES(?1,?2,?3,'codex',?4,?5,'{}')", params![id, thread, n, status, now()]).unwrap();
    }

    fn end(&self, run: &str, status: &str) {
        self.db.execute("UPDATE orchestration_v2_projection_runs SET status=?2 WHERE run_id=?1", [run, status]).unwrap();
    }

    fn helper(&self, parent: &str, child: &str, status: &str) {
        self.db
            .execute("INSERT OR REPLACE INTO orchestration_v2_projection_subagents VALUES(?1,?2,?3,'claudeAgent',?4,?5,'{\"title\":\"查資料\"}')", params![format!("s-{child}"), parent, child, status, now()])
            .unwrap();
    }

    fn message(&self, id: &str, thread: &str, run: &str, role: &str, payload: &str) {
        self.db.execute("INSERT INTO orchestration_v2_projection_messages VALUES(?1,?2,?3,?4,?5,?6)", params![id, thread, run, role, now(), payload]).unwrap();
    }

    fn item(&self, id: &str, thread: &str, run: &str, kind: &str, status: &str, payload: &str) {
        let n: i64 = self.db.query_row("SELECT COUNT(*) FROM orchestration_v2_projection_turn_items", [], |r| r.get(0)).unwrap();
        self.db
            .execute("INSERT INTO orchestration_v2_projection_turn_items VALUES(?1,?2,?3,?1,?4,?5,?6,?7,?8)", params![id, thread, run, n, kind, status, now(), payload])
            .unwrap();
    }

    fn background(&self, thread: &str, tasks: &str) {
        self.db
            .execute("INSERT OR REPLACE INTO orchestration_v2_projection_provider_threads VALUES(?1,?2,?3)", params![format!("pt-{thread}"), thread, format!("{{\"pendingBackgroundTasks\":{tasks}}}")])
            .unwrap();
    }

    fn poll(&mut self) -> (Vec<Agent>, Vec<Event>) {
        let (mut agents, mut events) = (vec![], vec![]);
        for u in self.feed.poll().unwrap() {
            match u {
                Update::State(s) => agents = s.agents,
                Update::Event(e) => events.push(e),
            }
        }
        (agents, events)
    }
}

#[test]
fn work_then_finish_reports_the_last_words() {
    let mut lab = Lab::new("finish");
    lab.thread("a", "gpt-6.3-astra", None);
    lab.run("old", "a", "completed");
    lab.run("r1", "a", "running");
    lab.item("i1", "a", "r1", "command_execution", "running", r#"{"input":"cd /x && RUST_LOG=1 cargo build"}"#);
    let (agents, events) = lab.poll();
    assert_eq!(agents[0].doing, BUSY);
    assert_eq!(agents[0].mood, Mood::Run);
    assert!(events.is_empty(), "啟動時不補報舊事件");
    lab.message("m", "a", "r1", "assistant", r###"{"text":"## 好了\n**全部**測試通過，見 [報告](http://x)"}"###);
    lab.end("r1", "completed");
    let (agents, events) = lab.poll();
    assert!(agents.is_empty());
    assert!(matches!(&events[..], [Event::Finished { text, failed: false, .. }] if text == "好了　全部測試通過，見 報告"), "{events:?}");
    assert!(lab.poll().1.is_empty());
}

#[test]
fn stopped_by_user_is_silent_and_failure_is_not() {
    let mut lab = Lab::new("stop");
    lab.thread("a", "x", None);
    lab.thread("b", "x", None);
    lab.run("ra", "a", "running");
    lab.run("rb", "b", "running");
    lab.poll();
    lab.end("ra", "interrupted");
    lab.end("rb", "failed");
    let events = lab.poll().1;
    assert!(matches!(&events[..], [Event::Finished { failed: true, who, .. }] if who.id == "b"), "{events:?}");
}

#[test]
fn a_run_shorter_than_one_poll_still_counts() {
    let mut lab = Lab::new("quick");
    lab.thread("a", "x", None);
    lab.poll();
    lab.run("r", "a", "completed");
    assert_eq!(lab.poll().1.len(), 1);
}

#[test]
fn helpers_spawn_talk_and_report_back() {
    let mut lab = Lab::new("team");
    lab.thread("lead", "gemini-4-neon", None);
    lab.run("r1", "lead", "running");
    lab.poll();
    lab.thread("kid", "claude-opus-5-6", Some("lead"));
    lab.helper("lead", "kid", "running");
    lab.run("r2", "kid", "running");
    let (agents, events) = lab.poll();
    assert_eq!(agents.iter().map(|a| a.who.id.as_str()).collect::<Vec<_>>(), ["lead", "kid"]);
    assert!(matches!(&events[..], [Event::Talk { kind: TalkKind::Spawn, from, to, .. }] if from.id == "lead" && to.id == "kid"), "{events:?}");

    lab.message("m1", "lead", "r1", "user", r#"{"senderThreadId":"kid","text":"做到一半了"}"#);
    let events = lab.poll().1;
    assert!(matches!(&events[..], [Event::Talk { kind: TalkKind::Message, text, .. }] if text == "做到一半了"), "{events:?}");

    // 主導者先停下來等：不能誤報完成。
    lab.end("r1", "completed");
    let (agents, events) = lab.poll();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(agents.iter().find(|a| a.who.id == "lead").unwrap().status, Status::Waiting);

    lab.message("m2", "kid", "r2", "assistant", r#"{"text":"交件"}"#);
    lab.end("r2", "completed");
    lab.helper("lead", "kid", "completed");
    let events = lab.poll().1;
    assert!(events.iter().any(|e| matches!(e, Event::Talk { kind: TalkKind::Report, text, .. } if text == "交件")), "{events:?}");
}

#[test]
fn native_helper_without_its_own_run_is_shown() {
    let mut lab = Lab::new("native");
    lab.thread("lead", "claude-opus-5-6", None);
    lab.run("r1", "lead", "running");
    lab.poll();
    lab.helper("lead", "kid", "running");
    let (agents, events) = lab.poll();
    assert_eq!((agents.len(), agents[1].who.title.as_str(), agents[1].who.model.as_str()), (2, "查資料", "claude-opus-5-6"));
    assert!(matches!(&events[..], [Event::Talk { kind: TalkKind::Spawn, .. }]));
    lab.helper("lead", "kid", "completed");
    assert!(matches!(&lab.poll().1[..], [Event::Talk { kind: TalkKind::Report, .. }]));
}

#[test]
fn pending_question_marks_the_agent_even_after_its_run_ended() {
    let mut lab = Lab::new("ask");
    lab.thread("a", "gpt", None);
    lab.item("q", "a", "r", "user_input_request", "running", r#"{"questions":[{"question":"要哪個？","options":[{"label":"甲"},{"label":"乙"}]},{"question":"再一題"}]}"#);
    lab.db.execute("INSERT INTO orchestration_v2_projection_runtime_requests VALUES('x','a','q','user_input','pending',?1)", [now()]).unwrap();
    let (agents, _) = lab.poll();
    assert_eq!(agents[0].status, Status::Asking);
    assert_eq!(agents[0].question, Some(Question { text: "要哪個？（還有 1 題）".into(), options: vec!["甲".into(), "乙".into()] }));
    lab.db.execute("UPDATE orchestration_v2_projection_runtime_requests SET status='resolved'", []).unwrap();
    assert!(lab.poll().0.is_empty());
}

#[test]
fn only_files_are_named() {
    assert_eq!(tool("Read", r#"{"file_path":"C:\\a\\main.rs","limit"#), (Mood::Read, "讀取 main.rs".into()));
    assert_eq!(tool("Edit", r#"{"file_path":"/x/index.html"}"#), (Mood::Write, "修改 index.html".into()));
    assert_eq!(tool("Read", "{}"), (Mood::Read, BUSY.into()));
    assert_eq!(tool("mcp__t3-code__delegate_task", "{}"), (Mood::Delegate, BUSY.into()));
    assert_eq!(tool("PowerShell", r#"{"command":"Get-Date"}"#), (Mood::Run, BUSY.into()));
    assert_eq!(tool("Skill", "{}"), (Mood::Run, BUSY.into()));
}

#[test]
fn words_and_todos_are_listed_but_not_thoughts_or_commands() {
    let mut lab = Lab::new("steps");
    lab.thread("a", "claude-opus-5-6", None);
    lab.run("r", "a", "running");
    lab.item("1", "a", "r", "dynamic_tool", "completed", r#"{"toolName":"Read","input":{"file_path":"/x/main.rs"}}"#);
    lab.item("2", "a", "r", "file_change", "completed", r#"{"fileName":"/x/main.rs"}"#);
    lab.item("3", "a", "r", "reasoning", "completed", r#"{"text":"先看測試"}"#);
    lab.item("3b", "a", "r", "assistant_message", "completed", r#"{"text":"我來改 **main**"}"#);
    lab.item("3c", "a", "r", "reasoning", "completed", "{}");
    lab.item("4", "a", "r", "file_change", "completed", r#"{"fileName":"/x/main.rs"}"#);
    lab.item("5", "a", "r", "command_execution", "running", r#"{"input":"cargo test"}"#);
    let steps = r#"{"steps":[{"text":"讀程式","status":"completed"},{"text":"跑測試","status":"running"},{"text":"交件","status":"pending"}]}"#;
    lab.db.execute("INSERT INTO orchestration_v2_projection_plans VALUES('p','r','todo_list',?1)", [steps]).unwrap();
    let a = &lab.poll().0[0];
    assert_eq!((a.mood, a.doing.as_str()), (Mood::Run, BUSY));
    assert_eq!(a.words, ["我來改 main"]);
    assert_eq!(a.todos.iter().map(|t| (t.text.as_str(), t.state)).collect::<Vec<_>>(), [("讀程式", Progress::Done), ("跑測試", Progress::Doing), ("交件", Progress::Waiting)]);
}

#[test]
fn a_helper_that_failed_is_not_celebrated() {
    let mut lab = Lab::new("setback");
    lab.thread("lead", "claude-opus-5-6", None);
    lab.run("r1", "lead", "running");
    lab.helper("lead", "kid", "running");
    lab.poll();
    lab.helper("lead", "kid", "failed");
    assert!(matches!(&lab.poll().1[..], [Event::Talk { kind: TalkKind::Setback, .. }]));
}

#[test]
fn waiting_for_background_work_stays_until_woken() {
    let mut lab = Lab::new("background");
    lab.thread("a", "x", None);
    lab.run("r1", "a", "running");
    lab.poll();
    lab.background("a", r#"[{"description":"開發伺服器"},{"description":"跑完整測試","awaited":true}]"#);
    lab.end("r1", "completed");
    let (agents, events) = lab.poll();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!((&agents[0].status, agents[0].doing.as_str()), (&Status::Waiting, "等 跑完整測試"));

    // 等到了、還沒叫醒：不能誤報完成。
    lab.background("a", "[]");
    let (agents, events) = lab.poll();
    assert!(events.is_empty() && agents[0].status == Status::Waiting, "{events:?}");

    lab.run("r2", "a", "running");
    let (agents, events) = lab.poll();
    assert!(events.is_empty() && agents[0].status == Status::Working, "{events:?}");
    lab.end("r2", "completed");
    assert!(matches!(&lab.poll().1[..], [Event::Finished { failed: false, .. }]));
}

#[test]
fn a_wait_nobody_wakes_ends_as_finished() {
    let mut lab = Lab::new("unwoken");
    lab.thread("a", "x", None);
    lab.run("r1", "a", "completed");
    lab.background("a", r#"[{"description":"測試","awaited":true}]"#);
    lab.poll();
    lab.background("a", "[]");
    assert!(lab.poll().1.is_empty());
    std::thread::sleep(Duration::from_millis(5100));
    let (agents, events) = lab.poll();
    assert!(agents.is_empty() && matches!(&events[..], [Event::Finished { .. }]), "{events:?}");
}

#[test]
fn background_servers_do_not_count_but_sign_in_asks() {
    let mut lab = Lab::new("signin");
    lab.thread("a", "x", None);
    lab.background("a", r#"[{"description":"開發伺服器"}]"#);
    assert!(lab.poll().0.is_empty());
    lab.background("a", r#"[{"description":"登入 GitHub","awaited":true,"needsUserAction":true}]"#);
    let a = lab.poll().0.remove(0);
    assert_eq!((a.status, a.question.unwrap().text.as_str()), (Status::Asking, "需要你操作：登入 GitHub"));
}

#[test]
fn watching_a_pull_request_counts_while_checks_run() {
    let mut lab = Lab::new("watch");
    lab.thread("a", "x", None);
    let set = |key: &str| format!("UPDATE orchestration_v2_projection_threads SET payload_json=json_set(payload_json,'$.pullRequests',json('[{{\"number\":12,\"{key}\":{{\"checksPending\":true}}}}]'))");
    lab.db.execute(&set("watch"), []).unwrap();
    assert_eq!(lab.poll().0[0].doing, "等 PR #12 的檢查");
    lab.db.execute(&set("endedWatch"), []).unwrap();
    lab.run("r", "a", "running");
    assert_eq!(lab.poll().0[0].status, Status::Working);
}
