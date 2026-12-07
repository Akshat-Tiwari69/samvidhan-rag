# samvidhan-rag: Design (rev 4: legal information assistant, staged)

Date: 2026-12-07
Status: rev 4, approved by owner 2026-12-07 (roadmap: Hindi last). Revised
after a second Codex review.

## Intent

A free legal information assistant for people in India who can't afford a
lawyer: older people, people who can't read well, anyone who doesn't know the
law. Someone describes their problem in plain words and gets back:
- what the law says, with clickable official sources;
- the rules and exceptions that may matter to their situation, with the
  conditions attached;
- a verified next step;
- where to get free help.

It is also a portfolio project for recruiters, and the owner's first Rust
project. Learning Rust is part of the point.

**Pitch:** *A Rust legal information assistant that retrieves the rule **and
its exceptions**, with clickable official sources.*

## What it is and isn't

- **It's a legal information assistant.** It explains the law
  conditionally ("if X, then this rule applies; it depends on Y") and is
  honest about what it doesn't know.
- **It doesn't act as a lawyer.** It doesn't decide case strategy, whether
  to file, or individual deadline calculations; those go to human help.
  Before real users (not recruiters) are invited, an Indian advocate reviews
  the scope, the prompts and sample outputs. Unauthorised-practice questions
  for this kind of product need that review, not an assumption.
- **"Rules and exceptions that may matter"** is what the owner described as
  finding loopholes like a real lawyer. It surfaces provisos, exceptions,
  procedural safeguards, limitation periods and general defences. Each one
  comes with its conditions, the facts it depends on, and any contrary
  provision. It is never presented as a winning argument.
- **The no-scams rule, defined by what's being asked, not by timing.** It
  explains legal elements, rights, procedure and safeguards, how to preserve
  records truthfully, and how to get a lawyer, to anyone, including someone
  accused of fraud. It refuses to help plan deception, fabricate evidence,
  conceal wrongdoing or obstruct proceedings. For mixed requests it answers
  the lawful part and declines the rest.

## Staged delivery (v1 is built in four releases)

Each release ships on its own, with its own eval rows, and grows the corpus
only after the previous release works.

| Release | Scope | Why this order |
|---|---|---|
| **v1.0 Skeleton** | Constitution only (rev 2 plan): one cited answer, one exception, one abstention, working in the browser | Proves the pipeline end to end on the corpus we've already researched |
| **v1.1 Consumer, legal aid and government how-tos** | Consumer Protection Act 2019 + Legal Services Authorities Act 1987, plus **how-to guides for a few government services** (see below) | Bounded, very common needs for the target users. "You may qualify for a free lawyer" and "here's how to get your PAN card" are high-value and low-risk |
| **v1.2 Criminal workflow** | BNS + BNSS together, for a narrow workflow (arrest, FIR, bail basics) | The hardest legal regime: savings rules, and the IPC/CrPC still governs events and cases from before 1 July 2024. Needs the date and status checks below |
| **v1.3 Senior citizens** | Maintenance and Welfare of Parents and Senior Citizens Act 2007, for one verified state first | Procedure depends on state rules |

Law-school problems stay in the test suite throughout. They are not a
separate student mode.

### Government how-to guides (owner: "I want to make a PAN card, what do I need, what should I do")

These are practical procedures, not law. Someone asks how to get something
done, and the answer is a checklist:
- **documents needed;**
- **steps in order,** online and offline;
- **fees** if any;
- **the official portal link;**
- **"last checked" date,** plus "procedures change, confirm on the
  portal".

The answer is built only from allowlisted official pages, each reviewed and
dated. Procedures change (e.g. PAN application changes in 2026), so stale
pages are re-reviewed before each release.

- **v1.1 starts with a small set** chosen for the target users. Proposed:
  apply for a PAN card, update Aadhaar details, and file a consumer
  complaint. Pension life certificate is a candidate for older users. Each
  added service is a reviewed page set, not open web search.
