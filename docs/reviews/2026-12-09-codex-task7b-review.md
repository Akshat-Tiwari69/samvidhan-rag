# Codex review: Task 7b (query restatement for retrieval)

Codex reviewed the retrieval change in `src/retrieve.rs`, plus the fixture updates in `src/answer.rs`. It worked read-only, continuing the same thread.

**Outcome: AGREE after 2 rounds.**

## Why interleave, not a max-score merge

Ranks of the target units on the full index (substantive units only). "Orig" is the question alone, "max" is a max-score merge, and "interleave" is the chosen rule:

| question | target | orig | max | interleave |
|---|---|---|---|---|
| "Can the government stop me from protesting?" | 19(1)(b) / 19(3) | 255 / 23 | 1 / 2 | 2 / 4 |
| "The police arrested my son and won't tell us why…" | 22(1) / 22(2) | 1 / 3 | 41 / 49 | 1 / 5 |
| "Can the government take my land?" | 300A | 9 | 3 | 6 |
| "Can I say what I want about the government online?" | 19(1)(a) / 19(2) | 861 / 167 | 6 / 5 | 12 / 10 |

The restatement's cosines run higher than the question's, so a max-score merge buries the question's own best hits. Interleaving keeps the top of both lists. Art. 21A, Art. 20(2) and Art. 17 stay 1st under all three rules.

## Round 1: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | One batch embeds the question and the restatement, so a rejected restatement aborted the whole answer | `embed_queries` retries with the question alone and drops the restatement; a failure of the question alone is still an error. Test `rejected_restatement_falls_back_to_the_question_alone` (original ranking and packed 22(1)) |
| 2 | The plan still said "merge by best score" | The Task 7b step and the `Retrieval` contract now specify interleaving, first-hit dedup and original-order coverage |

Accepted without change:
- `restate`, with its 400-character cap; the restatement is used only as an embedding query;
- `resolve_mentions` reading only the user's words;
- coverage routing on the original question's order and scores.

## Round 2: AGREE

## State at commit

- `cargo test`: 118 passed, 11 ignored. Clippy and fmt are clean.
- Live: 11 of 11, re-run on the final code. `live_protest_question` now passes: 19(1)(b) with 19(3) in Expanded, 19(1)(b) in Flat, and the arrest question's 22(1) in both modes.
- Known limits, left to the Task 8 dev eval:
  - the online-speech question ranks 19(1)(a)/19(2) 12th/10th;
  - each question takes 0.5–1 s longer (one extra chat call).
