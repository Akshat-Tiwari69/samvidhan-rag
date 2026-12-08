# Codex review: Task 7 (full audited Constitution corpus)

Codex reviewed the converter (`tools/extract_constitution.py`), `data/constitution.json`, `data/AUDIT.md`, `data/links.json`, `data/seed.json` and the related Rust changes. It worked read-only, continuing the same thread.

**Outcome: three rounds, then the owner decided.** Codex's round-3 verdict was DISAGREE on two points. The owner chose "fix both, then commit", and both were fixed (below). Owner decisions along the way:

- invalid or superseded text is handled by a reviewed status list, not by excluding it from evidence;
- the failing protest live test moves to a separate retrieval task, 7b, before Task 8.

## Round 1: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | Struck-down or superseded text was cited as operative. The warning notes sat only on Article headings: Arts. 368(4)/(5), 124A–C, 370. Sch. X para. 7's footnote was lost because its "*7." star is body-size | **Owner chose a reviewed status list:** `data/status.json` + `apply_status`. The converter now reads a leading body-size star as a marker, so para. 7 has the edition's note |
| 2 | p. 107 prints footnote "2." twice, so the Tamil Nadu 2010 "date to be notified" note was overwritten | `parse_footnotes` detects a repeated number. The first copy takes the missing number before it, and both cases are logged. Art. 168 now has the pending note |
| 3 | Missing links: 15(4)/(5)/(6)→15(2), 22(7)→22(4) | Added, plus 16(4A)/(4B)→16(2) ("Nothing in this article"). Test `this_article_qualifiers_pack_every_rule_they_lift` |
| 4 | The nested proviso under 22(4)(a) stays inline | **Disputed, then accepted by Codex:** it sits between (a) and "; or (b)", so a child unit would cut it from the sub-clause it limits. Test `nested_proviso_stays_with_its_sub_clause`, plus an audit case |
| 5 | The edition writes `243ZI`, but people type "243Z-I" | The resolver accepts either spelling of a final letter, never a shorter number. Test `hyphen_spellings_are_aliases` |
| – | Live tests could run against a stale index | `index::tests::live_index` checks the index's units against the current corpus |

## Round 2: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | Art. 168(1) is still sent as operative with "Tamil Nadu"; pending notes are never sent to the model | Status entry on 168(1) |
| 2 | The status list relied on the model obeying a note | **Proved live:** given 368(4)'s text and its warning, the model still stated it as current law. A wholly struck-down unit is now sent as its warning only, never its text. `NoteKind::Status`; `ShownExcerpt.status` is shown in bold on the page and in the closed source's label. Test `cited_struck_down_clause_carries_its_status` |
| 3 | `ask` and `serve` accepted an old index without the status notes | `source::load_corpus` + `Index::ensure_current` at both entry points. Test `index_without_current_status_notes_is_stale` |
| 4 | 16(4B) travelled without 16(4)/(4A), the reservations it counts | Links added. The new test found a resolver bug: "(4B)" resolved as a sub-clause. Fixed. Test `explicit_16_4b_brings_the_reservations_it_counts` |
| 5 | The `index --units data/seed.json` fallback fails against the full status list and links | Retired: `index` always builds the full corpus; `seed.json` stays as the golden fixture |

## Round 3: DISAGREE, then the owner decided

| # | Finding | Resolution (owner: "Fix both, then commit") |
|---|---|---|
| 1 | Partly valid text still reached the model: 168(1)'s "Tamil Nadu", 31C's struck-down words, the NJAC wording | Reviewed `text_in_force`, built mechanically from the edition's own notes (each bracketed span swapped once, checked), for 31C, 168(1), 124(2) (with its restored first proviso), 127(1), 128, 222(1), 224(1), 224(2), 224A and 231(2). The model gets "Text in force (reviewed): …". 217(1) has no clean swap, so it is sent as its notes only. A partial status no longer spreads to valid provisos. Test `superseded_wording_never_reaches_the_model` |
| 2 | Art. 370's replacement text could not be cited: it sits on the heading | The 370 warning quotes the C.O. 273 text word for word, so every Art. 370 source (p. 262) carries it. Test `explicit_art_370_packs_its_replacement_text` |

## State at commit

- `cargo test`: 116 passed, 11 ignored. Clippy and fmt are clean.
- Golden: 0 diffs. Index rebuilt: 2,294 units.
- Live: 10 of 11. `live_protest_question` still fails, as expected until Task 7b ("Can the government stop me from protesting?" ranks 19(1)(b) 302nd).
- Live checks:
  - Supreme Court appointments are answered from 124(2)'s in-force text;
  - 368(4)/(5) are called invalid;
  - two-House States leave out Tamil Nadu;
  - Art. 370 gives the C.O. 273 text.
