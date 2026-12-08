# Codex review: Task 3 (units, seed, links, coverage, index)

Codex reviewed Task 3 read-only, continuing the same thread. **Outcome: AGREE after 3 rounds.**
- One finding was partly argued: date detection for the criminal routes. It was settled with the minimal data-only fix Codex proposed.
- The routing URLs were placeholders during the review. That was agreed, because scripted access to India Code is blocked here; the owner supplies the verified URLs before commit.

## Round 1: DISAGREE

| # | Finding | Kind | Resolution |
|---|---|---|---|
| 1 | Broad coverage terms routed unrelated questions with a single match, so C3's ambiguity check couldn't catch them: "my husband was arrested at work" → divorce, "it beats me why…" → domestic violence, "my gas supplier kept my security deposit" → rent | blocking | Removed broad terms (husband, wife, security deposit, police station, in-laws, beats me, refund, …) and used issue-specific phrases. Negative tests added; the two-topic fixture now names two real disputes. |
| 2 | Wrong routes: the divorce record named the Special Marriage Act but linked to the Hindu Marriage Act; the BNS route ignored pre-1 July 2024 events | blocking | Divorce moved to the neutral `ic_home` route. The criminal routes were first given text naming the old laws; finished in round 2. |
| 3 | The Art. 22 pending note was cut short | blocking | Now the full footnote from PDF p. 43, verbatim, still `pending` and kept out of embeddings. |
| 4 | Header cap 180 + 21 overhead + a 2,000-char chunk = 2,201, one over the client's 2,200 cap | blocking | `MAX_HEADER_CHARS` derived as 2200 − 2000 − 21 = 179, with a test at the exact boundary. |
| 5 | `cosine` silently scored vectors of different sizes, and `load` didn't check stored sizes | blocking | `load` rejects missing or mixed-size vectors. `top_units` returns `Result` and errors on a query-size mismatch (plan updated). `cosine` returns 0 on mismatch. |
| — | A ranked heading unit can't support an answer | note | Added to plan Task 4: map heading hits to their substantive children, or drop them. |

## Round 2: DISAGREE

| # | Finding | Kind | Resolution |
|---|---|---|---|
| 1 | The theft and FIR texts said either the old or the new law may apply, but still linked only to the BNS/BNSS. Claude argued that date detection is v1.2 scope (design spec line 55) | blocking | Codex agreed date detection is out of scope and proposed a data-only fix, which was accepted. Both now use the neutral `ic_home` route, with text saying the applicable law depends on timing and pointing to free legal aid. The unused BNS/BNSS sources were removed. |

## Round 3: AGREE

No blocking findings. Results: `cargo test` 39 passed; clippy `-D warnings` and fmt clean; `cargo run --release -- index` built 30 units into 30 segments.

## After AGREE: verified URLs

The placeholders were replaced with pages verified in a browser on `indiacode.gov.in`, each confirmed as the central Act by its "Administered Ministry" line:
- Consumer Protection Act 2019
- Senior Citizens Act 2007
- Domestic Violence Act 2005
- the home page

India Code has no single state-Acts page, so rent routes to the home page with "open States Laws and pick your state". Codex confirmed this change: AGREE.

## Coverage routing redesign: AGREE after 3 rounds

The owner asked for routing that doesn't depend on specific words, because Hindi comes later. Claude measured meaning-based matching ([coverage-routing-probe.md](../coverage-routing-probe.md)), removed the `terms` word lists, and proposed letting the model choose the topic.

| Round | Codex finding | Resolution |
|---|---|---|
| 1 | A single valid citation doesn't prove the topic matches; the probe found rent ranked first for "My bank kept my fixed deposit" | A second, language-independent gate: the cited record must be the best-scoring coverage unit, with a score of at least 0.61. The prompt tells the model to cite none when no note clearly matches. |
| 1 | The routing metric ignored questions that should get no route | Every question is scored right / wrong / missed. Any wrong route is a critical error and blocks release. |
| 1 | A valid route plus an invalid number was ambiguous | One invalid evidence number means no route, with a test. |
| 2 | A route was still possible after the budget dropped a competing coverage note | All 3 shortlisted coverage notes must be in the final sent list, with a test. |
| 2 | The 0.61 threshold was a constant despite a configurable `EMBED_MODEL` | `coverage_min_score(embed_model)` returns `Some(0.61)` only for nomic v1.5; any other embedder never routes, with a test. |
| 3 | AGREE. Note: write "shortlists" instead of "sends" | Done. |

The code change in Task 3 was the removal of `terms` and `match_coverage_topic`, plus `deny_unknown_fields` on the data types. The gate itself is built in Tasks 4–5, per the updated plan.
