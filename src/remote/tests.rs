use super::*;

/// 假的 T3：依工具名稱回覆，並記下問過什麼。
#[derive(Default)]
struct Fake {
    threads: Vec<Value>,
    asked: Vec<(String, Value)>,
    offline: bool,
}

impl Ask for Fake {
    fn ask(&mut self, tool: &str, args: Value) -> Result<Value, Error> {
        self.asked.push((tool.into(), args.clone()));
        if tool != "t3_environment_links" && self.offline {
            return Err(Error::Failed("離線".into()));
        }
        Ok(match tool {
            "t3_environment_links" => json!({ "links": [{ "environmentId": "e", "label": "書房" }] }),
            "t3_project_list" => json!({ "projects": [{ "id": "p", "title": "island" }] }),
            "t3_thread_list" => {
                let busy = |t: &&Value| args.get("statuses").is_none_or(|s| list(s).contains(&t["status"]));
                json!({ "threads": self.threads.iter().filter(busy).collect::<Vec<_>>() })
            }
            "t3_thread_read" => {
                let thread = self.threads.iter().find(|t| t["threadId"] == args["threadId"]).unwrap();
                let item = |kind: &str, status: &str, text: &str| json!({ "type": kind, "status": status, "runId": "r", "text": text });
                let mut command = item("command_execution", "running", "$ cargo test");
                command["commandInput"] = "cargo test".into();
                json!({
                    "thread": { "status": thread["status"], "activeRunId": "r" },
                    "recentRuns": [{ "runId": "r", "requestedAt": "2026-12-24T00:00:00Z" }],
                    "items": [
                        item("todo_list", "running", "[completed] 讀程式\n[running] 跑測試\n[pending] 交件"),
                        item("dynamic_tool", "completed", r#"{"toolName":"Read","input":{"file_path":"/x/main.rs"}}"#),
                        item("file_change", "completed", "/x/main.rs\n+3 -1\n@@"),
                        item("user_input_request", "waiting", r#"[{"question":"要哪個？","options":[{"label":"甲"}]}]"#),
                        command,
                        item("assistant_message", "completed", "**好了**"),
                    ],
                })
            }
            other => panic!("不該呼叫 {other}"),
        })
    }
}

fn thread(id: &str, status: &str, parent: Option<&str>) -> Value {
    json!({
        "threadId": id, "projectId": "p", "title": format!("{id} 任務"), "status": status, "model": "claude-opus-5-6",
        "providerInstanceId": "claudeAgent", "parentThreadId": parent, "relationshipToParent": parent.map(|_| "subagent"),
        "waitingForInput": false, "updatedAt": status,
    })
}

fn look(w: &mut Watcher, t3: &mut Fake) -> (Vec<Agent>, Vec<Event>) {
    let events = w.look(t3).unwrap().into_iter().filter_map(|u| if let Update::Event(e) = u { Some(e) } else { None }).collect();
    (w.last.clone(), events)
}

#[test]
fn people_on_another_machine_come_with_details() {
    let (mut w, mut t3) = (Watcher::default(), Fake { threads: vec![thread("a", "running", None)], ..Default::default() });
    let (agents, events) = look(&mut w, &mut t3);
    let a = &agents[0];
    assert_eq!((a.who.home.as_ref().unwrap().name.as_str(), a.project.as_str(), a.doing.as_str()), ("書房", "island", "正在處理"));
    assert_eq!(a.todos.iter().map(|t| (t.text.as_str(), t.state)).collect::<Vec<_>>(), [("讀程式", Progress::Done), ("跑測試", Progress::Doing), ("交件", Progress::Waiting)]);
    assert_eq!(a.words, ["好了"]);
    assert!(events.is_empty() && a.question.is_none());
    // 沒有變化就不再重讀內容。
    t3.asked.clear();
    look(&mut w, &mut t3);
    assert!(t3.asked.iter().all(|(tool, _)| tool == "t3_thread_list"), "{:?}", t3.asked);
}

#[test]
fn spawn_wait_report_and_finish_play_out() {
    let (mut w, mut t3) = (Watcher::default(), Fake { threads: vec![thread("a", "running", None)], ..Default::default() });
    look(&mut w, &mut t3);
    t3.threads = vec![thread("kid", "running", Some("a")), thread("a", "running", None)];
    let (agents, events) = look(&mut w, &mut t3);
    assert_eq!(agents.iter().map(|a| a.who.id.as_str()).collect::<Vec<_>>(), ["a", "kid"]);
    assert!(matches!(&events[..], [Event::Talk { kind: TalkKind::Spawn, .. }]));

    // 主導者先停下來等隊友：不算完成。
    t3.threads = vec![thread("kid", "running", Some("a")), thread("a", "completed", None)];
    let (agents, events) = look(&mut w, &mut t3);
    assert!(events.is_empty() && agents[0].status == Status::Waiting);

    t3.asked.clear();
    t3.threads = vec![thread("kid", "completed", Some("a")), thread("a", "completed", None)];
    let (agents, events) = look(&mut w, &mut t3);
    assert!(agents.is_empty());
    assert!(events.iter().any(|e| matches!(e, Event::Talk { kind: TalkKind::Report, .. })));
    assert!(events.iter().any(|e| matches!(e, Event::Finished { text, failed: false, .. } if text == "好了")), "{events:?}");
    // 讀隊友的成果會讓 T3 以為主導者已收到，絕對不能讀。
    assert!(!t3.asked.iter().any(|(tool, args)| tool == "t3_thread_read" && args["threadId"] == "kid"));
}

#[test]
fn a_question_shows_its_options() {
    let mut asking = thread("a", "waiting", None);
    asking["waitingForInput"] = true.into();
    let (mut w, mut t3) = (Watcher::default(), Fake { threads: vec![asking], ..Default::default() });
    let a = look(&mut w, &mut t3).0.remove(0);
    assert_eq!((a.status, a.question), (Status::Asking, Some(Question { text: "要哪個？".into(), options: vec!["甲".into()] })));
}

#[test]
fn a_short_dropout_changes_nothing_and_a_long_one_clears_quietly() {
    let (mut w, mut t3) = (Watcher::default(), Fake { threads: vec![thread("a", "running", None)], ..Default::default() });
    look(&mut w, &mut t3);
    t3.offline = true;
    for _ in 1..PATIENCE {
        assert_eq!(look(&mut w, &mut t3).0.len(), 1);
    }
    let (agents, events) = look(&mut w, &mut t3);
    assert!(agents.is_empty() && events.is_empty());
}

#[test]
fn waiting_for_background_work_is_shown_as_waiting() {
    let mut waiting = thread("a", "waiting", None);
    waiting["pendingBackgroundTasks"] = json!([{ "description": "跑完整測試", "awaited": true }]);
    let (mut w, mut t3) = (Watcher::default(), Fake { threads: vec![waiting], ..Default::default() });
    let a = look(&mut w, &mut t3).0.remove(0);
    assert_eq!((a.status, a.doing.as_str()), (Status::Waiting, "等 跑完整測試"));
}
