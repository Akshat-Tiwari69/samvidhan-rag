# Codex review: Task 2 (model client, C2)

Codex reviewed `src/llm.rs` read-only, continuing the same thread. **Outcome: AGREE after 3 rounds.** All findings were accepted; nothing was argued or escalated.

## Round 1: DISAGREE

| # | Finding | Kind | Resolution |
|---|---|---|---|
| 1 | `done` was a required serde field, so a 200 body without it returned `Other` before the budget check. That broke the probe table's order: row 5 must run before row 6 | blocking | `done` made optional; a missing `done` counts as incomplete. Fixtures added. |
| 2 | `live_chat_json_parses_c1` checked only that the keys were present | blocking | Added a test-only `check_c1`: status enum, item shapes, element types, nullable `next_step`. A unit test proves it rejects each wrong shape. |
| 3 | The missing-model matcher accepted an empty name and trailing text | note | Now matches `model 'X' not found` exactly, with a non-empty name. |
| 4 | The plan said `from_env() -> Llm`, but the code returns `Result` | note | Plan updated to `Result<Llm, LlmError>`. |
| — | Deviations accepted without change: fallible `from_env`, the bearer token sent to chat only, the 2,200-char guard on embed input, timeouts mapped to `Unreachable`, no tokenizer fallback (the probe proved input is preserved) | accepted | No change. |

## Round 2: DISAGREE

| # | Finding | Kind | Resolution |
|---|---|---|---|
| 1 | Typed decoding still ran before the budget check: `message.content: null` failed to deserialize | blocking | **Root fix:** the body is parsed as a plain `serde_json::Value`, `prompt_eval_count` is checked first, and the completion fields are read with lenient accessors. No field's shape can skip the budget check. Fixtures cover null content both over and within budget. |
| 2 | `check_c1` treated a missing `next_step` as an explicit `null` | blocking | All six keys are now required to be present, with a fixture that removes `next_step`. |

## Round 3: AGREE

No blocking findings. Results: `cargo test llm` 18 passed; the 4 live tests passed against local Ollama; clippy `-D warnings` and `cargo fmt --check` clean.
