//! Windows 視窗細節：置頂、不搶焦點、滑鼠穿透、開機啟動、提示音。
use crate::model::Persona;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub fn process_alive(pid: u32) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

/// 已有一份在執行時回傳 false。互斥體隨程序結束自動釋放。
pub fn single_instance() -> bool {
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, wide("Local\\t3-island").as_ptr());
        !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn alert(text: &str) {
    message(text, MB_ICONERROR);
}

pub fn notice(text: &str) {
    message(text, MB_ICONINFORMATION);
}

fn message(text: &str, icon: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Nagisa").as_ptr(), icon | MB_SETFOREGROUND) };
}

/// 用目前的 Windows 帳號加密。
pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    crypt(plain, |input, output| unsafe { CryptProtectData(input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, output) })
}

pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    crypt(sealed, |input, output| unsafe { CryptUnprotectData(input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, output) })
}

fn crypt(data: &[u8], work: impl Fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    if work(&input, &mut output) == 0 {
        return None;
    }
    // SAFETY: 成功時系統配置了 cbData 位元組，複製後立刻歸還。
    unsafe {
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(out)
    }
}

/// 在 T3 Code 打開指定對話。
pub fn open_thread(who: &Persona) {
    let Some(env) = who.home.as_ref().map(|h| h.id.clone()).or_else(crate::feed::environment_id) else { return };
    // 交棒前的角色 id 帶有「#模型」尾碼。
    let thread = who.id.split('#').next().unwrap_or(&who.id);
    open_url(&thread_link(&env, thread));
}

pub fn open_url(url: &str) {
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

fn thread_link(env: &str, thread: &str) -> String {
    let encode = |s: &str| -> String {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    };
    format!("t3code://threads/{}/{}", encode(env), encode(thread))
}

/// 滑鼠按鍵此刻是不是真的按著；在視窗外放開時介面收不到通知。
pub fn mouse_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(*k as i32) } < 0)
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// 幾分鐘沒碰鍵盤滑鼠，或開了 Windows 的省電模式。
pub fn drowsy() -> bool {
    const AWAY_MS: u32 = 3 * 60 * 1000;
    unsafe {
        let mut input = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let away = GetLastInputInfo(&mut input) != 0 && GetTickCount().wrapping_sub(input.dwTime) > AWAY_MS;
        let mut power: SYSTEM_POWER_STATUS = std::mem::zeroed();
        away || GetSystemPowerStatus(&mut power) != 0 && power.SystemStatusFlag == 1
    }
}

/// 主螢幕正被全螢幕程式（遊戲、影片）占滿。
/// 除了使用中的視窗，也看螢幕正中央那個：影片在主螢幕、人在另一個螢幕做事時也算。
pub fn fullscreen() -> bool {
    unsafe {
        let area = monitor_rect(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY));
        let center = POINT { x: (area.left + area.right) / 2, y: (area.top + area.bottom) / 2 };
        [GetForegroundWindow(), GetAncestor(WindowFromPoint(center), GA_ROOT)].into_iter().any(|w| fills(w, &area))
    }
}

unsafe fn fills(window: HWND, area: &RECT) -> bool {
    if window.is_null() || window == GetShellWindow() || IsWindowVisible(window) == 0 {
        return false;
    }
    let mut name = [0u16; 64];
    let n = GetClassNameW(window, name.as_mut_ptr(), 64).max(0) as usize;
    // 桌面、工作列與 Alt+Tab 也占滿螢幕，但不是全螢幕程式。
    if matches!(String::from_utf16_lossy(&name[..n]).as_str(), "WorkerW" | "Progman" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow") {
        return false;
    }
    // 有些遊戲全螢幕時仍留著標題列的樣式，所以看內容實際占了哪裡；
    // 一般視窗最大化時內容也可能蓋滿（工作列自動隱藏），不算全螢幕。
    let framed = GetWindowLongPtrW(window, GWL_STYLE) & WS_CAPTION as isize == WS_CAPTION as isize;
    if framed && IsZoomed(window) != 0 {
        return false;
    }
    let (mut r, mut corner): (RECT, POINT) = std::mem::zeroed();
    GetClientRect(window, &mut r);
    ClientToScreen(window, &mut corner);
    corner.x <= area.left && corner.y <= area.top && corner.x + r.right >= area.right && corner.y + r.bottom >= area.bottom
}

/// 主螢幕每秒更新幾次；問不到時當作 60。
pub fn refresh_rate() -> u32 {
    unsafe {
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        let known = EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0;
        // 0 與 1 代表「硬體預設值」
        if known && mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency } else { 60 }
    }
}

