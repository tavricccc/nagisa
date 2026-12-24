use super::*;

fn who(id: &str, model: &str, parent: Option<&str>) -> Persona {
    Persona { id: id.into(), title: format!("{id} 任務"), model: model.into(), driver: String::new(), parent: parent.map(Into::into), home: None }
}

fn agent(id: &str, question: Option<&str>) -> Agent {
    Agent {
        who: who(id, "gpt", None),
        project: "p".into(),
        status: if question.is_some() { Status::Asking } else { Status::Working },
        mood: Mood::Run,
        doing: "執行 cargo".into(),
        since: 1,
        todos: vec![],
        words: vec![],
        action: None,
        question: question.map(|q| Question { text: q.into(), options: vec![] }),
    }
}

fn state(agents: Vec<Agent>) -> Snapshot {
    Snapshot { online: true, agents }
}

fn talk() -> Event {
    Event::Talk { from: who("a", "gpt", None), to: who("b", "claude", None), kind: TalkKind::Message, text: "嗨".into() }
}

/// 以 60 fps 推進。
fn run(island: &mut Island, clock: &mut f32, seconds: f32, at: Option<Pos2>) -> Vec<Action> {
    let mut out = vec![];
    for _ in 0..(seconds * 60.0) as usize {
        *clock += 1.0 / 60.0;
        out.extend(island.step(*clock, 1.0 / 60.0, Pointer { at, ..Default::default() }));
    }
    out
}

const TOP: Option<Pos2> = Some(Pos2::new(CANVAS.x / 2.0, 8.0));

#[test]
fn finishing_pops_up_then_folds_back() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(i.view(), View::Pill);
    i.push_event(Event::Finished { who: who("b", "gpt", None), text: "好".into(), failed: false });
    let actions = run(&mut i, &mut t, 1.0, None);
    assert_eq!((i.view(), actions), (View::Popup, vec![Action::Chime(Tone::Done)]));
    assert!(i.rect().height() > 150.0);
    run(&mut i, &mut t, DONE_STAY + 0.5, None);
    assert_eq!(i.view(), View::Pill);
    assert!(i.rect().height() < 40.0);
}

#[test]
fn hovering_holds_the_popup() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![]));
    i.push_event(Event::Finished { who: who("b", "gpt", None), text: "好".into(), failed: false });
    run(&mut i, &mut t, 1.0, None);
    run(&mut i, &mut t, 20.0, TOP);
    assert_eq!(i.view(), View::Popup);
}

#[test]
fn question_interrupts_talk_and_leaves_once_answered() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.push_event(talk());
    run(&mut i, &mut t, 0.5, None);
    assert!(matches!(i.popup, Some(Playing { what: Popup::Talk { .. }, .. })));
    i.set_snapshot(state(vec![agent("a", Some("要哪個？"))]));
    run(&mut i, &mut t, 0.1, None);
    assert!(matches!(i.popup, Some(Playing { what: Popup::Ask { .. }, .. })));
    // 同一題重複回報不會再彈
    i.set_snapshot(state(vec![agent("a", Some("要哪個？"))]));
    assert!(i.queue.is_empty());
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 0.1, None);
    assert_eq!(i.view(), View::Pill);
}

#[test]
fn hover_opens_the_panel_and_talk_waits() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 1.0, None);
    run(&mut i, &mut t, 0.5, TOP);
    assert_eq!(i.view(), View::Panel);
    i.push_event(talk());
    run(&mut i, &mut t, 1.0, TOP);
    assert_eq!(i.view(), View::Panel);
    run(&mut i, &mut t, 0.6, None);
    assert_eq!(i.view(), View::Popup);
}

#[test]
fn chatter_never_piles_up() {
    let mut i = Island::default();
    for _ in 0..20 {
        i.push_event(talk());
    }
    assert_eq!(i.queue.len(), 3);
}

#[test]
fn hides_when_t3_is_closed_or_when_asked_to() {
    let (mut i, mut t) = (Island::default(), 0.0);
    run(&mut i, &mut t, 2.0, None);
    assert!(i.concealed());
    i.set_snapshot(state(vec![]));
    run(&mut i, &mut t, 2.0, None);
    assert!(!i.concealed());
    i.hide_when_idle = true;
    run(&mut i, &mut t, 2.0, None);
    assert!(i.concealed());
}

