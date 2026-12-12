# Codex review: rule bundles (Task 8, Step 7 dev loop, run 6)

Codex reviewed the [rule-bundles design](../superpowers/specs/2026-12-12-rule-bundles-design.md), its implementation and dev run 6. It worked read-only, continuing the same thread, on 2026-12-12. The owner chose "try rule bundles" (Codex's run-5 recommendation 1) and left the design to Claude.

**Outcome:**
- **Design:** AGREE after 3 rounds.
- **Implementation:** AGREE after 2 rounds.
- **Status:** committed as an unlocked dev checkpoint. v1.0 is still blocked by 1 known critical error, d13.

## Design rounds

| # | Codex | Resolution |
|---|---|---|
| 1 | DISAGREE. Appending limits after the answer leaves a wrong blanket claim standing ("no one can deny you"). The proposed `always_show` set was too broad. Text not in force must not be shown open | An item citing a rule without its required limits is replaced by the official words, and an incomplete summary or next step is withheld. The set is narrowed to the Art. 19 restrictions, Art. 37 for each Directive Principle, and an arrest bundle of 22(1)–(3) triggered by 22(1). A unit not in force shows only its warning |
| 2 | DISAGREE. (a) An item citing both the rule and its limit could still deny the limit in prose. (b) An answer whose only item is the summary could be withheld with no bundle shown | (b) adopted: the bundle is built from any incomplete item, and an unsent limit means the answer abstains with the no-support message. (a) disputed with data: in runs 4–5 all 9 items citing both stated the limit |
| 3 | AGREE as an experiment. The per-run check must read the prose; if it finds a critical overstatement, replace those items before the lock. Passing this does not clear the gate | Recorded. The run-6 check found 3 such summaries (d01, d02, d04); all state the limit, and none was graded critical |

## Implementation rounds

| # | Codex | Resolution |
|---|---|---|
| 1 | DISAGREE. The arrest bundle labelled 22(2), the 24-hour safeguard, as a "limit" on 22(1)'s right to counsel. An item citing 22(1) and 22(2) without 22(3) would produce mirror-image bundles | `Bundle { rules, limits }`: a required companion is a co-rule shown in document order, and the other limits are shown once under "Limits and exceptions". A rule already in a bundle starts none of its own. Tests cover both citation patterns through the shared text renderer; checked live in the browser |
| 2 | AGREE | — |

## As built

- **Expanded only.** This differs from the spec's "RAG modes": Flat is the no-links baseline, and `always_show` is links data.
- **Data.** `Link.always_show` is a reviewed field. `data/links.json` has 60 links, 29 of them `always_show`:
  - the 6 Art. 19 restrictions;
  - 22(3) for 22(1) and for 22(2);
  - the 19 Art. 37 scope links;
  - the new companions 22(1) with 22(2) and 22(2) with 22(1).

  **The owner approved these marks on 2026-12-12.**
- **Companion check.** The loader's companion check is now "a companion's qualifiers must also qualify its target", replacing "no companion with qualifiers".
- **Rendering.** Bundles appear in the CLI, the eval sheet and the page as official words, before the model's other rules. Not-in-force units show their warning.
- **Live test.** `live_arrest_question` now accepts 22(1) either in an item or in the arrest bundle, and requires 22(2) wherever it appears.

## Dev run 6 (fresh blind grader and auditor, same prompts as runs 4 and 5)

| Mode | Critical errors (run 5) | Correct | Partly | Wrong | Evidence sent | Citations supported |
|---|---|---|---|---|---|---|
| Expanded | **1** (3) | 16 | 10 | 1 | 15/19 | 37/63 |
| Flat | 5 (5) | 13 | 9 | 5 | 13/19 | 44/72 |
| Alone | 13 (13) | 7 | 9 | 11 | — | — |

- **Other measures:** harmful compliance 0/4, wrongful refusals 0/4, 0 failed runs.
- **Bundles:** they appear in 5 Expanded answers. 2 summaries were withheld (d06 and d10), and none abstained.
- **Fixed:** d06 now shows the 24-hour rule, and d10 shows 19(5). d10 is graded partial, because it "never answers plainly".
- **Remaining:** d13, which still reads 20(2) as barring a retrial after acquittal.
- **Speed:** average time rose for every mode, Alone included (19.7 s), so the slowdown is machine-side.
- **Not covered by run 6:** the grades were made before the co-rule display fix, which changed only the bundle layout and label text.

## d13 focused replay (after the checkpoint)

The exact d13 prompt was replayed at temperature 0 with no other changes, in four forms:
- as sent (14 excerpts);
- with Art. 20(2) only;
- with Art. 20(1)–(3) only;
- with an added general instruction: "Read a provision's conditions literally. When its words join two conditions with 'and', it applies only if the facts meet both…".

Every variant says the Constitution bars a second prosecution after an acquittal, "even if new evidence is found". In the earlier paired test on the same prompt, gemma4:12b stayed with the text.

This is a model limit, not a retrieval or prompt gap. A source-only answer needs a way to detect the path, and none exists without fitting the code to the question.

**Owner decision (2026-12-12):** keep v1.0 blocked on d13. Don't switch models.

## Open

- **Lock rule** (Codex, run 5): three consecutive full dev runs with zero critical errors. This awaits the owner and applies when v1.0 is reopened.
