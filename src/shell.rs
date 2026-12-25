//! 視窗看守執行緒：滑鼠穿透、置頂、留意全螢幕，以及沒事時把視窗整個收掉。
//!
//! 視窗平常整片可穿透，收不到滑鼠事件，所以由這裡輪詢游標並叫醒介面。
use crate::win::{self, Window};
use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// 介面執行緒寫、看守執行緒讀（實體像素，相對視窗左上角）。
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub size: (i32, i32),
    /// 島的兩塊各自的範圍：左、上、右、下
    pub islands: [(i32, i32, i32, i32); 2],
}

impl Layout {
    fn hit(&self, (x, y): (i32, i32)) -> bool {
        self.islands.iter().any(|&(l, t, r, b)| (l..r).contains(&x) && (t..b).contains(&y))
    }

    /// 多久看一次游標：越遠越不急，但再遠也來得及在碰到島之前發現。
    fn nap(&self, (x, y): (i32, i32)) -> Duration {
        let (w, h) = self.size;
        let away = (-x).max(x - w).max(-y).max(y - h);
        Duration::from_millis(match away {
            ..0 => 12,
            0..500 => 50,
            _ => 100,
        })
    }
}

/// 島收起來時可以睡；`calls` 是被叫過幾次，用來發現「正要睡就有人叫」。
#[derive(Default)]
struct Rest {
    calls: u64,
    resting: bool,
}

impl Rest {
    fn call(&mut self) {
        self.calls += 1;
        self.resting = false;
    }

    fn lie_down(&mut self, seen: u64) {
        self.resting = self.calls == seen;
    }
}

pub struct Shell {
    ctx: egui::Context,
    layout: Mutex<Layout>,
    /// 視窗左上角
    origin: Mutex<(i32, i32)>,
    /// 介面已經在連續更新，不必再叫它
    busy: AtomicBool,
    drowsy: AtomicBool,
    /// 主螢幕上有全螢幕程式
    covered: AtomicBool,
    /// 島上有東西可看；沒有時視窗不露面，免得干擾全螢幕遊戲
    visible: AtomicBool,
    hz: AtomicU32,
    rest: Mutex<Rest>,
    bell: Condvar,
}

impl Shell {
    pub fn start(handle: isize, layout: Layout, ctx: egui::Context) -> Arc<Self> {
        let window = Window::new(handle);
        window.style(true);
        let shell = Arc::new(Self {
            ctx,
            origin: Mutex::new(window.place(layout.size.0, layout.size.1)),
            layout: Mutex::new(layout),
            busy: AtomicBool::new(false),
            drowsy: AtomicBool::new(false),
            covered: AtomicBool::new(win::fullscreen()),
            visible: AtomicBool::new(true),
            hz: AtomicU32::new(win::refresh_rate()),
            rest: Mutex::default(),
            bell: Condvar::new(),
        });
        let watched = shell.clone();
        std::thread::Builder::new().name("shell".into()).spawn(move || watched.watch(handle)).expect("無法建立看守執行緒");
        shell
    }

