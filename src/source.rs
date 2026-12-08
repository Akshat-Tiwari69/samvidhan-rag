//! Source units, links and sources (C4): types, loading and validation.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Heading,
    Operative,
    Proviso,
    Explanation,
    Illustration,
    Exception,
    TableRow,
    Coverage,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Amendment,
    Pending,
    Other,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub kind: NoteKind,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)] // a typo or stale field in reviewed data fails loudly
pub struct Unit {
    pub addr: String,
    pub parent: Option<String>,
    pub law: String,
    pub label: String,
    pub title: String,
    pub part: Option<String>,
    pub kind: Kind,
    pub text: String,
    pub notes: Vec<Note>,
    pub pages: [u32; 2],
    pub source: String,
}

/// `from` qualifies `to`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)] // a typo or stale field in reviewed data fails loudly
pub struct Link {
    pub from: String,
    pub to: String,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)] // a typo or stale field in reviewed data fails loudly
pub struct Source {
    pub id: String,
    pub title: String,
    pub url: String,
    pub sha256: Option<String>,
    pub edition_date: String,
    pub coverage: String,
    pub kind: String,
    pub exclusions: Vec<String>,
}

pub const MAX_UNIT_CHARS: usize = 6000;
pub const MAX_SEGMENT_CHARS: usize = 2000;

/// The client's cap on one embed input (Global Constraints; enforced in `llm::embed`).
pub const MAX_EMBED_CHARS: usize = 2200;
/// Chars a segment adds around `label` + `title`: "search_document: " (17), " — " (3), "\n" (1).
const HEADER_OVERHEAD: usize = 21;
/// Longest `label` + `title`, so header + a full chunk is at most `MAX_EMBED_CHARS` (179).
const MAX_HEADER_CHARS: usize = MAX_EMBED_CHARS - MAX_SEGMENT_CHARS - HEADER_OVERHEAD;

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> anyhow::Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn load_sources(path: &Path) -> anyhow::Result<Vec<Source>> {
    let sources: Vec<Source> = read_json(path)?;
    let mut ids = HashSet::new();
    for s in &sources {
        let id = &s.id;
        ensure!(ids.insert(id.as_str()), "duplicate source id {id}");
        ensure!(
            s.kind == "law" || s.kind == "routing_guidance",
            "source {id}: kind must be law or routing_guidance, got {:?}",
            s.kind
        );
        ensure!(
            s.url.starts_with("https://"),
            "source {id}: url must be https"
        );
        if s.url.ends_with(".pdf") {
            let ok = s
                .sha256
                .as_deref()
                .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
            ensure!(ok, "source {id}: a PDF needs its 64-hex sha256");
        }
    }
    Ok(sources)
}

pub fn load_units(paths: &[&Path], sources: &[Source]) -> anyhow::Result<Vec<Unit>> {
    let mut units: Vec<Unit> = Vec::new();
    for p in paths {
        units.extend(read_json::<Vec<Unit>>(p)?);
    }
    let source_kinds: HashMap<&str, &str> = sources
        .iter()
        .map(|s| (s.id.as_str(), s.kind.as_str()))
        .collect();
    let mut addrs = HashSet::new();
    for u in &units {
        ensure!(
            addrs.insert(u.addr.as_str()),
            "duplicate unit addr {}",
            u.addr
        );
    }
    for u in &units {
        let a = &u.addr;
        let Some(&source_kind) = source_kinds.get(u.source.as_str()) else {
            bail!("{a}: unknown source {:?}", u.source);
        };
        if let Some(parent) = &u.parent {
            ensure!(
                addrs.contains(parent.as_str()),
                "{a}: parent {parent} does not exist"
            );
            ensure!(
                a.starts_with(&format!("{parent}/")),
                "{a}: addr must extend its parent {parent}"
            );
        }
        ensure!(
            u.text.chars().count() <= MAX_UNIT_CHARS,
            "{a}: text is over {MAX_UNIT_CHARS} chars; split it structurally"
        );
        ensure!(
            u.label.chars().count() + u.title.chars().count() <= MAX_HEADER_CHARS,
            "{a}: label and title together are over {MAX_HEADER_CHARS} chars"
        );
        if u.kind == Kind::Heading {
            ensure!(u.text.is_empty(), "{a}: a heading unit is title-only");
        } else {
            ensure!(!u.text.trim().is_empty(), "{a}: text is empty");
        }
        if u.kind == Kind::Coverage {
            ensure!(
                source_kind == "routing_guidance",
                "{a}: a coverage unit's source must be routing_guidance"
            );
            ensure!(
                u.pages == [0, 0],
                "{a}: a coverage unit has no pages; use [0, 0]"
            );
        } else {
            ensure!(
                source_kind == "law",
                "{a}: source {} is not a law",
                u.source
            );
            ensure!(
                a.starts_with(&format!("{}/", u.source)),
                "{a}: addr must start with its source id"
            );
            ensure!(
                1 <= u.pages[0] && u.pages[0] <= u.pages[1],
                "{a}: bad pages {:?}",
                u.pages
            );
        }
    }
    Ok(units)
}

