//! 系統匣圖示與選單。
use crate::remote::Access;
use crate::settings::Settings;
use crate::win;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const REMOTE: &str = "顯示其他電腦";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Sound,
    HideWhenIdle,
    /// 顯示正在播的音樂
    Music,
    Autostart,
    /// 開啟調主題的畫面
    Theme,
    /// 顯示（或不再顯示）其他電腦
    Remote,
    Demo,
    Quit,
}

impl Command {
    const ALL: [Command; 8] = [Command::Sound, Command::HideWhenIdle, Command::Music, Command::Autostart, Command::Theme, Command::Remote, Command::Demo, Command::Quit];

    fn id(self) -> &'static str {
        match self {
            Command::Sound => "sound",
            Command::HideWhenIdle => "hide",
            Command::Music => "music",
            Command::Autostart => "autostart",
            Command::Theme => "theme",
            Command::Remote => "remote",
            Command::Demo => "demo",
            Command::Quit => "quit",
        }
    }
}

pub struct Tray {
    _icon: TrayIcon,
    autostart: CheckMenuItem,
    remote: CheckMenuItem,
}

impl Tray {
    /// 必須在有訊息迴圈的執行緒（主執行緒）建立。
    pub fn new(settings: &Settings, send: impl Fn(Command) + Send + Sync + 'static) -> Result<Self, Box<dyn std::error::Error>> {
        let autostart = CheckMenuItem::with_id(Command::Autostart.id(), "開機自動啟動", true, win::autostart(), None);
        let remote = CheckMenuItem::with_id(Command::Remote.id(), REMOTE, true, false, None);
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id(Command::Theme.id(), "主題", true, None),
            &PredefinedMenuItem::separator(),
            &CheckMenuItem::with_id(Command::Sound.id(), "提示音", true, settings.sound, None),
            &CheckMenuItem::with_id(Command::HideWhenIdle.id(), "沒有工作時隱藏", true, settings.hide_when_idle, None),
            &CheckMenuItem::with_id(Command::Music.id(), "顯示音樂", true, settings.music, None),
            &autostart,
            &remote,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(Command::Demo.id(), "看示範", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(Command::Quit.id(), "結束", true, None),
        ])?;
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(command) = Command::ALL.into_iter().find(|c| event.id == c.id()) {
                send(command);
            }
        }));
        let image = image::load_from_memory(include_bytes!("../assets/icon.png"))?.into_rgba8();
        let (w, h) = image.dimensions();
        let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("T3 Code 動態島").with_icon(Icon::from_rgba(image.into_raw(), w, h)?).build()?;
        Ok(Self { _icon: icon, autostart, remote })
    }

    /// 按下選單會自動切換打勾，一律改回實際狀態。
    pub fn sync_remote(&self, access: Access) {
        self.remote.set_checked(access == Access::On);
        self.remote.set_text(if access == Access::Expired { "顯示其他電腦（授權到期，按這裡重新同意）" } else { REMOTE });
    }

    /// 寫入登錄可能失敗，勾選狀態以實際結果為準。
    pub fn sync_autostart(&self) {
        self.autostart.set_checked(win::autostart());
    }
}
