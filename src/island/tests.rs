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
        doing: "修改 a.rs".into(),
        since: 1,
        todos: vec![],
        words: vec![],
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

fn shown(i: &Island, id: &str) -> State {
    i.stage.find(id).unwrap().signal.now
}

fn done(id: &str, failed: bool) -> Event {
    Event::Finished { who: who(id, "gpt", None), text: "好".into(), failed }
}

fn left_to_right(i: &Island) -> Option<(Vec<String>, Vec<String>)> {
    i.act.as_ref().map(|a| (a.left.clone(), a.right.clone()))
}

fn sides(left: &[&str], right: &[&str]) -> Option<(Vec<String>, Vec<String>)> {
    let own = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect();
    Some((own(left), own(right)))
}

#[test]
fn only_a_small_note_opens_by_itself() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    i.set_snapshot(state(vec![Agent { words: vec!["新的話".into()], ..agent("a", None) }, agent("b", Some("要哪個？"))]));
    i.push_event(talk());
    i.push_event(done("c", false));
    i.push_event(done("d", true));
    for _ in 0..600 {
        run(&mut i, &mut t, 1.0 / 60.0, None);
        assert_eq!(i.view(), View::Pill);
        assert!(i.rect().height() < 100.0 && i.rect().width() < 370.0);
    }
    run(&mut i, &mut t, 10.0, None);
    assert!(i.rect().height() < 37.0, "說完就收回去");
}

#[test]
fn the_most_urgent_sound_plays_once() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.push_event(done("c", false));
    i.set_snapshot(state(vec![agent("a", Some("要哪個？"))]));
    i.push_event(done("d", true));
    assert_eq!(run(&mut i, &mut t, 0.5, None), vec![Action::Chime(Tone::Ask)]);
    // 同一題重複回報不會再響
    i.set_snapshot(state(vec![agent("a", Some("要哪個？"))]));
    assert!(run(&mut i, &mut t, 0.5, None).is_empty());
}

#[test]
fn a_question_comes_first_and_stays_until_answered() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(shown(&i, "a"), State::Busy);
    let front = |i: &Island| i.stage.actors.iter().min_by(|a, b| a.slot.pos.total_cmp(&b.slot.pos)).unwrap().agent.who.id.clone();
    assert_eq!(front(&i), "a");
    i.set_snapshot(state(vec![agent("a", None), agent("b", Some("要哪個？"))]));
    // 有人在等回覆時，傳話不搶畫面
    i.push_event(talk());
    run(&mut i, &mut t, 60.0, None);
    assert_eq!((front(&i).as_str(), shown(&i, "b"), i.act.is_none()), ("b", State::Asking, true));
    i.set_snapshot(state(vec![agent("a", None), agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!((front(&i).as_str(), shown(&i, "b")), ("b", State::Busy), "剛有變化的留在最前面");
}

#[test]
fn a_failure_waits_to_be_seen_but_a_success_leaves() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), agent("b", None), agent("c", None)]));
    run(&mut i, &mut t, 1.0, None);
    i.set_snapshot(state(vec![agent("c", None)]));
    i.push_event(done("a", true));
    i.push_event(done("b", false));
    run(&mut i, &mut t, 60.0, None);
    assert!(i.stage.find("a").is_some() && i.stage.find("b").is_none());
    // 滑鼠只是掃過去不算看到
    run(&mut i, &mut t, 0.2, TOP);
    run(&mut i, &mut t, 2.0, None);
    assert!(i.stage.find("a").is_some());
    run(&mut i, &mut t, 2.0, TOP);
    assert!(i.stage.find("a").is_some(), "看的時候還在");
    run(&mut i, &mut t, 2.0, None);
    assert!(i.stage.find("a").is_none());
}

#[test]
fn chatter_never_piles_up() {
    let (mut i, mut t) = (Island::default(), 0.0);
    for _ in 0..20 {
        i.push_event(talk());
    }
    run(&mut i, &mut t, 14.0, None);
    assert!(!i.chatting());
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
fn everyone_shares_one_overlapping_stack() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), helper("a1", "a"), agent("b", None)]));
    run(&mut i, &mut t, 2.0, None);
    let x: Vec<f32> = i.stage.actors.iter().map(|a| a.slot.pos).collect();
    assert!(x.windows(2).all(|w| (8.0..18.0).contains(&(w[1] - w[0]))), "後一個被蓋住約一半：{x:?}");
    assert_eq!(i.more, 0);
}