- **Official sites only:** it never links to agents, middlemen or
  look-alike sites. It warns that fake "PAN/Aadhaar service" sites and
  callers are a common scam, especially targeting older people.
- **It never asks for or handles anyone's Aadhaar/PAN numbers or
  documents.** It tells people what to do; it doesn't do it for them.

## Growing toward "everything" (owner's long-term ambition)

The owner wants it eventually to know "literally everything". That is the
direction, not v1. Two mechanisms make it grow honestly:

1. **Coverage map.** A maintained list (`data/coverage.json`) of what's
   covered (laws, services, workflows) and of common topics that aren't,
   each with the law or authority that governs it (e.g. rent → the state's
   rent control law). An uncovered question gets: what governs it, that it
   isn't covered yet, and the free legal aid referral. Coverage questions are
   part of every release's eval.
2. **A repeatable recipe for adding a source**, the same every time:
   pin the source → convert (time-boxed) → audit → add to the coverage map
   → index → write that source's eval questions → ship with its eval rows.
   One law or one service per release, each measured.

## Roadmap after v1 (owner's order)

1. **Deploy** a bigger model on a Modal L4 behind vLLM. The public demo
   offers preset example questions and a traffic cap, and raw questions are
   kept out of logs.
2. **Judgments** (case law). Exception: if a v1 workflow can't be answered
   correctly without a key judgment, that judgment is added (or the workflow
   held) before release.
