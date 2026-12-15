---
name: nixon-testing
description: Use when adding or changing Nixon behaviour, to decide where a test goes and how to verify things that need hardware (mic, display, Claude CLI) on a headless box.
---

- Text behaviour (cleanup rules, dictionary, snippets, dev mode, learning): table-driven unit tests
  in the module, `(input, expected)` pairs taken from real dictation phrasing.
- LLM: never call the real CLI in tests. Use a fake `claude` shell script (see
  `llm::claude_cli::tests`) or a fake `Llm` impl (see `pipeline::tests`).
- STT: fake `Transcriber`. Audio DSP: synthesize sine/noise/silence clips in-test.
- Storage: `Store::open_in_memory()`.
- Shell (`src-tauri`): keep OS calls thin; unit-test the pure parts (key name mapping, clipboard
  restore ordering via a fake trait). Build on CI for both OSes.
- UI: vitest for pure TS helpers (formatting, hotkey capture parsing); `npm run check` for types.
- Anything that needs real hardware goes into README "Manual checks" with exact steps.