#[test]
fn both_sides_part_and_paper_flies_then_they_stack_again() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None), helper("x", "lead"), agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    let width = i.rect().width();
    i.push_event(hand("lead", "x", TalkKind::Message));
    i.push_event(hand("x", "lead", TalkKind::Message));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(left_to_right(&i), sides(&["lead"], &["x"]));
    let slot = |i: &Island, id: &str| i.stage.find(id).unwrap().slot.pos;
    assert!(slot(&i, "x") - slot(&i, "lead") > 90.0);
    assert_eq!(i.stage.find("b").unwrap().seat.target, 0.0, "旁人讓開");
    // 回話時不換邊
    run(&mut i, &mut t, 2.4, None);
    assert_eq!(left_to_right(&i), sides(&["lead"], &["x"]));
    run(&mut i, &mut t, 3.0, None);
    assert!(i.act.is_none() && (i.rect().width() - width).abs() < 1.0);
    assert!(slot(&i, "x") - slot(&i, "lead") < 18.0);
}

#[test]
fn a_crew_is_dispatched_together_and_strangers_show_up_for_it() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None)]));
    for id in ["x", "y", "z"] {
        i.push_event(hand("lead", id, TalkKind::Spawn));
    }
    i.push_event(hand("x", "lead", TalkKind::Report));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(left_to_right(&i), sides(&["lead"], &["x", "y", "z"]));
    // 交件是另一幕
    run(&mut i, &mut t, 3.0, None);
    assert_eq!(left_to_right(&i), sides(&["lead"], &["x"]));
    run(&mut i, &mut t, 5.0, None);
    assert_eq!(i.stage.actors.len(), 1, "客人演完就離開");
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
        assert!(i.rect().left() >= 0.0 && i.rect().right() <= CANVAS.x, "{:?}", i.rect());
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
fn talk_between_people_on_the_open_panel_plays_right_there() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None), helper("x", "lead")]));
    run(&mut i, &mut t, 1.0, None);
    run(&mut i, &mut t, 0.5, TOP);
    i.set_snapshot(state(vec![agent("lead", None)]));
    i.push_event(hand("x", "lead", TalkKind::Report));
    assert!(i.chatting() && i.view() == View::Panel);
    run(&mut i, &mut t, 3.0, TOP);
    assert!(i.stage.find("x").is_some(), "話說完才下台");
    run(&mut i, &mut t, 3.0, TOP);
    assert!(i.stage.find("x").is_none());
}

