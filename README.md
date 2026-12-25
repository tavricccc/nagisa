<p align="center">
  <img src="assets/icon.png" alt="" width="96">
</p>

<h1 align="center">Nagisa</h1>

<p align="center"><b>讓 T3 Code 裡的 AI，化身角色待在你的螢幕頂端。</b></p>

<p align="center">
  <a href="#開始使用">開始使用</a> ·
  <a href="#有什麼">功能</a> ·
  <a href="#你的資料">隱私</a>
</p>

<p align="center">
  <img src="docs/preview.png" alt="在螢幕頂端展開的 Nagisa：四位 AI 各有一張角色卡片，寫著任務和時間" width="820">
</p>

把工作交給幾個 AI，轉頭去忙別的，然後又一直切回來看做完了沒。Nagisa 幫你省下這一趟：它是貼在螢幕邊緣的一座小島，讓你看到 [T3 Code](https://github.com/pingdotgg/t3code) 裡誰在工作，有人需要你時會告訴你。

每個模型都有自己的角色：Claude、GPT、Gemini、DeepSeek、Grok、Kimi、Qwen 等等。Nagisa 是日文的「渚」，意思是水邊。

## 開始使用

需要 Windows 10 或 11、T3 Code 和 [Rust](https://rustup.rs)。目前還沒有安裝檔，要自己建置：

```
git clone https://github.com/tavricccc/nagisa
cd nagisa
cargo build --release
target\release\nagisa.exe
```

在 T3 Code 開始一件工作，島就會出現。想先看看樣子，執行 `nagisa.exe --demo`。

其他設定都在系統匣圖示的右鍵選單裡，包括開機自動啟動。

## 有什麼

### 平常只是一顆小膠囊

<p align="center">
  <img src="docs/pill.png" alt="疊成一排的頭像、兩位 AI 互相傳紙並寫著內容、短暫展開說明誰在等你回應" width="720">
</p>

正在工作的人疊成一排，收在小小的膠囊裡。頭像右下角的小徽章說明狀態。有人開始、說話、做完、失敗或要問你時，島會在正中央短暫展開告訴你，再自己收回去。沒人工作時就整座收起來。AI 之間派工、交談或交件時，兩邊會一起出現，紙從中間飛過去，底下寫著內容。回合結束但還在等背景工作或 PR 檢查的人會留在島上，頭像暗一點。

### 滑鼠移上去，看到整個團隊

每個人在做什麼、做了多久，一眼看完。子代理和派出她的主代理站在同一塊底座上。停在某張卡片上，會攤開她最近說的話和待辦清單。

### 需要你的時候才叫你

<p align="center">
  <img src="docs/ask.png" alt="帶著問號徽章的卡片，列出 AI 的問題和四個選項" width="820">
</p>

有問題的人會帶著問號、移到最前面，直到你回答。滑鼠移上去看問題，點一下就跳到 T3 Code 的那個對話。做完的人頭像打勾；失敗的人打叉，留到你看過為止。誰剛有變化，誰就排到最前面。

玩遊戲或看影片全螢幕時，整座島會收起來，只有要問你、做完或失敗的那一位才會出現。

### 也能控制音樂

<p align="center">
  <img src="docs/music.png" alt="上：音樂與 AI 分成左右兩座島；下：展開的播放器，有封面、波浪進度條和控制鍵" width="600">
</p>

Spotify 或瀏覽器正在播的歌，封面、歌名和歌手會出現在島上。有 AI 在工作時，島會像水滴一樣分成兩塊：左邊音樂、右邊 AI，移到哪一塊就展開哪一塊。點一下音樂可以暫停，展開後能換歌、拖曳進度。不想看到，在選單裡關掉就好。

### 換成你的顏色

<p align="center">
  <img src="docs/light.png" alt="淺色主題的島" width="820">
</p>

有六套主題可選，也能自己拖出底色和主色，文字會自動保持清楚。字型也能換成電腦裡裝好的任何一種，中英文都可以；它沒有的字會用預設字型補上。都在右鍵選單的「主題」裡。

### 其他電腦也一起顯示

別台電腦的 T3 Code 裡正在工作的 AI，可以加入同一座島：

1. 在 T3 Code 的設定 → Environments 按 **Link an environment**，連結另一台電腦。
2. 在 Nagisa 的系統匣圖示按右鍵，選「顯示其他電腦」，在打開的網頁按同意。

授權只能讀取，30 天到期後選單會請你重新同意。再按一次同一個選項就會撤銷。

## 你的資料

Nagisa 不用帳號，也不蒐集使用資料。它讀取這台電腦上 T3 Code 自己的檔案，不會寫入。

開啟「顯示其他電腦」後，Nagisa 只問這台電腦的 T3 Code，由它轉問其他電腦；只有申請授權時會經過你的 T3 Connect 網址。憑證以你的 Windows 帳號加密，和設定一起存在 `%APPDATA%\t3-island`。

## 開發

- `cargo test`：執行測試。
- `cargo run --bin island-shot [場景]`：不開視窗，把示範場景畫成 `out/*.png`。
- `cargo run --release --bin island-shot -- --bench [場景]`：量每一幀花多少時間，改動畫面前後各跑一次比較。
- `tools/`：立繪去背和產生圖示的腳本。

## 出處與授權

程式碼採 [MIT](LICENSE)。動畫、島形與繪圖的基礎來自[小糖岛仔](https://github.com/Renly1994/xiaotang-daozai)，同樣是 [MIT](licenses/xiaotang-daozai-LICENSE.txt)。

**角色立繪不是 MIT，請勿商用。** 這些同人圖出自 ZipZipPipe、上善無形與甶丶，由 [ai-girls](https://github.com/shuaizenge/ai-girls) 收錄，這裡的截圖也包含它們。各作者的條款見[立繪出處](assets/chara/CREDITS.md)。

Nagisa 是非官方的同人作品，與 T3 Code 和各家 AI 公司無關。模型名稱與商標屬於其公司。
