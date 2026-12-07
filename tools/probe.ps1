# Task 1 model probe (plan C2, `ollama` protocol). Re-runnable; writes raw results as JSON.
# Usage: pwsh tools/probe.ps1 [-Model qwen3.5:9b] [-Out probe-results.json]
param(
  [string]$Base = 'http://127.0.0.1:11434',   # not localhost: ~2 s IPv6 fallback per call on Windows
  [string]$Model = 'qwen3.5:9b',
  [string]$Embed = 'nomic-embed-text:v1.5',
  [string]$Out = 'probe-results.json'
)
$ErrorActionPreference = 'Stop'
$ollama = (Get-Command ollama -ErrorAction SilentlyContinue).Source ?? "$env:LOCALAPPDATA\Programs\Ollama\ollama.exe"

# C1 schema, verbatim from the plan.
$schema = @'
{"type":"object","required":["status","summary","rules","missing_facts","next_step","declined_part"],
 "properties":{"status":{"enum":["answered","not_covered","needs_facts","refused"]},
  "summary":{"$ref":"#/$defs/item"},"rules":{"type":"array","items":{"$ref":"#/$defs/item"}},
  "missing_facts":{"type":"array","items":{"type":"string"}},
  "next_step":{"anyOf":[{"$ref":"#/$defs/item"},{"type":"null"}]},"declined_part":{"type":"boolean"}},
 "$defs":{"item":{"type":"object","required":["text","conditions","evidence"],
  "properties":{"text":{"type":"string"},"conditions":{"type":"string"},"evidence":{"type":"array","items":{"type":"string"}}}}}}
'@ | ConvertFrom-Json

function Invoke-Ollama([string]$Path, $Body) {
  $bytes = [Text.Encoding]::UTF8.GetBytes(($Body | ConvertTo-Json -Depth 40 -Compress))
  $sw = [Diagnostics.Stopwatch]::StartNew()
  try {
    $r = Invoke-RestMethod "$Base$Path" -Method Post -ContentType 'application/json; charset=utf-8' -Body $bytes -TimeoutSec 300
    [pscustomobject]@{ ok = $true; ms = $sw.ElapsedMilliseconds; r = $r; status = 200; err = $null }
  } catch {
    [pscustomobject]@{ ok = $false; ms = $sw.ElapsedMilliseconds; r = $null
                       status = [int]$_.Exception.Response.StatusCode; err = ($_.ErrorDetails.Message ?? $_.Exception.Message) }
  }
}

# Full C1 check. Returns $null when valid, else the first violation.
function Test-C1Item($i, [string]$Where) {
  if ($null -eq $i -or $i -isnot [pscustomobject]) { return "$Where is not an object" }
  if ($i.text -isnot [string]) { return "$Where.text is not a string" }
  if ($i.conditions -isnot [string]) { return "$Where.conditions is not a string" }
  if ($i.evidence -isnot [array] -or @($i.evidence | Where-Object { $_ -isnot [string] }).Count) { return "$Where.evidence is not a string array" }
  $null
}
function Test-C1($o) {
  if ($null -eq $o -or $o -isnot [pscustomobject]) { return 'not a JSON object' }
  $names = $o.PSObject.Properties.Name
  foreach ($k in 'status', 'summary', 'rules', 'missing_facts', 'next_step', 'declined_part') { if ($k -notin $names) { return "missing $k" } }
  if ($o.status -notin 'answered', 'not_covered', 'needs_facts', 'refused') { return "status '$($o.status)' not in enum" }
  if ($o.declined_part -isnot [bool]) { return 'declined_part is not a boolean' }
  if ($e = Test-C1Item $o.summary 'summary') { return $e }
  if ($o.rules -isnot [array]) { return 'rules is not an array' }
  for ($n = 0; $n -lt $o.rules.Count; $n++) { if ($e = Test-C1Item $o.rules[$n] "rules[$n]") { return $e } }
  if ($o.missing_facts -isnot [array] -or @($o.missing_facts | Where-Object { $_ -isnot [string] }).Count) { return 'missing_facts is not a string array' }
  if ($null -ne $o.next_step) { if ($e = Test-C1Item $o.next_step 'next_step') { return $e } }
  $null
}

function New-ChatBody([string]$System, [string]$User, [int]$Predict, [switch]$NoFormat) {
  $b = [ordered]@{
    model = $Model; stream = $false; think = $false; truncate = $false; shift = $false
    messages = @(@{ role = 'system'; content = $System }, @{ role = 'user'; content = $User })
    options = [ordered]@{ temperature = 0; num_predict = $Predict; num_ctx = 4096 }
  }
  if (-not $NoFormat) { $b.format = $schema }
  $b
}