/// 連同繪製一起跑，按鈕與色盤的判定都在繪製時發生。
fn play(island: &mut Island, clock: &mut f32, frames: usize, pointer: Pointer) -> Vec<Action> {
    let ctx = egui::Context::default();
    theme::load_fonts(&ctx, None);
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

    // 按完成：收起來
    play(&mut i, &mut t, 1, Pointer { clicked: true, ..at(526.0, 202.0) });
    play(&mut i, &mut t, 10, Pointer::default());
    assert_eq!(i.view(), View::Pill);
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
    // 使用者自己按停：沒有成果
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
    run(&mut i, &mut t, 4.0, None);
    assert!(!i.concealed(), "結果多留幾秒");
    run(&mut i, &mut t, IDLE_STAY + 2.0, None);
    assert!(i.concealed(), "過幾秒才收起來");
    i.set_snapshot(state(vec![agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert!(!i.concealed());
}

fn song(title: &str, playing: bool) -> Option<Track> {
    Some(Track { title: title.into(), playing, length: 200.0, position: 50.0, at: now_ms(), rate: 1.0, toggle: true, next: true, previous: true, seek: true, ..Default::default() })
}

#[test]
fn music_brings_the_island_out_and_a_pause_puts_it_away() {
    let (mut i, mut t) = (Island { hide_when_idle: true, ..Default::default() }, 0.0);
    i.set_track(song("舊的", false));
    run(&mut i, &mut t, 2.0, None);
    assert!(i.concealed(), "一開始就停著的不打擾人");
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 60.0, None);
    assert_eq!((i.concealed(), i.view(), i.pace()), (false, View::Pill, Pace::Doze), "只有歌名時幾乎不必重畫");
    i.set_track(song("歌", false));
    run(&mut i, &mut t, 3.0, None);
    assert!(!i.concealed(), "還來得及按回來");
    run(&mut i, &mut t, 5.0, None);
    assert!(i.concealed());
}

#[test]
fn a_result_does_not_stay_for_the_whole_song() {
    let (mut i, mut t) = (Island { hide_when_idle: true, ..Default::default() }, 0.0);
    i.set_track(song("歌", true));
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 1.0, None);
    i.set_snapshot(state(vec![]));
    i.push_event(done("a", false));
    run(&mut i, &mut t, 5.0, None);
    assert!(i.split());
    run(&mut i, &mut t, 10.0, None);
    assert!(!i.concealed() && !i.body(Side::Crew).out, "只剩音樂");
}

#[test]
fn the_player_can_be_clicked_and_dragged() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_track(song("歌", true));
    let at = |x: f32, y: f32| Pointer { at: Some(Pos2::new(CANVAS.x / 2.0 + x, y)), ..Default::default() };
    play(&mut i, &mut t, 90, at(0.0, 8.0));
    assert_eq!((i.view(), i.rect().size().round()), (View::Panel, Vec2::new(player::ROW_W, 92.0)));

    // 由右到左：下一首、播放、上一首
    for (x, control) in [(172.0, Control::Next), (137.0, Control::Toggle), (102.0, Control::Previous)] {
        play(&mut i, &mut t, 1, Pointer { clicked: true, ..at(x, 32.0) });
        assert_eq!(play(&mut i, &mut t, 1, at(x, 32.0)), vec![Action::Music(control)]);
    }
    assert!(!i.player.playing(), "按下去立刻變成暫停");

    // 拖著的時候離開島也不收起來，放開才跳過去
    assert!(play(&mut i, &mut t, 5, Pointer { down: true, ..at(40.0, 68.0) }).is_empty());
    assert!(play(&mut i, &mut t, 60, Pointer { down: true, ..at(40.0, 300.0) }).is_empty());
    assert_eq!(i.view(), View::Panel);
    let sent = play(&mut i, &mut t, 1, at(40.0, 300.0));
    assert!(matches!(sent[..], [Action::Music(Control::Seek(s))] if (90.0..130.0).contains(&s)), "{sent:?}");
}

#[test]
fn everything_fits_the_window_with_music_below() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state((0..14).map(|n| agent(&format!("s{n}"), None)).collect()));
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 1.0, None);
    for _ in 0..180 {
        run(&mut i, &mut t, 1.0 / 60.0, TOP);
        assert!(i.rect().bottom() <= CANVAS.y - 20.0 && i.rect().right() <= CANVAS.x, "{:?}", i.rect());
    }
    i.set_track(None);
    run(&mut i, &mut t, 2.0, TOP);
    assert!((i.rect().height() - 228.0).abs() < 1.0, "音樂關掉後收回那一列");
}

