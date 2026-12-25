//! 把資料、島、視窗與系統匣接在一起。
use crate::demo;
use crate::feed::{self, Update};
use crate::fonts;
use crate::island::{Action, Island, Pace, Pointer, Tone, CANVAS};
use crate::model::{Agent, Snapshot, Track};
use crate::music::Music;
use crate::remote::{Access, Remote, Report};
use crate::settings::Settings;
use crate::shell::{Layout, Shell};
use crate::tray::{Command, Tray};
use crate::upstream::theme;
use crate::win::{self, Chime};
use eframe::egui::{self, Pos2, Vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

enum Message {
    Feed(Box<Update>),
    Remote(Report),
    Music(Option<Track>),
    Command(Command),
    /// 電腦裡有的字型
    Fonts(Vec<String>),
    /// 這種字型準備好了；用不了就是 `None`
    Font(String, Option<[fonts::Face; 3]>),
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
    music: Music,
    access: Access,
    everyone: Everyone,
    inbox: Receiver<Message>,
    /// 給臨時開的執行緒回報用
    send: Sender<Message>,
    /// 剛換字型，下一幀起才生效
    refont: bool,
    clock: f32,
    last: Instant,
    began: Instant,
    /// 介面執行緒目前是不是用省電的方式跑
    thrifty: bool,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Nagisa")
        .with_inner_size(CANVAS)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("nagisa", options, Box::new(|cc| Ok(Box::new(App::new(cc)?))))?;
    Ok(())
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let ctx = &cc.egui_ctx;
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else { return Err("只支援 Windows".into()) };
        let shell = Shell::start(handle.hwnd.get(), Layout { size: physical(CANVAS, ctx), ..Default::default() }, ctx.clone());

        let (send, inbox) = channel();
        let (feed_send, wake) = (send.clone(), shell.clone());
        feed::watch(move |update| {
            let alive = feed_send.send(Message::Feed(Box::new(update))).is_ok();
            wake.wake();
            alive
        });
        let (remote_send, wake) = (send.clone(), shell.clone());
        let remote = Remote::start(move |report| {
            // 介面已關閉時收不到也無妨。
            let _ = remote_send.send(Message::Remote(report));
            wake.wake();
        });
        let settings = Settings::load();
        let faces = settings.font.as_deref().and_then(fonts::faces);
        fonts::tidy(faces.as_ref());
        theme::load_fonts(ctx, faces);
        let (music_send, wake) = (send.clone(), shell.clone());
        let music = Music::start(settings.music, move |track| {
            // 介面已關閉時收不到也無妨。
            let _ = music_send.send(Message::Music(track));
            wake.wake();
        });
        let (wake, spare) = (shell.clone(), send.clone());
        let tray = Tray::new(&settings, move |command| {
            // 介面已關閉時收不到也無妨。
            let _ = send.send(Message::Command(command));
            wake.wake();
        })
        .map_err(|e| e.to_string())?;

        let mut island = Island::default();
        island.hide_when_idle = settings.hide_when_idle;
        island.mine = settings.mine;
        island.font = settings.font.clone();
        island.set_theme(settings.theme);
        let mut app = Self { island, demo: None, settings, shell, tray, remote, music, access: Access::Off, everyone: Everyone::default(), inbox, send: spare, refont: false, clock: 0.0, last: Instant::now(), began: Instant::now(), thrifty: false };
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
                Message::Fonts(names) => self.island.show_fonts(names),
                // 準備的時候又點了別的，就不用這個了
                Message::Font(name, _) if self.island.font.as_ref() != Some(&name) => {}
                Message::Font(name, Some(faces)) => self.set_font(ctx, Some(name), Some(faces)),
                Message::Font(name, None) => {
                    self.island.font.clone_from(&self.settings.font);
                    win::alert(&format!("「{name}」沒辦法用在島上，請換一種字型。"));
                }
                Message::Music(track) => self.island.set_track(track),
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
                Message::Command(Command::Music) => {
                    self.settings.music = !self.settings.music;
                    self.settings.save();
                    self.music.enable(self.settings.music);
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

    /// 比較花時間的事另外開一個執行緒做，島才不會停頓。
    fn aside(&self, work: impl FnOnce() -> Message + Send + 'static) {
        let (send, wake) = (self.send.clone(), self.shell.clone());
        std::thread::spawn(move || {
            // 介面已關閉時收不到也無妨。
            let _ = send.send(work());
            wake.wake();
        });
    }

    fn set_font(&mut self, ctx: &egui::Context, name: Option<String>, faces: Option<[fonts::Face; 3]>) {
        theme::load_fonts(ctx, faces);
        self.refont = true;
        self.island.font.clone_from(&name);
        self.settings.font = name;
        self.settings.save();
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

    fn act(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::ListFonts => self.aside(|| Message::Fonts(fonts::families())),
            Action::Font(None) => self.set_font(ctx, None, None),
            Action::Font(Some(name)) => self.aside(move || {
                let faces = fonts::faces(&name);
                Message::Font(name, faces)
            }),
            Action::Open(who) if self.demo.is_none() => win::open_thread(&who),
            Action::Music(control) if self.demo.is_none() => self.music.control(control),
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
        let calls = self.shell.calls();
        if std::mem::take(&mut self.refont) {
            theme::forget_layout(ctx);
        }
        self.receive(ctx);
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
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
            None => {
                self.island.covered = self.shell.covered();
                &mut self.island
            }
        };
        let actions = island.step(self.clock, dt.min(0.1), pointer);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| island.paint(ui));

        let px = |v: f32| (v * ppp).round() as i32;
        let islands = island.areas().map(|r| (px(r.left()), px(r.top()), px(r.right()), px(r.bottom())));
        self.shell.set_layout(Layout { size: physical(CANVAS, ctx), islands });
        let pace = island.pace();
        self.shell.set_busy(pace == Pace::Full);
        // 剛啟動時視窗還沒真的露面，等它穩定再關。
        let gone = pace == Pace::Gone && self.demo.is_none() && self.began.elapsed() > SETTLE_IN;
        self.shell.set_visible(!gone);
        if gone {
            self.shell.rest(calls);
        } else {
            let wait = interval(pace, self.shell.hz(), self.shell.drowsy());
            // egui 會自己先扣掉一幀的時間，要補回來才是真正想等的長度。
            ctx.request_repaint_after(if wait.is_zero() { wait } else { wait + Duration::from_secs_f32(ctx.input(|i| i.predicted_dt)) });
        }
        if self.thrifty != (pace < Pace::Calm) {
            self.thrifty = !self.thrifty;
            win::economy(self.thrifty);
        }
        for action in actions {
            self.act(ctx, action);
        }
    }
}

/// 啟動後至少這麼久才會整個休眠
const SETTLE_IN: Duration = Duration::from_secs(3);

/// 兩幀之間等多久；零代表跟著螢幕更新。
fn interval(pace: Pace, hz: u32, drowsy: bool) -> Duration {
    Duration::from_millis(match pace {
        // 高更新率螢幕隔幾次才畫一張：再高眼睛看不出差別，電卻照算。
        Pace::Full => {
            let skip = hz.div_ceil(150).max(1) - 1;
            return Duration::from_secs(1) * skip / hz.max(1);
        }
        Pace::Calm => 33,
        Pace::Work if drowsy => 80,
        Pace::Work => 33,
        Pace::Doze if drowsy => 250,
        Pace::Doze => 100,
        Pace::Gone => 1000,
    })
}

fn physical(size: Vec2, ctx: &egui::Context) -> (i32, i32) {
    let ppp = ctx.pixels_per_point();
    ((size.x * ppp).round() as i32, (size.y * ppp).round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_screens_do_not_mean_more_frames() {
        let fps = |hz: u32| {
            // 等完之後還要對齊到下一次螢幕更新
            let frames = (interval(Pace::Full, hz, false).as_secs_f32() * hz as f32).round() as u32 + 1;
            hz / frames
        };
        assert_eq!([60, 120, 144, 165, 210, 240, 360].map(fps), [60, 120, 144, 82, 105, 120, 120]);
    }

    #[test]
    fn slower_when_nobody_is_looking() {
        for pace in [Pace::Work, Pace::Doze] {
            assert!(interval(pace, 60, true) > interval(pace, 60, false));
        }
        assert_eq!(interval(Pace::Full, 60, true), Duration::ZERO, "正在演的動畫不受影響");
    }
}
