# Codex design reviews (2026-12-07)

These are the two earlier Codex reviews, with Claude's decisions. They are
summaries; the full reviews are in the session transcript.

## Review 1: Constitution-only plan (rev 1 → rev 2)

| # | Codex finding | Decision |
|---|---|---|
| 1 | PDF conversion can silently corrupt text (contents section, cross-page Articles, footnotes) | **Accepted.** Pinned source + SHA-256, a time-boxed extractor, four audit cases, a fallback converter, committed audited JSON |
| 2 | First useful answer comes 5 tasks too late | **Accepted.** Walking skeleton on a hand-checked seed set |
| 3 | Stripping `<think>` after the fact is the wrong fix | **Accepted.** Probe thinking control at the source; incomplete output fails |
| 4 | VRAM and context unmeasured | **Accepted.** 4K context, prompt budget, cold/warm probe, 4B fallback |
| 5 | Citation normalization can open the wrong passage | **Accepted.** The model cites excerpt numbers, which the server maps to exact passages |
| 6 | Eval can pass wrong answers; baseline unfair; tuning on reported set | **Accepted.** References, blind grading, held-out split, identical settings |
| 7 | Embedding limit applies to the assembled input | **Accepted.** 2,000-char units, length test, vector validation |
| 8 | `MIN_SCORE` turns similarity into a scope decision | **Accepted.** No cutoff unless the dev eval shows it helps |
| 9 | README overclaims; fresh-clone path broken | **Accepted.** Narrower pitch, fresh-clone check, interview prep |
| — | Structured status field | **Rejected then.** Kept the "Not covered:" prefix (reversed in review 2, once answers became multi-part) |
| — | Embedding model digest | **Rejected.** Overkill for v1; re-run `index` on change |

## Review 2: legal assistant design (rev 3 → rev 4)

| # | Codex finding | Decision |
|---|---|---|
| 1 | Six laws in one v1 is too big | **Accepted.** Staged releases v1.0–v1.3 |
| 2 | "Points in your favour" invites advice and cherry-picking; legal-practice claim overstated | **Accepted.** "Rules and exceptions that may matter" with conditions; advocate review before real users |
| 3 | "Current text only" can apply the wrong law (BNS/BNSS savings, state rules) | **Accepted.** Commencement metadata; `needs_facts` with date and state fields (v1.2/v1.3) |
| 4 | Following every reference swamps context and misses general exceptions | **Accepted.** Clause addresses, reviewed link map, one-hop expansion, flat vs expanded comparison |
| 5 | Data model too Constitution-shaped | **Accepted.** Law-scoped addresses, parents, kinds, page spans |
| 6 | Explainers and helplines need their own trust model | **Accepted.** Guidance vs law; verified help directory in the UI |
| 7 | Five mandatory sections reward filler | **Accepted.** Schema JSON, per-item evidence validation, fail closed |
| 8 | "Already happened" is the wrong scam boundary | **Accepted.** The boundary is the assistance requested; paired prompts |
| 9 | 60 questions can't show broad reliability | **Accepted.** Per-release evals, grouped splits, critical-error blocks |
| 10 | Roadmap tests capability before access | **Partly accepted.** Accessibility in v1; deploy with presets. The owner kept Hindi last |
| 11 | Earlier runtime risks still apply; vLLM won't serve embeddings | **Accepted.** Separate chat and embedding settings |
| 12 | Pitch gets weaker as promise grows | **Accepted.** "Retrieves the rule and its exceptions" |
| — | Advocate review and supervised pilot before any release | **Narrowed.** Required before real users, not for local and recruiter demos |