#[test]
fn fullscreen_hides_everything_but_what_needs_you() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let seated = |i: &Island| i.stage.actors.iter().filter(|a| a.seat.pos > 0.5).map(|a| a.agent.who.id.clone()).collect::<Vec<_>>();
    i.set_track(song("歌", true));
    i.set_snapshot(state(vec![agent("a", None), agent("b", None), helper("b1", "b"), agent("c", None)]));
    run(&mut i, &mut t, 1.0, None);
    assert!(!i.concealed());
    i.covered = true;
    run(&mut i, &mut t, 2.0, None);
    assert_eq!((i.concealed(), i.pace()), (true, Pace::Gone));
    // 換歌、傳話、隊友交件都不打擾
    i.set_track(song("下一首", true));
    i.push_event(talk());
    i.push_event(hand("b1", "b", TalkKind::Report));
    i.set_snapshot(state(vec![agent("a", None), agent("b", None), agent("c", None)]));
    for _ in 0..300 {
        run(&mut i, &mut t, 1.0 / 60.0, None);
        assert!(i.concealed());
    }
    // 有人要問你：只出現她，直到回答
    i.set_snapshot(state(vec![agent("a", Some("要哪個？")), agent("b", None), agent("c", None)]));
    run(&mut i, &mut t, 30.0, None);
    assert_eq!((i.concealed(), shown(&i, "a"), seated(&i)), (false, State::Asking, vec!["a".to_owned()]));
    i.set_snapshot(state(vec![agent("a", None), agent("b", None), agent("c", None)]));
    run(&mut i, &mut t, 2.0, None);
    assert!(i.concealed());
    // 做完、失敗各露面幾秒
    for (id, failed, word) in [("b", false, State::Done), ("c", true, State::Failed)] {
        let left = i.snapshot.agents.iter().filter(|a| a.who.id != id).cloned().collect();
        i.set_snapshot(state(left));
        i.push_event(done(id, failed));
        run(&mut i, &mut t, 1.5, None);
        assert_eq!((i.concealed(), shown(&i, id), seated(&i)), (false, word, vec![id.to_owned()]));
        run(&mut i, &mut t, 8.0, None);
        assert!(i.concealed());
    }
    // 離開全螢幕：大家回來，失敗的人仍等著被看到
    i.covered = false;
    run(&mut i, &mut t, 2.0, None);
    assert!(!i.concealed() && i.player.showing(t));
    assert_eq!(seated(&i), ["c", "a"], "失敗的人排前面");
}

fn aim(i: &Island, side: Side) -> Option<Pos2> {
    Some(Pos2::new(i.body_rect(side).center().x, 8.0))
}

#[test]
fn work_splits_off_from_the_music_and_melts_back() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![]));
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 2.0, None);
    let [music, crew] = i.areas();
    assert!(!i.split() && music.contains_rect(crew), "只有音樂時看起來是一塊");
    assert!((music.center().x - CANVAS.x / 2.0).abs() < 1.0);

    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 1.5, None);
    let [music, crew] = i.areas();
    assert!(crew.contains_rect(music) && (crew.center().x - CANVAS.x / 2.0).abs() < 1.0, "展開的在正中央，音樂先收進去");
    let mut necks = 0;
    for _ in 0..240 {
        run(&mut i, &mut t, 1.0 / 60.0, None);
        necks += usize::from(!i.neck().is_empty());
    }
    let [music, crew] = i.areas();
    assert!(necks > 3 && i.neck().is_empty(), "先黏著再斷開");
    assert!((crew.left() - music.right() - 14.0).abs() < 1.0, "音樂在左、AI 在右");
    assert!((music.left() + crew.right() - CANVAS.x).abs() < 1.0, "兩塊一起置中");
    assert!(i.touched(Pos2::new(music.right() + 7.0, 8.0)).is_none(), "空隙不擋滑鼠");

    i.set_snapshot(state(vec![]));
    run(&mut i, &mut t, 2.0, None);
    let [music, crew] = i.areas();
    assert!(!i.split() && music.contains_rect(crew));
}

#[test]
fn each_half_opens_its_own_content() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 2.0, None);
    let at = aim(&i, Side::Music);
    for _ in 0..90 {
        run(&mut i, &mut t, 1.0 / 60.0, at);
    }
    assert_eq!((i.view(), i.rect().size().round()), (View::Panel, Vec2::new(player::ROW_W, 92.0)));
    run(&mut i, &mut t, 2.0, None);
    let at = aim(&i, Side::Crew);
    run(&mut i, &mut t, 1.5, at);
    assert_eq!((i.view(), i.rect().height().round()), (View::Panel, 228.0));
    run(&mut i, &mut t, 2.0, None);
    assert!(i.split() && i.view() == View::Pill);
}

#[test]
fn a_quick_click_on_the_song_pauses_it() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 2.0, None);
    let click = |at| Pointer { at, clicked: true, ..Default::default() };
    let at = aim(&i, Side::Crew);
    assert!(i.step(t, 0.016, click(at)).is_empty(), "點 AI 那邊不影響音樂");
    run(&mut i, &mut t, 1.0, None);
    let at = aim(&i, Side::Music);
    assert_eq!(i.step(t, 0.016, click(at)), vec![Action::Music(Control::Toggle)]);
    assert!(!i.player.playing());
}

