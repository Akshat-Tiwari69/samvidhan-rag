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
    /// From the reviewed data/status.json: the text is not (fully) in force.
    Status,
    /// From the reviewed data/status.json: the wording in force, sent to the model instead of the text.
    InForce,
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

/// A reviewed relation: `from` is sent with `to` (see `LinkKind`).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)] // a typo or stale field in reviewed data fails loudly
pub struct Link {
    pub from: String,
    pub to: String,
    pub why: String,
    #[serde(default)]
    pub kind: LinkKind,
    /// Reviewed: `from` is a required limit of `to`, shown whenever `to` is (Expanded; see `answer::enforce`).
    #[serde(default)]
    pub always_show: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    /// `from` is an exception or limit on `to`: a hit on `from` anchors `to`, and Expanded sends `from` with `to`.
    #[default]
    Qualifier,
    /// `from` limits a whole class of rules (Art. 37 for Part IV): Expanded sends it with each `to`, but a hit
    /// on `from` stays its own rule instead of anchoring every `to`.
    Scope,
    /// `from` is a related protection, not a limit: Expanded sends it with `to`, tagged as related, one hop only.
    Companion,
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
    // A companion joins its target's group, so its own qualifiers arrive only if they also qualify the target.
    let qualifies = |from: &str, to: &str| {
        links
            .iter()
            .any(|x| x.kind == LinkKind::Qualifier && x.from == from && x.to == to)
    };
    for l in links.iter().filter(|l| l.kind == LinkKind::Companion) {
        for q in links
            .iter()
            .filter(|q| q.kind == LinkKind::Qualifier && q.to == l.from)
        {
            ensure!(
                qualifies(&q.from, &l.to),
                "companion {} -> {}: {} qualifies {} but not {}, so it would not be sent",
                l.from,
                l.to,
                q.from,
                l.from,
                l.to
            );
        }
    }
    Ok(links)
}

/// The served corpus: `constitution.json` and `coverage.json` in `dir`, with `status.json` applied.
pub fn load_corpus(dir: &Path, sources: &[Source]) -> anyhow::Result<Vec<Unit>> {
    let mut units = load_units(
        &[&dir.join("constitution.json"), &dir.join("coverage.json")],
        sources,
    )?;
    apply_status(&dir.join("status.json"), &mut units)?;
    Ok(units)
}

/// A reviewed warning for provisions the edition still prints but that are not (fully) in force.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // a typo or stale field in reviewed data fails loudly
struct Status {
    addrs: Vec<String>,
    note: String,
    /// The reviewed wording in force, for a single partly valid unit.
    #[serde(default)]
    text_in_force: Option<String>,
    reviewed: String,
}

