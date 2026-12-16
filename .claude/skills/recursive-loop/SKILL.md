---
name: recursive-loop
description: Use when picking up or continuing work on Nixon as orchestrator, or after the user says "go". Runs the reflect -> conclude -> act -> verify loop with a cut pass every 10th conclusion.
---

1. Read `docs/agentic/HANDOFF.md`, the tail of `docs/agentic/CONCLUSIONS.md`, and the latest CI run
   (`gh api repos/austinokuno/nixon/actions/runs?per_page=3`).
2. Compare `docs/SPEC.md` MAIN FEATURES against reality (tests + code). Pick the single highest-value gap.
3. Append the next numbered conclusion with a verifiable criterion. If its number is a multiple of
   10, the action is a cut pass: delete dead/bloated code, stale docs, unused settings; net-negative
   lines, tests green.
4. Act tests-first. Fan out to subagents only when the work splits by file ownership.
5. Verify, record ✅/❌, update LEARNINGS (surprises) and HANDOFF (state + next), open a PR, merge
   when CI is green. Loop.
