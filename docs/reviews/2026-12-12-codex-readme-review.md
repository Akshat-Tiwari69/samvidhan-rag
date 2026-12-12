# Codex review: README (Task 9, Step 1, 2026-12-12)

Codex worked read-only through direct `codex-companion` calls. The outcome was AGREE after 4 rounds. Every point it raised was a factual or wording fix, and all were accepted, so nothing went to the owner.

## Deviations from the plan

- **No held-out table:** v1.0 is blocked on d13 and the held-out set has not been run. The README shows the dev run 6 table instead, labelled as tuned-on and optimistic.
- **No demo GIF:** that is Step 2, still to do.

## Rounds

| # | Codex | Resolution |
|---|---|---|
| 1 | DISAGREE, 6 points: <br>(1) the README implied the server verifies accuracy, but it checks only that citations point to sent excerpts, and the audit supported 37/63; <br>(2) no "experimental", no advocate review before real users, no 112/15100 in the disclaimer, and "everything local" is only the default; <br>(3) the d06 and d13 examples dropped legal qualifications; <br>(4) wrong eval labels, a missing status column, bundles partly unblind the grader, and the grades predate the display fix; <br>(5) retrieval and routing were described loosely; <br>(6) setup gaps (start Ollama, when to reindex, the web-only language gate, Narrator pending) and the v1.1–v1.3 release map was missing | All adopted. The README was rewritten against the code and the run 6 report |
| 2 | DISAGREE, 4 points: <br>"cite the clauses they rest on" overstated; the limits check triggers on citations, not wording; the routing breakdown; "always shown" for the help directory; the reindex rule | All adopted |
| 3 | DISAGREE: the 4 routed questions are 3 rent and 1 domestic violence, not "rent, divorce, consumer" | Fixed |
| 4 | AGREE | — |
| 5 | Step 2 (demo GIF): the alt text and caption checked against the live run's page text. AGREE | — |

## Fresh-clone check (plan Step 3)

The repository was cloned into a temp folder and the README followed exactly:

| Step | Result |
|---|---|
| `cargo build --release` | 47 s |
| `index` | 24 s; 2,294 units including the 7 coverage notes |
| `ask` | arrest answer, with the 22(1)/(2) bundle and the 22(3) exception, in 26 s |
| `serve` | page 200; help lists 15100 and 112 |

The two `ollama pull` lines were not run, because both models were already installed. All local links in the README resolve.