/// Puts each `data/status.json` note first on its units. A wholly "Not in force" provision is noted on
/// all its descendants too, so no part of it is shown or sent without the warning; a partial or
/// "as printed" status covers only the listed unit, whose provisos stay valid.
pub fn apply_status(path: &Path, units: &mut [Unit]) -> anyhow::Result<()> {
    let statuses: Vec<Status> = read_json(path)?;
    let mut noted = HashSet::new();
    for s in &statuses {
        ensure!(
            [
                "Not in force: ",
                "Not in force as printed: ",
                "Partly not in force: "
            ]
            .iter()
            .any(|p| s.note.starts_with(p)),
            "status note must start \"Not in force\" or \"Partly not in force\": {}",
            s.note
        );
        let date = s.reviewed.as_bytes();
        ensure!(
            date.len() == 10
                && s.reviewed
                    .chars()
                    .enumerate()
                    .all(|(i, c)| if i == 4 || i == 7 {
                        c == '-'
                    } else {
                        c.is_ascii_digit()
                    }),
            "status reviewed date must be YYYY-MM-DD: {}",
            s.reviewed
        );
        let wholly = s.note.starts_with("Not in force: ");
        ensure!(
            s.text_in_force.is_none() || (!wholly && s.addrs.len() == 1),
            "status text_in_force needs one partly valid unit: {:?}",
            s.addrs
        );
        for a in &s.addrs {
            ensure!(units.iter().any(|u| &u.addr == a), "status: no unit {a}");
            let prefix = format!("{a}/");
            for u in units
                .iter_mut()
                .filter(|u| &u.addr == a || (wholly && u.addr.starts_with(&prefix)))
            {
                ensure!(
                    noted.insert(u.addr.clone()),
                    "status: {} is noted twice",
                    u.addr
                );
                u.notes.insert(
                    0,
                    Note {
                        kind: NoteKind::Status,
                        text: s.note.clone(),
                    },
                );
                if let Some(t) = &s.text_in_force {
                    u.notes.insert(
                        1,
                        Note {
                            kind: NoteKind::InForce,
                            text: t.clone(),
                        },
                    );
                }
            }
        }
    }
    Ok(())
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
    fn companion_must_not_carry_a_qualified_rule() {
        // 19(1) has a qualifier (19(2)); a companion would send it without that limit.
        let units = vec![
            unit("coi/art19/cl2", None, "x"),
            unit("coi/art19/cl1", None, "y"),
            unit("coi/art17", None, "z"),
        ];
        let bad = tmp_json(
            "companion-qualified",
            &serde_json::json!([
                {"from": "coi/art19/cl2", "to": "coi/art19/cl1", "why": "w"},
                {"from": "coi/art19/cl1", "to": "coi/art17", "why": "w", "kind": "companion"}
            ]),
        );
        let e = format!("{:#}", load_links(&bad, &units).unwrap_err());
        assert!(e.contains("coi/art19/cl1") && e.contains("qualif"), "{e}");
    }

    #[test]
    fn companion_may_share_its_qualifiers_with_its_target() {
        // 22(3) qualifies both 22(1) and 22(2), so the companion 22(2) never arrives without it.
        let units = vec![
            unit("coi/art22/cl1", None, "x"),
            unit("coi/art22/cl2", None, "y"),
            unit("coi/art22/cl3", None, "z"),
        ];
        let ok = tmp_json(
            "companion-shared",
            &serde_json::json!([
                {"from": "coi/art22/cl3", "to": "coi/art22/cl1", "why": "w", "always_show": true},
                {"from": "coi/art22/cl3", "to": "coi/art22/cl2", "why": "w", "always_show": true},
                {"from": "coi/art22/cl2", "to": "coi/art22/cl1", "why": "w", "kind": "companion", "always_show": true}
            ]),
        );
        let links = load_links(&ok, &units).unwrap();
        assert!(links.iter().all(|l| l.always_show));
        assert!(
            serde_json::from_value::<Link>(serde_json::json!({"from": "a", "to": "b", "why": "w"}))
                .is_ok_and(|l| !l.always_show)
        );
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
        let (corpus, coverage) = (data("constitution.json"), data("coverage.json"));
        let units = load_units(&[&corpus, &coverage], &sources).unwrap();
        assert!(units.iter().any(|u| u.addr == "coi/art19/cl1/b"));
        assert!(units.iter().filter(|u| u.kind == Kind::Coverage).count() >= 7);
        assert_eq!(load_links(&data("links.json"), &units).unwrap().len(), 60);
    }

    #[test]
    fn status_notes_reach_every_descendant() {
        let sources = load_sources(&data("sources.json")).unwrap();
        let mut units = load_units(&[&data("constitution.json")], &sources).unwrap();
        apply_status(&data("status.json"), &mut units).unwrap();
        let first = |a: &str| {
            let u = units.iter().find(|u| u.addr == a).unwrap();
            u.notes.first().map(|n| n.text.clone()).unwrap_or_default()
        };
        for a in [
            "coi/art368/cl4",
            "coi/art368/cl5",
            "coi/art124A",
            "coi/art124A/cl1",
            "coi/art124C",
            "coi/art124/cl2",
            "coi/art217/cl1",
            "coi/art370",
            "coi/art370/cl1/proviso1",
            "coi/art371D/cl5",
            "coi/sch10/para7",
        ] {
            assert!(first(a).starts_with("Not in force"), "{a}: {}", first(a));
        }
        for a in ["coi/art31C", "coi/art168/cl1"] {
            assert!(first(a).starts_with("Partly not in force"), "{a}");
        }
        // a partial or "as printed" status covers only its listed clause: these provisos are valid
        for a in [
            "coi/art368/cl1",
            "coi/art124",
            "coi/art21",
            "coi/sch10/para6",
            "coi/art124/cl2/proviso1",
            "coi/art31C/proviso1",
        ] {
            assert!(!first(a).contains("in force"), "{a}: {}", first(a));
        }
    }

    #[test]
    fn status_rejects_bad_entries() {
        let mut units = vec![
            unit("coi/art1", None, "x"),
            unit("coi/art1/cl1", Some("coi/art1"), "y"),
        ];
        let ok =
            r#"[{"addrs": ["coi/art1"], "note": "Not in force: x.", "reviewed": "2026-12-08"}]"#;
        for (bad, why) in [
            (ok.replace("coi/art1\"]", "coi/art9\"]"), "no unit"),
            (ok.replace("Not in force", "Gone"), "must start"),
            (ok.replace("2026-12-08", "soon"), "reviewed"),
            (
                ok.replace("coi/art1\"]", "coi/art1\", \"coi/art1/cl1\"]"),
                "twice",
            ),
            (
                ok.replace(r#""reviewed""#, r#""text_in_force": "x", "reviewed""#),
                "text_in_force",
            ),
            (
                ok.replace(
                    r#""Not in force: x.""#,
                    r#""Partly not in force: x.", "text_in_force": "x""#,
                )
                .replace(r#"["coi/art1"]"#, r#"["coi/art1", "coi/art1/cl1"]"#),
                "text_in_force",
            ),
        ] {
            let p = tmp_json(
                why.split(' ').next().unwrap(),
                &serde_json::from_str::<serde_json::Value>(&bad).unwrap(),
            );
            let e = apply_status(&p, &mut units.clone())
                .unwrap_err()
                .to_string();
            assert!(e.contains(why), "{why}: {e}");
        }
        let p = tmp_json(
            "status-ok",
            &serde_json::from_str::<serde_json::Value>(ok).unwrap(),
        );
        apply_status(&p, &mut units).unwrap();
        assert_eq!(units[1].notes[0].text, "Not in force: x.");
    }

    #[test]
    fn nested_proviso_stays_with_its_sub_clause() {
        // The proviso to Art. 22(4)(a) sits between (a) and "; or (b)": it stays in 22(4)'s text, so it is
        // always sent with the rule it limits (see AUDIT.md).
        let sources = load_sources(&data("sources.json")).unwrap();
        let units = load_units(&[&data("constitution.json")], &sources).unwrap();
        let text = &units
            .iter()
            .find(|u| u.addr == "coi/art22/cl4")
            .unwrap()
            .text;
        let (a, p, b) = (
            text.find("\n(a) ").unwrap(),
            text.find("\nProvided that nothing in this sub-clause")
                .unwrap(),
            text.find("; or\n(b) ").unwrap(),
        );
        assert!(a < p && p < b, "{text}");
        assert!(
            units
                .iter()
                .all(|u| u.parent.as_deref() != Some("coi/art22/cl4"))
        );
    }

    #[test]
    fn full_corpus_shape() {
        let sources = load_sources(&data("sources.json")).unwrap();
        // load_units checks unique addrs, parents, sources, MAX_UNIT_CHARS and header length
        let units = load_units(
            &[&data("constitution.json"), &data("coverage.json")],
            &sources,
        )
        .unwrap();
        let by: HashMap<&str, &Unit> = units.iter().map(|u| (u.addr.as_str(), u)).collect();
        for a in [
            "preamble", "art1", "art14", "art19", "art21", "art21A", "art22", "art32",
        ] {
            assert!(
                by.contains_key(format!("coi/{a}").as_str()),
                "coi/{a} missing"
            );
        }
        for a in [
            "art51A", "art243ZI", "art243ZT", "art300A", "art370", "art371-I", "art395",
        ] {
            assert!(
                by.contains_key(format!("coi/{a}").as_str()),
                "coi/{a} missing"
            );
        }
        let schedules = units
            .iter()
            .filter(|u| u.parent.is_none() && u.addr.starts_with("coi/sch"))
            .count();
        assert_eq!(schedules, 12);
        assert!(by.contains_key("coi/sch7/list1/e2A"));
        for u in &units {
            let num = u.addr.strip_prefix("coi/art").map(|r| {
                let digits: String = r.chars().take_while(char::is_ascii_digit).collect();
                digits.parse::<u32>().unwrap()
            });
            if num.is_some_and(|n| (12..=35).contains(&n)) {
                assert_eq!(
                    u.part.as_deref(),
                    Some("Part III — Fundamental Rights"),
                    "{}",
                    u.addr
                );
            }
        }
        // golden: the hand-checked seed equals the converted corpus, notes and pages included
        for s in load_units(&[&data("seed.json")], &sources).unwrap() {
            assert_eq!(by.get(s.addr.as_str()), Some(&&s), "{}", s.addr);
        }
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
        let mut units = load_units(
            &[&data("constitution.json"), &data("coverage.json")],
            &sources,
        )
        .unwrap();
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
