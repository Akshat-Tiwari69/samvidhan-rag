//! C2 model clients: chat and embed over Ollama's native API, with explicit failure modes.
//! The error mapping follows the ordered table in `docs/model-probe.md`.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Protocol {
    Ollama,
    OpenAi,
}

struct Endpoint {
    protocol: Protocol,
    base_url: String,
    model: String,
    api_key: Option<String>,
}

pub struct Llm {
    chat: Endpoint,
    embed: Endpoint,
    http: reqwest::Client,
}

#[derive(Debug, PartialEq)]
pub struct ChatResult {
    pub content: String,
    pub prompt_tokens: u32,
}

#[derive(Debug, PartialEq)]
pub enum LlmError {
    Unreachable(String),
    /// Connected, but no answer in time: usually other questions queued ahead in the model server.
    TimedOut,
    ModelMissing(String),
    Incomplete,
    InputTooLong,
    Other(String),
}

impl fmt::Display for LlmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LlmError::Unreachable(url) => {
                write!(
                    f,
                    "could not reach the model server at {url}. Is Ollama running?"
                )
            }
            LlmError::TimedOut => f.write_str(
                "the model server took too long to answer. It may be busy; please try again in a minute",
            ),
            LlmError::ModelMissing(m) => {
                write!(f, "model {m} is not installed. Run: ollama pull {m}")
            }
            LlmError::Incomplete => f.write_str("the model did not finish its answer"),
            LlmError::InputTooLong => {
                f.write_str("the question and sources were too long for the model")
            }
            LlmError::Other(msg) => f.write_str(msg),
        }
    }
}

// Crosses anyhow boundaries; callers downcast to find InputTooLong.
impl std::error::Error for LlmError {}

/// Per HTTP request. One answer takes about 30 s on the 8 GB GPU.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);

/// 6144 context − 900 output tokens (C2). A prompt above this is `InputTooLong`.
const MAX_PROMPT_TOKENS: u32 = 5244;
const MAX_EMBED_CHARS: usize = 2200;
const EMBED_BATCH: usize = 32;
const DEFAULT_BASE_URL: &str = "http://127.0.0.1:11434";

impl Protocol {
    fn parse(s: &str) -> Result<Protocol, LlmError> {
        match s {
            "ollama" => Ok(Protocol::Ollama),
            "openai" => Ok(Protocol::OpenAi),
            other => Err(LlmError::Other(format!(
                "protocol must be ollama or openai, got {other:?}"
            ))),
        }
    }
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

/// The C2 chat body with `format` copied verbatim from `schema` (field order is the struct's order).
#[derive(Serialize)]
struct ChatBody<'a> {
    model: &'a str,
    messages: [Message<'a>; 2],
    stream: bool,
    think: bool,
    format: &'a RawValue,
    truncate: bool,
    shift: bool,
    options: Value,
}

fn ollama_chat_body(
    model: &str,
    system: &str,
    user: &str,
    schema: &str,
) -> Result<String, LlmError> {
    let format: &RawValue = serde_json::from_str(schema)
        .map_err(|e| LlmError::Other(format!("the schema is not valid JSON: {e}")))?;
    let body = ChatBody {
        model,
        messages: [
            Message {
                role: "system",
                content: system,
            },
            Message {
                role: "user",
                content: user,
            },
        ],
        stream: false,
        think: false,
        format,
        truncate: false,
        shift: false,
        options: json!({"temperature": 0, "num_predict": 900, "num_ctx": 6144}),
    };
    serde_json::to_string(&body).map_err(|e| LlmError::Other(e.to_string()))
}

fn not_enabled() -> LlmError {
    LlmError::Other("openai protocol not enabled in v1.0".into())
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

impl Llm {
    /// Dev-tuning probes only: the same client with another chat model.
    #[cfg(test)]
    pub fn with_chat_model(mut self, model: &str) -> Llm {
        self.chat.model = model.into();
        self
    }

    pub fn from_env() -> Result<Llm, LlmError> {
        let chat = Endpoint {
            protocol: Protocol::parse(&env_or("LLM_PROTOCOL", "ollama"))?,
            base_url: env_or("LLM_BASE_URL", DEFAULT_BASE_URL),
            model: env_or("LLM_MODEL", "qwen3.5:9b"),
            api_key: std::env::var("LLM_API_KEY").ok().filter(|k| !k.is_empty()),
        };
        let embed = Endpoint {
            protocol: Protocol::parse(&env_or("EMBED_PROTOCOL", "ollama"))?,
            base_url: env_or("EMBED_BASE_URL", DEFAULT_BASE_URL),
            model: env_or("EMBED_MODEL", "nomic-embed-text:v1.5"),
            // ponytail: the key goes only to the chat server, never to a possibly different embed host.
            api_key: None,
        };
        Llm::new(chat, embed, ANSWER_TIMEOUT)
    }

    fn new(chat: Endpoint, embed: Endpoint, timeout: Duration) -> Result<Llm, LlmError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| LlmError::Other(format!("could not build the HTTP client: {e}")))?;
        Ok(Llm { chat, embed, http })
    }

