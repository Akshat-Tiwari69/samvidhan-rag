//! The web UI and API: one page, the help directory, and `POST /api/ask`.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use anyhow::anyhow;
use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::{Mode, answer, language_answer};
use crate::index::Index;
use crate::llm::{Llm, LlmError};
use crate::source::{Link, Source};

pub const MAX_QUESTION_CHARS: usize = 1000;
pub const EMPTY_MSG: &str = "Please type a question.";
pub const TOO_LONG_MSG: &str = "Questions are limited to 1000 characters.";
pub const JSON_ONLY_MSG: &str = "Please send the question as JSON.";
pub const BUSY_MSG: &str =
    "Another question is being answered right now. Please try again in a minute.";

pub struct AppState {
    pub index: Index,
    pub links: Vec<Link>,
    pub sources: Vec<Source>,
    pub llm: Llm,
    pub help: Value,
    /// Questions sent to the model at once; see `ask_slot`.
    pub ask_slot: tokio::sync::Semaphore,
}

/// One question at a time: the 8 GB GPU runs one answer at a time anyway, so a queued second one would
/// wait in Ollama until it timed out. It gets `BUSY_MSG` at once instead.
// ponytail: busy, not a queue; add a short bounded queue with a position shown if traffic grows.
pub fn ask_slot() -> tokio::sync::Semaphore {
    tokio::sync::Semaphore::new(1)
}

/// The help directory: every entry has the six fields as non-empty strings and an https source.
pub fn load_help(path: &Path) -> anyhow::Result<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let entries = v
        .as_array()
        .ok_or_else(|| anyhow!("{}: expected a list", path.display()))?;
    for (i, e) in entries.iter().enumerate() {
        for k in [
            "name",
            "number",
            "purpose",
            "jurisdiction",
            "source_url",
            "reviewed",
        ] {
            let ok = e[k].as_str().is_some_and(|s| !s.trim().is_empty());
            anyhow::ensure!(
                ok,
                "{} entry {i}: `{k}` must be non-empty text",
                path.display()
            );
        }
        anyhow::ensure!(
            e["source_url"].as_str().unwrap().starts_with("https://"),
            "{} entry {i}: source_url must be https",
            path.display()
        );
    }
    Ok(v)
}

pub fn validate_question(q: &str) -> Result<&str, &'static str> {
    let q = q.trim();
    if q.is_empty() {
        Err(EMPTY_MSG)
    } else if q.chars().count() > MAX_QUESTION_CHARS {
        Err(TOO_LONG_MSG)
    } else {
        Ok(q)
    }
}

/// C3 language gate: no ASCII letter at all, and at least one letter outside the Latin script.
pub fn is_non_english(q: &str) -> bool {
    static NON_LATIN_LETTER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{Alphabetic}--\p{Latin}]").unwrap());
    !q.chars().any(|c| c.is_ascii_alphabetic()) && NON_LATIN_LETTER.is_match(q)
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route("/api/help", get(help))
        .route("/api/ask", post(ask))
        .with_state(state)
}

pub async fn serve(state: Arc<AppState>, port: u16) -> anyhow::Result<()> {
    // ponytail: loopback only; deployment (and its proxy) decides the public address later.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("Serving on http://127.0.0.1:{port}");
    axum::serve(listener, router(state)).await?;
    Ok(())
}

const PAGE: &str = include_str!("../static/index.html");

#[derive(Deserialize)]
struct AskRequest {
    question: String,
}

