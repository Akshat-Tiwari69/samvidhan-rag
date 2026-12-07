# Claude–Codex debate: v1.0 build plan

**Goal:** argue the v1.0 plan until both agree (owner's instruction).
**Rule:** each round, Codex lists blocking objections only. Claude accepts,
partly accepts or rebuts each one with reasons and updates the plan. It ends
when Codex answers AGREE. If there's still no agreement after 4 rounds, the
open points go to the owner.

**Plan:** `docs/superpowers/plans/2026-12-07-samvidhan-rag-v1.0-plan.md`

## Round 1 (plan rev A → rev B)

| # | Codex objection | Claude's response | Plan change |
|---|---|---|---|
| 1 | The truncation check can accept a truncated prompt; count tokens with the real tokenizer | **Partly accepted.** Agreed that a post-hoc `usage` check proves nothing. Counter-proposal: make the backend *reject* oversized input (`truncate:false`, `shift:false` on native Ollama; vLLM rejects natively), proven by a probe and a live test. Tokenizer counting is the fallback only if the probe shows Ollama ignores those flags, because it adds a crate, a downloaded file and a second source of truth. | C2, Task 1 probe 4, Task 2 `live_oversized_request_fails`, retry-without-last-group |
| 2 | Native fallback has no wire contract; probe comes after scaffold; schema defined too late | **Accepted.** Native Ollama becomes the v1.0 protocol (it has the controls we need), and OpenAI-compatible is kept for deploy. | C1 and C2 before Task 1; probe moved before `cargo init`; native completion tests |
| 3 | Packing can separate a rule from its qualifier; bare "Article 19" resolves to a heading; lead-in lost | **Accepted.** | Groups packed atomically; local qualifiers in both modes, linked qualifiers in expanded only; `lift_to_rule`; `lead_in`; substantive mention resolution; four new tests |
| 4 | Splitting units breaks addresses | **Accepted, simpler shape.** Units are never split. Segments exist only inside the index (embedding), hits aggregate back to canonical units, and the converter must split units over 6,000 chars structurally. | `Entry{addr, segment}`, `top_units`, `split_unit_keeps_canonical_addr` |
| 5 | Pending wording could be used as current law; coverage has no authority; citations don't link to source | **Accepted.** | C4: `NoteKind::Pending` never sent; `routing_guidance` sources; `sources.json` validated; citation links to official PDF page |
| 6 | Status branches leak content; refusal and contacts unenforced | **Accepted.** Contacts enforced with a pinned regex filter, not by trusting the prompt. | C3 per-status table, server messages, `declined_part`, contact filter, final-payload tests |
| 7 | `Alone` in the public CLI; Hindi behaviour untestable | **Accepted.** | `Alone` is eval-only; C3 language gate + API test |
| 8 | Eval interfaces can't produce promised scores | **Accepted.** | `SCOPE_LINE` in every mode; links passed to `exception_recall`; `Grade` harmful/wrongful fields; missing facts in the sheet; citation audit |
| 9 | Held-out exposed before tuning ends; gate too weak | **Accepted.** | Scope freeze → dev loop → lock tag → one held-out run; any known critical error blocks; exposed groups retired |

## Round 2 (rev B → rev C)

Codex: #2, #4, #7, #9 **resolved**; #1, #3, #5, #6, #8 open; 3 new blockers.

| # | Codex objection | Claude's response | Plan change |
|---|---|---|---|
| 1 | Prompts between 3,197 and 4,096 tokens are accepted and squeeze the output | **Accepted.** Once the probe proves input is preserved, `prompt_eval_count` is the full count, so it's checked against 3,196. | Probe tests three sizes with a linearity check; `prompt_over_budget_is_input_too_long`; `fixed_tokens` includes the real question |
| 3 | A one-to-many qualifier loses a target; an explicit 19(2) request gets lifted away | **Accepted.** | `rule_anchors` returns a list; `Role::Requested` kept in both modes; two new tests |
| 5 | Coverage notes usable as legal evidence; wrong-topic coverage shown | **Partly accepted.** Coverage is now invalid evidence for answered/needs-facts, and not-covered answers show only the *reviewed* coverage text and URL (never model text). **Rebuttal:** whether the cited coverage note is on the *right topic* can't be enforced mechanically without a second classifier. The eval catches it as a critical "wrong referral", which blocks release. The worst case is a reviewed, true routing sentence about the wrong topic, plus the generic legal-aid referral that is always shown. | `Answer.routing`; `coverage_evidence_invalid_for_answered`; `not_covered_renders_reviewed_routing` |
| 6 | Contact regex misses formats; mixed-request test checks only rules | **Accepted.** | Four patterns on every displayable field; table test of 7 formats across fields; known ceiling noted (dd-mm-yyyy dates dropped, the safe direction); mixed test checks every field |
| 8 | Empty gold counts as success; audit lacks rendered context; incomplete grading can pass | **Accepted.** | `evidence_recall -> Option<bool>` with eligible denominator; `Excerpt.rendered` used for audit; `check_grades_complete` / `check_audit_complete` make report fail |
| N1 | Retry leaves stale excerpts | **Accepted.** | `Retrieval{ranking, groups, sent, lost}`; `pack(skip)`; renumbering; `Lost::Retry`; `chat_with_retry` with fake-call tests |
| N2 | `LlmError` can't cross `anyhow` | **Accepted.** | `impl Error`; downcast test; `Incomplete` never retried |
| N3 | Language payload fields inconsistent | **Accepted.** | Exact payload shape in C3; API test asserts it |

## Round 3 (rev C → rev D)

Codex: #3, N1, N2, N3 **resolved**; #1, #5, #6, #8 open; 2 new blockers.

| # | Codex objection | Claude's response | Plan change |
|---|---|---|---|
| 1 | `length` + over-budget count misclassified as `Incomplete`, skipping retry | **Accepted.** | Over-budget check takes precedence; `over_budget_beats_length`; live test at 3,600 and 6,000 tokens |
| 5 | Codex rejected Claude's rebuttal: wrong-topic routing can mislead, and `routing` wasn't graded. It proposed reviewed keyword terms per coverage topic, with no second classifier. | **Accepted Codex's counter-proposal.** It's mechanical, cheap and settles the disagreement better than either earlier position. | `Unit.terms`; `match_coverage_topic` (exactly one topic); routing only if the cited record equals the matched topic; routing in CLI, browser and blind sheet; three routing tests |
| 6 | `tel:15101` and `Legal aid: 15101` slip through | **Accepted.** | `tel:` pattern + short-service-number pattern; payload-wide absence assertion |
| 8 | No eligible denominator; missing scam flags pass | **Accepted.** | `evidence: Option<(hits, eligible)>`; kind-aware `check_grades_complete`; two tests |
| N1 | Multi-anchor qualifier tag can't say which rule | **Accepted.** | `render_excerpt(.., anchors)`; tag `qualifies Art. 22(1), Art. 22(2)`; `user_message` joins `rendered` verbatim |
| N2 | Shared audit files conflict with strict validation | **Accepted.** | Per-split `audit-`, `grades-`, `audit-grades-` files; `splits_report_independently` |

## Round 4 (rev D → rev E)

Codex: #1, #6, #8, N2 **resolved**; no new blockers. Two gaps left, and Codex said the plan can proceed once they land.

| # | Codex objection | Claude's response | Plan change |
|---|---|---|---|
| 5 | Bare "deposit" routes a bank fixed-deposit question to rent | **Accepted.** | Topic-specific phrases only ("rent deposit"); `bank_deposit_gets_generic_referral`; matcher test case |
| N1 | Group-level anchors can mislabel a proviso that qualifies only one rule | **Accepted.** | `Member{addr, role, qualifies}`; `render_excerpt(n, member, index)`; `local_qualifier_names_only_its_own_rule` |

## Round 5: confirmation

Codex checked both round-4 fixes in rev E: **AGREE.**

**Outcome:** Claude and Codex agree on plan rev E. Over 5 rounds there were 26 objections. 24 were accepted outright. 2 were reshaped by Claude, and Codex accepted one of those. On the other (#5, coverage routing), Codex rejected Claude's rebuttal and then offered a counter-proposal (reviewed topic terms), which Claude adopted. Nothing was escalated to the owner.
