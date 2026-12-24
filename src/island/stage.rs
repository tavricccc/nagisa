//! 舞台：記住每位在場者的進出場、步驟變化與分身長相，讓資料跳動時畫面仍然連續。
use super::*;
use crate::chara::charm::{self, VARIANTS};

/// 收工後在台上多留的秒數（打勾、鞠躬下台）。
const LINGER: f32 = 2.2;

/// 一個人的長相：同一張立繪的第幾位分身，以及她的代表色。
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub figure: &'static Figure,
    pub variant: u8,
    pub accent: Color32,
}

/// 下台的原因；`failed` 為 `None` 表示安靜離開（例如使用者自己按停）。
#[derive(Clone, Copy)]
pub(super) struct Exit {
    pub at: f32,
    pub failed: Option<bool>,
}

pub(super) struct Actor {
    pub agent: Agent,
    /// 主導者也在場的隊友
    pub helper: bool,
    /// 第幾層：0 是主導者，1 是隊友，2 是隊友派出的隊友
    pub level: u8,
    /// 0 = 還沒登場 / 已下台
    pub presence: Spring,
    /// 面板上展開看細節的程度
    pub open: Spring,
    /// 待辦清單捲到第幾項
    pub focus: Spring,
    /// 膠囊上輪到她被播報的程度
    pub spot: Spring,
    /// 上次換動作的時間與換之前的說明
    pub changed: f32,
    pub before: String,
    /// 上次完成一個待辦的時間
    pub ticked: f32,
    pub exit: Option<Exit>,
}

impl Actor {
    fn new(agent: Agent, t: f32) -> Self {
        let at = focus(&agent.todos) as f32;
        Self {
            agent,
            helper: false,
            level: 0,
            presence: Spring::new(0.0, 210.0, 0.78),
            open: Spring::new(0.0, 230.0, 0.86),
            focus: Spring::new(at, 120.0, 0.85),
            spot: Spring::new(0.0, 160.0, 0.9),
            changed: t,
            before: String::new(),
            ticked: f32::NEG_INFINITY,
            exit: None,
        }
    }

    fn update(&mut self, agent: Agent, t: f32) {
        if agent.doing != self.agent.doing {
            self.before = std::mem::take(&mut self.agent.doing);
            self.changed = t;
        }
        let (was, now) = (focus(&self.agent.todos), focus(&agent.todos));
        if now > was && was > 0 || now == was + 1 {
            self.ticked = t;
        }
        self.focus.target = now as f32;
        self.agent = agent;
        self.exit = None;
    }

    /// 現在該擺的表情：下台前先慶祝或沮喪一下。
    pub fn mood(&self) -> Mood {
        match self.exit {
            Some(Exit { failed: Some(false), .. }) => Mood::Done,
            Some(Exit { failed: Some(true), .. }) => Mood::Fail,
            _ => self.agent.mood,
        }
    }

    /// 0..1，給版面寬度與淡入淡出用。
    pub fn here(&self) -> f32 {
        self.presence.pos.clamp(0.0, 1.05)
    }

    pub fn asking(&self) -> bool {
        self.agent.status == Status::Asking && self.exit.is_none()
    }

    pub fn working(&self) -> bool {
        self.agent.status == Status::Working && self.exit.is_none()
    }
}

/// 目前做到第幾項：正在做的那項，沒有就是第一個還沒完成的。
pub(super) fn focus(todos: &[Todo]) -> usize {
    let at = |want: fn(Progress) -> bool| todos.iter().position(|t| want(t.state));
    at(|s| s == Progress::Doing).or_else(|| at(|s| s != Progress::Done)).unwrap_or(todos.len())
}

