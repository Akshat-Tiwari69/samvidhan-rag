# Constitution corpus audit

`data/constitution.json` is produced from `data/constitution.pdf` (source `coi` in `sources.json`, sha256 `de49fa4d…62fa2d`, edition as on 1 May 2026) by:

```
python -P -E tools/extract_constitution.py data/constitution.pdf data/constitution.json
```

The output is deterministic. There are no manual corrections to the corpus: whatever the converter cannot resolve, it prints in its log (115 lines), and the log is summarised below. Whether a provision is still in force is a separate, hand-reviewed layer (`data/status.json`, below).

## Tool choice: PyMuPDF instead of `pdf-extract`

The plan said to try `pdf-extract` first. It was not tried, and this is a deviation from the plan:

- `pdf-extract` is a new crate, so it needs a download, and downloads need the owner's OK.
- It returns plain text. The edition marks amendments with footnote markers that are only recognisable by font size (5–6.5 pt against 9–10 pt body text), and it shows clause depth by x position. Plain text loses both.
- PyMuPDF (`fitz`, bindings 2.1) was already installed and gives each span's text, size, font and position.

The converter is a one-off Python script, as the plan's fallback allows ("a layout-aware one-off script"). It is not part of the Rust build.

## Output

| | count |
|---|---|
| units | 2,287 |
| Articles (top-level `coi/artN` units, plus the Preamble) | 505 |
| Schedules | 12 (`coi/sch1` … `coi/sch12`) |
| kinds | operative 1,122 · table_row 692 · heading 273 · proviso 163 · explanation 37 |
| notes | amendment 885 · other 41 · pending 7 |
| longest unit | 4,335 chars (`coi/sch6/para4`), under `MAX_UNIT_CHARS` (6,000) |

**How the converter reads the edition:**

- **Pages:** pp. 32–381 only (see `exclusions` in `sources.json`). Running page heads (y < 58) and page numbers are dropped.
- **Footnotes:** a page's footnote area starts at the first small-print line below a blank gap. Footnote markers are small spans in body text. Each bracket that opens at a marker gives the covered text its note; the note's subject says what the bracket covered ("Clause (4)", "Article 21A", a quoted phrase, "The heading of Part XXI").
- **Note kinds:** a note is `pending` when the edition says "shall stand …" or "to be notified". Pending notes move to the top-level Article, prefixed with the clause ("Cl. (4): …").
- **Articles:** split at clauses and provisos/explanations. Enumerated sub-clauses stay in their clause's text, except in `coi/art19/cl1`, which is split on purpose, and in any unit that would exceed `MAX_UNIT_CHARS` (Art. 366, Art. 371F, Sch. VI para. 3B are split automatically).
- **Schedules:** one `heading` unit per Schedule, a heading per sub-list (`coi/sch1/states`, `coi/sch1/uts`, `coi/sch7/list1`…`list3`), and a `table_row` per entry, paragraph or Form:
  - entries: `coi/sch7/list1/e2A` = "Sch. VII, List I, entry 2A"; `coi/sch9/e1`; `coi/sch4/e1`;
  - paragraphs (Schedules II, V, VI, X): `coi/sch6/para20` = "Sch. VI, para. 20";
  - Forms (Schedule III): `coi/sch3/form3A` = "Sch. III, Form III-A";
  - Schedule I splits each entry into its name (the title) and its territories (the text); Schedule IV likewise into the State and its number of seats; the Fourth Schedule's opening words and its total are their own units (`coi/sch4/intro`, `coi/sch4/total`).

## Seed corrections (`data/seed.json`)

The hand-made seed had five differences from the edition. The corpus is right in each case, so the seed was changed to match. `full_corpus_shape` now requires every seed unit to equal its corpus unit exactly.

| Unit | Seed had | Edition has |
|---|---|---|
| `coi/art19/cl2` notes | the substitution note without "for cl. (2)" | the note's own words, "… s. 3, for cl. (2) (with retrospective effect)" |
| `coi/art22` notes | one pending note, for cl. (4) | five: cl. (4), and four "shall stand" notes on cl. (7) sub-clauses |
| `coi/art22` pages | [42, 43] | [42, 44]: clauses (5)–(7) are on p. 44 |
| `coi/art31` notes | the omission of Art. 31 only | also: 'Sub-heading "Right to Property" omitted …' (same Act, s. 5) |
| `coi/art51A` notes | "Part IVA (article 51A, clauses (a) to (j)) ins. by …" | "Part IVA and article 51A ins. by …", the wording the converter uses for any bracket that covers a heading and its Article (as in 300A) |

The test `answer::tests::cited_clause_shows_article_pending_note` now expects Art. 22's five pending notes instead of one.

## The plan's five audit cases

