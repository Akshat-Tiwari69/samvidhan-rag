# Codex review: `serve` concurrency (2026-12-12)

Codex worked read-only, through direct `codex-companion` calls, because the Bash relay was unavailable. The outcome was AGREE after 2 rounds.

## Problem

When questions arrived at the same time, they queued inside Ollama, which answers one at a time on the 8 GB GPU in about 30 s each. The ones waiting hit the 120 s HTTP timeout. That timeout was reported as `Unreachable`, so the user saw "could not reach the model server. Is Ollama running?", which was false. The problem first appeared as parallel live tests failing in the Task 8 dev loop.

## Change

- **`llm.rs`**
  - A new `LlmError::TimedOut` covers timeouts. Its public message is "took too long to answer. It may be busy; please try again in a minute". Connection errors stay `Unreachable`.
  - `Llm::new` now takes the timeout as a parameter, set by `ANSWER_TIMEOUT` (120 s).
- **`web.rs`**
  - `AppState.ask_slot` is a tokio `Semaphore(1)`. The ask handler calls `try_acquire` after validation and the language gate.
  - A second ask that needs the model gets a 503 with `BUSY_MSG` at once. It is not queued.
  - The slot is released when the answer ends, or when the client disconnects.
- **`static/index.html`:** the general 503 heading no longer gives a wait time. The server's message is the only retry instruction.
- **Cargo:** only tokio's `sync` feature was added. `Cargo.lock` is unchanged.

## Rounds

| # | Codex | Resolution |
|---|---|---|
| 1 | DISAGREE. The page said "try again in a few minutes" above "try again in a minute". The busy test held the slot itself, so it would still pass if the handler released its own slot before `answer` | The page heading is reduced to "The assistant is not available right now." New test `handler_holds_its_slot_while_the_model_works`: the model server is a silent listener, the first ask takes and keeps the slot, the second gets 503, and aborting the first frees the slot. A mutation check confirmed it: releasing the slot early makes the test fail |
| 2 | AGREE | — |

## Checks

- **Tests:** 155 pass, and clippy is clean.
- **Live:** two questions sent at the same moment got 200 (34 s) and 503 busy (0 s), and the next question got 200.
- **Browser:** the page shows the busy message and keeps the question in the box.

## Known limits

- **Busy, not a queue:** a second user is turned away. A short bounded queue that shows a position can come later if traffic grows.
- **Concurrent live tests:** `cargo test -- --ignored` still needs `--test-threads=1`. Those tests call `answer` directly, outside `serve`, but they now report a timeout instead of an unreachable server.
