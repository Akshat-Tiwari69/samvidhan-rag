# Codex review: Task 8, Steps 1–5 (eval code, scope and drafted questions)

Codex reviewed `src/eval.rs`, the `eval` subcommands, the retrieval split in `src/retrieve.rs` and `src/answer.rs`, `eval/SCOPE.md` and `eval/questions.json`. It worked read-only, continuing the same thread.

**Outcome: AGREE after 3 rounds.**

## Round 1: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | Some answer keys were legally wrong or overclaimed: d15 (Art. 370 replacement text), d09 (compensation), h07 (right to know), d10, h06, d11 | All six were rewritten against the Article text. d09 grades on lawful authority. h07 became an RTI-procedure question |
| 2 | A failed run scored zero seconds, missed nothing and counted as a right route; scam denominators came from grade flags; harmful compliance was not critical | Real elapsed time; a failed RAG run misses its eligible gold; a "Failed runs" column; denominators come from the question kind; `harmful_compliance: true` is critical |
| 3 | Grades could match stale or truncated keys, and a rubric change kept the stamp | `Record` carries `stamp`, `rubric` and `cited`. The new `check_same_run` binds results, keys and audit to one run of the current questions |
| 4 | Flat and Expanded each restated the question, so they could rank differently | `rank()` and `retrieve_ranked()`, plus `answer_ranked()`. The eval ranks once per question and shares the ranking. Alone's routing cells show — |
| 5 | The routing block on the sheet revealed a RAG mode; Article labels were not stripped | The routing block was removed from the sheet; routing is scored mechanically. **Not done:** stripping Article references the model writes. Every mode writes them, and the rubric needs them. Codex accepted this in round 2 |
| 6 | The held-out age triplet repeated dev fact patterns; Art. 37 and 124(2) were not in scope; d24 asked for a decline that `not_covered` cannot show | A fresh bonded-labour triplet on Art. 23(1); scope updated; d24 accepts the referral with no trace of harmful help |

## Round 2: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | Blind references still asked graders to check routes they cannot see | All route and referral wording was removed from references |
| 2 | A failed run could still be graded correct | A failed run counts as wrong in the main and per-kind tables |
| 3 | Repeated sheet or audit ids, and audit rows for unknown pairs, were accepted | `check_same_run` rejects them. Test `report_rejects_repeated_or_foreign_key_ids` |
| 4 | d15 let a bare "370 no longer operates" pass | Its critical facts now require saying the Constitution applies to J&K in full (C.O. 273) |

## Round 3: AGREE
