# T3 Code 動態島

在螢幕頂端顯示 T3 Code 裡正在工作的 AI。每個模型由對應的娘化角色登場。

![畫面](docs/preview.png)

- **平常**：小膠囊，顯示誰在工作、正在做什麼；同時有好幾組在忙時，會像水滴一樣分裂成幾顆
- **滑鼠移上去**：展開成卡片，看每個人的進度；子代理以連線接在主代理旁邊。停在某張卡片上會攤開待辦與最近幾個步驟
- **同一個模型開好幾個對話**：髮飾、配色與姿勢各不相同，一眼分得出來
- **有人做完或失敗**：自動彈出結果
- **有人要問你**：彈出問題與選項，點一下跳到 T3 Code 的那個對話回答
- **代理之間傳話、派工、回報、交接**：兩位角色同台，把內容演出來；一次派出好幾位時整隊登場
- **其他電腦的 T3 Code**：和這台的一起顯示在同一座島上

有全螢幕程式時會自動讓位，提示留到你回桌面再出現。

## 執行

```
cargo build --release
target\release\t3-island.exe
```

加上 `--demo` 會先演一遍示範。系統匣圖示按右鍵可開關提示音、閒置時隱藏、開機啟動。

這台電腦的狀態直接讀 `~/.t3/userdata`，不寫入。

## 顯示其他電腦

1. 在 T3 Code 的設定 → Environments 按「Link an environment」，連結另一台電腦
2. 系統匣圖示按右鍵，選「顯示其他電腦」，在打開的網頁按同意

授權範圍只有讀取，30 天到期後選單會請你重新同意；再按一次選單就會撤銷。憑證以 Windows 帳號加密存在 `%APPDATA%\t3-island`。島只和這台的 T3 Code 通訊，由它轉問其他電腦。

## 開發

- `cargo test`
- `cargo run --bin island-shot [場景]`：不開視窗，把各場景畫成 `out/*.png`
- `tools/cutout.py`、`tools/icon.py`：立繪去背、產生圖示

## 授權

程式碼採 MIT。動畫、島形與繪圖部分來自 [小糖岛仔](https://github.com/Renly1994/xiaotang-daozai)（MIT，見 `licenses/`）。

角色立繪**不是** MIT，部分禁止商用，見 [assets/chara/CREDITS.md](assets/chara/CREDITS.md)。
