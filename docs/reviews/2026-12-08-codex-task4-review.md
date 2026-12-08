# Codex review: Task 4 (grouped, exception-aware retrieval)

Codex reviewed `src/retrieve.rs` read-only, continuing the same thread. **Outcome: AGREE after 3 rounds.** Every finding was accepted.

## Deviations from the plan text, put to Codex

| # | Deviation | Verdict |
|---|---|---|
| 1 | `build_group` takes a list of requested clauses, so hits with the same anchors merge | accepted (later split into `requested` + `retrieved`) |
| 2 | New `candidate_groups`: the pure part of `retrieve`, for testing | accepted |
| 3 | A qualifier the search itself found travels in Flat too (role `Linked`) | sound, but had a hole (round 1 #3) |
| 4 | Heading and lead-in hits are dropped, not mapped to children | accepted |
| 5 | `lead_in` is empty unless an ancestor has lead-in text | accepted |
| 6 | `TOP_K` caps distinct search groups | accepted; "skip, not merge" on mention groups was wrong (round 1 #3) |
| 7 | Coverage notes never form search groups; the 3 best are always appended | accepted |
| 8 | A member already sent is not re-sent | partly wrong (round 1 #1, #2) |

## Round 1: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | De-duplication by address could leave 22(3) tagged as qualifying only 22(1) when a later group adds 22(2) | `pack` widens the sent block's tag to the union (same number) and counts the extra tokens against the later group |
| 2 | The retry could backfill a group the first packing left out, making the prompt bigger; `lost` could name a sent unit | A skipped group ends packing; `lost` is filtered against the final sent list. Regression test with the 100/50/75 shape |
| 3 | In Flat, a search-found qualifier was dropped when the user had named its rule | `build_group` takes `requested` and `retrieved` separately; search hits merge into mention groups. Same member order in both modes |
| 4 | The mention regex took one suffix letter: "243ZT" → 243Z, "21Apple" → 21A | Captures the whole ID, then looks it up |
| 5 | The pending-note test rendered a unit with no notes | Fixture with pending, amendment and other notes |
| — | The coverage test didn't check that all 3 candidates reach `sent` | Added |

## Round 2: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | Hyphenated IDs (`243Z-I`) still resolved to `243Z` | The regex keeps hyphens; exact lookup, no prefix fallback. Plan Task 7 now says IDs keep the PDF's spelling |
| 2 | A unit sent in the first prompt and removed by the retry could be reported as `Budget` | `lost` is one entry per unit, and `Retry` wins |

## Round 3: AGREE

No blockers. Open item carried to Task 7: the converter and `resolve_mentions` must agree on ID spelling.

Results: 21 retrieve tests pass (59 total), clippy `-D warnings` clean. Live check (nomic-embed-text, seed corpus) for "Can the government stop me from protesting?": both modes send 19(1)(b) and 19(3) in one group with the lead-in "All citizens shall have the right—". Flat also sends 19(3), because the search found it directly. Arts. 22(1)–(3) rank above Art. 19 for this question, so the answer step has to choose the right rule.