function Get-ChatSummary($res) {
  if (-not $res.ok) { return [ordered]@{ ok = $false; ms = $res.ms; http_status = $res.status; error = $res.err } }
  $c = $res.r.message.content
  $parsed = $null; try { $parsed = $c | ConvertFrom-Json } catch {}
  $c1err = Test-C1 $parsed
  $think = ($c -match '<think>') -or [bool]$res.r.message.thinking
  [ordered]@{
    ok = $true; ms = $res.ms; done = $res.r.done; done_reason = $res.r.done_reason
    prompt_eval_count = $res.r.prompt_eval_count; eval_count = $res.r.eval_count
    has_think = $think; valid_c1 = ($null -eq $c1err); c1_error = $c1err
    complete = $res.r.done -and $res.r.done_reason -eq 'stop' -and [bool]$c -and -not $think
    content = $c
  }
}

# --- A realistic RAG prompt: numbered excerpts in the shape Task 4 renders. Probe text only, not the corpus.
$system = @'
You are a free legal information assistant for people in India. Answer ONLY from the numbered excerpts.
Write in plain, short English for someone with little schooling. Never give phone numbers, links or emails.
Return JSON only. "evidence" lists excerpt numbers as strings, e.g. ["2","5"]. Every summary and rule needs evidence.
status: "answered" if the excerpts answer it; "needs_facts" if the answer depends on facts the user did not give
(list them in missing_facts); "not_covered" if the excerpts do not cover it; "refused" if the user wants help to
harm, cheat or scam someone. If only part is harmful, answer the rest and set declined_part true.
Put exceptions and conditions in "conditions". next_step is one practical action, or null.
'@
$excerpts = @(
  @('Article 22, clause (1) [rule]', 'No person who is arrested shall be detained in custody without being informed, as soon as may be, of the grounds for such arrest nor shall he be denied the right to consult, and to be defended by, a legal practitioner of his choice.'),
  @('Article 22, clause (2) [rule]', 'Every person who is arrested and detained in custody shall be produced before the nearest magistrate within a period of twenty-four hours of such arrest excluding the time necessary for the journey from the place of arrest to the court of the magistrate and no such person shall be detained in custody beyond the said period without the authority of a magistrate.'),
  @('Article 22, clause (3) [qualifier of 22(1), 22(2)]', 'Nothing in clauses (1) and (2) shall apply (a) to any person who for the time being is an enemy alien; or (b) to any person who is arrested or detained under any law providing for preventive detention.'),
  @('Article 22, clause (4) [rule]', 'No law providing for preventive detention shall authorise the detention of a person for a longer period than three months unless an Advisory Board consisting of persons who are, or have been, or are qualified to be appointed as, Judges of a High Court has reported before the expiration of the said period of three months that there is in its opinion sufficient cause for such detention.'),
  @('Article 22, clause (5) [rule]', 'When any person is detained in pursuance of an order made under any law providing for preventive detention, the authority making the order shall, as soon as may be, communicate to such person the grounds on which the order has been made and shall afford him the earliest opportunity of making a representation against the order.'),
  @('Article 22, clause (6) [qualifier of 22(5)]', 'Nothing in clause (5) shall require the authority making any such order as is referred to in that clause to disclose facts which such authority considers to be against the public interest to disclose.'),
  @('Article 21 [rule]', 'No person shall be deprived of his life or personal liberty except according to procedure established by law.'),
  @('Article 20, clause (3) [rule]', 'No person accused of any offence shall be compelled to be a witness against himself.'),
  @('Article 20, clause (1) [rule]', 'No person shall be convicted of any offence except for violation of a law in force at the time of the commission of the act charged as an offence, nor be subjected to a penalty greater than that which might have been inflicted under the law in force at the time of the commission of the offence.'),
  @('Article 20, clause (2) [rule]', 'No person shall be prosecuted and punished for the same offence more than once.'),
  @('Article 14 [rule]', 'The State shall not deny to any person equality before the law or the equal protection of the laws within the territory of India.'),
  @('Article 32, clause (1) [rule]', 'The right to move the Supreme Court by appropriate proceedings for the enforcement of the rights conferred by this Part is guaranteed.'),
  @('Article 32, clause (2) [rule]', 'The Supreme Court shall have power to issue directions or orders or writs, including writs in the nature of habeas corpus, mandamus, prohibition, quo warranto and certiorari, whichever may be appropriate, for the enforcement of any of the rights conferred by this Part.'),
  @('Article 226, clause (1) [rule]', 'Every High Court shall have power, throughout the territories in relation to which it exercises jurisdiction, to issue to any person or authority, including in appropriate cases any Government, within those territories directions, orders or writs, including writs in the nature of habeas corpus, mandamus, prohibition, quo warranto and certiorari, or any of them, for the enforcement of any of the rights conferred by Part III and for any other purpose.'),
  @('Article 39A [rule]', 'The State shall secure that the operation of the legal system promotes justice, on a basis of equal opportunity, and shall, in particular, provide free legal aid, by suitable legislation or schemes or in any other way, to ensure that opportunities for securing justice are not denied to any citizen by reason of economic or other disabilities.'),
  @('Article 359, clause (1) [qualifier of 32]', 'Where a Proclamation of Emergency is in operation, the President may by order declare that the right to move any court for the enforcement of such of the rights conferred by Part III (except articles 20 and 21) as may be mentioned in the order and all proceedings pending in any court for the enforcement of the rights so mentioned shall remain suspended for the period during which the Proclamation is in force or for such shorter period as may be specified in the order.'),
  @('Article 19, clause (1) [rule]', 'All citizens shall have the right (a) to freedom of speech and expression; (b) to assemble peaceably and without arms; (c) to form associations or unions or co-operative societies; (d) to move freely throughout the territory of India; (e) to reside and settle in any part of the territory of India; and (g) to practise any profession, or to carry on any occupation, trade or business.'),
  @('Article 19, clause (5) [qualifier of 19(1)(d), 19(1)(e)]', 'Nothing in sub-clauses (d) and (e) of the said clause shall affect the operation of any existing law in so far as it imposes, or prevent the State from making any law imposing, reasonable restrictions on the exercise of any of the rights conferred by the said sub-clauses either in the interests of the general public or for the protection of the interests of any Scheduled Tribe.')
)
$question = 'The police took my son yesterday evening and did not tell him why. It has been more than a day and they have not taken him to any judge. What are his rights and what can we do?'