#[test]
fn whoever_just_changed_comes_first_with_their_team() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let order = |i: &Island| i.stage.actors.iter().map(|a| a.agent.who.id.clone()).collect::<Vec<_>>();
    let all = |b: Option<&str>, c1: Agent| state(vec![agent("a", None), agent("b", b), agent("c", None), c1]);
    i.set_snapshot(all(None, helper("c1", "c")));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(order(&i), ["a", "b", "c", "c1"], "一起開始的照原本順序");
    // 換步驟不算，不然會一直跳
    i.set_snapshot(all(None, Agent { doing: "別的事".into(), ..helper("c1", "c") }));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(order(&i), ["a", "b", "c", "c1"]);
    i.set_snapshot(all(None, Agent { status: Status::Asking, ..helper("c1", "c") }));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(order(&i), ["c", "c1", "a", "b"], "整組一起往前，主導者仍帶頭");
    // 展開著時不動，收起來才重排
    run(&mut i, &mut t, 1.0, TOP);
    i.set_snapshot(all(Some("要哪個？"), helper("c1", "c")));
    run(&mut i, &mut t, 1.0, TOP);
    assert_eq!(order(&i), ["c", "c1", "a", "b"]);
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(order(&i), ["b", "c", "c1", "a"]);
}

#[test]
fn changes_are_told_one_at_a_time_and_the_big_ones_win() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let told = |i: &Island| Some(&i.peek).filter(|p| p.on()).and_then(|p| p.note.as_ref()).map(|n| (n.who.id.clone(), n.state));
    let is = |id: &str, state| Some((id.to_owned(), state));
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(told(&i), None, "剛連上時不報");
    i.set_snapshot(state(vec![agent("a", None), agent("b", None), helper("a1", "a")]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(told(&i), is("b", State::Busy));
    run(&mut i, &mut t, 2.5, None);
    assert_eq!(told(&i), None, "隊友開工由派工那一幕呈現");
    // 要緊的立刻接手，後面的排隊
    i.set_snapshot(state(vec![agent("a", Some("要哪個？")), agent("b", None)]));
    i.push_event(done("c", false));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(told(&i), is("a", State::Asking));
    // 同一個人又變了，直接換成最新的
    i.set_snapshot(state(vec![agent("a", None), agent("b", None)]));
    run(&mut i, &mut t, 0.5, None);
    assert_eq!(told(&i), is("a", State::Busy));
    run(&mut i, &mut t, 2.5, None);
    assert_eq!(told(&i), is("c", State::Done));
    run(&mut i, &mut t, 6.0, None);
    assert_eq!(told(&i), None);
    // 展開面板就不必再說
    run(&mut i, &mut t, 1.0, TOP);
    i.push_event(done("b", true));
    run(&mut i, &mut t, 0.5, TOP);
    assert_eq!(told(&i), None);
}

#[test]
fn a_new_song_changes_in_place() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_track(song("一", true));
    run(&mut i, &mut t, 1.0, None);
    let width = i.rect().width();
    i.set_track(song("名字長很多的下一首", true));
    for _ in 0..60 {
        run(&mut i, &mut t, 1.0 / 60.0, None);
        assert!(i.rect().height() < 37.0, "不展開");
    }
    assert!(i.rect().width() > width + 40.0);
}

#[test]
fn clicking_a_note_opens_that_conversation() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None), agent("b", Some("要哪個？"))]));
    run(&mut i, &mut t, 1.0, None);
    let sent = i.step(t, 0.016, Pointer { at: TOP, clicked: true, ..Default::default() });
    assert_eq!(sent, vec![Action::Open(who("b", "gpt", None))]);
}

