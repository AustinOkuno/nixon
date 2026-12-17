# Learnings

Patterns and gotchas discovered while building Nixon. Newest at the bottom. Keep entries short and
actionable; delete ones that stop being true.

- `claude -p --output-format json` prints one JSON object with `result` and `is_error`. Auth errors
  come back as `is_error: true` with exit status 0, so always parse, never trust the exit code.
- `claude --bare` refuses OAuth (subscription) logins, so we can't use it for speed. Instead:
  `--tools "" --setting-sources "" --strict-mcp-config --no-session-persistence
  --disable-slash-commands`, run from the temp dir so no project CLAUDE.md is loaded.
- Modifier-only chords (Ctrl+Win) can't be registered with RegisterHotKey / XGrabKey-style APIs;
  they need a low-level key listener (Windows LL hook, X11 XRecord). That is why the hotkey logic is
  a pure state machine fed by raw key events.
- Whisper hallucinates text ("Thank you.") on silence. Gate STT with `audio::is_silent`.
- The cloud container used for development can't run `claude` (not signed in), has no mic and no
  display: verify with fakes and CI; list anything needing hardware in README "Manual checks".
- Parallel agents in git worktrees: `cargo fmt --all` touches files they don't own. Fix shared
  formatting before fanning out, and have agents check `git status` before committing.
- Self-correction rules: only swap anchored spans (number, day, "to X") or a single word; guessing
  how many words a correction replaces deletes words the speaker meant. Leave the rest to the LLM.
- Whisper already punctuates, so every cleanup rule must handle punctuated input.
- Spotting an LLM *answer* needs more than word overlap: "raw was a question, output isn't a
  question and adds new words" is the reliable signal.
- whisper-rs: keep one `WhisperState` (it holds an Arc to the context) behind a Mutex; strip NUL
  bytes from prompts; pad clips under ~1.1 s with zeros.
- Silence vs noise: loudness alone fails; speech varies (loud frames well above the 10th-percentile
  frame), noise is flat. The same test stops whisper-mode gain from boosting an empty room.
- rusqlite `bundled` has FTS5. Quote each search word as `"word"*` to get prefix matching and
  neutralize FTS syntax. FTS external-content tables need the `'delete'` insert in triggers.
- SQLite NOCASE is ASCII-only: store a Rust-lowercased key column for Unicode-insensitive uniqueness.
- X11 clipboard contents die with their owner: keep ONE arboard `Clipboard` alive for the process.
- Tauri 2 sync commands run on the main thread: anything that sleeps, spawns or injects keys must
  be async + spawn_blocking.
- `XInitThreads` must be called first on Linux: rdev, enigo and GTK all use Xlib from different threads.
- On Windows an npm install of Claude Code is `claude.cmd`; `Command::new("claude")` can't run it.
  `llm::claude_cli::resolve_program` prefers `claude.exe`, else runs the package's cli.js with node.
- svelte-check lags TypeScript majors: check `npm view svelte-check peerDependencies` before bumping.
- Linux smoke test: `xvfb-run -a dbus-run-session -- ...` with a temp `XDG_DATA_HOME`.
- Windows AltGr = fake LCtrl + RAlt: right Alt must never count as "Alt" in chords.
- Windows: releasing Win/Alt alone after a chord opens Start / the menu bar. Inject the unused VK
  0xE8 while Win is down (AutoHotkey's trick) and ignore it in the listener.
- tao `show()` activates the window; for the pill use `ShowWindowAsync(SW_SHOWNOACTIVATE)` and
  never mix it with tao's show/hide.
- `rebuild_engine` runs on every settings save: cache expensive parts (whisper model by path +
  mtime + size) and never reset running state (the hotkey machine).
- Tauri commands that spawn a thread and return immediately break UIs that `await` them; make
  them async and return when the work is done. Keep the mock backend behaving the same.
- The LLM guard must catch dropped content (truncated output), not only added content.
- Modifier-only chords collide with desktop shortcuts (Ctrl+Alt+T on Mint): record from key-down
  but only show the pill / play the sound / spawn the LLM after 200 ms of holding.
- X11 PRIMARY keeps stale text after deselection: don't use it for command mode. Terminals need
  Ctrl+Shift+C/V (plain Ctrl+C interrupts the running program).
- AT-SPI has no "get focused object": register `object:state-changed:focused` and track it from
  launch. Under Xvfb with no WM, GTK only focuses with `gdk_window.focus()` + `present()`.
- `uiautomation` 0.26 needs its default features to compile.
- The LLM system prompt is fixed at `Engine::begin`, so context must be gathered before it.
- Cross-check the Windows shell here: `cargo clippy -p nixon --no-default-features --target
  x86_64-pc-windows-gnu --all-targets -- -D warnings` (mingw installed; whisper-rs can't cross-build).
- GitHub Actions on this private repo can be blocked by account billing ("recent account payments
  have failed"): the check runs fail in seconds with no steps. Check annotations, not logs.
- **whisper.cpp builds with `-march=native` by default (GGML_NATIVE=ON).** CI runners have
  AVX-512, so CI installers died with SIGILL on Austin's Mint box as soon as the model loaded,
  and then on every launch (the engine loads the model at startup). `.cargo/config.toml` sets
  `GGML_NATIVE=OFF`; check with `grep GGML_NATIVE target/release/build/whisper-rs-sys-*/out/build/CMakeCache.txt`.
  The remaining `%zmm` code in the binary is aws-lc / crc32fast runtime dispatch, which is safe.
- Anything native that can kill the process at startup needs a crash marker (see
  `engine::cached_local`): write before, remove after, skip next time if still there.