/// 讓目前的執行緒改用省電的方式跑（低時脈、效率核心），或恢復正常。
pub fn economy(on: bool) {
    let state = THREAD_POWER_THROTTLING_STATE {
        Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { THREAD_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    // 舊版 Windows 不支援時會失敗，照原本的方式跑就好。
    unsafe { SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling, (&raw const state).cast(), size_of_val(&state) as u32) };
}

pub struct Window(HWND);

impl Window {
    pub fn new(handle: isize) -> Self {
        Self(handle as HWND)
    }

    /// 不進工作列、不搶焦點；`through` 為真時滑鼠直接穿過去。
    pub fn style(&self, through: bool) {
        unsafe {
            let now = GetWindowLongPtrW(self.0, GWL_EXSTYLE);
            let mut want = (now | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED) as isize) & !(WS_EX_APPWINDOW as isize);
            if through {
                want |= WS_EX_TRANSPARENT as isize;
            } else {
                want &= !(WS_EX_TRANSPARENT as isize);
            }
            if want != now {
                SetWindowLongPtrW(self.0, GWL_EXSTYLE, want);
            }
            if now & WS_EX_LAYERED as isize == 0 {
                SetLayeredWindowAttributes(self.0, 0, 255, LWA_ALPHA);
            }
        }
    }

    /// 貼齊主螢幕頂端置中，回傳視窗左上角（實體像素）。
    pub fn place(&self, width: i32, height: i32) -> (i32, i32) {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let area = monitor_rect(monitor);
            let (x, y) = ((area.left + area.right - width) / 2, area.top);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(self.0, &mut r);
            let topmost = GetWindowLongPtrW(self.0, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0;
            if (r.left, r.top, r.right - r.left, r.bottom - r.top) != (x, y, width, height) || !topmost {
                SetWindowPos(self.0, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
            }
            (x, y)
        }
    }

    /// 露面，或從桌面合成裡整個拿掉。
    /// 不能用 `SW_HIDE`：隱藏的視窗收不到重畫通知，eframe 等不到就會空轉，吃滿一顆核心。
    pub fn show(&self, on: bool) {
        let cloak = i32::from(!on);
        unsafe { DwmSetWindowAttribute(self.0, DWMWA_CLOAK as u32, (&raw const cloak).cast(), size_of_val(&cloak) as u32) };
    }
}

unsafe fn monitor_rect(monitor: HMONITOR) -> RECT {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut info);
    info.rcMonitor
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "T3Island";

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0 }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let value = wide(format!("\"{}\"", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), REG_SZ, value.as_ptr().cast(), value.len() as u32 * 2);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr());
        }
    }
}

#[derive(Clone, Copy)]
pub enum Chime {
    Done,
    Ask,
    Fail,
}

/// 即時合成的短鈴聲（不附音檔）。
pub fn play(chime: Chime) {
    static SOUNDS: std::sync::OnceLock<[Vec<u8>; 3]> = std::sync::OnceLock::new();
    let sounds = SOUNDS.get_or_init(|| [bells(&[784.0, 988.0, 1319.0]), bells(&[880.0, 1175.0]), bells(&[523.0, 415.0])]);
    // SAFETY: 音訊資料存活到程序結束，非同步播放期間有效。
    unsafe { PlaySoundW(sounds[chime as usize].as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

fn bells(notes: &[f32]) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let len = (RATE as f32 * (0.11 * notes.len() as f32 + 0.6)) as usize;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + len as u32 * 2).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend((len as u32 * 2).to_le_bytes());
    for i in 0..len {
        let t = i as f32 / RATE as f32;
        let v: f32 = notes
            .iter()
            .enumerate()
            .map(|(k, hz)| {
                let t = t - 0.11 * k as f32;
                if t < 0.0 {
                    return 0.0;
                }
                let w = t * hz * std::f32::consts::TAU;
                (w.sin() + 0.35 * (w * 2.0).sin() * (-t * 6.0).exp()) * (-t * 7.0).exp() * (t * 400.0).min(1.0)
            })
            .sum();
        out.extend((((v * 0.13).clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_escape_the_whole_thread_id() {
        assert_eq!(thread_link("env-1", "thread:x%3Ay"), "t3code://threads/env-1/thread%3Ax%253Ay");
    }

    #[test]
    fn wave_header_matches_its_length() {
        let w = bells(&[440.0]);
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize + 8, w.len());
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize + 44, w.len());
    }

    #[test]
    fn dead_process_is_not_alive() {
        assert!(process_alive(std::process::id()));
        assert!(!process_alive(3));
    }
}
