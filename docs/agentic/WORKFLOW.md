# Recursive intelligence workflow

Austin's standing instruction: keep iterating on the project end to end with minimal input from him,
without trading away quality. The loop:

1. **Reflect** – read HANDOFF, the latest CONCLUSIONS, CI status and failing tests. What is the
   biggest gap between the product spec (`docs/SPEC.md`) and what actually works?
2. **Conclude** – pick ONE action with a verifiable success criterion. Append it to
   `CONCLUSIONS.md` as `N. <conclusion> — criterion: <how we will know>`.
3. **Act** – tests first, then code. Parallelize independent work across subagents with disjoint
   file ownership (see "Parallel work" below).
4. **Verify** – run the criterion. Record the result next to the conclusion (✅ / ❌ + why).
5. The result is the input of the next Reflect.

**Every 10th conclusion (10, 20, 30...) is a cut pass** (Karpathy-style): read the whole codebase
and delete or replace dead code, bloated abstractions, unused settings, speculative generality,
duplicate helpers and stale docs. Success criterion: net-negative line count with all tests green.

## When to ask Austin
Only for decisions that change the goal or can't be undone (e.g. dropping a platform, adding a paid
service). Use a multiple-choice decision card with a recommended option, and keep working on the
recommended option while waiting. He may say "stop" (pause) and "go" (resume from HANDOFF).

## Parallel work
- Split by file ownership, never by "half a file". Shared contracts (types, IPC) are written by the
  orchestrator first; agents implement behind them.
- Each agent: tests first, runs `cargo test -p nixon-core` / `npm test` for its area, reports what
  it verified and what it could not.
- The orchestrator integrates, runs the full suite, opens the PR, merges when CI is green.

## Definition of done (the whole project)
- Every MAIN FEATURE in `docs/SPEC.md` is implemented or explicitly deferred with a reason.
- CI green on Windows and Linux, installers built as artifacts.
- README explains install, first run, and what needs a manual test.
- Final self-check: "Are you sure there's nothing else you can iterate on, and further improvements?"
