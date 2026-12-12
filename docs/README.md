# samvidhan-rag docs

| Doc | What it is | Status |
|---|---|---|
| [Design](superpowers/specs/2026-12-07-samvidhan-rag-design.md) | What we're building and why: users, scope, staged releases v1.0–v1.3, roadmap, answer contract, data model, retrieval, eval | rev 4, approved 2026-12-07 |
| [v1.0 build plan](superpowers/plans/2026-12-07-samvidhan-rag-v1.0-plan.md) | Task-by-task plan for v1.0 (Constitution skeleton), built with Codex | rev E, agreed by Claude and Codex 2026-12-07 |
| [Design reviews](reviews/2026-12-07-codex-design-reviews.md) | Codex's two earlier reviews and what was accepted or rejected | closed |
| [Plan debate](reviews/2026-12-07-codex-plan-debate.md) | Round-by-round Claude–Codex argument over the v1.0 plan | closed: AGREE after 5 rounds |
| [Model probe](model-probe.md) | Task 1: what Ollama and the models actually do (limits, errors, speed), with [raw results](model-probe-results.json) | all 10 checks pass, 2026-12-08 |
| [Task 1 review](reviews/2026-12-08-codex-task1-review.md) | Codex's review of Task 1 and the fixes | closed: AGREE after 2 rounds |
| [Task 2 review](reviews/2026-12-08-codex-task2-review.md) | Codex's review of the model client and the fixes | closed: AGREE after 3 rounds |
| [Coverage routing probe](coverage-routing-probe.md) | Why topic routing uses the model plus a retrieval-score check instead of word lists (Hindi-ready) | decided 2026-12-08 |
| [Task 3 review](reviews/2026-12-08-codex-task3-review.md) | Codex's review of the units, coverage map and index, and the fixes | closed: AGREE after 3 rounds |
| [Task 4 review](reviews/2026-12-08-codex-task4-review.md) | Codex's review of grouped, exception-aware retrieval and packing, and the fixes | closed: AGREE after 3 rounds |
| [Task 5 review](reviews/2026-12-08-codex-task5-review.md) | Codex's review of structured answers and C3 enforcement, plus live results | closed: AGREE after 4 rounds; all live tests pass |
| [Task 6 review](reviews/2026-12-08-codex-task6-review.md) | Codex's review of the web UI, help directory and `serve`, plus live browser checks | code: no blockers after 3 rounds; 200% zoom passed (owner); Narrator pending |
| [Task 7 review](reviews/2026-12-08-codex-task7-review.md) | Codex's review of the full audited corpus, the reviewed "not in force" status layer and the new links | owner decided after 3 rounds: fix both last points, then commit |
| [Task 7b review](reviews/2026-12-09-codex-task7b-review.md) | Codex's review of the query-restatement search (interleaved with the question's own ranking) | AGREE after 2 rounds |
| [Task 8 review](reviews/2026-12-10-codex-task8-review.md) | Codex's review of the eval code, frozen scope and drafted questions | AGREE after 3 rounds |
| [Task 8 dev-loop review](reviews/2026-12-11-codex-task8-devloop-review.md) | Codex's review of the dev tuning, the model comparison and the release gate | AGREE |
| [Task 8 dev run 5 review](reviews/2026-12-11-codex-task8-devloop-run5-review.md) | Codex's review of Expanded-only `ask`, scope and companion links, and dev run 5 | AGREE after 3 rounds; v1.0 blocked (3 critical) |
| [Rule bundles review](reviews/2026-12-12-codex-rule-bundles-review.md) | Codex's review of the rule-bundles design, its implementation and dev run 6 | design AGREE after 3 rounds, code after 2; v1.0 blocked on d13 (owner, 2026-12-12) |
| [`serve` concurrency review](reviews/2026-12-12-codex-serve-concurrency-review.md) | Codex's review of one-question-at-a-time `serve` and the separate timeout error | AGREE after 2 rounds |
| [README review](reviews/2026-12-12-codex-readme-review.md) | Codex's review of the project README against the code and dev run 6, plus the fresh-clone check | AGREE after 4 rounds |

## Release map

1. **v1.0:** Constitution skeleton: exception-aware answers in the browser, plus the eval (this plan)
2. **v1.1:** Consumer Protection Act, Legal Services Authorities Act, government how-to guides (PAN, Aadhaar update, consumer complaint)
3. **v1.2:** BNS + BNSS criminal workflow (arrest, FIR, bail), with date and status checks
4. **v1.3:** Senior Citizens Act (one state first)
5. Then: deploy on Modal L4 → judgments → document upload → Hindi and voice

Each release after v1.0 gets its own plan in `superpowers/plans/`, following the design's recipe for adding a source.
