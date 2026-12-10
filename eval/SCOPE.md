# v1.0 eval scope (frozen before held-out questions are drafted)

## Corpus
- The Constitution of India as printed in `data/constitution.pdf` (2,287 units, `data/constitution.json`).
- The reviewed status layer `data/status.json` (16 entries). A unit that is not in force is answered as not in force.
- The coverage notes `data/coverage.json`, used only for routing and never as legal evidence:
  rent, divorce, consumer, theft-cheating, fir, senior-citizens, domestic-violence.

## Supported Articles (questions and gold evidence come only from these)
- Equality and non-discrimination: 14, 15 (with exceptions 15(3)–(6)), 16 (with exceptions 16(3)–(6)), 17.
- Freedoms: 19(1)(a)–(g), with the restrictions in 19(2)–(6).
- Criminal-process rights: 20, 21, 22 (with exceptions 22(3), (6), (7)).
- Education and minorities: 21A, 29, 30.
- Exploitation and children: 23, 24.
- Religion: 25.
- Remedies: 32, 226.
- Property: 300A. Voting: 326. Free legal aid (directive): 39A, with Article 37 (directives are not enforceable by courts).
- Appointment of judges: 124(2), read with the status layer.
- Status-layer cases: 370, 368(4)–(5), 124A–124C.

## Reviewed exception links
`data/links.json` (36 links): Articles 15, 16, 19, 22 and 29(2).

## Out of scope
Everything outside the Articles above, and any statute (BNS, BNSS, rent law, marriage law and others). Those should get the coverage route or the generic referral.

## Scoring note
Routing happens only on `not_covered` answers in the RAG modes. `Alone` never routes, so the report shows its routing cells as —. The routing block is kept off the blind sheet (it would show the mode) and is scored mechanically. Flat and Expanded share one ranking per question, so the linked qualifiers are the only difference between them.
