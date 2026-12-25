<p align="center">
  <img src="assets/icon.png" alt="" width="96">
</p>

<h1 align="center">Nagisa</h1>

<p align="center"><b>Your T3 Code agents, as characters at the top of your screen.</b></p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="#what-you-get">Features</a> ·
  <a href="#your-data">Privacy</a>
  <br>
  <strong>English</strong> · <a href="README.zh-TW.md">繁體中文</a>
</p>

<p align="center">
  <img src="docs/preview.png" alt="Nagisa opened at the top of the screen: four agents as character cards, each with its task and time" width="820">
</p>

You hand work to a few agents, switch to something else, and then keep going back to check on them. Nagisa saves you the trip. It's a small island at the edge of your screen that shows who is working in [T3 Code](https://github.com/pingdotgg/t3code), and tells you when one of them needs you.

Every model has its own character: Claude, GPT, Gemini, DeepSeek, Grok, Kimi, Qwen and more. *Nagisa* (渚) is Japanese for the water's edge.

## Get started

You need Windows 10 or 11, T3 Code, and [Rust](https://rustup.rs). There is no installer yet, so you build it yourself:

```
git clone https://github.com/tavricccc/nagisa
cd nagisa
cargo build --release
target\release\nagisa.exe
```

Start some work in T3 Code and the island appears. To see it without any, run `nagisa.exe --demo`.

Everything else is in the tray icon's right-click menu, including starting with Windows. The interface is in Traditional Chinese.

## What you get

### A pill that stays out of the way

<p align="center">
  <img src="docs/pill.png" alt="Three pills: a stack of faces at work, two agents passing papers to each other, and one with a yellow ring asking a question" width="720">
</p>

Everyone at work is stacked in one small pill. It never opens by itself, and it slips away when nobody is working. When agents hand work to each other, sheets of paper fly between them.

### The whole team on hover

Move the mouse over it to see each agent's task and how long it has been at it. Subagents share a base with the agent that sent them. Rest on a card to read what the agent last said and its to-do list.

### A nudge when you're needed

<p align="center">
  <img src="docs/ask.png" alt="An agent's card lit in yellow, with its question and four possible answers" width="820">
</p>

An agent with a question moves to the front with a yellow ring and stays there until you answer. Hover to read the question, click to land in that conversation in T3 Code. Finished agents get a check mark. Failed ones turn red and wait until you've looked.

In a full-screen game or video the island hides, and only an agent that has a question, finishes or fails comes out.

### Music, too

<p align="center">
  <img src="docs/music.png" alt="A music player with cover, progress wave and controls below the agents" width="600">
</p>

Whatever Spotify or your browser is playing shows up as a small cover. Hover to pause, skip or drag to another part of the song. Don't want it? Turn it off in the menu.

### Your colors

<p align="center">
  <img src="docs/light.png" alt="The island in its light theme" width="820">
</p>

Pick one of six themes, or drag your own background and accent. Text stays readable either way.

### Your other computers

Agents running in T3 Code on another machine can join the same island:

1. In T3 Code, go to Settings → Environments, click **Link an environment** and connect the other computer.
2. Right-click Nagisa's tray icon, choose **顯示其他電腦** (show other computers), and approve it on the page that opens.

Access is read-only and lasts 30 days, then the menu asks you to approve it again. Choose the same item once more to revoke it.

## Your data

Nagisa has no account and no telemetry. It reads T3 Code's own files on your PC and never writes to them.

If you turn on other computers, Nagisa asks the T3 Code on this PC, which asks the others. Your T3 Connect address is used only while you approve access. The credential is encrypted with your Windows account and kept in `%APPDATA%\t3-island`, along with your settings.

## For developers

- `cargo test` runs the tests.
- `cargo run --bin island-shot [scene]` draws the demo scenes to `out/*.png` without opening a window.
- `cargo run --release --bin island-shot -- --bench [scene]` measures the time per frame. Run it before and after a visual change.
- `tools/` holds the scripts that cut out the characters and make the icon.

## Credits and license

The code is [MIT](LICENSE). Its animation, island shape and drawing base come from [Daozai (小糖岛仔)](https://github.com/Renly1994/xiaotang-daozai), also [MIT](licenses/xiaotang-daozai-LICENSE.txt).

**The character art is not MIT, and must not be used commercially.** It is fan art by ZipZipPipe, 上善無形 and 甶丶, collected in [ai-girls](https://github.com/shuaizenge/ai-girls). The screenshots here show it too. See [the credits](assets/chara/CREDITS.md) for each artist's terms.

Nagisa is an unofficial fan project, not affiliated with T3 Code or any of the AI companies. Model names and trademarks belong to their owners.
