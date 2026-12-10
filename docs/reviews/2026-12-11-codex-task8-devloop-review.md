# Codex review: Task 8, Step 7 dev loop (tuning, model choice and release gate)

Codex reviewed the uncommitted dev-loop diff against `2b6a4d2`, the dev reports for runs 1–4, and a blind paired model test. It worked read-only, continuing the same thread, in three consultations on 2026-12-10 and 2026-12-11.

**Outcome: AGREE to commit as a dev-loop checkpoint, with the configuration unlocked until Step 8.**

## Dev runs (blind-graded, fresh graders each run)

| Run | Change | Critical errors, Expanded (Flat) | Correct, Expanded (Flat) | Required evidence sent, Expanded (Flat) |
|---|---|---|---|---|
| 1 | Harness as committed | 6 (6) | 15 (15) | 10/19 (10/19) |
| 2 | TOP_K 10, context 6144, budget 4950, topic restatement, "own words" line, RAG support rules | 5 (6) | 17 (17) | 13/19 (12/19) |
| 3 | Status and coverage rules, clipped long restatements | 7 (7) | 12 (15) | 13/19 (12/19) |
| 4 | Token estimate `chars/4` | 4 (5) | 14 (15) | 14/19 (13/19) |

The model-alone baseline went 11, 12, 13 and 14 critical errors across the runs with almost no change, so grader and run variation is real. Codex: three scores show the variation but don't establish a noise band.

## Consultation 1: model choice — DISAGREE with a full Gemma dev run

| # | Point | Resolution |
|---|---|---|
| 1 | Six non-blind failures can't pick a model; run a small paired blind test on pinned rankings, graded on the enforced shown text | Done: `live_paired_models`, 13 dev questions, one shuffled blind sheet |
| 2 | The errors mix missing evidence, distractors and misreading; qwen's d16 answer also invented Art. 124D | Accepted; diagnosed before any model change |
| 3 | Make latency a gate (provisional: warm p95 ≤ 30 s) | Recorded; Gemma's 19–59 s would fail it on this card |
| 4 | Change one variable at a time; check gold in the final packed prompt | The gold probe now reports packed gold |

Paired result (13 each): critical errors qwen 8, Gemma 4; correct 5 each; wrongful refusals qwen 1, Gemma 3; answer time qwen 5.6–11.7 s, Gemma 18.9–58.9 s (28% on the CPU). **The owner chose qwen.**

## Consultation 2: fine-tuning — AGREE: none in v1.0

Even with Modal for training, it can't fix gold that is never retrieved, and there is no reviewed training data. A later experiment would be a bf16 LoRA on the same 9B base, with 150–250 reviewed synthetic examples kept away from dev and held-out, compared blind as matched Q4 GGUFs in local Ollama under an owner-set spend cap. **The owner deferred fine-tuning until after v1.0.**

## Consultation 3: run 4 and the diff — AGREE

| # | Point | Resolution |
|---|---|---|
| 1 | `chars/4` is a reasonable packing heuristic; the real `prompt_eval_count` guard does the safety work. Six English prompts don't establish a worst case: below about 3.78 chars per token the 294-token margin is gone | Kept. The overrun path is unchanged (InputTooLong, drop the last group, fail closed); run 4 had 0 retries. Boundary checks with dense English and mixed script before the lock |
| 2 | Plan references to `chars/3` and `3196` are stale | Fixed in the plan and the `llm.rs` comment |
| 3 | `fixed_tokens` is shared; the probes and `with_chat_model` are test-only | No change |
| 4 | The gains are provisional: aggregate grades don't separate the estimator from other tuning or grader variation | Report the evidence gains together with citation support (Expanded about 52%) |
| 5 | Next: check whether Art. 37 reaches d04; diagnose Art. 17 separately; replay d06 and d13 with focused evidence; grade d10 consistently | Open |
| 6 | Release gate: keep zero known critical errors for every user-facing mode that ships (Flat too, if users can pick it). If errors persist, publish as an experimental checkpoint and say v1.0 is blocked. Freeze the gate and configuration before held-out | Owner decision, before Step 8 |

Remaining run-4 RAG critical errors: d13 (20(2) said to bar retrial after acquittal, both modes), d06 (24-hour rule omitted although 22(2) was sent; Flat misuses 22(6)), d04 (39A called a guaranteed right, both modes), d08 (Art. 17 ranks #86, both modes), d10 (Flat omits 19(5)).
