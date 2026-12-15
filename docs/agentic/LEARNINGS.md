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
