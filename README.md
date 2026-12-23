# T3 Code 動態島

在螢幕頂端顯示 T3 Code 裡正在工作的 AI。每個模型由對應的娘化角色登場。

![畫面](docs/preview.png)

- **平常**：小膠囊，顯示誰在工作、正在做什麼
- **滑鼠移上去**：展開成卡片，看每個人的進度；子代理以連線接在主代理旁邊
- **有人做完或失敗**：自動彈出結果
- **有人要問你**：彈出問題與選項，點一下跳到 T3 Code 的那個對話回答
- **代理之間傳話、派工、回報、交接**：兩位角色同台，把內容演出來

有全螢幕程式時會自動讓位，提示留到你回桌面再出現。

## 執行

```
cargo build --release
target\release\t3-island.exe
```

加上 `--demo` 會先演一遍示範。系統匣圖示按右鍵可開關提示音、閒置時隱藏、開機啟動。

只讀取 `~/.t3/userdata` 裡的本機資料，不寫入，也不連網。

## 開發

- `cargo test`
- `cargo run --bin island-shot [場景]`：不開視窗，把各場景畫成 `out/*.png`
- `tools/cutout.py`、`tools/icon.py`：立繪去背、產生圖示

## 授權

程式碼採 MIT。動畫、島形與繪圖部分來自 [小糖岛仔](https://github.com/Renly1994/xiaotang-daozai)（MIT，見 `licenses/`）。

角色立繪**不是** MIT，部分禁止商用，見 [assets/chara/CREDITS.md](assets/chara/CREDITS.md)。
