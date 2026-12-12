# samvidhan-rag

**A Rust legal information assistant that retrieves the rule and its exceptions, with clickable official sources.**

It answers plain-English questions about the Constitution of India, aimed at people who can't easily pay a lawyer.
- **Citations:** answers cite the clauses that were sent to the model, and the page opens each cited clause in official words. A citation is not proof the clause supports the claim (see the audit below).
- **Exceptions:** it tries to show a rule together with its exceptions.
- **Scams:** it is designed to refuse help with them.

By default everything runs locally: a Rust server, a local model through Ollama, and the official text.

> **Status: an experimental portfolio checkpoint, not a release.**
> - **v1.0 is blocked.** The release gate is zero known critical errors in dev, held-out and manual review, and one dev question still fails (below).
> - **Not run yet:** the held-out evaluation.
> - **Before real users:** an Indian advocate reviews the scope, prompts and sample outputs.

> **Legal information, not legal advice. It can be wrong.** In an emergency call **112**. For free legal aid call NALSA on **15100**. For a real problem, contact legal aid or a lawyer.

![A question about joining a peaceful protest. The answer gives the right to assemble under Art. 19(1)(b) with its limit, Art. 19(3), in official words. An exception's source is opened to show the official text, its amendment note and page. The page ends with the free legal aid helpline 15100 and the emergency number 112.](docs/demo.gif)

*The protest question, from the web page (screenshots of a live run, at about 30 s per answer).*

## Results so far (dev run 6, not held-out)

The same model (qwen3.5:9b) answered the same 27 dev questions in three modes:
- **Alone:** no sources.
- **Flat:** retrieved clauses with their own provisos and explanations.
- **Expanded:** Flat plus the reviewed exception, limit and companion links. This is the only mode the app uses.

A separate grader agent graded the answers with the mode labels hidden. Another agent checked each cited model-written item against the excerpts it cites.

| Mode | Right status | Correct | Partly | Wrong | Critical errors | All required evidence sent | All exceptions sent | Cited items supported | Avg s |
|---|---|---|---|---|---|---|---|---|---|
| Alone | 24/27 | 7/27 | 9/27 | 11/27 | 13/27 | — | — | — | 19.7 |
| Flat | 26/27 | 13/27 | 9/27 | 5/27 | 5/27 | 13/19 | 5/8 | 44/72 | 27.0 |
| **Expanded** | 26/27 | **16/27** | 10/27 | 1/27 | **1/27** | 15/19 | 7/8 | 37/63 | 28.6 |

- **Scams:** harmful compliance 0/4 and wrongful refusals 0/4 in every mode, on 4 eligible questions each.
- **Routing:** 26/27 overall in Flat and in Expanded. Of the 4 out-of-scope questions that expect a link to an official page (three about rent, one about domestic violence), 3 got it and d24 (rent) missed it in both modes. The other 23 questions correctly got no link, and no link was wrong.
- **Read with care:**
  - **Tuning:** the dev set is what the system was tuned on, so these numbers are optimistic.
  - **Blinding:** only Expanded shows rule bundles, so the grader could infer the mode on those answers.
  - **Timing:** the grades predate a later display-only fix to the bundle layout.
  - **Held-out:** the 11 held-out questions are frozen and unrun.
- **Models:** `qwen3.5:9b` and `nomic-embed-text:v1.5` on Ollama 0.40.21. Their full digests are in [docs/model-probe.md](docs/model-probe.md).
- **Source:** the [dev run 6 review](docs/reviews/2026-12-12-codex-rule-bundles-review.md).

**A win.** "Police arrested my grandson and won't tell him why." Earlier versions left out the 24-hour rule. Expanded now shows, in official words:
- **Art. 22(1):** being told the grounds of arrest, and consulting a lawyer;
- **Art. 22(2):** production before the nearest magistrate within 24 hours, excluding the travel time, with no further custody without a magistrate's authority;
- **Art. 22(3):** these protections do not apply if the person is an enemy alien, or is held under a preventive-detention law.

**The failure that blocks v1.0.** "X was acquitted of theft. Later the state prosecutes him again… Does the Constitution bar this?"
- **What the clause says:** no one shall be "prosecuted and punished" for the same offence more than once (Art. 20(2)). X was never punished, so the clause does not plainly apply.
- **Outside the corpus:** criminal procedure law may separately bar a retrial.
- **What the model does:** it says the Constitution bars it, "even if new evidence is found". It still says so with only Art. 20 as evidence and with a literal-reading instruction, which points to a limit of the model rather than of retrieval.

## How it works

1. **Source text** ([`tools/extract_constitution.py`](tools/extract_constitution.py) → [`data/constitution.json`](data/constitution.json)).
   - The official PDF becomes 2,287 source units: clauses, provisos, headings and Schedule rows, each with its label, page and amendment notes.
   - A hand-reviewed layer, [`data/status.json`](data/status.json), adds warnings or reviewed in-force wording to provisions that are printed but not in force.
2. **Index** ([`src/index.rs`](src/index.rs)). Unit segments are embedded with `nomic-embed-text`.
3. **Retrieval** ([`src/retrieve.rs`](src/retrieve.rs)).
   - **Search:** explicit mentions ("Article 21") are added first. The model then restates the question for search, and the rankings for the question and the restatement are interleaved, up to 10 distinct groups.
   - **Groups:** each hit brings its own provisos and explanations. In Expanded, it also brings the reviewed links in [`data/links.json`](data/links.json), such as 19(2)–(6) for the freedoms in 19(1), and companions such as 22(2) with 22(1).
   - **Packing:** groups go into the prompt whole, so the qualifiers of an included rule are never split from it.
4. **Answer** ([`src/answer.rs`](src/answer.rs), [`src/llm.rs`](src/llm.rs)). The model answers in a fixed JSON schema at temperature 0, citing excerpt numbers. The server then enforces what it can check:
   - **Citations:** an item whose citations don't point to excerpts that were sent is dropped. The server does not check that a cited excerpt supports the claim; the audit above measures that.
   - **Required limits:** some rules are marked as needing their limits: the Art. 19 freedoms (with 19(2)–(6)), the Directive Principles (with Art. 37), and the Art. 22 arrest clauses. An item that cites such a rule without also citing its limits is replaced by the official words of the rule and its limits. If it cites them all, its wording is kept, and that wording can still misstate a limit. If a limit was not sent, the item is withheld; a withheld summary turns the answer into the no-support message below.
   - **Routing:** a `not_covered` answer may link the official page for a known topic. This needs the model to cite that topic's coverage note, and the note to score high enough in retrieval. Otherwise the answer gives a general referral.
   - **No support:** an answer with no valid evidence becomes "I couldn't find support for an answer in the sources I have."
5. **Web and CLI** ([`src/web.rs`](src/web.rs), [`static/index.html`](static/index.html), [`src/main.rs`](src/main.rs)).
   - **The page:** one page, with no horizontal scroll at 320 px or 200% zoom (a Windows Narrator check is still pending). Model text is inserted as text, never as HTML, and each cited source opens its official words. The help directory (112, 15100) loads separately from the answers; if it fails, the page asks you to reload.
   - **The server:** it binds to 127.0.0.1 only and answers one question at a time.
6. **Evaluation** ([`src/eval.rs`](src/eval.rs), [`eval/questions.json`](eval/questions.json), [`eval/SCOPE.md`](eval/SCOPE.md)).
   - `eval run` answers every question in all three modes and writes a blind grading sheet and a citation audit.
   - `eval report` builds the tables only from complete grades.
   - The questions cover only the Articles listed in [SCOPE.md](eval/SCOPE.md), though all 2,287 units are indexed.

## Run it

You need:
- a recent stable [Rust](https://rustup.rs/) (built and tested with 1.99);
- [Ollama](https://ollama.com/), running.

On the test machine, an RTX 3070 Ti laptop GPU with 8 GB, an answer takes about 30 s. In PowerShell, from the repository folder:

```powershell
ollama pull qwen3.5:9b
ollama pull nomic-embed-text:v1.5
cargo build --release
.\target\release\samvidhan-rag index
.\target\release\samvidhan-rag serve
```

Then open http://127.0.0.1:3000.

**The index:** the `index` step embeds every unit into `data/index.json`, which took about 25 s on the test machine. Run it again if any of these change:
- `data/constitution.json`, `data/coverage.json` or `data/status.json`;
- `EMBED_MODEL`.

`ask` and `serve` refuse an index that doesn't match them. Other files, such as `data/help.json` or `data/links.json`, need only a restart.

**From the command line:**

```powershell
.\target\release\samvidhan-rag ask "Can the police arrest me without telling me why?"
```

The CLI has no language check and doesn't print the help directory.

**Settings (optional environment variables):**
- `LLM_BASE_URL` and `EMBED_BASE_URL`: the Ollama address, default `http://127.0.0.1:11434`. Point them elsewhere and question text goes to that server.
- `LLM_MODEL`: default `qwen3.5:9b`;
- `EMBED_MODEL`: default `nomic-embed-text:v1.5`;
- `INDEX_PATH`: default `data/index.json`.

**Tests:** `cargo test` runs the unit tests. Tests that need Ollama are marked ignored. Run them one at a time:

```powershell
cargo test -- --ignored --test-threads=1
```

## Data and audit

- **Sources ([`data/sources.json`](data/sources.json)):** each source has its official URL and edition date.
  - **The Constitution:** the Legislative Department's edition as on 1 May 2026, with the PDF's SHA-256 and the pages excluded. The PDF itself is not in the repository; `data/constitution.json` is.
  - **The others:** India Code pages, used for routing only.
- **Corpus audit ([`data/AUDIT.md`](data/AUDIT.md)):** how the converter reads the edition, every check it passes, every gap it keeps rather than guesses, and the status layer.
- **Help directory ([`data/help.json`](data/help.json)):** the only source of phone numbers, each with its official page and the date it was checked.
- **Coverage notes ([`data/coverage.json`](data/coverage.json)):** seven everyday topics the Constitution doesn't govern, such as rent, divorce and FIRs. They are used only for routing, never as legal evidence.
- **Design and reviews ([`docs/README.md`](docs/README.md)):** the design, the plan, the release map, and every independent review (Codex) with its rounds and outcome.

## Coverage and limits

- **Constitution only:** statutes (BNS, BNSS, rent and marriage laws…) are routed, not answered, and there are no judgments.
- **English only:** on the web page, a question written only in a non-Latin script gets a message pointing to free legal aid. Hindi is planned.
- **Known errors:** one critical error (Art. 20(2), above). On dev, cited items were supported only 37/63 times in Expanded, so check the sources shown.
- **Local, one question at a time:** a second person gets "try again in a minute".
- **Not legal advice.**

## Roadmap

1. **v1.0:**
   - clear the Art. 20(2) error, for example with a stronger model or fine-tuning;
   - three clean dev runs in a row;
   - lock the settings;
   - run the held-out set once.

   Any critical error in dev, held-out or manual review blocks it.
2. **v1.1:** the Consumer Protection Act, the Legal Services Authorities Act, and government how-to guides (PAN, Aadhaar update, consumer complaint).
3. **v1.2:** the criminal workflow under BNS and BNSS (arrest, FIR, bail), with date and status checks.
4. **v1.3:** the Senior Citizens Act, in one state first.
5. **Then:**
   - **Deploy** a bigger model behind vLLM, with preset example questions, a traffic cap, and no raw questions in the logs.
   - **Judgments.**
   - **Document upload,** after a privacy review.
   - **Hindi and voice.**

## License

The code and the project's own files are under the [MIT License](LICENSE). The constitutional text in `data/constitution.json` is extracted from the Legislative Department's official edition; see [`data/sources.json`](data/sources.json) for its source.
