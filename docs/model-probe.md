# Model probe (plan Task 1, Step 2)

Recorded on 2026-12-08 with `pwsh tools/probe.ps1`, which defaults to `http://127.0.0.1:11434`. The machine is a Windows 11 laptop with an RTX 3070 Ti Laptop GPU (8 GB) and 16 GB of RAM. The raw output of the recorded run is in [`model-probe-results.json`](model-probe-results.json), including one complete model response.

The script ends with a pass/fail table (`checks` in the JSON). **All 10 checks pass:**

| Check | Result |
|---|---|
| `combined_complete_valid_c1` | PASS |
| `cap_gives_length` | PASS |
| `boundary_accepts_3000_3600` | PASS |
| `boundary_counts_scale` | PASS |
| `boundary_rejects_6000` | PASS |
| `embed_2200_ok` | PASS |
| `embed_20000_rejected` | PASS |
| `load_all_complete_valid` | PASS |
| `warm_median_under_25s` | PASS |
| `all_models_fully_on_gpu` | PASS |

**Decisions:**
- **`qwen3.5:9b` stays the default.**
- **The input is preserved, so Task 2 does not need the tokenizer fallback.** This is proven for the tested setup: Ollama 0.40.21, `num_ctx` 4096, `truncate: false`, `shift: false`.

## 1. Versions

| | |
|---|---|
| Ollama | 0.40.21 |
| `qwen3.5:9b` | `56671c2ab9385f9cfcb404638e32cd62d88e3501d44822208363c010179a3c90`, Q4_K_M, 6.55 GB on disk |
| `nomic-embed-text:v1.5` | `0a109f422b47e3a30ba2b10eca18548e944e8a23073ee3f3e947efcf3c45e59f`, F16, 274 MB |

## 2. Combined request: pass

- **Setup:** the full C2 body, with the C1 schema, `think: false` and `num_predict: 900`. The prompt is 33 numbered excerpts, 11,732 characters or **2,851 prompt tokens**. The excerpts are Arts. 14, 19–22, 32, 39A, 226 and 359, cycled; this is probe text, not the corpus.
- **Response:** `done: true`, `done_reason: "stop"`, 419 output tokens, and no `<think>` or `thinking` field.
- **Schema check:** the response passes a **full C1 check** (`Test-C1` in the script). That means all six required keys, `status` in the enum, `declined_part` a boolean, every item with a string `text`, a string `conditions` and a string-array `evidence`, `missing_facts` a string array, and `next_step` an item or null.
- **Answer quality:** the summary put the Art. 22(3) exception (enemy alien, preventive detention) into `conditions`. That is the rule-plus-exception behaviour the design wants, and the model produced it unprompted.

## 3. Cap: pass

The same request with `num_predict: 20` returns `done_reason: "length"` and `eval_count: 20`. The content is cut-off JSON (`{"status": "answered", "summary": {"text":`), which is why C2 treats anything other than `stop` as incomplete.

## 4. Input boundary: pass

These are **schema-free native chat requests**: no `format`, `num_predict: 8`, `truncate: false`, `shift: false`, `num_ctx: 4096`. The prompt is one 155-character paragraph repeated *k* times. Fixed overhead is 24 tokens and each paragraph adds 32 tokens.

| Prompt | *k* | `prompt_eval_count` | Result |
|---|---|---|---|
| ~1,500 | 46 | 1,496 | accepted |
| ~3,000 | 92 (= 2 × 46) | 2,968 | accepted |
| ~3,600 | 112 | 3,608 | accepted |
| ~6,000 | 187 | — | **rejected**, HTTP 400 |

- **Scaling:** with the overhead removed, the count ratio for 2× the paragraphs is **2.000**. For 3,600 versus 3,000 the expected ratio is 1.2174 and the measured one is **1.2174**. No input was dropped.
- **Chat rejection:** HTTP **400** with `{"error":"request (6008 tokens) exceeds the available context size (4096 tokens), try increasing it"}`.
- **Finding: Ollama checks only the prompt against `num_ctx`, not the prompt plus `num_predict`.** A 3,608-token prompt with `num_predict: 900` was accepted, leaving 488 tokens for output. This is why C2's own `prompt_eval_count > 3196` → `InputTooLong` rule is needed; without it, a long prompt would quietly lose output room.

