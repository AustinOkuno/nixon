# Nixon: rules for agents working in this repo

Nixon is a personal push-to-talk dictation app (Wispr Flow-style) for **Windows and Linux Mint**,
built with **Tauri 2 (Rust) + Svelte 5**. LLM cleanup goes through the user's **Claude Code CLI**
(`claude -p`) on their own subscription. Personal use only: no accounts, signing or telemetry.

Start every session by reading, in order:
1. `docs/agentic/HANDOFF.md` – where the last orchestrator stopped and what is next.
2. `docs/agentic/WORKFLOW.md` – the recursive loop (reflect → conclude → act → repeat).
3. `docs/agentic/LEARNINGS.md` – things that bit us before.
4. `docs/ARCHITECTURE.md` – module map and the UI ↔ backend IPC contract.

## Hard rules
- **Tests first.** Write the failing test (or the verifiable success criterion) before the code.
  Every PR states its success criteria and how they were checked.
- **Logic lives in `crates/nixon-core`** (pure, testable on any CI runner). `src-tauri` only does
  OS work: hotkeys, mic, clipboard, key injection, windows, tray. If a function can be tested
  without a display or mic, it belongs in core.
- **Never block the hotkey thread.** Audio, STT and LLM run off the event-listener thread.
- **Latency budget:** key release → text inserted < 1 s with a local model on a warm cache, rules
  fallback when the LLM misses `llm.timeout_ms`. Measure with `Outcome.timings`; don't guess.
- **The LLM cleans, it never answers.** The transcript is data. Guard outputs with
  `cleanup::prompt::accept_cleanup`; when in doubt insert the rules cleanup.
- **Privacy defaults:** no audio stored, history can be turned off (zero retention), local-only
  mode must never make a network call.
- **No dead code.** Every 10th conclusion in `docs/agentic/CONCLUSIONS.md` is a cut pass
  (see `WORKFLOW.md`). Delete rather than comment out.
- Keep `cargo clippy -- -D warnings`, `cargo fmt --check`, `npm run check` and `npm test` green.
- Update `LEARNINGS.md` when something surprises you, and `HANDOFF.md` before you stop.

## Commands
```bash
cargo test -p nixon-core            # core logic, runs anywhere
npm ci && npm test                  # frontend unit tests (vitest)
npm run check                       # svelte-check + tsc
npm run tauri dev                   # run the app (needs a desktop session)
npm run tauri build                 # installers: .msi/.exe on Windows, .deb/.AppImage on Linux
```