1. **Cross-page clause (Art. 22):** `coi/art22` spans pp. 42–44. `coi/art22/cl4` runs from p. 43 to p. 44 as one unit with no page-break debris. ✔
2. **Nested proviso:** `coi/art229/cl1/proviso1` is a child of clause (1), not of the Article, and carries its own note (the omission of "in which the High Court has its principal seat"). ✔

   A proviso nested one level deeper, under a sub-clause, stays in its clause's text. The proviso to Art. 22(4)(a) ("Provided that nothing in this sub-clause …") sits between (a) and "; or (b)" in `coi/art22/cl4`. Sub-clauses are not units (outside the reviewed `coi/art19/cl1` split), so a separate unit would cut the proviso off from the sub-clause it limits and break the "or" between (a) and (b). Inline, it is always sent with the rule. The same holds for the 24 other units with an indented proviso. Test: `nested_proviso_stays_with_its_sub_clause`. ✔
3. **Omission note (Art. 31):** the text is "[Compulsory acquisition of property.]—Omitted.", with the two notes above. ✔
4. **Pending wording:** Art. 22's five notes are `pending`. They are not in the embedded text (`segments` drops pending notes) but are shown with any cited Art. 22 clause. Across the whole corpus there are 7 pending notes, among them the Tamil Nadu Legislative Council Act, 2010 note on Art. 168(1) (see "Misnumbered footnote" below). ✔
5. **Table (Seventh Schedule):** the three Lists have 98 / 59 / 52 entries:
   - List I: entries 1–97, plus 2A, 92A and 92B, without the omitted 33, 92 and 92C;
   - List II: entries 1–66, without the omitted 11, 19, 20, 29, 36, 52 and 55;
   - List III: entries 1–47, plus 11A, 17A, 17B, 20A and 33A.
   
   Each omission's note is on the next entry, e.g. "Entry 92 omitted by …" on `coi/sch7/list1/e92A`. ✔

## Provisions not in force (`data/status.json`)

The edition still prints some text that is not law. Its notes say so, but a note sits on the unit its bracket or marker touches, often an Article heading, so citing a clause showed the text without the warning. `data/status.json` is a short hand-reviewed list, kept apart from the converter's output, reviewed against the edition's own notes on 2026-12-08 and 2026-12-09:

