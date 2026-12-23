use super::*;

fn who(id: &str, model: &str, parent: Option<&str>) -> Persona {
    Persona { id: id.into(), title: format!("{id} 任務"), model: model.into(), driver: String::new(), parent: parent.map(Into::into) }
}

fn agent(id: &str, question: Option<&str>) -> Agent {
    Agent {
        who: who(id, "gpt", None),
        project: "p".into(),
        status: if question.is_some() { Status::Asking } else { Status::Working },
        mood: Mood::Run,
        doing: "執行 cargo".into(),
        since: 1,
        plan: None,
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
    assert!(matches!(i.popup, Some((Popup::Talk { .. }, _))));
    i.set_snapshot(state(vec![agent("a", Some("要哪個？"))]));
    run(&mut i, &mut t, 0.1, None);
    assert!(matches!(i.popup, Some((Popup::Ask { .. }, _))));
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
    assert_eq!(views::model_name("claude-opus-5-6"), "Opus 5.6");
    assert_eq!(views::model_name("gpt-6.3-astra"), "GPT 6.3 Astra");
    assert_eq!(views::model_name("bazaarlink/deepseek-v4.1-flash-1214:floor"), "Deepseek V4.1 Flash");
    assert_eq!(views::elapsed(59_000), "59 秒");
    assert_eq!(views::elapsed(3_720_000), "1 小時 2 分");
}