    pub fn chat_model(&self) -> &str {
        &self.chat.model
    }

    pub fn embed_model(&self) -> &str {
        &self.embed.model
    }

    /// `schema` is JSON text, sent verbatim: the model writes its keys in the schema's order, and C1 puts
    /// `status` first. Going through a serde_json `Value` would sort them alphabetically, which measurably
    /// changed answers (docs/reviews/2026-12-08-codex-task5-review.md).
    pub async fn chat_json(
        &self,
        system: &str,
        user: &str,
        schema: &str,
    ) -> Result<ChatResult, LlmError> {
        let ep = &self.chat;
        if ep.protocol == Protocol::OpenAi {
            return Err(not_enabled());
        }
        let body = ollama_chat_body(&ep.model, system, user, schema)?;
        let (status, text) = self.post(ep, "/api/chat", body).await?;
        parse_ollama_chat(status, &text)
    }

    /// Embeds `texts` in batches of 32. Callers add the `search_document: ` / `search_query: ` prefix.
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, LlmError> {
        let ep = &self.embed;
        if ep.protocol == Protocol::OpenAi {
            return Err(not_enabled());
        }
        if texts.iter().any(|t| t.chars().count() > MAX_EMBED_CHARS) {
            return Err(LlmError::InputTooLong);
        }
        let mut all = Vec::with_capacity(texts.len());
        for batch in texts.chunks(EMBED_BATCH) {
            let body = json!({"model": ep.model, "input": batch, "truncate": false});
            let (status, text) = self.post(ep, "/api/embed", body.to_string()).await?;
            if !(200..300).contains(&status) {
                return Err(http_error(status, &text));
            }
            let r: EmbedResponse = serde_json::from_str(&text)
                .map_err(|e| LlmError::Other(format!("unexpected embed response: {e}")))?;
            validate_embeddings(&r.embeddings, batch.len())?;
            all.extend(r.embeddings);
        }
        validate_embeddings(&all, texts.len())?; // also catches dimensions differing across batches
        Ok(all)
    }

    async fn post(
        &self,
        ep: &Endpoint,
        path: &str,
        body: String,
    ) -> Result<(u16, String), LlmError> {
        let net_err = |e: reqwest::Error| {
            if e.is_connect() {
                LlmError::Unreachable(ep.base_url.clone())
            } else if e.is_timeout() {
                LlmError::TimedOut
            } else {
                LlmError::Other(format!("request to {} failed: {e}", ep.base_url))
            }
        };
        let mut req = self
            .http
            .post(format!("{}{path}", ep.base_url.trim_end_matches('/')))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(key) = &ep.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req.send().await.map_err(net_err)?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(net_err)?;
        Ok((status, text))
    }
}