#[test]
fn names_and_durations_read_naturally() {
    assert_eq!(words::model_name("claude-opus-5-6"), "Opus 5.6");
    assert_eq!(words::model_name("gpt-6.3-astra"), "GPT 6.3 Astra");
    assert_eq!(words::model_name("bazaarlink/deepseek-v4.1-flash-1214:floor"), "Deepseek V4.1 Flash");
    assert_eq!(words::elapsed(59_000), "59 秒");
    assert_eq!(words::elapsed(3_720_000), "1 小時 2 分");
}

fn helper(id: &str, parent: &str) -> Agent {
    let mut a = agent(id, None);
    a.who = who(id, "claude", Some(parent));
    a
}

fn hand(from: &str, to: &str, kind: TalkKind) -> Event {
    let person = |id: &str| who(id, "gpt", (id != "lead").then_some("lead"));
    Event::Talk { from: person(from), to: person(to), kind, text: "事情".into() }
}

#[test]
fn each_team_becomes_its_own_drop_and_merges_back_before_opening() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), helper("a1", "a")]));
    run(&mut i, &mut t, 1.5, None);
    assert!(i.drops.is_empty(), "只有一組人時不分裂");
    i.set_snapshot(state(vec![agent("a", None), helper("a1", "a"), agent("b", None), agent("c", None)]));
    run(&mut i, &mut t, 2.0, None);
    assert_eq!(i.drops.len(), 2);
    let hull = i.hull();
    assert!(hull.left() < i.rect().left() - 20.0 && hull.right() > i.rect().right() + 20.0, "左右各一滴");
    // 滑鼠碰到最外側的水滴也會展開，而且不會因為面板比較窄又關掉。
    let edge = Some(Pos2::new(hull.right() - 6.0, 12.0));
    run(&mut i, &mut t, 0.5, edge);
    assert_eq!(i.view(), View::Panel);
    assert!(i.drops.iter().all(|d| d.split.pos < 0.05));
    run(&mut i, &mut t, 2.0, edge);
    assert_eq!(i.view(), View::Panel);
}

#[test]
fn many_teams_stay_inside_the_window() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let ids: Vec<String> = (0..14).map(|n| format!("s{n}")).collect();
    let mut agents: Vec<Agent> = ids.iter().map(|id| agent(id, None)).collect();
    for a in &mut agents {
        a.doing = "正在處理一件名字非常非常長的事情 with a long tail".into();
    }
    i.set_snapshot(state(agents));
    for _ in 0..240 {
        run(&mut i, &mut t, 1.0 / 60.0, None);
        assert!(i.hull().left() >= 0.0 && i.hull().right() <= CANVAS.x, "{:?}", i.hull());
    }
}

#[test]
fn sessions_of_the_same_model_look_different_and_stay_so() {
    let mut i = Island::default();
    let ids = ["a", "b", "c", "d"];
    i.set_snapshot(state(ids.iter().map(|id| agent(id, None)).collect()));
    let looks = |i: &mut Island| ids.map(|id| i.stage.look(&who(id, "gpt", None)).variant);
    let before = looks(&mut i);
    let unique: std::collections::HashSet<u8> = before.into_iter().collect();
    assert_eq!(unique.len(), 4);
    i.set_snapshot(state(vec![agent("d", None), agent("b", None)]));
    assert_eq!(looks(&mut i), before, "有人離開或換順序時不換裝");
}

#[test]
fn dispatching_a_crew_plays_as_one_scene() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None)]));
    i.push_event(hand("lead", "x", TalkKind::Spawn));
    i.push_event(hand("lead", "y", TalkKind::Spawn));
    assert_eq!(i.queue.len(), 1);
    run(&mut i, &mut t, 1.0, None);
    // 演到一半才派出的人直接加入；交件則是另一幕。
    i.push_event(hand("lead", "z", TalkKind::Spawn));
    i.push_event(hand("x", "lead", TalkKind::Report));
    assert!(matches!(&i.popup, Some(Playing { what: Popup::Squad { members, .. }, .. }) if members.len() == 3));
    assert_eq!(i.queue.len(), 1);
}

