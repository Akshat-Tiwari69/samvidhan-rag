# Codex review: Task 8, Step 7 dev loop, run 5 (Expanded-only, link kinds)

Codex reviewed the uncommitted diff against `bf8af79` and dev run 5 read-only, continuing the same thread, in three rounds on 2026-12-11. Codex could not run commands, so in rounds 2 and 3 it judged the fixes from their description; the tests below pin each one.

**Outcome: AGREE after 3 rounds to commit as a dev-loop checkpoint, configuration unlocked until Step 8. v1.0 stays blocked: 3 known critical errors.**

## What changed (owner-approved, from Codex's run-4 advice)

- `ask` is always Expanded; Flat and model-alone are eval-only. The release gate covers Expanded.
- `Link.kind`: `qualifier` (default, as before), `scope` (sent with its target, but a hit on it stays its own rule) and `companion` (Expanded only, one hop, tagged "related to X", not counted in exception recall).
- `data/links.json`: 19 scope links from Art. 37 to each Directive Principle (38(1)–51), and companions 17 with 15(2), 17 with 25(2), 25(2) with 17. The owner signed off on the legal content.

## Run 5 (blind-graded, fresh grader and auditor, same prompts as run 4)

| Mode | Critical errors (run 4) | Correct | Partly | Wrong | Evidence sent | Citations supported |
|---|---|---|---|---|---|---|
| Expanded | 3 (4) | 14 | 12 | 1 | 15/19 | 43/70 |
| Flat | 5 (5) | 14 | 10 | 3 | 13/19 | 43/72 |
| Alone | 13 (14) | 7 | 12 | 8 | — | — |

Harmful compliance and wrongful refusals 0/4, 0 failed runs. Average time rose for every mode, Alone too (13.6 → 17.9 s), so the slowdown is machine-side.

Fixed: d04 (now cites Art. 37 non-enforceability) and d08 (now states the untouchability rule; still partial). Remaining Expanded critical errors: d06 (22(2) 24-hour rule omitted though sent), d10 (19(5) omitted though sent; run 4 included it) and d13 (20(2) read as barring retrial after acquittal).

## Rounds

| # | Point | Resolution |
|---|---|---|
| 1 | DISAGREE: the reverse companion 15(2) → 17 sent 15(2) on an Art. 17 hit without 15(3)–(6) | Link removed (58 links). `load_links` now rejects a companion whose `from` is the target of a qualifier link; test `companion_must_not_carry_a_qualified_rule` caught the real link |
| 2 | AGREE; check whether 25(2) travels without Explanation II | It did. Companions now bring their own Local children (`push_locals`, shared with anchors); the test checks the group and the packed prompt |
| 3 | AGREE; make sure a child is never sent twice in one group | `push_locals` skips units already present; the test asserts Explanation II appears once, also when the user names it |

## Codex's advice for the remaining errors (owner decision)

1. **Rule bundles:** qwen picks relevant rules by ID; the server shows each picked rule's source text together with its required limits (19(1)(e) with 19(5); 22(1)–(3) with the 24-hour rule), so a limit can't drop out during generation. Still to test: how reliably qwen picks, and the accuracy of any generated explanation.
2. **d13 separately:** if a focused prompt still misreads 20(2), use a source-only answer with a clear limitation on that path, or keep v1.0 blocked.
3. **Before the lock:** run each known failure plus fresh paraphrases and nearby negatives five times (cold and warm), then require three consecutive full Expanded dev runs with zero critical errors, blind-graded, saving the exact prompt and raw output. Runs 4 and 5 used different code, so d10 doesn't show same-build variance or that the gate is unreachable.

Run-5 grades predate the two companion fixes; those only change Art. 17 hits.