#[derive(Deserialize)]
struct EmbedResponse {
    embeddings: Vec<Vec<f32>>,
}

/// Rows 2, 3, 4 and 7 of the probe's error table, for any non-2xx response.
fn http_error(status: u16, body: &str) -> LlmError {
    if body.contains("exceeds the available context size")
        || body.contains("input length exceeds the context length")
    {
        return LlmError::InputTooLong;
    }
    if status == 404
        && let Some(model) = missing_model(body)
    {
        return LlmError::ModelMissing(model);
    }
    LlmError::Other(format!(
        "model server returned HTTP {status}: {}",
        body.trim()
    ))
}

/// The model name from Ollama's `{"error":"model 'X' not found"}`.
fn missing_model(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let model = v["error"]
        .as_str()?
        .strip_prefix("model '")?
        .strip_suffix("' not found")?;
    (!model.is_empty()).then(|| model.to_string())
}

pub fn parse_ollama_chat(status: u16, body: &str) -> Result<ChatResult, LlmError> {
    if !(200..300).contains(&status) {
        return Err(http_error(status, body));
    }
    // Read as a plain value so no field's shape can skip the budget check below.
    let v: Value = serde_json::from_str(body)
        .map_err(|e| LlmError::Other(format!("unexpected chat response: {e}")))?;
    let count = v["prompt_eval_count"].as_u64();
    // Row 5 runs before row 6: an over-budget prompt is InputTooLong even when cut off,
    // so the caller drops a group and retries.
    if count.is_some_and(|n| n > u64::from(MAX_PROMPT_TOKENS)) {
        return Err(LlmError::InputTooLong);
    }
    let content = v["message"]["content"].as_str().unwrap_or("");
    let thinking = v["message"]["thinking"].as_str().unwrap_or("");
    let complete = v["done"].as_bool() == Some(true)
        && v["done_reason"].as_str() == Some("stop")
        && !content.trim().is_empty()
        && !content.contains("<think>")
        && !content.contains("</think>")
        && thinking.trim().is_empty();
    if !complete {
        return Err(LlmError::Incomplete);
    }
    // Without the count the budget can't be checked, so fail closed. Fits u32: it is <= MAX_PROMPT_TOKENS.
    let prompt_tokens = count
        .ok_or_else(|| LlmError::Other("chat response has no prompt_eval_count".into()))?
        as u32;
    Ok(ChatResult {
        content: content.to_string(),
        prompt_tokens,
    })
}