- **Wholly not in force** (the warning also goes on every descendant):
  - Arts. 124A–124C: inserted by the Ninety-ninth Amendment, struck down on 16-10-2015;
  - Art. 368(4) and (5) (Minerva Mills);
  - Art. 370: inoperative from 6-8-2019. Its warning quotes, word for word, the substituted text from C.O. 273 (the edition's note on Art. 370, p. 262), so every Art. 370 source carries the text that applies;
  - Art. 371D(5) (P. Sambamurthy);
  - Sch. X para. 7 (Kihoto Hollohon). The converter now reads its body-size "*" before "7." as a footnote marker, so the unit also has the edition's own note.
- **Partly not in force:** the warning is on the listed clause only, because its provisos are valid. Each has a reviewed `text_in_force`:
  - Art. 31C: without the words the edition prints in italics (struck down in Kesavananda Bharati), and with "the principles specified in clause (b) or clause (c) of article 39" for the Forty-second Amendment's "Part IV" (Minerva Mills);
  - Art. 168(1): without "Tamil Nadu", which awaits commencement of the Tamil Nadu Legislative Council Act, 2010.
- **Not in force as printed:** the NJAC wording of the struck-down Ninety-ninth Amendment, in Arts. 124(2), 127(1), 128, 217(1), 222(1), 224(1), 224(2), 224A and 231(2).
  - The `text_in_force` swaps the span inside each NJAC bracket for the earlier wording that the clause's own note quotes. Each swap is checked to match exactly once.
  - Art. 124(2) also gets back its first proviso ("the Chief Justice of India shall always be consulted"), and Art. 231(2) its sub-clause (a), both quoted in their notes.
  - Art. 217(1) has no `text_in_force`: the edition prints the old wording's tail after the bracket, so a swap would duplicate it. It is sent as its notes, which hold the earlier wording.

`text_in_force` is allowed only on a single unit that is not wholly struck down. Every listed address must exist, and no unit may get two status notes; `apply_status` fails otherwise. The notes have their own kinds (`status`, `in_force`):

- **The model:**
  - A wholly struck-down unit is sent as its label and warning only, never its text. In a live run, given the text and the warning, the model still stated Art. 368(4) as current law.
  - A partly valid unit is sent as "Text in force (reviewed): …", or, with none, as its notes only. The printed wording never reaches the model as a rule.
- **The page:** the warning is in bold above the official text and in the closed source's label ("Art. 368(4) — Not in force"). The reviewed wording in force is listed with the notes. The CLI marks the citation the same way ("PDF p. 260; Not in force").
- **Stale data:** `ask` and `serve` refuse an index whose units differ from the current corpus with its status notes, with a rebuild message.

Tests: `status_notes_reach_every_descendant`, `status_rejects_bad_entries`, `superseded_wording_never_reaches_the_model`, `explicit_art_370_packs_its_replacement_text`, `cited_struck_down_clause_carries_its_status`, `index_without_current_status_notes_is_stale`.

Live checks:
- "How are Supreme Court judges appointed?" is answered from Art. 124(2)'s in-force text (consultation of judges), not the NJAC.
- "Can Parliament's constitutional amendments be challenged in court?" calls 368(4) and (5) invalid.
- "Which States have two Houses of Legislature?" leaves out Tamil Nadu.
- "What does Article 370 say now?" gives the C.O. 273 text.

## Checks

- **Pages, every unit:** for each of 1,835 units with at least 40 letters, the first 40 letters must appear on its first page and the last 40 on its last page. 5 misses, all of them checked by hand and fine:
  - `coi/art123/cl2`, `coi/art233/cl1`, `coi/art358/cl2`, `coi/art393`: the 40 letters straddle a page break.
  - `coi/sch3/form3A`: the unit starts at its title, at the foot of p. 300.
- **Whole text, single-page units:** each of 1,793 single-page units must appear contiguously on its page. 12 misses, all expected:
  - Art. 159 and nine Third Schedule Forms: the printed "solemnly affirm" line sits mid-oath (see below);
  - Art. 214 and Art. 393, where the PDF's text layer stores a line out of reading order (the converter reads lines top to bottom).
  - **Oath wording:** the edition prints "solemnly affirm" on its own line under "swear in the name of God". Both the Articles (60, 69, 159) and the Third Schedule Forms render it inline as "swear in the name of God/solemnly affirm".
- **Spot check, 10 random units** (`random.seed(2026)`): each was compared by hand with the PDF text, label, page and notes. All 10 match:
  - `coi/art95/cl1`, `coi/art239AA/cl8`, `coi/art324/cl6`, `coi/art332/cl3B`, `coi/art80/cl5`;
  - `coi/sch9/e273`, `coi/sch9/e84`, `coi/sch9/e276`, `coi/sch9/e136`, `coi/sch1/states/e5`.
- **Article numbering:** every number from 1 to 395 is present except 238 (see below). Letter suffixes run without gaps; 243ZI is printed "243 ZI." in the edition and is read correctly. The edition writes 243ZI without a hyphen but 371-I with one; addresses keep its spelling, and the resolver accepts either spelling of a final letter ("Art. 243Z-I", "Art. 371I"), never a shorter number (test: `hyphen_spellings_are_aliases`).
- **Golden:** the seed's 23 units equal their corpus units (`full_corpus_shape`).

## Known gaps in the edition (kept, not guessed)

- **Art. 238:** absent. The edition prints Part VII as omitted with no Art. 238 heading.
- **Markers with no footnote text on their page:** 30 markers, on these pages:
  - Articles: pp. 178, 179 (×2), 208, 209, 210 (×2), 212, 213;
  - Schedules: pp. 309, 310, 313, 314 (×4), 337, 340, 344, 345, 349, 350, 352, 353 (×3), 369, 370, 373, 374.

  These spans get no note. Rendering p. 178 confirms that it has no footnote. Taking a note from another page could attach the wrong amendment.
- **Brackets that never close:** 27 brackets, each closed at the end of its Article or Schedule entry and logged:
  - Articles: pp. 68, 107, 108, 118, 135, 150, 195, 241, 262;
  - Schedules: 15 in Schedule IV, whose printed brackets do not balance, and one each in Sch. I (Union territories, entry 6) and Sch. III (Forms III and VII).
- **Misnumbered footnote:** p. 107 prints footnote "2." twice and no "1.". The first "2." (the Tamil Nadu Legislative Council Act, 2010, date to be notified) is read as footnote 1, which the page's "1[" marker uses; the converter logs it. Any other repeated number is logged; this is the only one in the edition. Art. 168(1) thus carries the pending note on "Tamil Nadu".
- **Second Schedule heading:** it is not in the PDF's text layer on p. 294. The converter starts the Second Schedule at its "[Articles 59(3), …]" line.
- **Title line:** "THE CONSTITUTION OF INDIA" on p. 32 is not a unit.
- **Omission rows:** rows of stars ("* * * *", "87* * * *"), when they mark a removed entry or clause with no printed text, are not units. Their note goes to the next unit.
- **Brackets around a heading only** (e.g. the heading of Part XXI, "Saving of Certain Laws"): noted on the next unit, with the heading named as the subject.
- **Page ranges:** cover the unit's own text, from the page of its label to the page of its last line.
