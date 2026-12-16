# Nixon

**Hold a hotkey, talk, let go: clean text appears wherever your cursor is.**
Nixon is a personal push-to-talk AI dictation app for **Windows** and **Linux Mint**, in the
spirit of Wispr Flow. Speech is transcribed locally with Whisper, then tidied by Claude through
your own Claude Code CLI (`claude -p`), and pasted into the focused app (any app, no plugins).

![Home](docs/screenshots/home.png)

## What it does

| | |
|---|---|
| **Push-to-talk** | Hold **Ctrl+Win** (Linux: Ctrl+Super), speak, release. |
| **Hands-free** | Double-tap the hotkey to start, tap once to stop. Esc cancels. |
| **Command mode** | Select text, hold **Ctrl+Alt**, say "make this more concise" / "translate to Spanish" / "turn into bullets". Nothing selected? Ask a quick question and the answer is typed in. |
| **AI cleanup** | Drops "um/uh/like", false starts and stutters; applies self-corrections ("at 2, actually 3pm" → "at 3pm"); punctuation, paragraphs, spoken lists → bullets or numbers. It never answers or adds content (a guard rejects LLM output that does). |
| **Context aware** | Reads the focused app: casual in chat, formal in email, code-aware in IDEs. Optional: reads text near the cursor to spell names right. |
| **Styles** | Tone per category: personal, work, email, other. Per-app overrides (or disable Nixon in an app). |
| **Dictionary** | Custom words and "sounds like" variants. **Learns automatically** when you fix a word after Nixon inserts it, or when you edit a dictation in History. |
| **Snippets** | Say "my calendar link" → your saved text. |
| **Developer mode** | "camel case user id" → `userId`, "snake case", "at file utils dot ts" → `@utils.ts`. On automatically in editors and terminals. |
| **Multilingual** | Multilingual Whisper models with auto-detect; cleanup keeps your language and mid-sentence switches. |
| **Whisper mode** | Boosts quiet or whispered speech for shared spaces. |
| **History & stats** | Searchable history (raw vs. cleaned, copy, re-insert, edit). Words, WPM, time saved, streaks. |
| **Privacy** | Audio is never stored by default. Zero-retention mode (no history). Local-only mode (no network at all: local Whisper + Ollama or rules-only cleanup). |

![History](docs/screenshots/history-dark.png)

## Install