    pub fn set_layout(&self, layout: Layout) {
        *self.layout.lock().unwrap() = layout;
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Relaxed);
    }

    /// 使用者離開座位或正在省電，動畫可以慢一點。
    pub fn drowsy(&self) -> bool {
        self.drowsy.load(Relaxed)
    }

    /// 主螢幕上有全螢幕程式。
    pub fn covered(&self) -> bool {
        self.covered.load(Relaxed)
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Relaxed);
    }

    /// 睡到有人叫；全螢幕期間順便留意它結束了沒。
    fn sleep(&self) {
        const PEEK: Duration = Duration::from_secs(1);
        let mut rest = self.rest.lock().unwrap();
        while rest.resting {
            if !self.covered() {
                rest = self.bell.wait(rest).unwrap();
                continue;
            }
            rest = self.bell.wait_timeout(rest, PEEK).unwrap().0;
            if rest.resting && !win::fullscreen() {
                drop(rest);
                self.covered.store(false, Relaxed);
                return self.wake();
            }
        }
    }

    /// 主螢幕每秒更新幾次。
    pub fn hz(&self) -> u32 {
        self.hz.load(Relaxed)
    }

    /// 有新東西要處理：睡著的話先起來。哪個執行緒都能呼叫。
    pub fn wake(&self) {
        self.rest.lock().unwrap().call();
        self.bell.notify_one();
        self.ctx.request_repaint();
    }

    /// 處理訊息之前先記下，交給 [`Self::rest`]。
    pub fn calls(&self) -> u64 {
        self.rest.lock().unwrap().calls
    }

    /// 島已經完全收起來：關掉視窗、停止一切更新，直到有人 [`Self::wake`]。
    /// `seen` 之後又被叫過就不睡，免得漏掉剛到的訊息。
    pub fn rest(&self, seen: u64) {
        self.rest.lock().unwrap().lie_down(seen);
    }

    /// 游標相對視窗左上角的位置（實體像素）。
    pub fn cursor(&self) -> (i32, i32) {
        let (c, o) = (win::cursor(), *self.origin.lock().unwrap());
        (c.0 - o.0, c.1 - o.1)
    }

    fn watch(&self, handle: isize) {
        const CHORES: Duration = Duration::from_millis(600);
        /// 每做幾次雜務重新問一次螢幕更新率
        const HZ_EVERY: u32 = 50;
        win::economy(true);
        let window = Window::new(handle);
        let (mut since_chores, mut chores) = (Duration::ZERO, 0u32);
        let (mut last, mut was_inside, mut shown) = ((0, 0), false, true);
        loop {
            let rest = self.rest.lock().unwrap();
            if rest.resting {
                drop(rest);
                window.show(false);
                shown = false;
                self.sleep();
                // 醒來先確認位置再露面。
                (since_chores, chores) = (CHORES, 0);
            } else {
                drop(rest);
            }
            let layout = *self.layout.lock().unwrap();
            if since_chores >= CHORES {
                since_chores = Duration::ZERO;
                *self.origin.lock().unwrap() = window.place(layout.size.0, layout.size.1);
                self.drowsy.store(win::drowsy(), Relaxed);
                if chores.is_multiple_of(HZ_EVERY) {
                    self.hz.store(win::refresh_rate(), Relaxed);
                }
                chores = chores.wrapping_add(1);
                let covered = win::fullscreen();
                if self.covered.swap(covered, Relaxed) != covered {
                    self.ctx.request_repaint();
                }
            }
            let visible = self.visible.load(Relaxed);
            if shown != visible {
                shown = visible;
                window.show(visible);
                self.ctx.request_repaint();
            }

            let at = self.cursor();
            let inside = layout.hit(at);
            window.style(!inside);
            if inside != was_inside || (inside && at != last && !self.busy.load(Relaxed)) {
                self.ctx.request_repaint();
            }
            (last, was_inside) = (at, inside);
            let nap = layout.nap(at);
            since_chores += nap;
            std::thread::sleep(nap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = Layout { size: (960, 290), islands: [(400, 0, 560, 34), (574, 0, 640, 34)] };

    #[test]
    fn only_the_island_takes_the_mouse() {
        assert!(LAYOUT.hit((480, 10)));
        assert!(LAYOUT.hit((400, 0)));
        assert!(!LAYOUT.hit((480, 34)));
        assert!(LAYOUT.hit((600, 10)) && !LAYOUT.hit((567, 10)), "兩塊之間點得到後面的視窗");
        assert!(!LAYOUT.hit((100, 10)));
    }

    #[test]
    fn looks_less_often_when_the_cursor_is_far() {
        let naps = [(480, 100), (480, 400), (-300, 10), (480, 1200), (3000, 10)].map(|p| LAYOUT.nap(p).as_millis());
        assert_eq!(naps, [12, 50, 50, 100, 100]);
    }

    #[test]
    fn a_call_while_lying_down_is_not_missed() {
        let mut rest = Rest::default();
        let seen = rest.calls;
        rest.call();
        rest.lie_down(seen);
        assert!(!rest.resting, "收完訊息之後又有人叫，不能睡");
        rest.lie_down(rest.calls);
        assert!(rest.resting);
        rest.call();
        assert!(!rest.resting);
    }
}