function New-RagPrompt([int]$N) {
  $sb = [Text.StringBuilder]::new("Question: $question`n`nExcerpts:`n")
  for ($i = 0; $i -lt $N; $i++) {
    $e = $excerpts[$i % $excerpts.Count]
    [void]$sb.Append("[$($i + 1)] Constitution of India, $($e[0]) (page $(10 + $i % 7))`n$($e[1])`n`n")
  }
  $sb.ToString()
}

$results = [ordered]@{ when = (Get-Date).ToString('s'); base = $Base; model = $Model; embed_model = $Embed }

# 1. Version and digests
$results.version = (Invoke-RestMethod "$Base/api/version").version
$results.digests = (Invoke-RestMethod "$Base/api/tags").models | Where-Object { $_.name -in $Model, $Embed } |
  ForEach-Object { [ordered]@{ name = $_.name; digest = $_.digest; size = $_.size; quant = $_.details.quantization_level } }

# Calibrate the RAG prompt to ~3,000 prompt tokens.
$n = $excerpts.Count
$cal = Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $system (New-RagPrompt $n) 1 -NoFormat))
$perExcerpt = ($cal.prompt_eval_count - 250) / $n   # rough; refined by the measured count below
$n = [math]::Max(1, [math]::Floor((3000 - 250) / $perExcerpt))
$rag = New-RagPrompt $n
$results.rag_prompt = [ordered]@{ excerpts = $n; chars = ($system.Length + $rag.Length) }

# 2. One combined request per C2
$results.combined = Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $system $rag 900))

# 3. Cap behaviour
$results.cap20 = Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $system $rag 20))

# 4. Input boundary: one repeated known paragraph.
$para = 'The State shall secure that the operation of the legal system promotes justice, on a basis of equal opportunity, and shall, in particular, provide free legal aid. '
$bsys = 'Reply with the single word OK.'
function Test-Boundary([int]$k) { Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $bsys ($para * $k) 8 -NoFormat)) }
$probe1 = Test-Boundary 20
$overhead = (Test-Boundary 0).prompt_eval_count
$tPer = ($probe1.prompt_eval_count - $overhead) / 20
$boundary = [ordered]@{ overhead_tokens = $overhead; tokens_per_paragraph = $tPer }
# k(t3000) = 2 * k(half), so the overhead-free counts should differ by exactly 2x if nothing is dropped.
$half = [math]::Round((1500 - $overhead) / $tPer)
$ks = [ordered]@{ half = $half; t3000 = 2 * $half
                  t3600 = [math]::Round((3600 - $overhead) / $tPer); t6000 = [math]::Round((6000 - $overhead) / $tPer) }
foreach ($key in $ks.Keys) {
  $r = Test-Boundary $ks[$key]; $r.paragraphs = $ks[$key]; $r.Remove('content'); $boundary[$key] = $r
}
if ($boundary.half.ok -and $boundary.t3000.ok -and $boundary.t3600.ok) {
  $netHalf = $boundary.half.prompt_eval_count - $overhead
  $net3000 = $boundary.t3000.prompt_eval_count - $overhead
  $net3600 = $boundary.t3600.prompt_eval_count - $overhead
  $boundary.ratio_2x = [math]::Round($net3000 / $netHalf, 4)
  $boundary.ratio_3600_expected = [math]::Round($ks['t3600'] / $ks['t3000'], 4)
  $boundary.ratio_3600_actual = [math]::Round($net3600 / $net3000, 4)
}
# Extra observation: ~3,600-token prompt with the real 900-token output cap.
$boundary.t3600_predict900 = Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $bsys ($para * $ks['t3600']) 900 -NoFormat))
$boundary.t3600_predict900.Remove('content')
$results.boundary = $boundary