pub fn load_links(path: &Path, units: &[Unit]) -> anyhow::Result<Vec<Link>> {
    let links: Vec<Link> = read_json(path)?;
    let addrs: HashSet<&str> = units.iter().map(|u| u.addr.as_str()).collect();
    let mut pairs = HashSet::new();
    for l in &links {
        for end in [&l.from, &l.to] {
            ensure!(
                addrs.contains(end.as_str()),
                "link {} -> {}: no unit {end}",
                l.from,
                l.to
            );
        }
        ensure!(
            l.from != l.to,
            "link {}: a unit can't qualify itself",
            l.from
        );
        ensure!(
            pairs.insert((&l.from, &l.to)),
            "duplicate link {} -> {}",
            l.from,
            l.to
        );
    }
    Ok(links)
}

/// Embedding inputs for one unit: `search_document: {label} — {title}\n{chunk}`.
/// Pending notes are never sent; other notes follow the text.
pub fn segments(u: &Unit) -> Vec<String> {
    let header = format!("search_document: {} — {}", u.label, u.title);
    if u.kind == Kind::Heading {
        return vec![header];
    }
    let mut body = u.text.clone();
    for n in u.notes.iter().filter(|n| n.kind != NoteKind::Pending) {
        body.push_str("\nNote: ");
        body.push_str(&n.text);
    }
    chunks(&body, MAX_SEGMENT_CHARS)
        .into_iter()
        .map(|c| format!("{header}\n{c}"))
        .collect()
}

