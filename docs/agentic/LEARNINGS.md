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
- Self-correction markers by strength: "no wait", "or rather", "scratch that" may rewrite
  generically; "actually", "sorry", "I mean" only replace a same-kind phrase (number, day, "to X").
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
