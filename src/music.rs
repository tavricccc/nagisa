//! 正在播的音樂：讀 Windows 的媒體控制（SMTC），Spotify、瀏覽器、播放器都會出現在這裡。
//!
//! 全靠系統通知，沒有變化時整條執行緒都在睡。
use crate::model::{now_ms, Control, Cover, Track};
use eframe::egui::ColorImage;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::RuntimeType;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows_future::{AsyncOperationCompletedHandler, AsyncOperationWithProgressCompletedHandler, IAsyncOperation};

/// 封面縮到這麼大就夠清楚了
const COVER: u32 = 192;
const COVER_BYTES: u64 = 20 << 20;
/// 播放器回報的位置和推算的差這麼多秒以內，就不必驚動畫面
const DRIFT: f32 = 1.2;
/// 換歌時通知會連來好幾個，等它們到齊
const GATHER: Duration = Duration::from_millis(60);
/// 按了按鈕之後多久核對一次實際狀態
const VERIFY: Duration = Duration::from_millis(1200);
const PATIENCE: Duration = Duration::from_secs(3);
/// 剛開機時系統的媒體服務可能還沒好
const RETRY: Duration = Duration::from_secs(15);

enum Order {
    /// 系統說有東西變了；`true` 代表播放器增減
    Changed(bool),
    Control(Control),
    Enable(bool),
}

pub struct Music(Sender<Order>);

impl Music {
    /// 有變化時呼叫 `report`；沒有東西可播時給 `None`。
    pub fn start(enabled: bool, report: impl Fn(Option<Track>) + Send + 'static) -> Self {
        let (send, inbox) = channel();
        let bell = send.clone();
        std::thread::Builder::new().name("music".into()).spawn(move || Watcher { bell, enabled, players: Vec::new(), last: None, raw: None, cover: None }.run(&inbox, report)).expect("無法建立音樂執行緒");
        Self(send)
    }

    pub fn control(&self, control: Control) {
        // 執行緒和程式同壽命，送不到代表正在關閉。
        let _ = self.0.send(Order::Control(control));
    }

    pub fn enable(&self, on: bool) {
        let _ = self.0.send(Order::Enable(on));
    }
}

/// 一個正在聽的播放器；丟掉時順便取消通知。
struct Player {
    session: Session,
    tokens: [Option<i64>; 3],
}

impl Player {
    fn new(session: Session, bell: &Sender<Order>) -> Self {
        let ring = || {
            let bell = bell.clone();
            move || {
                let _ = bell.send(Order::Changed(false));
                Ok(())
            }
        };
        let (a, b, c) = (ring(), ring(), ring());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a())).ok(),
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b())).ok(),
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c())).ok(),
        ];
        Self { session, tokens }
    }

    fn playing(&self) -> bool {
        self.session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == PlaybackStatus::Playing)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let [media, playback, timeline] = self.tokens;
        // 播放器已經關掉時取消會失敗，反正也不會再有通知。
        let _ = media.map(|t| self.session.RemoveMediaPropertiesChanged(t));
        let _ = playback.map(|t| self.session.RemovePlaybackInfoChanged(t));
        let _ = timeline.map(|t| self.session.RemoveTimelinePropertiesChanged(t));
    }
}

struct Watcher {
    bell: Sender<Order>,
    enabled: bool,
    players: Vec<Player>,
    /// 上次交出去的
    last: Option<Track>,
    /// 播放器上次回報的位置與時間，原封不動
    raw: Option<(i64, i64)>,
    /// 上次解開的封面，以及原始檔案的雜湊
    cover: Option<Cover>,
}