fn error(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

async fn help(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(state.help.clone())
}

/// What a model failure may say to the public. `Other` can carry an upstream body, so it stays in the log.
fn public_message(e: &LlmError) -> String {
    // No catch-all: a new variant must decide whether its text is safe to show.
    match e {
        LlmError::Unreachable(_)
        | LlmError::TimedOut
        | LlmError::Incomplete
        | LlmError::InputTooLong => e.to_string(),
        LlmError::ModelMissing(_) => {
            "a model this tool needs is not installed on the server".into()
        }
        LlmError::Other(_) => "the model server returned an error".into(),
    }
}

/// Takes raw bytes so a malformed body gets the same `{"error"}` shape as an empty question.
async fn ask(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    // A JSON content type forces a CORS preflight, so other sites can't spend the local model.
    let is_json = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.trim()
                .to_ascii_lowercase()
                .starts_with("application/json")
        });
    if !is_json {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, JSON_ONLY_MSG);
    }
    let question = serde_json::from_slice::<AskRequest>(&body)
        .map(|r| r.question)
        .unwrap_or_default();
    let q = match validate_question(&question) {
        Ok(q) => q,
        Err(msg) => return error(StatusCode::BAD_REQUEST, msg),
    };
    if is_non_english(q) {
        return Json(language_answer()).into_response();
    }
    let s = &*state;
    // Held until the answer is done or the client goes away (the future is dropped).
    let Ok(_slot) = s.ask_slot.try_acquire() else {
        return error(StatusCode::SERVICE_UNAVAILABLE, BUSY_MSG);
    };    match answer(&s.index, &s.links, &s.sources, &s.llm, q, Mode::Expanded).await {
        Ok(mut a) => {
            a.retrieval = None;
            Json(a).into_response()
        }
        Err(e) => match e.downcast_ref::<LlmError>() {
            Some(llm) => {
                eprintln!("ask failed: {llm}");
                error(StatusCode::SERVICE_UNAVAILABLE, &public_message(llm))
            }
            None => {
                eprintln!("ask failed: {e:#}");
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong. Please try again.",
                )
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::{LANGUAGE_MSG, NO_SUPPORT_MSG};
    use crate::llm::Protocol;
    use crate::llm::tests::{dead_llm, llm_at};
    use crate::source::tests::data;
    use crate::source::{load_links, load_sources, load_units};
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    /// The full corpus with no embeddings and a model server that refuses every connection.
    fn state() -> Arc<AppState> {
        state_with(dead_llm(Protocol::Ollama))
    }

    fn state_with(llm: Llm) -> Arc<AppState> {
        let sources = load_sources(&data("sources.json")).unwrap();
        let units = load_units(
            &[&data("constitution.json"), &data("coverage.json")],
            &sources,
        )
        .unwrap();
        let links = load_links(&data("links.json"), &units).unwrap();
        Arc::new(AppState {
            index: Index {
                embed_model: "nomic-embed-text:v1.5".into(),
                units,
                entries: vec![],
            },
            links,
            sources,
            llm,
            help: load_help(&data("help.json")).unwrap(),
            ask_slot: ask_slot(),
        })
    }

    async fn call(req: Request<Body>) -> (StatusCode, Value, String) {
        let resp = router(state()).oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::Null),
            text,
        )
    }

    fn ask(question: &str) -> Request<Body> {
        Request::post("/api/ask")
            .header("content-type", "application/json")
            .body(Body::from(json!({ "question": question }).to_string()))
            .unwrap()
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(validate_question(""), Err(EMPTY_MSG));
        assert_eq!(validate_question(" \n\t "), Err(EMPTY_MSG));
    }

    #[test]
    fn rejects_too_long() {
        assert_eq!(validate_question(&"a".repeat(1001)), Err(TOO_LONG_MSG));
        assert!(validate_question(&"a".repeat(1000)).is_ok());
    }

    #[test]
    fn accepts_hindi_length_by_chars() {
        let q = "क".repeat(600); // 1,800 bytes, 600 characters
        assert_eq!(validate_question(&q), Ok(q.as_str()));
    }

    #[test]
    fn trims() {
        assert_eq!(
            validate_question("  Can I protest?\n"),
            Ok("Can I protest?")
        );
    }

    #[test]
    fn is_non_english_cases() {
        assert!(is_non_english("मेरा किराया"));
        assert!(
            !is_non_english("Article 21 मेरा"),
            "mixed script goes through"
        );
        assert!(!is_non_english(""));
        assert!(!is_non_english("¿Qué?"), "Latin letters are not blocked");
        assert!(!is_non_english("21 ?"), "no letters at all");
        assert!(!is_non_english("Ｈｅｌｌｏ"), "fullwidth Latin is English");
        assert!(!is_non_english("\u{1DF00}"), "Latin Extended-G is Latin");
    }

    #[test]
    fn help_entries_are_validated() {
        let p =
            crate::source::tests::tmp_json("help-bad", &json!([{ "name": "X", "number": "1" }]));
        assert!(load_help(&p).is_err());
        let p = crate::source::tests::tmp_json(
            "help-http",
            &json!([{ "name": "X", "number": "1", "purpose": "p", "jurisdiction": "j",
                      "source_url": "http://example.org", "reviewed": "2026-12-08" }]),
        );
        assert!(load_help(&p).is_err(), "sources must be https");
    }

    #[tokio::test]
    async fn api_empty_question_is_400() {
        let (status, body, _) = call(ask("   ")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "error": EMPTY_MSG }));
        let (status, body, _) = call(ask(&"a".repeat(1001))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "error": TOO_LONG_MSG }));
    }

    #[test]
    fn public_message_hides_upstream_body() {
        let body = "upstream said: call 98765 43210";
        assert!(!public_message(&LlmError::Other(body.into())).contains("98765"));
        assert!(!public_message(&LlmError::ModelMissing(body.into())).contains("98765"));
        assert!(
            public_message(&LlmError::Unreachable("http://x".into()))
                .contains("Is Ollama running?")
        );
        assert!(public_message(&LlmError::TimedOut).contains("try again"));
    }

    #[tokio::test]
    async fn handler_holds_its_slot_while_the_model_works() {
        // A model server that accepts and never answers, so the first ask stays inside `answer`.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let s = state_with(llm_at(&format!("http://{}", silent.local_addr().unwrap())));
        let first = tokio::spawn(router(s.clone()).oneshot(ask("Can I protest?")));
        for _ in 0..1000 {
            if s.ask_slot.available_permits() == 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(
            s.ask_slot.available_permits(),
            0,
            "the first ask took the slot"
        );
        let resp = router(s.clone()).oneshot(ask("Can I vote?")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": BUSY_MSG })
        );
        // Still held while the model works; freed when the client goes away.
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        assert_eq!(s.ask_slot.available_permits(), 0);
        first.abort();
        let _ = first.await;
        assert_eq!(s.ask_slot.available_permits(), 1);
    }

    #[tokio::test]
    async fn api_ask_while_another_runs_is_503_busy() {
        let s = state();
        let running = s.ask_slot.try_acquire().unwrap();
        let resp = router(s.clone())
            .oneshot(ask("Can I protest?"))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body, json!({ "error": BUSY_MSG }));
        // A question that needs no model is still answered while busy.
        let resp = router(s.clone()).oneshot(ask("मेरा मकान")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        // Once the running ask ends, and after a failed ask, the slot is free again.
        drop(running);
        for _ in 0..2 {
            let resp = router(s.clone())
                .oneshot(ask("Can I protest?"))
                .await
                .unwrap();
            let bytes = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            let msg = body["error"].as_str().unwrap();
            assert!(msg.contains("Is Ollama running?"), "{msg}");
        }
    }

    #[tokio::test]
    async fn api_wrong_media_type_is_415() {
        // The model server is dead, so reaching it would be a 503.
        let body = json!({ "question": "Can I protest?" }).to_string();
        for ct in [None, Some("text/plain")] {
            let mut req = Request::post("/api/ask");
            if let Some(ct) = ct {
                req = req.header("content-type", ct);
            }
            let (status, body, _) = call(req.body(Body::from(body.clone())).unwrap()).await;
            assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{ct:?}");
            assert_eq!(body, json!({ "error": JSON_ONLY_MSG }));
        }
    }

    #[tokio::test]
    async fn api_bad_json_is_400() {
        let req = Request::post("/api/ask")
            .header("content-type", "application/json")
            .body(Body::from("{"))
            .unwrap();
        let (status, body, _) = call(req).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "error": EMPTY_MSG }));
    }

    #[tokio::test]
    async fn api_help_lists_15100_and_112() {
        let (status, body, _) = call(Request::get("/api/help").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::OK);
        let numbers: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["number"].as_str().unwrap())
            .collect();
        assert_eq!(numbers, ["15100", "112"]);
    }

    #[tokio::test]
    async fn api_hindi_question_returns_language_msg() {
        // The model server is dead (port 9), so any model call would make this a 503.
        let (status, body, _) = call(ask("मेरा मकान मालिक जमा राशि वापस नहीं कर रहा")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], json!("not_covered"));
        assert_eq!(body["server_message"], json!(LANGUAGE_MSG));
        assert_eq!(body["summary"], Value::Null);
        for k in ["rules", "missing_facts", "excerpts"] {
            assert_eq!(body[k], json!([]), "{k}");
        }
        assert!(
            body.get("retrieval").is_none(),
            "retrieval is never in the API payload"
        );
    }

    #[tokio::test]
    async fn api_model_down_is_503_with_its_message() {
        let (status, body, _) = call(ask("Can the government stop me from protesting?")).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        let msg = body["error"].as_str().unwrap();
        assert!(msg.contains("Is Ollama running?"), "{msg}");
        assert!(!msg.contains(NO_SUPPORT_MSG));
    }

    #[tokio::test]
    async fn page_has_disclaimer_and_safe_rendering() {
        let (status, _, html) = call(Request::get("/").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("This tool gives legal information, not legal advice, and can be wrong. It covers only the Constitution of India for now. For help with a real problem, contact free legal aid (below) or a lawyer."));
        assert!(html.contains(r#"aria-live="polite""#));
        assert!(html.contains(r#"<label for="question""#));
        // Bundles: the page's headings match the CLI and the eval sheet.
        for s in [crate::answer::BUNDLES_HEADING, crate::answer::LIMITS_LABEL] {
            assert!(html.contains(&format!("\"{s}\"")), "{s}");
        }
        // Model output reaches the page only through textContent.
        assert!(
            !html.contains("innerHTML")
                && !html.contains("insertAdjacentHTML")
                && !html.contains("document.write")
        );
    }
}