### From CI (easiest)
Every push to `main` builds installers. Open the latest successful
[CI run](https://github.com/AustinOkuno/nixon/actions/workflows/ci.yml), download the
`nixon-Windows` (`.msi` / `-setup.exe`) or `nixon-Linux` (`.deb` / `.AppImage`) artifact.
The Windows installer is unsigned: SmartScreen → "More info" → "Run anyway".

### Build it yourself
Prerequisites: Rust (stable), Node 22, and:
- **Windows:** Visual Studio Build Tools (C++ workload), CMake, LLVM (for whisper.cpp bindings;
  set `LIBCLANG_PATH=C:\Program Files\LLVM\bin` if needed). WebView2 ships with Windows 11.
- **Linux Mint / Ubuntu:**
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev \
    libasound2-dev libxdo-dev libxtst-dev libxi-dev libx11-dev cmake clang libclang-dev libssl-dev
  ```
Then:
```bash
npm ci
npm run tauri build      # installers in target/release/bundle/
npm run tauri dev        # or run it in dev mode
```
Optional GPU speed-up for Whisper: `cargo` features `whisper-vulkan` or `whisper-cuda` on nixon-core.

### Claude Code
Install and sign in to [Claude Code](https://claude.com/claude-code) once (`claude` in a terminal).
Nixon calls `claude -p --model haiku` with no tools, no session persistence and no project
settings, using your own subscription. On Windows both the native installer (`claude.exe`) and the
npm install (`claude.cmd`) are found automatically; otherwise set the full path in
Settings → AI cleanup. Other options there: any OpenAI-compatible endpoint (e.g. Ollama at
`http://localhost:11434/v1/chat/completions`) or rules-only cleanup.

## First run
Onboarding walks through: a system check (mic, key injection, session type, Claude CLI), the
speech model download (default `base`, 142 MB, multilingual; `small` is more accurate, `large-v3-turbo-q5_0`
is best but slower on CPU), a Claude test, and a practice dictation. After that Nixon lives in the
tray; close the window to hide it.

### Linux notes
- Mint's default Cinnamon session is X11: everything works.
- **Wayland:** global key capture isn't possible there. Bind a desktop keyboard shortcut to
  `nixon --toggle` (start/stop hands-free) instead; the tray item does the same.
- Reading nearby text and learning from edits use AT-SPI. If the system check says accessibility
  is off: `gsettings set org.gnome.desktop.interface toolkit-accessibility true`, then log in again.
  Chrome/VS Code/Electron need `--force-renderer-accessibility` to expose their text.

## How it works

```
key down ─► capture focused app + (optional) nearby text ─► start mic
          ─► after 200 ms held: show pill, spawn `claude -p` with the system prompt (hides CLI start-up)
key up   ─► silence gate ─► Whisper (vocabulary + on-screen names as prompt)
          ─► rules cleanup ─► Claude cleanup (guarded; falls back to rules on timeout or bad output)
          ─► snippets ─► dictionary ─► dev mode ─► paste (clipboard saved and restored; typing fallback)
```
Everything that isn't OS glue lives in `crates/nixon-core` and is unit tested. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the module map and the UI ↔ backend contract.

| Path | What |
|---|---|
| `crates/nixon-core` | Hotkey state machine, context/styles, cleanup rules + LLM prompt/guard, dictionary, snippets, dev mode, learning, SQLite store, stats, audio DSP, STT (whisper.cpp / cloud), LLM (Claude CLI / OpenAI-compatible), pipeline |
| `src-tauri` | Key listener (Windows LL hook / X11), mic (cpal), pill + main windows, tray, paste/typing (arboard + enigo), focused-field text (UI Automation / AT-SPI), IPC commands |
| `src` | Svelte 5 UI: home, history, dictionary, snippets, styles, settings, onboarding, pill |

## Development
```bash
cargo test --workspace                                   # ~170 Rust tests
cargo clippy --workspace --all-targets -- -D warnings
npm test && npm run check                                # UI tests + type check
npm run dev                                              # UI in a browser with a mock backend
```
Agent workflow (rules, recursive loop, learnings, handoff, skills): [CLAUDE.md](CLAUDE.md),
[docs/agentic](docs/agentic), [.claude/skills](.claude/skills).

## Manual checks on real hardware
These can't be verified in CI. Please try them on your machines:

1. **Hotkeys (Windows):** hold Ctrl+Win, speak, release: text appears and the Start menu does **not** open.
   Double-tap → hands-free; tap → stop. Esc cancels. Typing AltGr characters (e.g. `@` on a German layout) must not start recording.
2. **Hotkeys (Mint):** same with Ctrl+Super; Cinnamon's menu should not pop up on release (report if it does).
   Ctrl+Alt+T still opens a terminal without the pill flashing.
3. **Pill:** appears above the taskbar, transparent, waveform moves, and it never steals focus (text still lands in your app).
4. **Paste:** in a browser, Slack/Discord, VS Code, Word/LibreOffice, a terminal (uses Ctrl+Shift+V). Your clipboard content is back afterwards.
5. **Command mode:** select a paragraph, hold Ctrl+Alt, "make this shorter". With nothing selected: "what's 15% of 240".
6. **Latency:** History shows timings per dictation. Target: < 1 s for STT + paste; Claude adds its own round trip (falls back to the rules result after the timeout, default 6 s).
7. **Learning:** dictate a name, fix it in place, dictate again (or wait 20 s): it shows up in Dictionary as auto-learned.
8. **Launch at login, tray menu, `nixon --toggle`.**

## Not in v1
Meeting transcription, speaker diarization, wake words, team sharing, mobile keyboard.

Personal project, MIT licensed.