#[test]
fn a_reply_continues_the_scene_without_swapping_sides() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.push_event(hand("lead", "x", TalkKind::Message));
    i.push_event(hand("x", "lead", TalkKind::Message));
    run(&mut i, &mut t, 0.2, None);
    while i.queue.len() == 1 {
        run(&mut i, &mut t, 0.1, None);
    }
    assert!(matches!(&i.popup, Some(Playing { what: Popup::Talk { left: Some(left), .. }, .. }) if left == "lead"));
}

#[test]
fn talk_between_people_on_the_open_panel_plays_right_there() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None), helper("x", "lead")]));
    run(&mut i, &mut t, 1.0, None);
    run(&mut i, &mut t, 0.5, TOP);
    i.set_snapshot(state(vec![agent("lead", None)]));
    i.push_event(hand("x", "lead", TalkKind::Report));
    assert!(i.queue.is_empty() && i.chatting());
    run(&mut i, &mut t, 3.0, TOP);
    assert!(i.stage.find("x").is_some(), "話說完才下台");
    run(&mut i, &mut t, 3.0, TOP);
    assert!(i.stage.find("x").is_none());
}

/// 連同繪製一起跑，按鈕與色盤的判定都在繪製時發生。
fn play(island: &mut Island, clock: &mut f32, frames: usize, pointer: Pointer) -> Vec<Action> {
    let ctx = egui::Context::default();
    theme::load_fonts(&ctx);
    let mut out = vec![];
    for _ in 0..frames {
        *clock += 1.0 / 60.0;
        out.extend(island.step(*clock, 1.0 / 60.0, pointer));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| island.paint(ui));
        });
    }
    out
}

#[test]
fn the_theme_follows_the_drag_and_is_saved_on_release() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.open_studio();
    // 調主題時不被提示打斷
    i.push_event(Event::Finished { who: who("b", "gpt", None), text: "好".into(), failed: false });
    play(&mut i, &mut t, 60, Pointer::default());
    assert_eq!(i.view(), View::Studio);
    let origin = i.rect().min;
    let at = |x: f32, y: f32| Pointer { at: Some(origin + Vec2::new(x, y)), ..Default::default() };

    // 按住底色盤靠上緣的地方：變成淺色
    let before = i.theme;
    let held = play(&mut i, &mut t, 5, Pointer { down: true, ..at(260.0, 112.0) });
    assert!(i.skin.light() && i.theme != before && held.is_empty());
    // 拖出色盤外仍跟著走
    play(&mut i, &mut t, 5, Pointer { down: true, ..at(260.0, 200.0) });
    assert!(!i.skin.light());
    let mine = i.theme;
    let saved = play(&mut i, &mut t, 3, at(260.0, 200.0));
    assert_eq!(saved, vec![Action::Restyle { theme: mine, mine: Some(mine) }]);

    // 換成現成的，自己調的那份還在
    play(&mut i, &mut t, 1, Pointer { clicked: true, ..at(195.0, 32.0) });
    let saved = play(&mut i, &mut t, 1, at(195.0, 32.0));
    assert_eq!(saved, vec![Action::Restyle { theme: Theme::default(), mine: Some(mine) }]);

    // 按完成：收起來，剛才等著的提示才出現
    play(&mut i, &mut t, 1, Pointer { clicked: true, ..at(526.0, 202.0) });
    play(&mut i, &mut t, 10, Pointer::default());
    assert_eq!(i.view(), View::Popup);
}

#[test]
fn the_todo_list_points_at_the_step_in_progress() {
    let list = |states: &[Progress]| states.iter().map(|s| Todo { text: String::new(), state: *s }).collect::<Vec<_>>();
    use Progress::*;
    assert_eq!(stage::focus(&list(&[Done, Doing, Waiting])), 1);
    assert_eq!(stage::focus(&list(&[Done, Waiting])), 1, "沒有正在做的就看下一項");
    assert_eq!(stage::focus(&list(&[Done, Done])), 2);
}

#[test]
fn nothing_to_show_means_no_waiting_around() {
    let (mut i, mut t) = (Island { hide_when_idle: true, ..Default::default() }, 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 2.0, None);
    // 使用者自己按停：沒有成果，也不會彈提示
    i.set_snapshot(state(vec![]));
    run(&mut i, &mut t, 2.0, None);
    assert!(i.concealed());
}