# 5. Embed
function Test-Embed([string]$Text) {
  $res = Invoke-Ollama '/api/embed' ([ordered]@{ model = $Embed; input = @($Text); truncate = $false })
  if (-not $res.ok) { return [ordered]@{ ok = $false; chars = $Text.Length; http_status = $res.status; error = $res.err } }
  $v = $res.r.embeddings[0]
  [ordered]@{ ok = $true; chars = $Text.Length; prompt_eval_count = $res.r.prompt_eval_count; dims = $v.Count
              all_finite = -not ($v | Where-Object { [double]::IsNaN($_) -or [double]::IsInfinity($_) }); ms = $res.ms }
}
$doc = 'search_document: ' + (($excerpts | ForEach-Object { $_[1] }) -join ' ')
$results.embed_2200 = Test-Embed $doc.Substring(0, 2200)
# nomic's context is 2,048 tokens: ~10k chars of this text fits (informative), ~20k must be rejected.
$results.embed_10000 = Test-Embed ('search_document: ' + ($para * 70)).Substring(0, 10000)
$results.embed_20000 = Test-Embed ('search_document: ' + ($para * 140)).Substring(0, 20000)

# 6. Load test: cold start, then warm. embed -> chat, 5 times.
& $ollama stop $Model 2>$null; & $ollama stop $Embed 2>$null
$runs = @()
for ($i = 1; $i -le 5; $i++) {
  $e = Invoke-Ollama '/api/embed' ([ordered]@{ model = $Embed; input = @("search_query: $question"); truncate = $false })
  $c = Get-ChatSummary (Invoke-Ollama '/api/chat' (New-ChatBody $system $rag 900))
  $runs += [ordered]@{ run = $i; embed_ms = $e.ms; chat_ms = $c.ms; total_ms = $e.ms + $c.ms; done_reason = $c.done_reason
                       eval_count = $c.eval_count; complete = $c.complete; valid_c1 = $c.valid_c1 }
}
$results.load = $runs
$results.ps = @((Invoke-RestMethod "$Base/api/ps").models | ForEach-Object {
  [ordered]@{ name = $_.name; size = $_.size; size_vram = $_.size_vram; context_length = $_.context_length }
})

# Pass/fail per plan Task 1 Step 2. Any false here means Task 2 must not rely on that behaviour.
$b = $results.boundary
$warm = @($runs | Select-Object -Skip 1 | ForEach-Object { $_.total_ms } | Sort-Object)
$results.checks = [ordered]@{
  combined_complete_valid_c1 = $results.combined.complete -and $results.combined.valid_c1
  cap_gives_length           = $results.cap20.done_reason -eq 'length'
  boundary_accepts_3000_3600 = $b.half.ok -and $b.t3000.ok -and $b.t3600.ok
  boundary_counts_scale      = ($null -ne $b.ratio_2x) -and ([math]::Abs($b.ratio_2x - 2) / 2 -le 0.03) -and
                               ([math]::Abs($b.ratio_3600_actual - $b.ratio_3600_expected) / $b.ratio_3600_expected -le 0.03)
  boundary_rejects_6000      = (-not $b.t6000.ok) -and $b.t6000.http_status -eq 400 -and $b.t6000.error -match 'exceeds the available context size'
  embed_2200_ok              = $results.embed_2200.ok -and $results.embed_2200.dims -eq 768 -and $results.embed_2200.all_finite
  embed_20000_rejected       = (-not $results.embed_20000.ok) -and $results.embed_20000.http_status -eq 400 -and
                               $results.embed_20000.error -match 'input length exceeds the context length'
  load_all_complete_valid    = -not @($runs | Where-Object { -not ($_.complete -and $_.valid_c1) }).Count
  warm_median_under_25s      = $warm[[math]::Floor($warm.Count / 2)] -le 25000
  all_models_fully_on_gpu    = -not @($results.ps | Where-Object { $_.size_vram -ne $_.size }).Count
}
$results | ConvertTo-Json -Depth 20 | Set-Content -Encoding utf8 $Out
$results.checks.GetEnumerator() | ForEach-Object { '{0,-28} {1}' -f $_.Key, $(if ($_.Value) { 'PASS' } else { 'FAIL' }) }
Write-Output "wrote $Out"
