# Conclusions log

Numbered so every 10th can be a cut pass. Format: `N. conclusion — criterion — result`.

1. Repo is empty; put all OS-independent logic in a `nixon-core` crate with fixed contracts first so
   five agents can work in parallel without merge conflicts — criterion: `cargo test -p nixon-core`
   compiles with stubs — ✅ (34/35 pass; the failing one waits on `audio::is_silent`).
2. `claude -p` has a process start cost; spawn it at hotkey-DOWN and stream the transcript into
   stdin at key-up (`llm::Prepared`) — criterion: fake-CLI test proves stdin→result path and kill on
   timeout — ✅.
3. Rules-based cleanup always runs and is the fallback when the LLM is slow, missing, or "answers"
   the transcript — criterion: pipeline tests for LLM error / rules-only / guard rejection — ✅.
4. Fan out five agents (text, storage, audio/STT, OS shell, UI) in separate git worktrees with
   disjoint file ownership — criterion: each branch green on its own, merged tree green —
   ✅ 114 core + 38 shell Rust tests, 37 UI tests, clippy -D warnings, svelte-check clean.
5. Wire the shell's pending core stubs (whisper, model download, history edit, learned words)
   directly and delete the stub module — criterion: no `pending_core` left, tests green — ✅.
6. Windows `claude.cmd` can't be spawned by Rust `Command` — resolve `claude.exe` or run the npm
   package's cli.js through node — criterion: unit test of resolution table — ✅.
7. Biggest spec gaps after v0.1: nearby text and learning from edits (both need the focused
   field's text) plus unreviewed seams between five agents' code — run a field-text agent and a
   bug-review agent in parallel — criterion: AT-SPI read verified live under Xvfb; each bug fixed
   with a regression test — ✅ (9 bugs fixed: AltGr, Start menu, pill focus, double-tap, model reload...).
8. Fix the 8 review findings in files the review agent couldn't touch — criterion: regression tests
   where testable, all suites green, Windows cross-clippy clean — ✅ (download_model awaits,
   modifier-only chords confirm after 200 ms, terminal copy Ctrl+Shift+C, no stale PRIMARY,
   toggle-session tap stops, hotkeys suspended while rebinding, snippets before dictionary,
   kebab-case history categories).
9. Latency must be measurable on Austin's machines, and the README must tell him how to install
   and what to try by hand — persist STT/LLM/total timings per dictation (schema v3) and show them
   in History; write README with manual checks; build a .deb locally since CI is blocked —
   criterion: store round-trip test, `npm run check`, `tauri build` produces .deb/.AppImage — ✅.
10. **Cut pass.** Scripted scan for pub items with no production callers (Rust: references outside
    `mod tests`; TS: exports referenced nowhere else). Removed `Store::history_since`,
    `prune_history{,_before}` (no retention setting uses them), the shell's duplicate `local_day`
    (core has `stats::today_local_days`), TS `chordFromEvent` (test-only); moved a command that sat
    after the test module. Reviewed `cleanup/rules.rs` (1.1k code lines): kept, it is the only
    cleanup in local-only mode and when Claude times out; every stage is covered by tests —
    criterion: net-negative lines, all suites green — ✅ (−83 lines; 172 Rust + 34 UI tests).
11. Austin: the Linux CI build quit during onboarding and now won't open at all. Cause: whisper.cpp
    compiled with -march=native on an AVX-512 runner → SIGILL when the downloaded model loads,
    which also happens at every startup — set GGML_NATIVE=OFF for all builds, bump CI caches, add a
    crash marker so a model load that kills the process is skipped on the next launch — criterion:
    CMakeCache shows GGML_NATIVE=OFF, no ggml AVX-512 code in the binary, crash-marker unit test — ✅.
