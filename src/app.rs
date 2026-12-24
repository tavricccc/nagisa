//! 把資料、島、視窗與系統匣接在一起。
use crate::demo;
use crate::feed::{self, Update};
use crate::island::{Action, Island, Pointer, Tone, CANVAS};
use crate::model::{Agent, Snapshot};
use crate::remote::{Access, Remote, Report};
use crate::settings::Settings;
use crate::shell::{Layout, Shell};
use crate::tray::{Command, Tray};
use crate::upstream::theme;
use crate::win::{self, Chime};
use eframe::egui::{self, Pos2, Vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

enum Message {
    Feed(Box<Update>),
    Remote(Report),
    Command(Command),
}

/// 這台與其他電腦的人合在同一座島上。
#[derive(Default)]
struct Everyone {
    here: Snapshot,
    away: Vec<Agent>,
}

impl Everyone {
    fn together(&self) -> Snapshot {
        Snapshot { online: self.here.online, agents: self.here.agents.iter().chain(&self.away).cloned().collect() }
    }
}

struct App {
    island: Island,
    /// 示範中的島；期間真的那座照常收資料，但暫停演出
    demo: Option<demo::Show>,
    settings: Settings,
    shell: Arc<Shell>,
    tray: Tray,
    remote: Remote,
    access: Access,
    everyone: Everyone,
    inbox: Receiver<Message>,
    clock: f32,
    last: Instant,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let viewport = egui::ViewportBuilder::default()
        .with_title("T3 Code 動態島")
        .with_inner_size(CANVAS)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("t3-island", options, Box::new(|cc| Ok(Box::new(App::new(cc)?))))?;
    Ok(())
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let ctx = &cc.egui_ctx;
        theme::load_fonts(ctx);
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else { return Err("只支援 Windows".into()) };
        let shell = Shell::start(handle.hwnd.get(), Layout { size: physical(CANVAS, ctx), ..Default::default() }, ctx.clone());

        let (send, inbox) = channel();
        let (feed_send, wake) = (send.clone(), ctx.clone());
        feed::watch(move |update| {
            let alive = feed_send.send(Message::Feed(Box::new(update))).is_ok();
            wake.request_repaint();
            alive
        });
        let (remote_send, wake) = (send.clone(), ctx.clone());
        let remote = Remote::start(move |report| {
            // 介面已關閉時收不到也無妨。
            let _ = remote_send.send(Message::Remote(report));
            wake.request_repaint();
        });
        let settings = Settings::load();
        let wake = ctx.clone();
        let tray = Tray::new(&settings, move |command| {
            // 介面已關閉時收不到也無妨。
            let _ = send.send(Message::Command(command));
            wake.request_repaint();
        })
        .map_err(|e| e.to_string())?;

        let mut island = Island::default();
        island.hide_when_idle = settings.hide_when_idle;
        island.mine = settings.mine;
        island.set_theme(settings.theme);
        let mut app = Self { island, demo: None, settings, shell, tray, remote, access: Access::Off, everyone: Everyone::default(), inbox, clock: 0.0, last: Instant::now() };
        if std::env::args().any(|a| a == "--demo") {
            app.start_demo();
        }
        Ok(app)
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.inbox.try_recv() {
            match message {
                Message::Feed(update) => match *update {
                    Update::State(s) => {
                        self.everyone.here = s;
                        self.island.set_snapshot(self.everyone.together());
                    }
                    Update::Event(e) => self.island.push_event(e),
                },
                Message::Remote(report) => match report {
                    Report::Update(update) => match *update {
                        Update::State(s) => {
                            self.everyone.away = s.agents;
                            self.island.set_snapshot(self.everyone.together());
                        }
                        Update::Event(e) => self.island.push_event(e),
                    },
                    Report::Access(access) => {
                        self.access = access;
                        self.tray.sync_remote(access);
                    }
                },
                Message::Command(Command::Remote) => {
                    if self.access == Access::On { self.remote.forget() } else { self.remote.connect() }
                    self.tray.sync_remote(self.access);
                }
                Message::Command(Command::Sound) => {
                    self.settings.sound = !self.settings.sound;
                    self.settings.save();
                    if self.settings.sound {
                        win::play(Chime::Done);
                    }
                }
                Message::Command(Command::HideWhenIdle) => {
                    self.settings.hide_when_idle = !self.settings.hide_when_idle;
                    self.settings.save();
                    self.island.hide_when_idle = self.settings.hide_when_idle;
                }
                Message::Command(Command::Autostart) => {
                    win::set_autostart(!win::autostart());
                    self.tray.sync_autostart();
                }
                Message::Command(Command::Theme) => {
                    self.end_demo();
                    self.island.open_studio();
                }
                Message::Command(Command::Demo) => self.start_demo(),
                Message::Command(Command::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }

    /// 立繪貼圖兩座島共用，交接時一起帶走。
    fn start_demo(&mut self) {
        self.end_demo();
        let mut show = demo::Show::new(self.clock);
        std::mem::swap(&mut show.island.library, &mut self.island.library);
        show.island.set_theme(self.settings.theme);
        self.demo = Some(show);
    }

    fn end_demo(&mut self) {
        if let Some(mut show) = self.demo.take() {
            std::mem::swap(&mut show.island.library, &mut self.island.library);
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Open(who) if self.demo.is_none() => win::open_thread(&who),
            Action::Restyle { theme, mine } => {
                (self.settings.theme, self.settings.mine) = (theme, mine);
                self.settings.save();
            }
            Action::Chime(tone) if self.settings.sound => win::play(match tone {
                Tone::Done => Chime::Done,
                Tone::Ask => Chime::Ask,
                Tone::Fail => Chime::Fail,
            }),
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receive(ctx);
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        // 全螢幕期間時間暫停，提示留到回桌面再演。
        if self.shell.covered() {
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        self.clock += dt;
        if self.demo.as_ref().is_some_and(|d| d.over(self.clock)) {
            self.end_demo();
        }

        let ppp = ctx.pixels_per_point();
        let (x, y) = self.shell.cursor();
        let pointer = ctx.input(|i| Pointer {
            at: Some(Pos2::new(x as f32 / ppp, y as f32 / ppp)),
            clicked: i.pointer.primary_clicked(),
            down: i.pointer.primary_down() && win::mouse_down(),
            scroll: i.raw_scroll_delta.x + i.raw_scroll_delta.y,
        });
        let island = match &mut self.demo {
            Some(show) => {
                show.direct(self.clock);
                &mut show.island
            }
            None => &mut self.island,
        };
        let actions = island.step(self.clock, dt.min(0.1), pointer);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| island.paint(ui));

        let r = island.hull();
        let px = |v: f32| (v * ppp).round() as i32;
        let hit = if island.concealed() { (0, 0, 0, 0) } else { (px(r.left()), px(r.top()), px(r.right()), px(r.bottom())) };
        self.shell.set_layout(Layout { size: physical(CANVAS, ctx), island: hit });
        ctx.request_repaint_after(Duration::from_millis(match () {
            _ if island.concealed() => 1000,
            _ if island.lively() => 0,
            _ if island.idle() => 100,
            _ => 40,
        }));
        for action in actions {
            self.act(action);
        }
    }
}

fn physical(size: Vec2, ctx: &egui::Context) -> (i32, i32) {
    let ppp = ctx.pixels_per_point();
    ((size.x * ppp).round() as i32, (size.y * ppp).round() as i32)
}
