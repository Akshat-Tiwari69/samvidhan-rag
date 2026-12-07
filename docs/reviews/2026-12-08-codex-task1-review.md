# Codex review: Task 1 (probe, scaffold, pinned source)

Codex reviewed Task 1 read-only, continuing the plan-debate thread. **Outcome: AGREE after 2 rounds.** All findings were accepted; nothing was argued or escalated.

## Round 1: DISAGREE

| # | Finding | Kind | Resolution |
|---|---|---|---|
| 1 | The probe's `parses_c1` checked only that the JSON parsed, plus `status` and `declined_part`, so it would pass a bad status or missing keys | blocking | Added full C1 validation (`Test-C1`), a `complete` flag, and a final PASS/FAIL `checks` table. Re-ran the probe. |
| 2 | The embed-oversize correction appeared in the report but not in the re-runnable script, and no token count or HTTP status was recorded | blocking | Added a 20,000-char sample that must return HTTP 400 `input length exceeds the context length`. The script now records token counts and status codes. Plan Step 2.5 corrected. |
| 3 | The error table had no precedence for HTTP 200 with `prompt_eval_count > 3196`, which must map to `InputTooLong` before `Incomplete` | blocking | The table is now ordered, with the over-budget row first. 404 maps to `ModelMissing` only when the body names a missing model. |
| 4 | Wording overstated a few results ("deterministic", the 4.7× margin, boundary probes not marked schema-free) | note | Reworded. |
| 5 | The probe defaulted to `localhost`, which contradicts the new plan default | note | Default changed to `127.0.0.1`. |
| 6 | The PDF has 402 pages, not 403 | note | Exclusion is now `pp. 382-402`. |
| — | The other deviations (`127.0.0.1` default, routing entries moved to Task 3, reqwest without TLS) | accepted | No change. |

## Round 2: AGREE

Codex independently validated the saved response against C1. It also confirmed the 20,000-char HTTP 400 and the `InputTooLong` precedence. Raw evidence: [`docs/model-probe-results.json`](../model-probe-results.json).