#[derive(Default)]
pub(super) struct Stage {
    pub actors: Vec<Actor>,
    /// 誰是第幾位分身；對話結束後仍記得，同一個人不會中途換裝。
    looks: HashMap<String, (&'static str, u8)>,
    /// 主題指定的主色，取代每個人自己的代表色
    pub tint: Option<Color32>,
}

impl Stage {
    pub fn sync(&mut self, agents: &[Agent], t: f32) {
        let mut old = std::mem::take(&mut self.actors);
        for agent in agents {
            let mut actor = match old.iter().position(|a| a.agent.who.id == agent.who.id) {
                Some(i) => {
                    // 留下位置標記，讓正在下台的人插回原本的鄰居旁邊。
                    let mut kept = std::mem::replace(&mut old[i], Actor::new(agent.clone(), t));
                    kept.update(agent.clone(), t);
                    kept
                }
                None => Actor::new(agent.clone(), t),
            };
            let lead = agent.who.parent.as_ref().and_then(|p| self.actors.iter().find(|a| a.agent.who.id == *p));
            actor.level = lead.map_or(0, |l| l.level + 1);
            actor.helper = lead.is_some();
            self.actors.push(actor);
        }
        let mut before: Option<String> = None;
        for mut actor in old {
            let id = actor.agent.who.id.clone();
            if !agents.iter().any(|a| a.who.id == id) {
                actor.exit.get_or_insert(Exit { at: t, failed: None });
                let at = before.and_then(|b| self.actors.iter().position(|a| a.agent.who.id == b)).map_or(0, |i| i + 1);
                self.actors.insert(at, actor);
            }
            before = Some(id);
        }
        for agent in agents {
            self.look(&agent.who);
        }
        if self.looks.len() > 200 {
            self.looks.retain(|id, _| agents.iter().any(|a| a.who.id == *id));
        }
    }

    pub fn find(&self, id: &str) -> Option<&Actor> {
        self.actors.iter().find(|a| a.agent.who.id == id)
    }

    /// 事件說明了她為什麼離開。
    pub fn bow(&mut self, id: &str, failed: bool) {
        if let Some(exit) = self.actors.iter_mut().find(|a| a.agent.who.id == id).and_then(|a| a.exit.as_mut()) {
            exit.failed = Some(failed);
        }
    }

    /// `speaking` 是話還沒說完的人，說完才下台。
    pub fn step(&mut self, t: f32, dt: f32, speaking: &[String]) {
        for a in &mut self.actors {
            let stay = match a.exit {
                None => true,
                Some(Exit { at, failed: Some(_) }) => t - at < LINGER || speaking.contains(&a.agent.who.id),
                Some(_) => false,
            };
            a.presence.target = f32::from(stay);
            if a.exit.is_some() {
                a.open.target = 0.0;
            }
            for s in [&mut a.presence, &mut a.open, &mut a.focus, &mut a.spot] {
                s.step(dt);
            }
        }
        self.actors.retain(|a| a.exit.is_none() || a.presence.target > 0.0 || a.presence.pos > 0.01);
    }

    /// 還有動畫沒跑完，需要每一幀都畫。
    pub fn moving(&self, t: f32) -> bool {
        self.actors.iter().any(|a| {
            a.exit.is_some() || t - a.changed < 0.8 || t - a.ticked < 1.0 || [&a.presence, &a.open, &a.focus, &a.spot].iter().any(|s| !s.settled(1.0))
        })
    }

    /// 查長相；第一次見面時分配一個目前沒人用的分身。
    pub fn look(&mut self, who: &Persona) -> Look {
        let figure = figure_of(who);
        let variant = match self.looks.get(&who.id) {
            Some((key, variant)) if *key == figure.key => *variant,
            _ => {
                let taken: Vec<u8> = self.actors.iter().filter_map(|a| self.looks.get(&a.agent.who.id)).filter(|(key, _)| *key == figure.key).map(|l| l.1).collect();
                // 全都有人用時，挑用得最少的。
                let free = (0..VARIANTS).min_by_key(|v| taken.iter().filter(|t| *t == v).count()).unwrap_or(0);
                self.looks.insert(who.id.clone(), (figure.key, free));
                free
            }
        };
        Look { figure, variant, accent: self.tint.unwrap_or_else(|| charm::accent(figure.theme, variant)) }
    }

    /// 一位主導者與她的隊友為一組，回傳在 `actors` 裡的範圍。
    pub fn groups(&self) -> Vec<std::ops::Range<usize>> {
        let mut out: Vec<std::ops::Range<usize>> = Vec::new();
        for (i, a) in self.actors.iter().enumerate() {
            match out.last_mut() {
                Some(last) if a.helper => last.end = i + 1,
                _ => out.push(i..i + 1),
            }
        }
        out
    }
}
