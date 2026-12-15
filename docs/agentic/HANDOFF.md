# Handoff

_Updated by the orchestrator before it stops. The next orchestrator starts here._

## State
- All modules implemented and merged (see CONCLUSIONS 1-6). Rust: 114 core + 38 shell tests;
  UI: 37 vitest tests. Nothing has run on real Windows/Mint hardware yet; CI builds installers.

## Next (in priority order)
1. Get CI green on windows-latest (first real Windows compile of src-tauri and whisper-rs).
2. Latency: measure `Outcome.timings` on real hardware; consider a warm `claude` process
   (stream-json) if spawn-at-keydown is not enough.
3. Correction learning beyond the History editor (read the focused field after insertion via
   UI Automation on Windows / AT-SPI on Linux).
4. Conclusion 10 is a cut pass.