#[test]
fn updates_slow_down_once_nothing_moves() {
    let (mut i, mut t) = (Island { hide_when_idle: true, ..Default::default() }, 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 3.0, None);
    assert_eq!(i.pace(), Pace::Work);
    run(&mut i, &mut t, 0.3, TOP);
    assert_eq!(i.pace(), Pace::Full, "正在展開");
    run(&mut i, &mut t, 3.0, TOP);
    assert_eq!((i.view(), i.pace()), (View::Panel, Pace::Calm), "滑鼠停著不動");
    run(&mut i, &mut t, 0.1, TOP.map(|p| p + Vec2::new(5.0, 0.0)));
    assert_eq!(i.pace(), Pace::Full, "滑鼠一動就要跟手");
    run(&mut i, &mut t, 2.0, None);
    i.set_snapshot(state(vec![]));
    run(&mut i, &mut t, 3.0, None);
    assert_eq!(i.pace(), Pace::Gone);
}

#[test]
fn the_last_result_shrinks_lingers_then_leaves_until_someone_works_again() {
    let (mut i, mut t) = (Island { hide_when_idle: true, ..Default::default() }, 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 60.0, None);
    assert!(!i.concealed(), "有人在工作就一直在");
    i.set_snapshot(state(vec![]));
    i.push_event(Event::Finished { who: who("a", "gpt", None), text: "好".into(), failed: false });
    run(&mut i, &mut t, DONE_STAY + 1.0, None);
    assert!(i.view() == View::Pill && !i.concealed(), "先縮回膠囊");
    run(&mut i, &mut t, IDLE_STAY + 1.5, None);
    assert!(i.concealed(), "過幾秒才收起來");
    i.set_snapshot(state(vec![agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert!(!i.concealed());
}

fn speaking(id: &str, lines: &[(bool, &str)]) -> Agent {
    let words = lines.iter().map(|(thought, text)| Words { thought: *thought, text: (*text).into() }).collect();
    Agent { words, ..agent(id, None) }
}

fn saying(i: &Island) -> Option<&str> {
    match &i.popup.as_ref()?.what {
        Popup::Say { text, .. } => Some(text),
        _ => None,
    }
}

#[test]
fn new_words_open_the_island_once_and_fold_back() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![speaking("a", &[(false, "早就說過的話")])]));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(i.view(), View::Pill, "進場前說的不補報");
    i.set_snapshot(state(vec![speaking("a", &[(true, "想一想"), (false, "早就說過的話")])]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(i.view(), View::Pill, "思考不彈");
    i.set_snapshot(state(vec![speaking("a", &[(false, "接著改版")])]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!((i.view(), saying(&i)), (View::Popup, Some("接著改版")));
    // 同一段話越寫越長：原地更新
    i.set_snapshot(state(vec![speaking("a", &[(false, "接著改版型的欄寬")])]));
    assert_eq!((saying(&i), i.queue.len()), (Some("接著改版型的欄寬"), 0));
    run(&mut i, &mut t, 8.0, None);
    assert_eq!(i.view(), View::Pill);
    i.set_snapshot(state(vec![speaking("a", &[(false, "接著改版型的欄寬，再檢查手機")])]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(i.view(), View::Pill, "收掉後不因為同一段話再彈");
}

#[test]
fn words_stay_quiet_for_helpers_and_the_open_panel_and_yield_to_results() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let team = |lead: &str, kid: &str| state(vec![speaking("a", &[(false, lead)]), Agent { who: who("k", "claude", Some("a")), ..speaking("k", &[(false, kid)]) }]);
    i.set_snapshot(team("一", "二"));
    i.set_snapshot(team("一", "隊友說話"));
    assert!(i.queue.is_empty());
    run(&mut i, &mut t, 1.0, TOP);
    assert_eq!(i.view(), View::Panel);
    i.set_snapshot(team("面板上看得到", "隊友說話"));
    assert!(i.queue.is_empty());
    run(&mut i, &mut t, 1.0, None);
    i.set_snapshot(team("全部做好", "隊友說話"));
    run(&mut i, &mut t, 0.5, None);
    assert!(saying(&i).is_some());
    i.push_event(Event::Finished { who: who("a", "gpt", None), text: "全部做好".into(), failed: false });
    run(&mut i, &mut t, 0.1, None);
    assert!(matches!(i.popup, Some(Playing { what: Popup::Done { .. }, .. })));
}
