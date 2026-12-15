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
