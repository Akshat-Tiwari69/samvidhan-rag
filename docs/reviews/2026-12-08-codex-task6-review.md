# Codex review: Task 6 (web UI, help directory, `serve`)

Codex reviewed `src/web.rs`, `static/index.html`, `data/help.json` and the related changes to `answer.rs`, `llm.rs` and `main.rs`. It worked read-only, continuing the same thread.

**Outcome: no code blockers after 3 rounds.** Every finding was accepted and fixed. Codex's last verdict is still DISAGREE, but only because two acceptance checks remain that only the owner can do (see the end of this log). Under the process, the owner decides.

## Live checks before review (browser, qwen3.5:9b)

These all behaved as planned:
- **Direct question (Art. 21):** answered, with expandable sources.
- **Protest question:** answered, citing Art. 19(1)(b) and 19(3).
- **Rent question:** routed to the coverage note as not covered, with an "Official source" link.
- **Scam request:** refused.
- **Mixed request (arrest + hide evidence):** `DECLINED_PART_MSG`, with the summary hidden.
- **Hindi question:** `LANGUAGE_MSG`, with no model call.
- **Empty question:** 400.
- **Model down (dead `LLM_BASE_URL`):** 503.
- **Keyboard only:** the whole flow works.
- **Width:** no horizontal scroll at 375 px or 320 px with all sources open.
- **Contrast:** every pair is at least 5.9:1.

Fixes made during the live checks:
1. **Referral said twice.** The Hindi answer read "…contact free legal aid below. See free legal aid below." The page now skips the referral when the message already ends with it. The referral is also a link to the help list.
2. **Keyboard focus lost.** Disabling the focused Ask button dropped focus to `<body>`. Focus now returns to the button after the answer.
3. **Unkind model-down message.** The 503 page now leads with "The assistant is not available right now. Please try again in a few minutes." The technical message is shown below it as "Details".

Codex accepted these decisions:
- model output reaches the page only through text nodes;
- `<details>`/`<summary>` for the evidence controls;
- a visually hidden "(opens in a new tab)";
- no CSP header for this loopback-only release.

## Round 1: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | `LlmError::Other` can carry the upstream response body, and the API and the "Details" line showed it: unreviewed text (possibly contacts) reaching the user | `public_message` returns fixed text for `Other`; the raw error goes to stderr. Test `public_message_hides_upstream_body` |
| 2 | `/api/ask` read raw bytes, so a `text/plain` cross-site POST (no CORS preflight) could spend the local model | Requires `application/json`, else 415 with `{"error"}`. Test `api_wrong_media_type_is_415` uses the dead port-9 model, so reaching the model would show as 503 |
| 3 | Rust's parser accepts `"+1"` but the page's `/^\d+$/` doesn't, so an accepted citation lost its source control | `evidence_n` accepts digits only. Test `evidence_n_is_digits_only` |
| 4 | Hard-coded Latin ranges blocked fullwidth English | Ranges widened (fully replaced in round 2) |
| 5 | 200% zoom and Narrator not yet checked | 200% approximated with CSS zoom (round 2 says that doesn't count); both left to the owner |

## Round 2: DISAGREE

| # | Finding | Resolution |
|---|---|---|
| 1 | `ModelMissing` takes the model name from the upstream 404 body, which also reached the user | `public_message` is an exhaustive match with no catch-all; `ModelMissing` gives a fixed message. The test covers it |
| 2 | `str::trim` strips U+0085 but JavaScript's `trim` doesn't, so `"\u{85}1"` passed `enforce` and lost its source on the page | `evidence_n` trims ASCII whitespace only. What the server accepts is now a strict subset of what the page accepts |
| 3 | U+1DF00 (Latin Extended-G) was still blocked | `[\p{Alphabetic}--\p{Latin}]` via the existing `regex` crate; no new dependency |

## Round 3: no code blockers

Codex confirmed all three fixes. These remain:

- [x] **Owner:** no horizontal scroll at real 200% browser zoom (Ctrl +), with sources open. Passed 2026-12-08.
- [ ] **Owner:** Windows Narrator reads a completed answer and can operate a source control.