impl Watcher {
    fn run(mut self, inbox: &Receiver<Order>, report: impl Fn(Option<Track>)) {
        let manager = loop {
            match Manager::RequestAsync().ok().and_then(wait) {
                Some(manager) => break manager,
                None => std::thread::sleep(RETRY),
            }
        };
        let (a, b) = (self.bell.clone(), self.bell.clone());
        for made in [
            manager.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Order::Changed(true)); Ok(()) })),
            manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Order::Changed(true)); Ok(()) })),
        ] {
            if let Err(error) = made {
                eprintln!("收不到媒體通知：{error}");
            }
        }
        self.meet(&manager);
        let mut verify = false;
        loop {
            let now = self.enabled.then(|| self.read(&manager)).flatten();
            if differs(self.last.as_ref(), now.as_ref()) {
                self.last.clone_from(&now);
                report(now);
            }
            let first = if verify { inbox.recv_timeout(VERIFY) } else { inbox.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            let first = match first {
                Ok(order) => order,
                Err(RecvTimeoutError::Timeout) => {
                    // 畫面已經先照著按鈕變了；不管播放器有沒有照做，都再給一次實際狀態。
                    verify = false;
                    let now = self.read(&manager);
                    self.last.clone_from(&now);
                    report(now);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if matches!(first, Order::Changed(_)) {
                std::thread::sleep(GATHER);
            }
            let mut crowd = false;
            for order in std::iter::once(first).chain(inbox.try_iter()) {
                match order {
                    Order::Changed(players) => crowd |= players,
                    Order::Control(control) => {
                        self.control(&manager, control);
                        verify = true;
                    }
                    Order::Enable(on) => {
                        self.enabled = on;
                        crowd = true;
                        verify &= on;
                    }
                }
            }
            if crowd {
                self.meet(&manager);
            }
        }
    }

    /// 重新認識目前有哪些播放器。
    fn meet(&mut self, manager: &Manager) {
        self.players.clear();
        if self.enabled {
            if let Ok(sessions) = manager.GetSessions() {
                self.players = sessions.into_iter().map(|s| Player::new(s, &self.bell)).collect();
            }
        }
    }

    /// 系統認定的那個，除非它停著而別人正在播。
    fn choose(&self, manager: &Manager) -> Option<Session> {
        let current = manager.GetCurrentSession().ok();
        let id = |s: &Session| s.SourceAppUserModelId().ok();
        let busy: Vec<&Player> = self.players.iter().filter(|p| p.playing()).collect();
        let same = busy.iter().find(|p| current.as_ref().is_some_and(|c| id(c) == id(&p.session)));
        same.or(busy.first()).map(|p| p.session.clone()).or(current)
    }

    fn control(&mut self, manager: &Manager, control: Control) {
        let Some(session) = self.choose(manager) else { return };
        let playing = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == PlaybackStatus::Playing);
        let sent = match control {
            Control::Toggle if playing => session.TryPauseAsync(),
            Control::Toggle => session.TryPlayAsync(),
            Control::Next => session.TrySkipNextAsync(),
            Control::Previous => session.TrySkipPreviousAsync(),
            Control::Seek(at) => {
                // 播放器常常過幾秒才回報新位置，這段時間先當作已經跳過去了，否則會彈回原處。
                if let Some(last) = &mut self.last {
                    (last.position, last.at) = (at, now_ms());
                }
                let start = session.GetTimelineProperties().and_then(|t| t.StartTime()).map_or(0, |t| t.Duration);
                session.TryChangePlaybackPositionAsync(start + (f64::from(at) * TICKS) as i64)
            }
        };
        if let Err(error) = sent {
            eprintln!("播放器沒有回應：{error}");
        }
    }

    fn read(&mut self, manager: &Manager) -> Option<Track> {
        let session = self.choose(manager)?;
        let media = wait(session.TryGetMediaPropertiesAsync().ok()?)?;
        let title = media.Title().ok()?.to_string_lossy();
        if title.trim().is_empty() {
            return None;
        }
        let info = session.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok()? == PlaybackStatus::Playing;
        let can = info.Controls().ok()?;
        let mut track = Track {
            title,
            artist: media.Artist().map(|a| a.to_string_lossy()).unwrap_or_default(),
            playing,
            rate: info.PlaybackRate().and_then(|r| r.Value()).map_or(1.0, |r| r as f32),
            toggle: [can.IsPlayPauseToggleEnabled(), if playing { can.IsPauseEnabled() } else { can.IsPlayEnabled() }].into_iter().any(|x| x.unwrap_or(false)),
            next: can.IsNextEnabled().unwrap_or(false),
            previous: can.IsPreviousEnabled().unwrap_or(false),
            seek: can.IsPlaybackPositionEnabled().unwrap_or(false),
            ..Default::default()
        };
        self.place(&session, &mut track);
        track.cover = self.cover(&media);
        Some(track)
    }

    /// 播到哪裡。
    fn place(&mut self, session: &Session, track: &mut Track) {
        let Ok(line) = session.GetTimelineProperties() else { return };
        let span = |t: windows::core::Result<windows::Foundation::TimeSpan>| t.map_or(0, |t| t.Duration);
        let start = span(line.StartTime());
        let raw = (span(line.Position()) - start, line.LastUpdatedTime().map_or(0, |t| t.UniversalTime));
        track.length = ((span(line.EndTime()) - start) as f64 / TICKS).max(0.0) as f32;
        let now = now_ms();
        // 有些播放器暫停、繼續都不更新位置：照原本推算的接下去，才不會把暫停的時間也算進去。
        let before = self.last.as_ref().filter(|l| self.raw == Some(raw) && l.same_song(track));
        (track.position, track.at) = match before {
            Some(last) => (last.now(now), now),
            None => (((raw.0 as f64) / TICKS) as f32, reported(raw.1, now)),
        };
        self.raw = Some(raw);
    }

    fn cover(&mut self, media: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Cover> {
        let bytes = picture(media)?;
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hash);
        let id = hash.finish();
        if self.cover.as_ref().is_none_or(|c| c.id != id) {
            self.cover = Some(Cover { id, image: Arc::new(square(&bytes)?) });
        }
        self.cover.clone()
    }
}