/// Greedy whitespace split into chunks of at most `max` chars; a longer word is cut by chars.
fn chunks(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0;
    for word in text.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        for piece in chars.chunks(max) {
            if cur_len > 0 && cur_len + 1 + piece.len() > max {
                out.push(std::mem::take(&mut cur));
                cur_len = 0;
            }
            if cur_len > 0 {
                cur.push(' ');
                cur_len += 1;
            }
            cur.extend(piece);
            cur_len += piece.len();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Writes `v` as JSON to a per-process temp file and returns its path.
    pub(crate) fn tmp_json(name: &str, v: &impl Serialize) -> PathBuf {
        let p = std::env::temp_dir().join(format!("samvidhan-{}-{name}.json", std::process::id()));
        std::fs::write(&p, serde_json::to_vec(v).unwrap()).unwrap();
        p
    }

    pub(crate) fn data(file: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(file)
    }

    fn source(id: &str, kind: &str) -> Source {
        Source {
            id: id.into(),
            title: id.into(),
            url: format!("https://example.gov.in/{id}"),
            sha256: None,
            edition_date: "2026-05-01".into(),
            coverage: String::new(),
            kind: kind.into(),
            exclusions: vec![],
        }
    }

    pub(crate) fn sources() -> Vec<Source> {
        vec![source("coi", "law"), source("rt", "routing_guidance")]
    }

    pub(crate) fn unit(addr: &str, parent: Option<&str>, text: &str) -> Unit {
        Unit {
            addr: addr.into(),
            parent: parent.map(Into::into),
            law: "Constitution of India".into(),
            label: addr.into(),
            title: "Title".into(),
            part: None,
            kind: Kind::Operative,
            text: text.into(),
            notes: vec![],
            pages: [1, 1],
            source: "coi".into(),
        }
    }

    fn cov(addr: &str) -> Unit {
        Unit {
            law: "Coverage map".into(),
            kind: Kind::Coverage,
            pages: [0, 0],
            source: "rt".into(),
            ..unit(addr, None, "routing text")
        }
    }

    fn load(name: &str, units: &[Unit]) -> anyhow::Result<Vec<Unit>> {
        let p = tmp_json(name, &units);
        load_units(&[&p], &sources())
    }

    fn err(r: anyhow::Result<Vec<Unit>>) -> String {
        format!("{:#}", r.unwrap_err())
    }

    #[test]
    fn load_rejects_duplicate_addr() {
        let u = unit("coi/art14", None, "x");
        assert!(err(load("dup", &[u.clone(), u])).contains("duplicate"));
    }

    #[test]
    fn load_rejects_missing_parent() {
        let u = unit("coi/art19/cl1", Some("coi/art19"), "x");
        assert!(err(load("parent", &[u])).contains("parent"));
    }

    #[test]
    fn load_rejects_unknown_source() {
        let u = Unit {
            source: "nope".into(),
            ..unit("nope/art1", None, "x")
        };
        assert!(err(load("source", &[u])).contains("source"));
    }

    #[test]
    fn load_rejects_oversized_unit() {
        let u = unit("coi/art1", None, &"a".repeat(MAX_UNIT_CHARS + 1));
        assert!(err(load("big", &[u])).contains("6000"));
        assert!(
            load(
                "fits",
                &[unit("coi/art1", None, &"a".repeat(MAX_UNIT_CHARS))]
            )
            .is_ok()
        );
    }

    #[test]
    fn links_must_resolve() {
        let units = vec![
            unit("coi/art19/cl2", None, "x"),
            unit("coi/art19/cl1", None, "y"),
        ];
        let good = tmp_json(
            "link-good",
            &serde_json::json!([{"from": "coi/art19/cl2", "to": "coi/art19/cl1", "why": "w"}]),
        );
        assert_eq!(load_links(&good, &units).unwrap().len(), 1);
        let bad = tmp_json(
            "link-bad",
            &serde_json::json!([{"from": "coi/art19/cl2", "to": "coi/art99", "why": "w"}]),
        );
        assert!(format!("{:#}", load_links(&bad, &units).unwrap_err()).contains("coi/art99"));
    }

    #[test]
    fn coverage_units_need_routing_source() {
        assert!(load("cov-ok", &[cov("coverage/rent")]).is_ok());
        let cov_on_law = Unit {
            source: "coi".into(),
            ..cov("coi/rent")
        };
        assert!(err(load("cov-law", &[cov_on_law])).contains("routing_guidance"));
        let law_on_route = Unit {
            source: "rt".into(),
            ..unit("rt/art1", None, "x")
        };
        assert!(err(load("law-route", &[law_on_route])).contains("not a law"));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let mut v = serde_json::to_value([unit("coi/art14", None, "x")]).unwrap();
        v[0]["terms"] = serde_json::json!(["rent"]);
        let p = tmp_json("unknown-field", &v);
        let e = format!("{:#}", load_units(&[&p], &sources()).unwrap_err());
        assert!(e.contains("unknown field"), "{e}");
    }

    #[test]
    fn real_data_loads() {
        let sources = load_sources(&data("sources.json")).unwrap();
        let (seed, coverage) = (data("seed.json"), data("coverage.json"));
        let units = load_units(&[&seed, &coverage], &sources).unwrap();
        assert!(units.iter().any(|u| u.addr == "coi/art19/cl1/b"));
        assert!(units.iter().filter(|u| u.kind == Kind::Coverage).count() >= 7);
        assert_eq!(load_links(&data("links.json"), &units).unwrap().len(), 6);
    }

    #[test]
    fn segments_exclude_pending_notes() {
        let u = Unit {
            notes: vec![
                Note {
                    kind: NoteKind::Pending,
                    text: "PENDINGTEXT".into(),
                },
                Note {
                    kind: NoteKind::Amendment,
                    text: "AMENDTEXT".into(),
                },
            ],
            ..unit("coi/art22/cl1", None, "body")
        };
        let all = segments(&u).join("\n");
        assert!(all.contains("AMENDTEXT") && all.contains("body"));
        assert!(!all.contains("PENDINGTEXT"));
    }

    #[test]
    fn heading_is_one_label_title_segment() {
        let u = Unit {
            kind: Kind::Heading,
            label: "Art. 19".into(),
            title: "Freedom".into(),
            ..unit("coi/art19", None, "")
        };
        assert_eq!(
            segments(&u),
            vec!["search_document: Art. 19 — Freedom".to_string()]
        );
    }

    #[test]
    fn longest_header_and_chunk_fit_the_embed_cap() {
        let room = MAX_HEADER_CHARS - 1;
        let u = Unit {
            label: "L".into(),
            title: "t".repeat(room),
            ..unit("coi/art1", None, &"y".repeat(MAX_UNIT_CHARS))
        };
        assert!(load("max-header", std::slice::from_ref(&u)).is_ok());
        let longest = segments(&u)
            .iter()
            .map(|s| s.chars().count())
            .max()
            .unwrap();
        assert_eq!(longest, MAX_EMBED_CHARS);
        let over = Unit {
            title: "t".repeat(room + 1),
            ..u
        };
        assert!(err(load("over-header", &[over])).contains("label and title"));
    }

    #[test]
    fn segments_fit() {
        let sources = load_sources(&data("sources.json")).unwrap();
        let mut units =
            load_units(&[&data("seed.json"), &data("coverage.json")], &sources).unwrap();
        let words = "liberty ".repeat(MAX_UNIT_CHARS / 8);
        units.push(unit("coi/big", None, &words));
        units.push(unit("coi/oneword", None, &"x".repeat(MAX_UNIT_CHARS)));
        for u in &units {
            for s in segments(u) {
                assert!(s.starts_with("search_document: "), "{s}");
                assert!(
                    s.chars().count() <= MAX_EMBED_CHARS,
                    "{} is {} chars",
                    u.addr,
                    s.len()
                );
            }
        }
    }
}
