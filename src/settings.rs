//! 使用者偏好，存在 %APPDATA%\t3-island\settings.json。
use crate::skin::Theme;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 完成或提問時播放提示音
    pub sound: bool,
    /// 沒有人工作時整座島收起來
    pub hide_when_idle: bool,
    /// 顯示正在播的音樂
    pub music: bool,
    pub theme: Theme,
    /// 自選的字型；沒有就用預設的
    pub font: Option<String>,
    /// 自己調過的主題，換去別的還找得回來
    pub mine: Option<Theme>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { sound: false, hide_when_idle: true, music: true, theme: Theme::default(), font: None, mine: None }
    }
}

pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("t3-island"))
}

fn file() -> Option<PathBuf> {
    Some(folder()?.join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        file().map(|p| Self::read(&p)).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(Err(error)) = file().map(|p| self.write(&p)) {
            eprintln!("設定無法儲存：{error}");
        }
    }

    fn read(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, path: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().expect("設定檔一定在資料夾裡"))?;
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::PRESETS;

    #[test]
    fn survives_a_round_trip_and_a_broken_file() {
        let path = std::env::temp_dir().join(format!("t3-island-{}", std::process::id())).join("settings.json");
        let mine = Settings { sound: true, hide_when_idle: true, music: false, theme: PRESETS[3].1, font: Some("標楷體".into()), mine: Some(PRESETS[2].1) };
        mine.write(&path).unwrap();
        assert_eq!(Settings::read(&path), mine);
        std::fs::write(&path, "{ 壞掉").unwrap();
        assert_eq!(Settings::read(&path), Settings::default());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