/// WinRT 的時間單位是 100 奈秒
const TICKS: f64 = 1e7;

/// 播放器說這個位置是什麼時候的（Unix 毫秒）；沒填或亂填就當作現在。
fn reported(universal: i64, now: i64) -> i64 {
    const EPOCH: i64 = 11_644_473_600_000;
    const LONGEST: i64 = 24 * 3600 * 1000;
    let at = universal / 10_000 - EPOCH;
    if (now - LONGEST..=now).contains(&at) { at } else { now }
}

/// 值得更新畫面嗎？位置照著時間走不算變化。
fn differs(old: Option<&Track>, new: Option<&Track>) -> bool {
    let (Some(old), Some(new)) = (old, new) else { return old.is_some() != new.is_some() };
    let now = now_ms();
    (old.now(now) - new.now(now)).abs() > DRIFT || Track { position: new.position, at: new.at, ..old.clone() } != *new
}

/// 等系統回覆；播放器當掉時不會一直卡著。
fn wait<T: RuntimeType + 'static>(work: IAsyncOperation<T>) -> Option<T> {
    let (send, done) = channel();
    work.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        // 等太久已經放棄時沒有人收
        let _ = send.send(());
        Ok(())
    }))
    .ok()?;
    done.recv_timeout(PATIENCE).ok()?;
    work.GetResults().ok()
}

fn picture(media: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let stream = wait(media.Thumbnail().ok()?.OpenReadAsync().ok()?)?;
    let size = stream.Size().ok().filter(|s| (1..COVER_BYTES).contains(s))? as u32;
    let (send, done) = channel();
    let read = stream.ReadAsync(&Buffer::Create(size).ok()?, size, InputStreamOptions::None).ok()?;
    read.SetCompleted(&AsyncOperationWithProgressCompletedHandler::new(move |_, _| {
        let _ = send.send(());
        Ok(())
    }))
    .ok()?;
    done.recv_timeout(PATIENCE).ok()?;
    let buffer = read.GetResults().ok()?;
    let mut bytes = vec![0; buffer.Length().ok()? as usize];
    DataReader::FromBuffer(&buffer).ok()?.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// 影片縮圖是橫的：取中間的正方形。
fn square(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let side = image.width().min(image.height());
    let image = image.crop_imm((image.width() - side) / 2, (image.height() - side) / 2, side, side);
    let image = image.resize_exact(COVER, COVER, image::imageops::FilterType::Triangle).into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([COVER as usize; 2], &image))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track { title: "歌".into(), playing: true, length: 200.0, rate: 1.0, position: 10.0, at: now_ms(), ..Default::default() }
    }

    #[test]
    fn only_real_changes_reach_the_screen() {
        let old = track();
        let later = Track { position: 15.0, at: old.at + 5000, ..old.clone() };
        assert!(!differs(Some(&old), Some(&later)), "照著時間走");
        assert!(differs(Some(&old), Some(&Track { position: 60.0, ..old.clone() })), "跳到別處");
        assert!(differs(Some(&old), Some(&Track { playing: false, ..old.clone() })));
        assert!(differs(Some(&old), None) && !differs(None, None));
    }

    #[test]
    fn nonsense_timestamps_mean_now() {
        let now = 1_800_000_000_000;
        assert_eq!(reported(0, now), now);
        assert_eq!(reported((now - 5000 + 11_644_473_600_000) * 10_000, now), now - 5000);
        assert_eq!(reported(i64::MAX, now), now);
    }

    #[test]
    fn wide_thumbnails_become_square() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(320, 180, |x, _| image::Rgb(if (70..250).contains(&x) { [255, 0, 0] } else { [0; 3] })).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let cover = square(png.get_ref()).unwrap();
        assert_eq!(cover.size, [COVER as usize; 2]);
        assert!(cover.pixels.iter().all(|p| p.r() > 250), "兩側的黑邊切掉了");
        assert!(square(b"not a picture").is_none());
    }
}