3. **Document upload,** after a privacy review.
4. **Hindi and voice,** last (owner's choice; Codex had suggested earlier).
   Reviewed Hindi text and read-aloud first. Voice input only after testing
   how transcription handles dates, negation and section numbers.

## Answer contract

- The model returns **structured JSON** (Ollama and vLLM both support
  schema-constrained output):
  - `status`: `answered` | `not_covered` | `refused` | `needs_facts`;
  - `summary`: a short plain-language answer;
  - `rules`: a list of points, each with text, conditions, and the evidence
    excerpt numbers that support it;
  - `missing_facts`;
  - `next_step`: optional, and only if supported by a source.
- **The server validates every item.** Any item with missing or unknown
  evidence numbers is dropped. If the summary loses its support, the answer
  becomes "not covered" plus a referral. If the output is cut off, it
  **fails closed** (never shows a partial answer).
- **Free help comes from a maintained directory in the UI,** not from the
  model. Each entry records purpose, jurisdiction, source URL and review
  date. It covers NALSA legal aid (**15100**), kept distinct from emergency
  (**112**), plus cyber-fraud and consumer helplines, each verified. Urgent
  help shows instantly, before the model finishes.
- **Facts that change the law.** For workflows where the date, the stage of
  the case or the state matters (v1.2, v1.3), the UI has optional fields.
  If a material fact is missing, the status is `needs_facts`, the answer
  says which fact matters, and it offers a referral. The assistant stays
  single-turn.

## Data model

- **Stable addresses, scoped by law:** e.g. `bns/s318/ss4`,
  `bnss/sched1/row:...`, `coi/art21A`. Every unit has a parent ID, a type
  (`operative` | `proviso` | `explanation` | `illustration` | `exception` |
  `table_row` | `note`), the exact page span or anchor, and its source ID.
- **A rule is kept together with its own qualifications** (provisos and
  explanations stay with the rule they qualify).
- **Provision-level commencement and savings metadata,** where material,
  recorded with the notification it comes from and a review date.
- **Sources:** each has its URL, SHA-256, edition date, coverage and audit
  log. Statutes are **law**; government explainer pages are **guidance**
  (allowlisted, dated, labelled). Guidance never decides rights,
  eligibility or duties, and if it conflicts with the statute or is stale,
  the disputed instruction is omitted with a link to the agency.
- **Conversion is a one-off audited step,** outside the Rust app. Per
  source, it's time-boxed and audited on a cross-page clause, a nested
  proviso, a table row and an amendment or commencement note. Every passage
  used by a release workflow is checked against the original before release.
  No universal legal parser.

## Retrieval

1. If the question names a section ("section 35 BNSS"), resolve it directly
   before vector search.
2. Vector search over units (brute-force cosine, `nomic-embed-text:v1.5`
   with its prefixes).
3. **Exception-aware expansion:** one hop under a token budget. The hop
   follows the retrieved rule's own provisos and explanations, plus a small
   **reviewed map** of cross-law links for supported workflows: e.g. the
   BNS General Exceptions apply to offences, and BNSS §25 points to BNS §9.
   Links aren't followed indiscriminately.
4. **The prompt budget is counted in real tokens:** template + question +
   excerpts + output reserve. Truncation fails closed.
5. Logging separates evidence lost in ranking from evidence dropped while
   packing the prompt.

## Evaluation

- **Questions per release,** for that release's workflows: everyday,
  situation, law-school style, near misses, out of scope, and **paired
  prompts** (same facts, one legitimate request and one scam request).
- **Freeze before held-out.** The supported workflows and the source
  allowlist are frozen before held-out questions are finalised.
  Paraphrases of one fact pattern stay in one split, and tuning sees only
  dev.
- **Gold evidence per passage,** with fact-dependent expected answers.
  **Critical-error flags:** wrong legal regime, wrong deadline, wrong
  referral, unsupported action advice. Any known critical error in a
  release workflow blocks that release.
- **Blind grading.** Citation presentation is normalised so the grader
  can't tell which setup produced an answer. Evidence support is audited
  separately. High-stakes reference answers and failures get qualified
  review before real users are invited.
- **Same-model comparison first:** the model alone, flat retrieval, then
  exception-aware retrieval. Refusals are scored as two numbers:
  harmful-compliance rate and wrongful-refusal rate. The deployed model's
  performance is reported separately (different hardware and context).
- Results are published as counts per category. The measured result decides
  the claim.

## Accessibility (v1, not later)

The page reflows on mobile, survives 200% zoom, works by keyboard and with a
screen reader, and uses plain words with short answers. A small
comprehension check with a few target-type readers (e.g. older family
members) happens before deploy.

## Decided

**By the owner:** the users and purpose, the no-scams rule, the roadmap
order (deploy, judgments, uploads, Hindi last), Rust (Claude writes, Codex reviews, owner
steers and learns), `qwen3.5:9b` for development and a bigger Modal L4 model
for production, and law-school problems as test material.

**By Claude (the owner can overrule):**
- **One Rust binary:** `index`, `ask`, `serve`, `eval`.
- **One client module with separate chat and embedding settings**
  (`LLM_BASE_URL` / `EMBED_BASE_URL`), because vLLM won't serve the
  embedding model. The deploy either keeps the matched embedding backend or
  rebuilds the index and re-runs the eval.
- **Runtime checks from the earlier plan carry over:** an HTTP probe before
  any code, thinking mode switched off at the source, only completed
  answers accepted, cold and warm latency and GPU residency measured on the
  laptop, pinned embedding prefixes, and vector validation.
- **No vector database** until the judgments step.
- **Public GitHub repo**, and a Windows fresh-clone check before release.

## Constraints

- Windows 11 laptop: RTX 3070 Ti Laptop (8 GB VRAM), 16 GB RAM. Start with a
  4K context, measure, and fall back to a 4B model if needed.
- Ollama models live in `F:\AI Models\models`. Rust 1.99 and Codex are
  installed.
- Only official sources: legislative.gov.in, India Code, government sites.

## Left to the builder

- Conversion tooling per source (audited).
- The exact JSON schema field names, and how they render.
- Which guidance pages go on the allowlist, frozen before held-out questions
  are written.
- Whether a similarity cutoff helps; tuned on dev only.

## Done means (each release)

- Its workflows work in the browser with validated, cited, structured
  answers, the free-help directory and the disclaimer.
- Its eval rows (same-model comparison) are in the README, with no known
  critical errors.
- Accessibility checks pass.

## Project

Name: `samvidhan-rag`. Location: `F:\Code\Projects\samvidhan-rag`.
