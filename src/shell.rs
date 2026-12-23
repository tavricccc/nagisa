//! 視窗看守執行緒：滑鼠穿透、置頂、全螢幕讓位。
//!
//! 視窗平常整片可穿透，收不到滑鼠事件，所以由這裡輪詢游標並叫醒介面。
use crate::win::{self, Window};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 介面執行緒寫、看守執行緒讀（實體像素，相對視窗左上角）。
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub size: (i32, i32),
    /// 島體範圍：左、上、右、下
    pub island: (i32, i32, i32, i32),
}

impl Layout {
    fn hit(&self, (x, y): (i32, i32)) -> bool {
        let (l, t, r, b) = self.island;
        (l..r).contains(&x) && (t..b).contains(&y)
    }
}

#[derive(Default)]
pub struct Shell {
    layout: Mutex<Layout>,
    /// 視窗左上角
    origin: Mutex<(i32, i32)>,
    covered: AtomicBool,
}

impl Shell {
    pub fn start(handle: isize, layout: Layout, ctx: egui::Context) -> Arc<Self> {
        let window = Window::new(handle);
        let shell = Arc::new(Self { layout: Mutex::new(layout), ..Default::default() });
        window.style(true);
        *shell.origin.lock().unwrap() = window.place(layout.size.0, layout.size.1);
        let watched = shell.clone();
        std::thread::Builder::new().name("shell".into()).spawn(move || watched.watch(handle, &ctx)).expect("無法建立看守執行緒");
        shell
    }

    pub fn set_layout(&self, layout: Layout) {
        *self.layout.lock().unwrap() = layout;
    }

    /// 有全螢幕程式，島已經讓位。
    pub fn covered(&self) -> bool {
        self.covered.load(Ordering::Relaxed)
    }

    /// 游標相對視窗左上角的位置（實體像素）。
    pub fn cursor(&self) -> (i32, i32) {
        let (c, o) = (win::cursor(), *self.origin.lock().unwrap());
        (c.0 - o.0, c.1 - o.1)
    }

    fn watch(&self, handle: isize, ctx: &egui::Context) {
        const NEAR: Duration = Duration::from_millis(12);
        const FAR: Duration = Duration::from_millis(50);
        const CHORES: Duration = Duration::from_millis(600);
        let window = Window::new(handle);
        let mut since_chores = Duration::ZERO;
        let (mut last, mut was_inside) = ((0, 0), false);
        loop {
            let layout = *self.layout.lock().unwrap();
            let at = self.cursor();
            let inside = layout.hit(at) && !self.covered();
            window.style(!inside);
            if (inside && at != last) || inside != was_inside {
                ctx.request_repaint();
            }
            (last, was_inside) = (at, inside);

            let near = (0..layout.size.0).contains(&at.0) && (0..layout.size.1).contains(&at.1);
            let nap = if near { NEAR } else { FAR };
            since_chores += nap;
            if since_chores >= CHORES {
                since_chores = Duration::ZERO;
                *self.origin.lock().unwrap() = window.place(layout.size.0, layout.size.1);
                let covered = window.covered_by_fullscreen();
                if self.covered.swap(covered, Ordering::Relaxed) != covered {
                    window.show(!covered);
                    ctx.request_repaint();
                }
            }
            std::thread::sleep(nap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_island_takes_the_mouse() {
        let layout = Layout { size: (960, 290), island: (400, 0, 560, 34) };
        assert!(layout.hit((480, 10)));
        assert!(layout.hit((400, 0)));
        assert!(!layout.hit((480, 34)));
        assert!(!layout.hit((100, 10)));
    }
}