pub fn validate_embeddings(v: &[Vec<f32>], expected_count: usize) -> Result<(), LlmError> {
    let bad = |msg: String| Err(LlmError::Other(format!("bad embeddings: {msg}")));
    if v.len() != expected_count {
        return bad(format!("expected {expected_count}, got {}", v.len()));
    }
    let dims = v.first().map_or(0, Vec::len);
    for (i, e) in v.iter().enumerate() {
        if e.is_empty() || e.len() != dims {
            return bad(format!("vector {i} has {} dims, expected {dims}", e.len()));
        }
        if e.iter().any(|x| !x.is_finite()) {
            return bad(format!("vector {i} has a non-finite value"));
        }
        if e.iter().all(|x| *x == 0.0) {
            return bad(format!("vector {i} is all zeros"));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    fn chat_body(done: bool, reason: &str, content: &str, prompt_eval_count: u32) -> String {
        json!({
            "done": done,
            "done_reason": reason,
            "message": {"role": "assistant", "content": content},
            "prompt_eval_count": prompt_eval_count
        })
        .to_string()
    }

    fn endpoint(protocol: Protocol, base_url: &str, model: &str) -> Endpoint {
        Endpoint {
            protocol,
            base_url: base_url.to_string(),
            model: model.to_string(),
            api_key: None,
        }
    }

    /// A model server at `url`, with the real timeout.
    pub(crate) fn llm_at(url: &str) -> Llm {
        Llm::new(
            endpoint(Protocol::Ollama, url, "m"),
            endpoint(Protocol::Ollama, url, "e"),
            ANSWER_TIMEOUT,
        )
        .unwrap()
    }

    /// Nothing listens on port 9 (discard), so connections are refused.
    pub(crate) fn dead_llm(protocol: Protocol) -> Llm {
        Llm::new(
            endpoint(protocol, "http://127.0.0.1:9", "m"),
            endpoint(protocol, "http://127.0.0.1:9", "e"),
            ANSWER_TIMEOUT,
        )
        .unwrap()
    }

    fn c1() -> &'static str {
        crate::answer::C1
    }

    #[test]
    fn chat_body_keeps_schema_key_order() {
        let body = ollama_chat_body("m", "sys", "usr", crate::answer::C1).unwrap();
        let props = &body[body.find(r#""properties""#).unwrap()..];
        let at = |k: &str| props.find(&format!("\"{k}\"")).unwrap();
        let (st, su, de) = (at("status"), at("summary"), at("declined_part"));
        assert!(st < su && su < de, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["think"], json!(false));
        assert_eq!(v["options"]["num_predict"], json!(900));
        assert_eq!(v["messages"][1]["content"], json!("usr"));
        assert!(ollama_chat_body("m", "s", "u", "{not json").is_err());
    }

    /// Test-only full check of a C1 response: keys, enum, nested item shapes, element types.
    fn check_c1(v: &Value) -> Result<(), String> {
        fn strings(v: &Value, what: &str) -> Result<(), String> {
            match v.as_array() {
                Some(a) if a.iter().all(Value::is_string) => Ok(()),
                _ => Err(format!("{what} must be an array of strings")),
            }
        }
        fn item(v: &Value, what: &str) -> Result<(), String> {
            if !(v["text"].is_string() && v["conditions"].is_string()) {
                return Err(format!("{what} needs string text and conditions"));
            }
            strings(&v["evidence"], &format!("{what}.evidence"))
        }
        // Indexing a missing key yields Null, so require presence explicitly.
        for key in [
            "status",
            "summary",
            "rules",
            "missing_facts",
            "next_step",
            "declined_part",
        ] {
            if v.get(key).is_none() {
                return Err(format!("missing {key}"));
            }
        }
        let status = v["status"].as_str().unwrap_or("");
        if !["answered", "not_covered", "needs_facts", "refused"].contains(&status) {
            return Err(format!("bad status {:?}", v["status"]));
        }
        item(&v["summary"], "summary")?;
        let rules = v["rules"].as_array().ok_or("rules must be an array")?;
        for (i, r) in rules.iter().enumerate() {
            item(r, &format!("rules[{i}]"))?;
        }
        strings(&v["missing_facts"], "missing_facts")?;
        if !v["next_step"].is_null() {
            item(&v["next_step"], "next_step")?;
        }
        if !v["declined_part"].is_boolean() {
            return Err("declined_part must be a boolean".into());
        }
        Ok(())
    }

    #[test]
    fn c1_checker_rejects_wrong_shapes() {
        let item = json!({"text": "t", "conditions": "", "evidence": ["1"]});
        let good = json!({"status": "answered", "summary": item, "rules": [item],
                          "missing_facts": [], "next_step": null, "declined_part": false});
        assert_eq!(check_c1(&good), Ok(()));
        let breaks: [(&str, Value); 6] = [
            ("status", json!("maybe")),
            ("summary", json!("a string")),
            (
                "rules",
                json!([{"text": "t", "conditions": "", "evidence": [1]}]),
            ),
            ("missing_facts", json!([1])),
            ("next_step", json!({"text": "t"})),
            ("declined_part", json!("no")),
        ];
        for (key, bad) in breaks {
            let mut v = good.clone();
            v[key] = bad;
            assert!(check_c1(&v).is_err(), "{key}");
        }
        for key in ["declined_part", "next_step"] {
            let mut missing = good.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(check_c1(&missing).is_err(), "missing {key}");
        }
    }

    const PARA: &str = "The State shall secure that the operation of the legal system promotes justice, on a basis of equal opportunity, and shall, in particular, provide free legal aid. ";

    #[tokio::test]
    async fn unreachable_server_gives_hint() {
        let err = dead_llm(Protocol::Ollama)
            .chat_json("s", "u", c1())
            .await
            .unwrap_err();
        assert_eq!(err, LlmError::Unreachable("http://127.0.0.1:9".into()));
        assert!(err.to_string().contains("Is Ollama running?"));
        assert!(err.to_string().contains("http://127.0.0.1:9"));
    }

    #[tokio::test]
    async fn slow_server_is_timed_out_not_unreachable() {
        // The OS accepts the connection into the backlog, but nothing ever answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", silent.local_addr().unwrap());
        let llm = Llm::new(
            endpoint(Protocol::Ollama, &url, "m"),
            endpoint(Protocol::Ollama, &url, "e"),
            Duration::from_millis(300),
        )
        .unwrap();
        let err = llm.chat_json("s", "u", c1()).await.unwrap_err();
        assert_eq!(err, LlmError::TimedOut);
        assert!(!err.to_string().contains("Is Ollama running?"), "{err}");
    }

    #[test]
    fn native_length_is_incomplete() {
        let r = parse_ollama_chat(200, &chat_body(true, "length", "{\"status\":", 812));
        assert_eq!(r, Err(LlmError::Incomplete));
    }

    #[test]
    fn native_not_done_is_incomplete() {
        let r = parse_ollama_chat(200, &chat_body(false, "stop", "{}", 812));
        assert_eq!(r, Err(LlmError::Incomplete));
    }

    #[test]
    fn native_empty_content_is_incomplete() {
        assert_eq!(
            parse_ollama_chat(200, &chat_body(true, "stop", "", 812)),
            Err(LlmError::Incomplete)
        );
        assert_eq!(
            parse_ollama_chat(200, &chat_body(true, "stop", "  \n", 812)),
            Err(LlmError::Incomplete)
        );
    }

    #[test]
    fn native_think_is_incomplete() {
        let r = parse_ollama_chat(200, &chat_body(true, "stop", "<think>hm</think>{}", 812));
        assert_eq!(r, Err(LlmError::Incomplete));
        let with_field = json!({
            "done": true, "done_reason": "stop", "prompt_eval_count": 812,
            "message": {"role": "assistant", "content": "{}", "thinking": "let me think"}
        });
        assert_eq!(
            parse_ollama_chat(200, &with_field.to_string()),
            Err(LlmError::Incomplete)
        );
    }

    #[test]
    fn native_ok_parses() {
        let r = parse_ollama_chat(200, &chat_body(true, "stop", "{\"a\":1}", 812)).unwrap();
        assert_eq!(r.prompt_tokens, 812);
        assert_eq!(r.content, "{\"a\":1}");
    }

    #[test]
    fn prompt_over_budget_is_input_too_long() {
        assert_eq!(
            parse_ollama_chat(200, &chat_body(true, "stop", "{}", MAX_PROMPT_TOKENS + 1)),
            Err(LlmError::InputTooLong)
        );
        assert!(parse_ollama_chat(200, &chat_body(true, "stop", "{}", MAX_PROMPT_TOKENS)).is_ok());
    }

    #[test]
    fn over_budget_beats_length() {
        let r = parse_ollama_chat(
            200,
            &chat_body(true, "length", "{", MAX_PROMPT_TOKENS + 300),
        );
        assert_eq!(r, Err(LlmError::InputTooLong));
    }

    #[test]
    fn missing_done_follows_the_error_order() {
        let over = json!({"done_reason": "length", "prompt_eval_count": MAX_PROMPT_TOKENS + 300});
        assert_eq!(
            parse_ollama_chat(200, &over.to_string()),
            Err(LlmError::InputTooLong)
        );
        let within = json!({"done_reason": "stop", "prompt_eval_count": 812,
                            "message": {"content": "{}"}});
        assert_eq!(
            parse_ollama_chat(200, &within.to_string()),
            Err(LlmError::Incomplete)
        );
        let null_done = json!({"done": null, "done_reason": "stop", "prompt_eval_count": 812,
                               "message": {"content": "{}"}});
        assert_eq!(
            parse_ollama_chat(200, &null_done.to_string()),
            Err(LlmError::Incomplete)
        );
        // Null content: over budget still wins; within budget it is incomplete.
        let null_over = json!({"done": true, "done_reason": "length", "prompt_eval_count": MAX_PROMPT_TOKENS + 300,
                               "message": {"content": null}});
        assert_eq!(
            parse_ollama_chat(200, &null_over.to_string()),
            Err(LlmError::InputTooLong)
        );
        let null_within = json!({"done": true, "done_reason": "stop", "prompt_eval_count": 812,
                                 "message": {"content": null}});
        assert_eq!(
            parse_ollama_chat(200, &null_within.to_string()),
            Err(LlmError::Incomplete)
        );
    }

    #[test]
    fn missing_prompt_count_is_an_error() {
        let body = json!({"done": true, "done_reason": "stop", "message": {"content": "{}"}});
        assert!(matches!(
            parse_ollama_chat(200, &body.to_string()),
            Err(LlmError::Other(_))
        ));
    }

    #[test]
    fn llm_error_downcasts_through_anyhow() {
        let e = anyhow::Error::from(LlmError::InputTooLong);
        assert_eq!(e.downcast_ref::<LlmError>(), Some(&LlmError::InputTooLong));
    }

    #[test]
    fn context_error_is_input_too_long() {
        // Exact texts recorded by the Task 1 probe.
        let chat = r#"{"error":"request (6008 tokens) exceeds the available context size (4096 tokens), try increasing it"}"#;
        let embed = r#"{"error":"the input length exceeds the context length"}"#;
        assert_eq!(parse_ollama_chat(400, chat), Err(LlmError::InputTooLong));
        assert_eq!(parse_ollama_chat(500, chat), Err(LlmError::InputTooLong));
        assert_eq!(http_error(400, embed), LlmError::InputTooLong);
    }

    #[test]
    fn missing_model_and_other_http_errors() {
        let e = parse_ollama_chat(404, r#"{"error":"model 'qwen9:x' not found"}"#).unwrap_err();
        assert_eq!(e, LlmError::ModelMissing("qwen9:x".into()));
        assert_eq!(
            e.to_string(),
            "model qwen9:x is not installed. Run: ollama pull qwen9:x"
        );
        // A 404 that does not name a missing model, exactly, is a plain HTTP error.
        for body in [
            r#"{"error":"model '' not found"}"#,
            r#"{"error":"model 'x' not found, try pulling it"}"#,
        ] {
            assert!(
                matches!(parse_ollama_chat(404, body), Err(LlmError::Other(_))),
                "{body}"
            );
        }
        let e = parse_ollama_chat(404, "404 page not found").unwrap_err();
        assert!(
            matches!(&e, LlmError::Other(m) if m.contains("404") && m.contains("page not found"))
        );
        let e = parse_ollama_chat(503, r#"{"error":"busy"}"#).unwrap_err();
        assert!(matches!(&e, LlmError::Other(m) if m.contains("503") && m.contains("busy")));
    }

    #[test]
    fn display_messages_are_exact() {
        assert_eq!(
            LlmError::Incomplete.to_string(),
            "the model did not finish its answer"
        );
        assert_eq!(
            LlmError::InputTooLong.to_string(),
            "the question and sources were too long for the model"
        );
        assert_eq!(
            LlmError::Unreachable("http://h:1".into()).to_string(),
            "could not reach the model server at http://h:1. Is Ollama running?"
        );
    }

    #[test]
    fn rejects_bad_vectors() {
        assert!(validate_embeddings(&[vec![0.1, 0.2], vec![0.3, 0.4]], 2).is_ok());
        assert!(validate_embeddings(&[], 0).is_ok());
        assert!(validate_embeddings(&[vec![0.0, 0.0]], 1).is_err(), "zero");
        assert!(
            validate_embeddings(&[vec![f32::NAN, 0.1]], 1).is_err(),
            "NaN"
        );
        assert!(
            validate_embeddings(&[vec![f32::INFINITY, 0.1]], 1).is_err(),
            "inf"
        );
        assert!(validate_embeddings(&[vec![0.1, 0.2]], 2).is_err(), "count");
        assert!(
            validate_embeddings(&[vec![0.1, 0.2], vec![0.3]], 2).is_err(),
            "mixed dims"
        );
        assert!(validate_embeddings(&[vec![]], 1).is_err(), "empty vector");
    }

    #[tokio::test]
    async fn embed_rejects_long_input_before_sending() {
        // The dead server proves nothing was sent: sending would give Unreachable.
        let err = dead_llm(Protocol::Ollama)
            .embed(&["x".repeat(2201)])
            .await
            .unwrap_err();
        assert_eq!(err, LlmError::InputTooLong);
        assert_eq!(dead_llm(Protocol::Ollama).embed(&[]).await, Ok(vec![]));
    }

    #[tokio::test]
    async fn openai_is_not_enabled() {
        let llm = dead_llm(Protocol::OpenAi);
        let want = LlmError::Other("openai protocol not enabled in v1.0".into());
        assert_eq!(llm.chat_json("s", "u", c1()).await, Err(want));
        assert!(Protocol::parse("bogus").is_err());
        assert_eq!(Protocol::parse("openai"), Ok(Protocol::OpenAi));
    }

    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_missing_model_message() {
        let mut llm = Llm::from_env().unwrap();
        llm.chat.model = "no-such-model:latest".into();
        let err = llm.chat_json("s", "u", c1()).await.unwrap_err();
        assert_eq!(err, LlmError::ModelMissing("no-such-model:latest".into()));
        assert!(err.to_string().contains("ollama pull no-such-model:latest"));
    }

    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_chat_json_parses_c1() {
        let llm = Llm::from_env().unwrap();
        let user = "Excerpts:\n[1] Article 21. No person shall be deprived of his life or personal liberty except according to procedure established by law.\n\nQuestion: Can the police take away my liberty without any legal procedure?";
        let r = llm
            .chat_json(
                "Answer using only the numbered excerpts. Cite excerpt numbers as evidence. Reply only with JSON matching the schema.",
                user,
                c1(),
            )
            .await
            .unwrap();
        let v: Value = serde_json::from_str(&r.content).unwrap();
        check_c1(&v).unwrap_or_else(|e| panic!("{e}: {}", r.content));
        assert!(r.prompt_tokens > 0);
    }

    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_embed_returns_vectors() {
        let llm = Llm::from_env().unwrap();
        let v = llm
            .embed(&[
                "search_document: Article 21 protects life and personal liberty.".into(),
                "search_query: can police arrest me without reason".into(),
            ])
            .await
            .unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].len(), 768);
    }

    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_oversized_request_fails() {
        let llm = Llm::from_env().unwrap();
        // 187 paragraphs gave 6,008 prompt tokens in the probe: over MAX_PROMPT_TOKENS but inside the
        // 6144 context. 230 (about 7,400) is over the context itself.
        for k in [187, 230] {
            let r = llm
                .chat_json("Reply with the single word OK.", &PARA.repeat(k), c1())
                .await;
            assert_eq!(r, Err(LlmError::InputTooLong), "{k} paragraphs");
        }
    }
}