#[test]
fn every_new_sentence_is_shown_but_work_details_are_not() {
    let (mut i, mut t) = (Island::default(), 0.0);
    let said = |words: &str, doing: &str| state(vec![Agent { words: vec![words.into()], doing: doing.into(), ..agent("a", None) }, agent("b", None)]);
    let text = |i: &Island| i.peek.on().then(|| i.peek.note.as_ref().unwrap().text.clone());
    i.set_snapshot(said("一", "修改 a.rs"));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(text(&i), None);
    i.set_snapshot(said("一", "修改 b.rs"));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(text(&i), None, "換檔案不展開");
    for words in ["二", "二，還在說", "三"] {
        i.set_snapshot(said(words, "修改 b.rs"));
        run(&mut i, &mut t, 0.5, None);
        assert_eq!(text(&i).as_deref(), Some(words));
    }
    run(&mut i, &mut t, 6.0, None);
    assert_eq!(text(&i), None);
    i.covered = true;
    i.set_snapshot(said("四", "修改 b.rs"));
    run(&mut i, &mut t, 1.0, None);
    assert_eq!(text(&i), None, "全螢幕時不說過程");
}

#[test]
fn scenes_queue_up_and_a_question_cuts_in() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("lead", None), helper("x", "lead"), agent("b", None)]));
    run(&mut i, &mut t, 1.0, None);
    i.push_event(hand("lead", "x", TalkKind::Message));
    i.push_event(done("c", false));
    run(&mut i, &mut t, 1.0, None);
    assert!(i.act.is_some(), "先演傳紙");
    // 有人要問你：打斷，說完再從頭演
    i.set_snapshot(state(vec![agent("lead", None), helper("x", "lead"), agent("b", Some("要哪個？"))]));
    run(&mut i, &mut t, 1.0, None);
    assert!(i.act.is_none() && i.peek.note.as_ref().unwrap().state == State::Asking);
    run(&mut i, &mut t, 5.0, None);
    assert!(i.act.is_some(), "接著演完被打斷的，即使還沒回答");
    run(&mut i, &mut t, 3.0, None);
    assert_eq!(i.peek.note.as_ref().unwrap().state, State::Done);
    run(&mut i, &mut t, 6.0, None);
    assert!(!i.peek.on());
}

#[test]
fn open_cards_never_show_the_player() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_track(song("歌", true));
    run(&mut i, &mut t, 1.0, None);
    i.set_track(song("歌", false));
    i.set_snapshot(state(vec![agent("a", None)]));
    run(&mut i, &mut t, 10.0, None);
    assert!(!i.split(), "暫停久了，音樂不在旁邊");
    run(&mut i, &mut t, 1.5, TOP);
    assert_eq!((i.view(), i.rect().height().round()), (View::Panel, 228.0));
}

#[test]
fn a_font_can_be_picked_and_put_back() {
    let (mut i, mut t) = (Island::default(), 0.0);
    i.set_snapshot(state(vec![agent("a", None)]));
    i.open_studio();
    play(&mut i, &mut t, 60, Pointer::default());
    let origin = i.rect().min;
    let mut press = |i: &mut Island, x: f32, y: f32| {
        let at = Some(origin + Vec2::new(x, y));
        play(i, &mut t, 1, Pointer { at, clicked: true, ..Default::default() });
        play(i, &mut t, 1, Pointer { at, ..Default::default() })
    };
    assert_eq!(press(&mut i, 225.0, 202.0), vec![Action::ListFonts]);
    i.show_fonts((0..60).map(|n| format!("字型 {n}")).collect());
    assert_eq!(press(&mut i, 420.0, 28.0), vec![Action::Font(Some("字型 0".into()))]);
    assert!(press(&mut i, 420.0, 28.0).is_empty(), "已經在用的不必再換");
    // 重新打開會捲到目前用的；捲不出清單的範圍
    i.font = Some("字型 59".into());
    i.open_fonts();
    assert_eq!(i.scroll.pos, 31.0 * 28.0 - 166.0);
    i.show_fonts(vec!["甲".into()]);
    assert_eq!(press(&mut i, 200.0, 28.0), vec![Action::Font(None)]);
    // 按完成先回到主題，再按一次才關
    press(&mut i, 530.0, 202.0);
    assert!(i.studio.is_some() && !i.listing());
    press(&mut i, 530.0, 202.0);
    assert!(i.studio.is_none());
}
