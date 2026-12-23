#![windows_subsystem = "windows"]

fn main() {
    if !t3_island::win::single_instance() {
        return;
    }
    if let Err(error) = t3_island::app::run() {
        t3_island::win::alert(&format!("動態島無法啟動：{error}"));
    }
}
