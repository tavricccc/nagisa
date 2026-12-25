#![windows_subsystem = "windows"]

fn main() {
    if !nagisa::win::single_instance() {
        return;
    }
    if let Err(error) = nagisa::app::run() {
        nagisa::win::alert(&format!("Nagisa 無法啟動：{error}"));
    }
}