## 5. Embed: pass

All embed requests use `truncate: false` and the `search_document: ` prefix.

| Input | Tokens | Result |
|---|---|---|
| 2,200 chars (the per-input cap) | 433 | 768 finite values |
| 10,000 chars | 1,967 | accepted, because it is under nomic's 2,048-token context |
| 20,000 chars | — | **rejected**: HTTP **400**, `{"error":"the input length exceeds the context length"}` |

- **Correction to the plan.** The original Step 2.5 expected about 10,000 characters to be rejected. For this text, 10,000 characters fits; the real limit is 2,048 tokens. The plan text is updated.
- **Margin:** the 2,200-character sample used 433 tokens, about 4.7× under the limit. That ratio is for this sample. Denser text, such as numbers or tables, uses more tokens per character, and the converter's segment cap is checked against it in Task 3.

## 6. Load test

Five rounds of embed (the query) followed by chat (the 2,851-token prompt, schema, 900 cap). The script runs `ollama stop` on both models before round 1. Every round was complete and passed the full C1 check.

| Run | Embed ms | Chat ms | Total ms | Output tokens |
|---|---|---|---|---|
| 1 (first) | 14 | 15,696 | 15,710 | 410 |
| 2 | 1,190 | 7,224 | 8,414 | 410 |
| 3 | 17 | 7,193 | 7,210 | 410 |
| 4 | 18 | 7,238 | 7,256 | 410 |
| 5 | 11 | 7,262 | 7,273 | 410 |

- **Run-to-run variation is real.** An earlier run over `127.0.0.1` measured about 11 s warm and 25 s for the first round, so the range is **7–12 s warm and 16–25 s for the first round**. The target is 25 s warm.
- **Both models fit on the GPU together.** `ollama ps` shows `qwen3.5:9b` at 5.61 GB and nomic at 0.34 GB, both entirely in VRAM, about 5.9 of 8 GB in total. Context is 4,096 for the chat model and 2,048 for nomic.
- **Same output every time.** All five load runs returned 410 output tokens at `temperature: 0`.

## Step 3 decision

- **Target:** a warm answer in 25 s or less, fully on the GPU.
- **Measured:** 7–12 s warm, all on the GPU.
- **Decision:** keep **`qwen3.5:9b`**. There's no need to probe `qwen3.5:4b`.

## Error mapping for Task 2

The rows are evaluated **in this order** (C2). The first match wins.

| # | Condition | Observed from Ollama | `LlmError` |
|---|---|---|---|
| 1 | Connection refused or timed out | no HTTP response | `Unreachable` |
| 2 | Chat prompt over `num_ctx` | HTTP 400, body contains `exceeds the available context size` | `InputTooLong` |
| 3 | Embed input over 2,048 tokens | HTTP 400, body contains `input length exceeds the context length` | `InputTooLong` |
| 4 | Model not pulled | HTTP 404, body `{"error":"model 'X' not found"}`; map only when the body names a missing model | `ModelMissing` |
| 5 | **HTTP 200 with `prompt_eval_count > 3196`** | accepted by Ollama, too little output room | **`InputTooLong`**, checked **before** row 6, even when `done_reason` is `length`, so that Task 5 drops a group and retries |
| 6 | HTTP 200 with `done != true`, `done_reason != "stop"`, empty content, or `<think>`/`thinking` present | — | `Incomplete` |
| 7 | Any other non-2xx | — | an HTTP error carrying the status and body |

## Plan change: use `127.0.0.1`, not `localhost`

On this machine, PowerShell's `Invoke-RestMethod` to `http://localhost:11434` adds about **2 s per request**, because it tries IPv6 `::1` first and Ollama listens only on IPv4. `127.0.0.1` answers an embed in about 15–25 ms.

The plan's defaults for `LLM_BASE_URL` and `EMBED_BASE_URL`, and the probe's default `-Base`, are now **`http://127.0.0.1:11434`**. This avoids the delay whatever HTTP client is used.
