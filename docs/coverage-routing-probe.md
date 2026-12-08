# Coverage routing: word lists vs meaning (2026-12-08)

**Question:** can "which not-covered topic is this question about?" be answered without word lists, so that it also works in Hindi later?

**Method:**
- Built a fresh index from `data/seed.json` and `data/coverage.json` with `nomic-embed-text:v1.5`.
- Embedded 21 questions with `search_query: `: 14 that clearly belong to one of the 7 coverage topics, and 7 that are ambiguous or belong to none.
- For each question, recorded the best and second-best coverage topic by cosine similarity, and the margin between them.

| Expected | Best coverage topic | Score | Runner-up | Margin | Question |
|---|---|---|---|---|---|
| rent | rent | 0.687 | divorce | 0.153 | My landlord won't give back my deposit after I moved out |
| rent | rent | 0.572 | domestic-violence | 0.057 | The owner of my flat is forcing me to leave without notice |
| divorce | divorce | 0.637 | rent | 0.079 | How can I end my marriage? |
| divorce | divorce | 0.643 | domestic-violence | 0.079 | My wife wants to separate, who gets the children? |
| consumer | consumer | 0.583 | fir | 0.095 | The phone I bought stopped working in a week and the shop refuses to replace it |
| consumer | consumer | 0.555 | theft-cheating | 0.072 | An online seller sent me a fake product |
| theft-cheating | theft-cheating | 0.574 | domestic-violence | 0.039 | Someone stole my bike from outside my house |
| theft-cheating | theft-cheating | 0.525 | rent | 0.005 | A man took money from me promising a job and disappeared |
| fir | fir | 0.699 | consumer | 0.092 | The police refused to write down my complaint |
| fir | fir | 0.676 | theft-cheating | 0.077 | How do I report a crime at the police station? |
| senior-citizens | **divorce** | 0.518 | senior-citizens | 0.003 | My son has thrown me out and won't support me in my old age |
| senior-citizens | senior-citizens | 0.772 | divorce | 0.169 | Can elderly parents claim money from their children? |
| domestic-violence | domestic-violence | 0.524 | divorce | 0.038 | My husband beats me every day |
| domestic-violence | **divorce** | 0.512 | domestic-violence | 0.009 | My in-laws harass me for more money |
| two topics | divorce | 0.568 | domestic-violence | 0.003 | My husband beats me and I want a divorce |
| none | rent | 0.604 | theft-cheating | 0.041 | My bank kept my fixed deposit |
| none | consumer | 0.522 | senior-citizens | 0.006 | Can the government stop me from protesting? |
| none | fir | 0.546 | rent | 0.070 | The police arrested my son and won't say why |
| none | domestic-violence | 0.539 | divorce | 0.021 | my husband was arrested at work |
| none | fir | 0.545 | senior-citizens | 0.007 | it beats me why my pension stopped |
| none | divorce | 0.471 | theft-cheating | 0.009 | What is the capital of France? |

## Findings

- **Embedding similarity alone can't pick the topic.**
  - The top topic was wrong for 2 of the 14 clear questions.
  - Correct margins ranged from 0.003 to 0.169, and wrong or unrelated margins reached 0.070, so no margin threshold separates them.
- **The right topic was always among the top 2 coverage topics.** That makes the embedder good at shortlisting topics, not at choosing between them.
- The model reads the question and the shortlisted coverage notes, so it can choose between them. Qwen also reads Hindi.

## Decision (after Codex review)

Word lists (`terms`) are removed. Routing uses two signals that don't depend on any language, and **both** must agree:
1. **The model chooses.** Retrieval always shortlists the 3 best-scoring coverage notes as candidates. In a `not_covered` answer, the model cites exactly one coverage note, and only if it clearly matches. Every evidence number must be valid.
2. **The retrieval score confirms.**
   - The cited note must be the best-scoring coverage unit.
   - Its score must be at least `COVERAGE_MIN_SCORE` = **0.61** (for `nomic-embed-text:v1.5`).
   - On this sample, 6 of the 14 clear questions are **eligible by score**, all with the correct top topic. None of the 7 ambiguous or unrelated questions is. The probe measured retrieval scores only; whether Qwen cites those routes is measured in the eval.
   - The threshold applies only to `nomic-embed-text:v1.5`. Any other embedder never routes until it is calibrated.
   - All 3 shortlisted coverage notes must reach the model, so it can see the alternatives.

Otherwise the person gets the generic free legal aid referral, which is the safe default.

Follow-up:
- The eval scores routing on every question; any wrong route is a critical error.
- The threshold is re-checked on the dev eval.
- Hindi later needs a multilingual embedder, a fresh calibration and an end-to-end Hindi routing eval.
