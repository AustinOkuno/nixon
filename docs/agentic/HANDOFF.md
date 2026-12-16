# Handoff

_Updated by the orchestrator before it stops. The next orchestrator starts here._

## State (after conclusion 10)
- Every MAIN FEATURE in docs/SPEC.md is implemented: push-to-talk / hands-free / command mode,
  local Whisper + cloud STT, Claude CLI / Ollama / rules cleanup with guard, context + styles,
  nearby text (UIA / AT-SPI), dictionary + learning from edits, snippets, developer mode,
  whisper mode, history (with latency), stats, settings, privacy modes, onboarding.
- Tests: 172 Rust (122 core + 50 shell), 34 UI. Windows shell cross-clippy clean (mingw).
- A Linux .deb built from this tree is in the project files (`builds/`); runs on Mint 22+.
- Nothing has run on real Windows/Mint hardware or with a real Whisper model or a signed-in
  `claude` (none possible in the dev container).

## Blocked on Austin
- PR 1 can't get CI: GitHub Actions refused to start jobs for billing on the private repo.
  Austin chose "make the repo public" but repo-settings writes are blocked for the agent; he
  needs to flip visibility himself. Then re-run CI (`gh api -X POST
  repos/AustinOkuno/nixon/actions/runs/<id>/rerun`), fix any Windows-only compile issues
  (first real MSVC + whisper-rs build), merge PR 1.
- Feedback from the README "Manual checks" on his machines.

## Next ideas (only once there is hardware feedback)
1. Latency: if History shows Claude > ~1.5 s, consider a warm `claude` stream-json session or
   inserting the rules result first for very short utterances.
2. Cinnamon Super-key menu after Ctrl+Super (no mask key on Linux) — maybe default Linux chord
   to Ctrl+Alt+Space if it bites.
3. GPU whisper (`whisper-vulkan`) as an opt-in build for larger models.
4. Conclusion 20 is the next cut pass.
