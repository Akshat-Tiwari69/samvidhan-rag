//! Retrieval: explicit mentions + vector search → groups (a rule with its qualifications) → whole-group packing.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::index::{Hit, Index};
use crate::llm::{Llm, LlmError};
use crate::source::{Kind, Link, LinkKind, NoteKind, Unit};

pub const TOP_K: usize = 10;
pub const PROMPT_BUDGET_TOKENS: usize = 4950;
pub const COVERAGE_CANDIDATES: usize = 3;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub enum Via {
    Mention,
    Search,
}

/// Rule = an anchor rule; Requested = a clause the user named (both modes, even a qualifier);
/// Local = a child proviso/explanation/exception (both modes); Linked = a links.json qualifier or scope link
/// (Expanded only, or found by search); Related = a companion link (Expanded only).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub enum Role {
    Rule,
    Requested,
    Local,
    Linked,
    /// A companion-linked protection (Expanded only); `qualifies` names the rules it is related to.
    Related,
}

/// `qualifies` = the anchors this member actually qualifies; empty for a rule.
#[derive(Clone, Debug, Serialize)]
pub struct Member {
    pub addr: String,
    pub role: Role,
    pub qualifies: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub anchors: Vec<String>,
    pub members: Vec<Member>,
    pub via: Via,
    pub score: Option<f32>,
}

/// `rendered` is the exact block sent to the model.
#[derive(Clone, Debug, Serialize)]
pub struct Excerpt {
    pub n: usize,
    pub addr: String,
    pub role: Role,
    pub group: usize,
    pub rendered: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub enum Lost {
    Budget,
    Retry,
}

#[derive(Clone, Debug, Serialize)]
pub struct Retrieval {
    /// The model's restatement of the question, searched alongside it; None if it failed.
    pub restated: Option<String>,
    /// Merged search order (see `merge_rankings`); coverage notes in the original question's order.
    pub ranking: Vec<Hit>,
    pub groups: Vec<Group>,
    pub sent: Vec<Excerpt>,
    pub lost: Vec<(String, Lost)>,
}

fn is_local(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Proviso | Kind::Explanation | Kind::Illustration | Kind::Exception
    )
}

/// A heading, or a lead-in like 19(1) whose operative children carry the substance.
// ponytail: O(units) per call; precompute a child map if the full corpus makes this slow.
fn is_container(u: &Unit, index: &Index) -> bool {
    u.kind == Kind::Heading
        || index
            .units
            .iter()
            .any(|c| c.parent.as_deref() == Some(u.addr.as_str()) && c.kind == Kind::Operative)
}

fn same_set(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bart(?:icle)?\.?\s*(\d+[a-z]*(?:-[a-z]+)*)\b((?:\s*\(\s*[0-9a-z]+\s*\))*)")
        .unwrap()
});
static PAREN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\s*([0-9a-zA-Z]+)\s*\)").unwrap());

/// Constitution article mentions as canonical substantive addrs, in question order.
/// A container ("Article 19", "Art. 19(1)") expands to the substantive units under it.
// ponytail: Constitution articles only; Act sections arrive with the full corpus (Task 7).
pub fn resolve_mentions(question: &str, index: &Index) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in MENTION.captures_iter(question) {
        // The edition spells "243ZI" but "371-I"; accept either spelling of a final letter, never a prefix.
        let n = c[1].to_uppercase();
        let hyphened = match n.char_indices().last() {
            Some((i, ch)) if ch.is_ascii_alphabetic() && !n.contains('-') => {
                format!("{}-{ch}", &n[..i])
            }
            _ => n.clone(),
        };
        let Some(mut addr) = [n.clone(), n.replace('-', ""), hyphened]
            .into_iter()
            .map(|v| format!("coi/art{v}"))
            .find(|a| index.unit(a).is_some())
        else {
            continue;
        };
        for p in PAREN.captures_iter(&c[2]) {
            // "(4B)" is clause 4B, "(b)" sub-clause b
            if p[1].starts_with(|ch: char| ch.is_ascii_digit()) {
                addr += &format!("/cl{}", p[1].to_uppercase());
            } else {
                addr += &format!("/{}", p[1].to_lowercase());
            }
        }
        let Some(u) = index.unit(&addr) else { continue };
        let found: Vec<String> = if is_container(u, index) {
            let prefix = format!("{addr}/");
            index
                .units
                .iter()
                .filter(|d| d.addr.starts_with(&prefix) && !is_container(d, index))
                .map(|d| d.addr.clone())
                .collect()
        } else {
            vec![addr]
        };
        for a in found {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

/// A qualifier → every rule it qualifies (its links' targets, or its parent for a local kind); a rule → itself.
pub fn rule_anchors(addr: &str, index: &Index, links: &[Link]) -> Vec<String> {
    let targets: Vec<String> = links
        .iter()
        .filter(|l| l.from == addr && l.kind == LinkKind::Qualifier)
        .map(|l| l.to.clone())
        .collect();
    if !targets.is_empty() {
        return targets;
    }
    match index.unit(addr) {
        Some(u) if is_local(&u.kind) => u.parent.iter().cloned().collect(),
        _ => vec![addr.to_string()],
    }
}

/// The container chain above a unit, root first: "Art. 19 — <title>. All citizens shall have the right—".
/// Empty unless some ancestor has lead-in text: a bare heading already shows in the excerpt header.
pub fn lead_in(addr: &str, index: &Index) -> String {
    let mut parts = Vec::new();
    let mut has_text = false;
    let mut cur = index.unit(addr).and_then(|u| u.parent.as_deref());
    while let Some(p) = cur.and_then(|a| index.unit(a)) {
        if !is_container(p, index) {
            break;
        }
        if p.kind == Kind::Heading {
            let stop = if p.title.ends_with('.') { "" } else { "." };
            parts.push(format!("{} — {}{stop}", p.label, p.title));
        } else {
            has_text = true;
            parts.push(p.text.clone());
        }
        cur = p.parent.as_deref();
    }
    if !has_text {
        return String::new();
    }
    parts.reverse();
    parts.join(" ")
}

/// `a`'s local children (explanations, provisos) not already in `members`, each tagged as qualifying `a`.
fn push_locals(members: &mut Vec<Member>, index: &Index, a: &str) {
    for c in index
        .units
        .iter()
        .filter(|c| c.parent.as_deref() == Some(a) && is_local(&c.kind))
    {
        if members.iter().any(|m| m.addr == c.addr) {
            continue;
        }
        members.push(Member {
            addr: c.addr.clone(),
            role: Role::Local,
            qualifies: vec![a.to_string()],
        });
    }
}

/// Members, in the same order in both modes: each anchor (Rule) with its Local children, then the clauses
/// the user named (Requested), then qualifiers the search itself found (Linked, so Flat keeps them too), and
/// last, in Expanded only, the links.json qualifiers nothing retrieved. No duplicates.
#[allow(clippy::too_many_arguments)] // ponytail: one caller plus tests; a params struct when a second appears
pub fn build_group(
    anchors: &[String],
    requested: &[String],
    retrieved: &[String],
    index: &Index,
    links: &[Link],
    expanded: bool,
    via: Via,
    score: Option<f32>,
) -> Group {
    let qualifies = |addr: &str| -> Vec<String> {
        links
            .iter()
            .filter(|l| l.from == addr && l.kind != LinkKind::Companion && anchors.contains(&l.to))
            .map(|l| l.to.clone())
            .collect()
    };
    let mut members: Vec<Member> = Vec::new();
    for a in anchors {
        members.push(Member {
            addr: a.clone(),
            role: Role::Rule,
            qualifies: vec![],
        });
        push_locals(&mut members, index, a);
    }
    for r in requested {
        match members.iter_mut().find(|m| &m.addr == r) {
            Some(m) => m.role = Role::Requested,
            None => members.push(Member {
                addr: r.clone(),
                role: Role::Requested,
                qualifies: qualifies(r),
            }),
        }
    }
    let linked = retrieved.iter().map(String::as_str).chain(
        links
            .iter()
            .filter(|l| expanded && l.kind != LinkKind::Companion)
            .map(|l| l.from.as_str()),
    );
    for r in linked {
        let q = qualifies(r);
        if !q.is_empty() && !members.iter().any(|m| m.addr == r) {
            members.push(Member {
                addr: r.to_string(),
                role: Role::Linked,
                qualifies: q,
            });
        }
    }
    for l in links
        .iter()
        .filter(|l| expanded && l.kind == LinkKind::Companion && anchors.contains(&l.to))
    {
        match members.iter_mut().find(|m| m.addr == l.from) {
            Some(m) if m.role == Role::Related && !m.qualifies.contains(&l.to) => {
                m.qualifies.push(l.to.clone())
            }
            Some(_) => {}
            None => {
                members.push(Member {
                    addr: l.from.clone(),
                    role: Role::Related,
                    qualifies: vec![l.to.clone()],
                });
                // A companion travels with its own explanations and provisos.
                push_locals(&mut members, index, &l.from);
            }
        }
    }
    Group {
        anchors: anchors.to_vec(),
        members,
        via,
        score,
    }
}

/// Candidate groups in send order: mentions, then up to TOP_K search groups by score, then the
/// COVERAGE_CANDIDATES best coverage notes. `ranking` is best first.
pub fn candidate_groups(
    question: &str,
    ranking: &[Hit],
    index: &Index,
    links: &[Link],
    expanded: bool,
) -> Vec<Group> {
    struct Spec {
        anchors: Vec<String>,
        requested: Vec<String>,
        retrieved: Vec<String>,
        via: Via,
        score: Option<f32>,
    }
    let mut specs: Vec<Spec> = Vec::new();
    for m in resolve_mentions(question, index) {
        let anchors = rule_anchors(&m, index, links);
        match specs.iter_mut().find(|s| same_set(&s.anchors, &anchors)) {
            Some(s) => s.requested.push(m),
            None => specs.push(Spec {
                anchors,
                requested: vec![m],
                retrieved: vec![],
                via: Via::Mention,
                score: None,
            }),
        }
    }
    let mut searched = 0;
    for h in ranking {
        if searched == TOP_K {
            break;
        }
        let Some(u) = index.unit(&h.addr) else {
            continue;
        };
        // ponytail: heading and lead-in hits are dropped, not mapped to their children; map them if recall suffers.
        if u.kind == Kind::Coverage || is_container(u, index) {
            continue;
        }
        let anchors = rule_anchors(&h.addr, index, links);
        match specs.iter_mut().find(|s| same_set(&s.anchors, &anchors)) {
            Some(s) => s.retrieved.push(h.addr.clone()),
            None => {
                searched += 1;
                specs.push(Spec {
                    anchors,
                    requested: vec![],
                    retrieved: vec![h.addr.clone()],
                    via: Via::Search,
                    score: Some(h.score),
                });
            }
        }
    }
    let coverage = ranking
        .iter()
        .filter(|h| {
            index
                .unit(&h.addr)
                .is_some_and(|u| u.kind == Kind::Coverage)
        })
        .take(COVERAGE_CANDIDATES);
    for h in coverage {
        specs.push(Spec {
            anchors: vec![h.addr.clone()],
            requested: vec![],
            retrieved: vec![],
            via: Via::Search,
            score: Some(h.score),
        });
    }
    specs
        .into_iter()
        .map(|s| {
            build_group(
                &s.anchors,
                &s.requested,
                &s.retrieved,
                index,
                links,
                expanded,
                s.via,
                s.score,
            )
        })
        .collect()
}

/// The exact excerpt block (format fixed in Task 5). A qualifier's tag names only the rules it qualifies.
pub fn render_excerpt(n: usize, member: &Member, index: &Index) -> String {
    let u = index
        .unit(&member.addr)
        .expect("group members come from the index");
    let part = u
        .part
        .as_ref()
        .map(|p| format!(" ({p})"))
        .unwrap_or_default();
    let tag = match member.role {
        _ if u.kind == Kind::Coverage => "coverage note".to_string(),
        Role::Rule => "rule".to_string(),
        Role::Requested => "requested".to_string(),
        Role::Local | Role::Linked | Role::Related => {
            let labels: Vec<&str> = member
                .qualifies
                .iter()
                .map(|a| index.unit(a).map_or(a.as_str(), |r| r.label.as_str()))
                .collect();
            let verb = if member.role == Role::Related {
                "related to"
            } else {
                "qualifies"
            };
            format!("{verb} {}", labels.join(", "))
        }
    };
    let mut out = format!("[{n}] {} — {}{part} [{tag}]", u.label, u.title);
    let context = lead_in(&u.addr, index);
    if !context.is_empty() {
        out += &format!("\nContext: {context}");
    }
    out += "\n";
    // A provision wholly not in force goes to the model as its reviewed warning only, so the model can
    // say it is not in force but never state it as law (it did, live, given the text and the warning).
    // The page still shows the official text under the warning.
    // A partly valid one goes as its reviewed wording in force, or, with none, as its notes only.
    let note = |k: NoteKind| u.notes.iter().find(|x| x.kind == k);
    out += &match (note(NoteKind::Status), note(NoteKind::InForce)) {
        (_, Some(t)) => format!("Text in force (reviewed): {}", t.text),
        (Some(s), None) if s.text.starts_with("Not in force: ") => {
            "(Text not sent: it is not in force.)".to_string()
        }
        (Some(_), None) => {
            "(Text not sent: it is not in force as printed; see the notes.)".to_string()
        }
        (None, None) => u.text.clone(),
    };
    let notes: Vec<&str> = u
        .notes
        .iter()
        .filter(|x| x.kind != NoteKind::Pending && x.kind != NoteKind::InForce) // in force: sent above
        .map(|x| x.text.as_str())
        .collect();
    if !notes.is_empty() {
        out += &format!("\nNotes: {}", notes.join(" | "));
    }
    out
}

// ponytail: chars/4 is the measured English rate for qwen3.5 (3.95-4.33 chars per token over six full dev
// prompts); chars/3 left about a quarter of the budget unused. The model's prompt_eval_count is the real
// check (an overrun retries with the last group dropped). Hindi tokenizes far denser: re-measure before then.
pub fn estimate_tokens(s: &str) -> usize {
    s.chars().count().div_ceil(4)
}

/// Whole groups only, in order, numbered from 1 in send order. A member an earlier group already sent is
/// not sent again, but its qualifier tag widens to the rules this group adds. Groups that don't fit are
/// Lost::Budget. A group in `skip` (the retry drops the last sent group) is Lost::Retry and ends packing,
/// so a retry never backfills a group the first packing left out. `lost` never names a sent unit.
pub fn pack(
    groups: &[Group],
    skip: &[usize],
    index: &Index,
    fixed_tokens: usize,
) -> (Vec<Excerpt>, Vec<(String, Lost)>) {
    let budget = PROMPT_BUDGET_TOKENS.saturating_sub(fixed_tokens);
    let mut sent: Vec<(Excerpt, Member)> = Vec::new();
    let mut lost: Vec<(String, Lost)> = Vec::new();
    let mut used = 0;
    let mut ended = false;
    for (gi, g) in groups.iter().enumerate() {
        let mut fresh: Vec<&Member> = Vec::new();
        let mut widened: Vec<(usize, Member, String)> = Vec::new();
        for m in &g.members {
            let Some(pos) = sent.iter().position(|(e, _)| e.addr == m.addr) else {
                fresh.push(m);
                continue;
            };
            let old = &sent[pos].1;
            let extra: Vec<&String> = m
                .qualifies
                .iter()
                .filter(|a| !old.qualifies.contains(a))
                .collect();
            if matches!(old.role, Role::Local | Role::Linked | Role::Related) && !extra.is_empty() {
                let mut wide = old.clone();
                wide.qualifies.extend(extra.into_iter().cloned());
                let rendered = render_excerpt(sent[pos].0.n, &wide, index);
                widened.push((pos, wide, rendered));
            }
        }
        if ended || skip.contains(&gi) {
            let why = if ended { Lost::Budget } else { Lost::Retry };
            lost.extend(fresh.iter().map(|m| (m.addr.clone(), why.clone())));
            ended = true;
            continue;
        }
        let blocks: Vec<(Excerpt, Member)> = fresh
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let n = sent.len() + i + 1;
                let e = Excerpt {
                    n,
                    addr: m.addr.clone(),
                    role: m.role.clone(),
                    group: gi,
                    rendered: render_excerpt(n, m, index),
                };
                (e, (*m).clone())
            })
            .collect();
        // +1 per block for the blank line between blocks
        let cost: usize = blocks
            .iter()
            .map(|(e, _)| estimate_tokens(&e.rendered) + 1)
            .sum::<usize>()
            + widened
                .iter()
                .map(|(pos, _, r)| {
                    estimate_tokens(r).saturating_sub(estimate_tokens(&sent[*pos].0.rendered))
                })
                .sum::<usize>();
        if used + cost <= budget {
            used += cost;
            for (pos, wide, rendered) in widened {
                sent[pos].0.rendered = rendered;
                sent[pos].1 = wide;
            }
            sent.extend(blocks);
        } else {
            lost.extend(fresh.iter().map(|m| (m.addr.clone(), Lost::Budget)));
        }
    }
    let sent: Vec<Excerpt> = sent.into_iter().map(|(e, _)| e).collect();
    lost.retain(|(a, _)| !sent.iter().any(|e| &e.addr == a));
    // One entry per unit; Retry wins, because a unit the retry removed was in the first prompt.
    let mut once: Vec<(String, Lost)> = Vec::new();
    for (a, why) in lost {
        match once.iter_mut().find(|(x, _)| *x == a) {
            Some(slot) if why == Lost::Retry => slot.1 = Lost::Retry,
            Some(_) => {}
            None => once.push((a, why)),
        }
    }
    (sent, once)
}

/// First packing for a question: embed, rank every unit, build candidate groups, pack.
const RESTATE_PROMPT: &str = "Name the subjects of the Constitution of India that the user's question is about: the right, freedom, prohibition or power involved, and any limit or exception on it. Write two to four short phrases in the Constitution's own wording, separated by semicolons, with no Article numbers, under 200 characters. Do not answer the question.";
const RESTATE_SCHEMA: &str =
    r#"{"type":"object","properties":{"restated":{"type":"string"}},"required":["restated"]}"#;
const MAX_RESTATED_CHARS: usize = 400;

/// Plain questions ("stop me from protesting") rarely share words with the Constitution's ("assemble
/// peaceably"), so the model restates them for search only. Any failure just means searching the question
/// alone; the answer call reports a model that is down.
async fn restate(llm: &Llm, question: &str) -> Option<String> {
    let r = llm
        .chat_json(RESTATE_PROMPT, question, RESTATE_SCHEMA)
        .await
        .ok()?;
    let v: serde_json::Value = serde_json::from_str(&r.content).ok()?;
    clip_restated(v["restated"].as_str()?)
}

/// The restatement as sent to search: whole if it fits MAX_RESTATED_CHARS, else its leading
/// semicolon-separated phrases that fit (the model often runs long); None if not even one fits.
fn clip_restated(s: &str) -> Option<String> {
    let s = s.trim();
    if s.chars().count() <= MAX_RESTATED_CHARS {
        return (!s.is_empty()).then(|| s.to_string());
    }
    let mut out = String::new();
    for p in s.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let next = if out.is_empty() {
            p.to_string()
        } else {
            format!("{out}; {p}")
        };
        if next.chars().count() > MAX_RESTATED_CHARS {
            break;
        }
        out = next;
    }
    (!out.is_empty()).then_some(out)
}

/// The question's and the restatement's rankings interleaved, keeping each address's first hit. Their
/// cosines differ in scale (formal restatements score higher), so a max-score merge let one query bury the
/// other's best hits (22(1) fell from 1st to 41st). Coverage notes come last, in the original question's
/// order only: routing (C3) reads the user's own words.
pub fn merge_rankings(original: &[Hit], restated: &[Hit], index: &Index) -> Vec<Hit> {
    let coverage = |h: &&Hit| {
        index
            .unit(&h.addr)
            .is_some_and(|u| u.kind == Kind::Coverage)
    };
    let a: Vec<&Hit> = original.iter().filter(|h| !coverage(h)).collect();
    let b: Vec<&Hit> = restated.iter().filter(|h| !coverage(h)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Hit> = Vec::with_capacity(original.len());
    for i in 0..a.len().max(b.len()) {
        for h in [a.get(i), b.get(i)].into_iter().flatten() {
            if seen.insert(h.addr.as_str()) {
                out.push((*h).clone());
            }
        }
    }
    out.extend(original.iter().filter(|h| coverage(h)).cloned());
    out
}

/// Embeds the question and its restatement in one batch. If that batch fails (the embedder rejects the
/// restatement, or a vector is invalid), the question is embedded alone and the restatement dropped, so a
/// bad restatement can never stop the answer.
async fn embed_queries<F, Fut>(
    question: &str,
    restated: Option<String>,
    embed: F,
) -> Result<(Vec<Vec<f32>>, Option<String>), LlmError>
where
    F: Fn(Vec<String>) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<Vec<f32>>, LlmError>>,
{
    let original = format!("search_query: {question}");
    if let Some(r) = &restated
        && let Ok(v) = embed(vec![original.clone(), format!("search_query: {r}")]).await
    {
        return Ok((v, restated));
    }
    Ok((embed(vec![original]).await?, None))
}

/// The question's ranking over the whole index, before grouping and packing.
#[derive(Clone)]
pub struct Ranked {
    pub restated: Option<String>,
    pub ranking: Vec<Hit>,
}

/// Restates, embeds and ranks once. The eval shares one `Ranked` between Flat and Expanded so the linked
/// qualifiers are the only difference between them.
pub async fn rank(index: &Index, llm: &Llm, question: &str) -> anyhow::Result<Ranked> {
    let restated = restate(llm, question).await;
    let (q, restated) = embed_queries(question, restated, |texts| async move {
        llm.embed(&texts).await
    })
    .await?;
    let original = index.top_units(&q[0], usize::MAX)?;
    let ranking = match q.get(1) {
        Some(v) => merge_rankings(&original, &index.top_units(v, usize::MAX)?, index),
        None => original,
    };
    Ok(Ranked { restated, ranking })
}

pub fn retrieve_ranked(
    index: &Index,
    links: &[Link],
    question: &str,
    ranked: Ranked,
    expanded: bool,
    fixed_tokens: usize,
) -> Retrieval {
    // Mentions come from the user's own words only, never from the restatement.
    let groups = candidate_groups(question, &ranked.ranking, index, links, expanded);
    let (sent, lost) = pack(&groups, &[], index, fixed_tokens);
    Retrieval {
        restated: ranked.restated,
        ranking: ranked.ranking,
        groups,
        sent,
        lost,
    }
}

pub async fn retrieve(
    index: &Index,
    links: &[Link],
    llm: &Llm,
    question: &str,
    expanded: bool,
    fixed_tokens: usize,
) -> anyhow::Result<Retrieval> {
    let ranked = rank(index, llm, question).await?;
    Ok(retrieve_ranked(
        index,
        links,
        question,
        ranked,
        expanded,
        fixed_tokens,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::Mode;
    use crate::source::tests::{data, unit};
    use crate::source::{Note, load_links, load_sources, load_units};

    fn seed() -> (Index, Vec<Link>) {
        let sources = load_sources(&data("sources.json")).unwrap();
        let units = load_units(
            &[&data("constitution.json"), &data("coverage.json")],
            &sources,
        )
        .unwrap();
        let links = load_links(&data("links.json"), &units).unwrap();
        (
            Index {
                embed_model: "m".into(),
                units,
                entries: vec![],
            },
            links,
        )
    }

    fn fixture(units: Vec<Unit>) -> Index {
        Index {
            embed_model: "m".into(),
            units,
            entries: vec![],
        }
    }

    fn hit(addr: &str, score: f32) -> Hit {
        Hit {
            addr: addr.into(),
            score,
        }
    }

    fn addrs(g: &Group) -> Vec<&str> {
        g.members.iter().map(|m| m.addr.as_str()).collect()
    }

    fn sent_addrs(e: &[Excerpt]) -> Vec<&str> {
        e.iter().map(|x| x.addr.as_str()).collect()
    }

    /// Rules A (coi/art90) and B (coi/art91); B has a proviso child.
    fn local_fixture() -> Index {
        let a = Unit {
            label: "Art. 90".into(),
            ..unit("coi/art90", None, "Rule A text.")
        };
        let b = Unit {
            label: "Art. 91".into(),
            ..unit("coi/art91", None, "Rule B text.")
        };
        let p = Unit {
            label: "Art. 91, proviso".into(),
            kind: Kind::Proviso,
            ..unit(
                "coi/art91/p1",
                Some("coi/art91"),
                "Provided that B does not apply to X.",
            )
        };
        fixture(vec![a, b, p])
    }

    #[test]
    fn resolves_article_mentions() {
        let (idx, _) = seed();
        assert_eq!(
            resolve_mentions("What does Art. 19(2) say?", &idx),
            ["coi/art19/cl2"]
        );
        assert_eq!(
            resolve_mentions("explain art 21A please", &idx),
            ["coi/art21A"]
        );
        assert_eq!(
            resolve_mentions("article 19 (1) (b)", &idx),
            ["coi/art19/cl1/b"]
        );
        assert!(
            resolve_mentions("Article 999 and Art. 238", &idx).is_empty(),
            "not in the corpus (the edition has no Art. 238)"
        );
        assert!(
            resolve_mentions("Article 21Apple", &idx).is_empty(),
            "not 21A"
        );
        let z = fixture(vec![
            unit("coi/art243Z", None, "z"),
            unit("coi/art243ZT", None, "zt"),
        ]);
        assert_eq!(
            resolve_mentions("What is Article 243ZT?", &z),
            ["coi/art243ZT"]
        );
        let h = fixture(vec![unit("coi/art243Z", None, "z")]);
        assert!(
            resolve_mentions("Article 243Z-I", &h).is_empty(),
            "a missing 243Z-I never falls back to 243Z"
        );
        let h = fixture(vec![
            unit("coi/art243Z", None, "z"),
            unit("coi/art243Z-I", None, "zi"),
        ]);
        assert_eq!(resolve_mentions("Article 243z-i", &h), ["coi/art243Z-I"]);
    }

    #[test]
    fn hyphen_spellings_are_aliases() {
        // The edition prints "243ZI" but "371-I"; people write either form for both.
        let (idx, _) = seed();
        for q in ["Article 243ZI", "Article 243Z-I", "art. 243z-i"] {
            assert_eq!(resolve_mentions(q, &idx)[0], "coi/art243ZI", "{q}");
        }
        for q in ["Article 371-I", "Article 371I"] {
            assert_eq!(resolve_mentions(q, &idx), ["coi/art371-I"], "{q}");
        }
        assert_eq!(resolve_mentions("Article 243Z", &idx)[0], "coi/art243Z");
    }

    #[test]
    fn bare_article_resolves_to_substantive_units() {
        let (idx, _) = seed();
        let got = resolve_mentions("Tell me about Article 19", &idx);
        assert_eq!(
            got,
            [
                "coi/art19/cl1/a",
                "coi/art19/cl1/b",
                "coi/art19/cl1/c",
                "coi/art19/cl1/d",
                "coi/art19/cl1/e",
                "coi/art19/cl1/f",
                "coi/art19/cl1/g",
                "coi/art19/cl2",
                "coi/art19/cl3",
                "coi/art19/cl4",
                "coi/art19/cl5",
                "coi/art19/cl6"
            ]
        );
        assert!(!got.contains(&"coi/art19".to_string()), "heading");
        assert!(
            !got.contains(&"coi/art19/cl1".to_string()),
            "lead-in container"
        );
    }

    #[test]
    fn qualifier_ranked_first_anchors_its_rule() {
        let (idx, links) = seed();
        let groups = candidate_groups("q", &[hit("coi/art19/cl3", 0.9)], &idx, &links, true);
        assert_eq!(groups[0].anchors, ["coi/art19/cl1/b"]);
        assert_eq!(groups[0].via, Via::Search);
        assert!(addrs(&groups[0]).contains(&"coi/art19/cl3"));
    }

    #[test]
    fn one_to_many_qualifier_keeps_all_anchors() {
        let (idx, links) = seed();
        let groups = candidate_groups("q", &[hit("coi/art22/cl3", 0.9)], &idx, &links, true);
        assert_eq!(groups[0].anchors, ["coi/art22/cl1", "coi/art22/cl2"]);
        let (sent, _) = pack(&groups[..1], &[], &idx, 0);
        assert_eq!(
            sent_addrs(&sent),
            ["coi/art22/cl1", "coi/art22/cl2", "coi/art22/cl3"]
        );
    }

    #[test]
    fn this_article_qualifiers_pack_every_rule_they_lift() {
        // "Nothing in this article" covers both 15(1) and 15(2); 22(7) lifts the three-month limit in 22(4).
        let (idx, links) = seed();
        for (q, rules) in [
            ("coi/art15/cl4", vec!["coi/art15/cl1", "coi/art15/cl2"]),
            ("coi/art15/cl6", vec!["coi/art15/cl1", "coi/art15/cl2"]),
            ("coi/art16/cl4A", vec!["coi/art16/cl1", "coi/art16/cl2"]),
            ("coi/art22/cl7", vec!["coi/art22/cl4"]),
        ] {
            let groups = candidate_groups("q", &[hit(q, 0.9)], &idx, &links, true);
            assert!(
                rules
                    .iter()
                    .all(|r| groups[0].anchors.contains(&r.to_string())),
                "{q}: {:?}",
                groups[0].anchors
            );
            let (sent, lost) = pack(&groups[..1], &[], &idx, 0);
            let sent = sent_addrs(&sent);
            assert!(
                rules.iter().chain([&q]).all(|a| sent.contains(a)),
                "{q}: {sent:?}"
            );
            assert!(lost.is_empty(), "{q}: {lost:?}");
        }
    }

    #[test]
    fn explicit_16_4b_brings_the_reservations_it_counts() {
        let (idx, links) = seed();
        for expanded in [false, true] {
            let groups =
                candidate_groups("What does Article 16(4B) say?", &[], &idx, &links, expanded);
            let (sent, lost) = pack(&groups, &[], &idx, 0);
            let sent = sent_addrs(&sent);
            for a in [
                "coi/art16/cl4B",
                "coi/art16/cl4",
                "coi/art16/cl4A",
                "coi/art16/cl1",
                "coi/art16/cl2",
            ] {
                assert!(
                    sent.contains(&a),
                    "expanded={expanded}: {a} not in {sent:?}"
                );
            }
            assert!(lost.is_empty(), "{lost:?}");
        }
    }

    #[tokio::test]
    async fn rejected_restatement_falls_back_to_the_question_alone() {
        let (mut idx, links) = seed();
        idx.entries = [("coi/art22/cl1", [1.0, 0.0]), ("coi/art21", [0.0, 1.0])]
            .into_iter()
            .map(|(a, v)| crate::index::Entry {
                addr: a.into(),
                segment: 0,
                embedding: v.to_vec(),
            })
            .collect();
        // the embedder rejects any batch holding the restatement
        let embed = |texts: Vec<String>| async move {
            if texts.len() == 2 {
                Err(LlmError::InputTooLong)
            } else {
                Ok(vec![vec![1.0, 0.0]])
            }
        };
        let (q, restated) = embed_queries("q", Some("r".into()), embed).await.unwrap();
        assert_eq!((q.len(), restated), (1, None));
        let ranking = idx.top_units(&q[0], usize::MAX).unwrap();
        assert_eq!(ranking[0].addr, "coi/art22/cl1", "the original ranking");
        let (sent, _) = pack(
            &candidate_groups("q", &ranking, &idx, &links, false),
            &[],
            &idx,
            0,
        );
        assert!(
            sent_addrs(&sent).contains(&"coi/art22/cl1"),
            "and its packed excerpts"
        );
        // a working batch keeps both; a failing question alone is still an error
        let ok = |texts: Vec<String>| async move { Ok(vec![vec![1.0, 0.0]; texts.len()]) };
        let (q, restated) = embed_queries("q", Some("r".into()), ok).await.unwrap();
        assert_eq!((q.len(), restated.as_deref()), (2, Some("r")));
        let down =
            |_: Vec<String>| async { Err::<Vec<Vec<f32>>, _>(LlmError::Unreachable("x".into())) };
        assert!(embed_queries("q", Some("r".into()), down).await.is_err());
    }

    #[test]
    fn long_restatement_keeps_leading_phrases() {
        assert_eq!(clip_restated("  a; b  ").as_deref(), Some("a; b"));
        let long = format!(
            "{}; {}; {}",
            "x".repeat(150),
            "y".repeat(150),
            "z".repeat(150)
        );
        let c = clip_restated(&long).unwrap();
        assert_eq!(c, format!("{}; {}", "x".repeat(150), "y".repeat(150)));
        assert!(clip_restated(&"w".repeat(MAX_RESTATED_CHARS + 1)).is_none());
        assert!(clip_restated("   ").is_none());
    }

    #[test]
    fn merged_ranking_interleaves_and_keeps_original_coverage() {
        let (idx, _) = seed();
        let original = [
            hit("coi/art22/cl1", 0.60),
            hit("coverage/rent", 0.58),
            hit("coi/art21", 0.55),
            hit("coverage/fir", 0.50),
            hit("coi/art14", 0.40),
        ];
        // the restatement's cosines run higher; a max-score merge would bury 22(1)
        let restated = [
            hit("coi/art19/cl1/b", 0.80),
            hit("coverage/divorce", 0.79),
            hit("coi/art21", 0.78),
            hit("coi/art19/cl3", 0.77),
        ];
        let m = merge_rankings(&original, &restated, &idx);
        let order: Vec<&str> = m.iter().map(|h| h.addr.as_str()).collect();
        assert_eq!(
            order,
            [
                "coi/art22/cl1",
                "coi/art19/cl1/b",
                "coi/art21",
                "coi/art14",
                "coi/art19/cl3",
                "coverage/rent",
                "coverage/fir",
            ]
        );
        assert_eq!(m[2].score, 0.55, "a shared unit keeps its first score");
        assert_eq!(merge_rankings(&original, &[], &idx).len(), original.len());
    }

    #[test]
    fn explicit_qualifier_request_kept_in_both_modes() {
        let (idx, links) = seed();
        for expanded in [false, true] {
            let groups =
                candidate_groups("What does Article 19(2) say?", &[], &idx, &links, expanded);
            assert_eq!(
                groups[0].anchors,
                ["coi/art19/cl1/a"],
                "expanded={expanded}"
            );
            assert_eq!(groups[0].via, Via::Mention);
            let req = groups[0]
                .members
                .iter()
                .find(|m| m.addr == "coi/art19/cl2")
                .unwrap();
            assert_eq!(req.role, Role::Requested);
            let (sent, _) = pack(&groups, &[], &idx, 0);
            assert_eq!(
                sent_addrs(&sent),
                ["coi/art19/cl1/a", "coi/art19/cl2"],
                "expanded={expanded}"
            );
        }
    }

    #[test]
    fn flat_group_has_local_not_linked() {
        let (idx, links) = seed();
        let g = build_group(
            &["coi/art19/cl1/b".into()],
            &[],
            &[],
            &idx,
            &links,
            false,
            Via::Search,
            None,
        );
        assert_eq!(addrs(&g), ["coi/art19/cl1/b"]);
        let local = local_fixture();
        let g = build_group(
            &["coi/art91".into()],
            &[],
            &[],
            &local,
            &[],
            false,
            Via::Search,
            None,
        );
        assert_eq!(addrs(&g), ["coi/art91", "coi/art91/p1"]);
        assert_eq!(g.members[1].role, Role::Local);
    }

    #[test]
    fn flat_keeps_retrieved_qualifier() {
        // Flat drops qualifiers it only knows from links.json, never one the search itself found.
        let (idx, links) = seed();
        let groups = candidate_groups(
            "q",
            &[hit("coi/art19/cl3", 0.9), hit("coi/art19/cl1/b", 0.8)],
            &idx,
            &links,
            false,
        );
        assert_eq!(
            groups.iter().filter(|g| g.via == Via::Search).count(),
            1,
            "same anchor set merges"
        );
        let (sent, _) = pack(&groups, &[], &idx, 0);
        assert_eq!(sent_addrs(&sent), ["coi/art19/cl1/b", "coi/art19/cl3"]);
        assert_eq!(sent[1].role, Role::Linked);
    }

    #[test]
    fn expanded_group_adds_linked() {
        let (idx, links) = seed();
        let g = build_group(
            &["coi/art19/cl1/b".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        assert_eq!(addrs(&g), ["coi/art19/cl1/b", "coi/art19/cl3"]);
        assert_eq!(g.members[1].role, Role::Linked);
        assert_eq!(g.members[1].qualifies, ["coi/art19/cl1/b"]);
    }

    #[test]
    fn scope_hit_stays_its_own_rule() {
        let (idx, links) = seed();
        assert_eq!(rule_anchors("coi/art37", &idx, &links), ["coi/art37"]);
        for expanded in [false, true] {
            let groups = candidate_groups("q", &[hit("coi/art37", 0.9)], &idx, &links, expanded);
            assert_eq!(groups[0].anchors, ["coi/art37"]);
            assert_eq!(
                addrs(&groups[0]),
                ["coi/art37"],
                "no Part IV rule rides along"
            );
        }
        let groups = candidate_groups("What does Article 37 say?", &[], &idx, &links, true);
        assert_eq!(groups[0].anchors, ["coi/art37"]);
    }

    #[test]
    fn scope_link_sent_with_each_directive_principle_in_expanded() {
        let (idx, links) = seed();
        for rule in ["coi/art39A", "coi/art45"] {
            let g = build_group(
                &[rule.into()],
                &[],
                &[],
                &idx,
                &links,
                true,
                Via::Search,
                None,
            );
            let m = g
                .members
                .iter()
                .find(|m| m.addr == "coi/art37")
                .expect(rule);
            assert_eq!(
                (m.role.clone(), m.qualifies.clone()),
                (Role::Linked, vec![rule.to_string()])
            );
            let flat = build_group(
                &[rule.into()],
                &[],
                &[],
                &idx,
                &links,
                false,
                Via::Search,
                None,
            );
            assert_eq!(addrs(&flat), [rule]);
        }
        let groups = candidate_groups("q", &[hit("coi/art39A", 0.9)], &idx, &links, true);
        let (sent, _) = pack(&groups, &[], &idx, 0);
        assert_eq!(sent_addrs(&sent), ["coi/art39A", "coi/art37"]);
        assert!(
            sent[1].rendered.contains("[qualifies Art. 39A]"),
            "{}",
            sent[1].rendered
        );
    }

    #[test]
    fn companion_sent_one_hop_in_expanded_only() {
        let (idx, links) = seed();
        assert_eq!(rule_anchors("coi/art17", &idx, &links), ["coi/art17"]);
        let g = build_group(
            &["coi/art15/cl2".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        let m = g.members.iter().find(|m| m.addr == "coi/art17").unwrap();
        assert_eq!(
            (m.role.clone(), m.qualifies.clone()),
            (Role::Related, vec!["coi/art15/cl2".to_string()])
        );
        let r = render_excerpt(2, m, &idx);
        assert!(r.contains("[related to Art. 15(2)]"), "{r}");
        let flat = build_group(
            &["coi/art15/cl2".into()],
            &[],
            &[],
            &idx,
            &links,
            false,
            Via::Search,
            None,
        );
        assert!(!addrs(&flat).contains(&"coi/art17"));
        // 25(2) brings 17, but not 17's own companion 15(2): one hop.
        let g = build_group(
            &["coi/art25/cl2".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        assert!(addrs(&g).contains(&"coi/art17"));
        assert!(!addrs(&g).contains(&"coi/art15/cl2"));
        // 17 brings 25(2) with Explanation II, which widens "Hindus" in 25(2)(b).
        let g = build_group(
            &["coi/art17".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        let once = |sent: &[&str], a: &str| sent.iter().filter(|s| **s == a).count() == 1;
        let sent = addrs(&g);
        assert!(once(&sent, "coi/art25/cl2"), "{sent:?}");
        assert!(once(&sent, "coi/art25/cl2/expl2"), "{sent:?}");
        let groups = candidate_groups("q", &[hit("coi/art17", 0.9)], &idx, &links, true);
        let (sent, _) = pack(&groups, &[], &idx, 0);
        assert!(once(&sent_addrs(&sent), "coi/art25/cl2/expl2"));
        // Named by the user as well: still sent once.
        let g = build_group(
            &["coi/art17".into()],
            &["coi/art25/cl2/expl2".into()],
            &[],
            &idx,
            &links,
            true,
            Via::Mention,
            None,
        );
        let sent = addrs(&g);
        assert!(once(&sent, "coi/art25/cl2/expl2"), "{sent:?}");
    }

    #[test]
    fn lead_in_preserved() {
        let (idx, links) = seed();
        let g = build_group(
            &["coi/art19/cl1/b".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        let r = render_excerpt(1, &g.members[0], &idx);
        assert!(r.contains("Context: Art. 19 — Protection of certain rights regarding freedom of speech, etc. All citizens shall have the right—"), "{r}");
        assert!(r.starts_with("[1] Art. 19(1)(b) — Protection of certain rights regarding freedom of speech, etc. (Part III — Fundamental Rights) [rule]"), "{r}");
        assert!(
            r.ends_with("to assemble peaceably and without arms;"),
            "{r}"
        );
        assert_eq!(lead_in("coi/art21", &idx), "");
        assert_eq!(
            lead_in("coi/art22/cl1", &idx),
            "",
            "a heading alone is already in the header"
        );
    }

    #[test]
    fn multi_anchor_qualifier_names_both_rules() {
        let (idx, links) = seed();
        let anchors = ["coi/art22/cl1".to_string(), "coi/art22/cl2".to_string()];
        let g = build_group(&anchors, &[], &[], &idx, &links, true, Via::Search, None);
        let q = g
            .members
            .iter()
            .find(|m| m.addr == "coi/art22/cl3")
            .unwrap();
        let r = render_excerpt(3, q, &idx);
        assert!(r.contains("[qualifies Art. 22(1), Art. 22(2)]"), "{r}");
    }

    #[test]
    fn local_qualifier_names_only_its_own_rule() {
        let idx = local_fixture();
        let anchors = ["coi/art90".to_string(), "coi/art91".to_string()];
        let g = build_group(&anchors, &[], &[], &idx, &[], false, Via::Search, None);
        let p = g.members.iter().find(|m| m.addr == "coi/art91/p1").unwrap();
        let r = render_excerpt(3, p, &idx);
        assert!(r.contains("[qualifies Art. 91]"), "{r}");
        assert!(!r.contains("Art. 90"), "{r}");
    }

    #[test]
    fn pending_notes_never_rendered() {
        let u = Unit {
            notes: vec![
                Note {
                    kind: NoteKind::Pending,
                    text: "PENDING-X".into(),
                },
                Note {
                    kind: NoteKind::Amendment,
                    text: "AMEND-Y".into(),
                },
                Note {
                    kind: NoteKind::Other,
                    text: "OTHER-Z".into(),
                },
            ],
            ..unit("coi/art90", None, "Rule text.")
        };
        let idx = fixture(vec![u]);
        let m = Member {
            addr: "coi/art90".into(),
            role: Role::Rule,
            qualifies: vec![],
        };
        let r = render_excerpt(1, &m, &idx);
        assert!(r.ends_with("\nNotes: AMEND-Y | OTHER-Z"), "{r}");
        assert!(!r.contains("PENDING-X"), "{r}");
    }

    #[test]
    fn budget_fits_rule_only_drops_whole_group() {
        let (idx, links) = seed();
        let g = build_group(
            &["coi/art19/cl1/b".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        let rule_cost = estimate_tokens(&render_excerpt(1, &g.members[0], &idx)) + 1;
        let fixed = PROMPT_BUDGET_TOKENS - rule_cost; // room for the rule, not its qualifier
        let (sent, lost) = pack(&[g], &[], &idx, fixed);
        assert!(sent.is_empty());
        assert_eq!(
            lost,
            [
                ("coi/art19/cl1/b".to_string(), Lost::Budget),
                ("coi/art19/cl3".to_string(), Lost::Budget)
            ]
        );
    }

    #[test]
    fn pack_skip_marks_retry_and_renumbers() {
        let (idx, links) = seed();
        let gs: Vec<Group> = ["coi/art14", "coi/art21", "coi/art21A"]
            .iter()
            .map(|a| {
                build_group(
                    &[a.to_string()],
                    &[],
                    &[],
                    &idx,
                    &links,
                    true,
                    Via::Search,
                    None,
                )
            })
            .collect();
        // The retry drops the last sent group; earlier groups keep their numbers 1..n.
        let (sent, lost) = pack(&gs, &[2], &idx, 0);
        assert_eq!(sent_addrs(&sent), ["coi/art14", "coi/art21"]);
        assert_eq!(sent.iter().map(|e| e.n).collect::<Vec<_>>(), [1, 2]);
        assert!(sent[1].rendered.starts_with("[2] "));
        assert_eq!(sent[1].group, 1);
        assert_eq!(lost, [("coi/art21A".to_string(), Lost::Retry)]);
    }

    #[test]
    fn retry_never_backfills_and_lost_excludes_sent() {
        let (idx, links) = seed();
        let gs: Vec<Group> = ["coi/art14", "coi/art51A", "coi/art21"]
            .iter()
            .map(|a| {
                build_group(
                    &[a.to_string()],
                    &[],
                    &[],
                    &idx,
                    &links,
                    true,
                    Via::Search,
                    None,
                )
            })
            .collect();
        let cost = |g: &Group| estimate_tokens(&render_excerpt(1, &g.members[0], &idx)) + 1;
        // Room for groups 0 and 2, not 1: the first packing sends 0 and 2 and loses 1 to the budget.
        let fixed = PROMPT_BUDGET_TOKENS - (cost(&gs[0]) + cost(&gs[2]));
        let (first, lost) = pack(&gs, &[], &idx, fixed);
        assert_eq!(sent_addrs(&first), ["coi/art14", "coi/art21"]);
        assert_eq!(lost, [("coi/art51A".to_string(), Lost::Budget)]);
        // Room for 0 and 1 but not 2: retrying without group 1 must not admit group 2.
        let fixed = PROMPT_BUDGET_TOKENS - (cost(&gs[0]) + cost(&gs[1]));
        let (sent, lost) = pack(&gs, &[1], &idx, fixed);
        assert_eq!(sent_addrs(&sent), ["coi/art14"]);
        assert_eq!(
            lost,
            [
                ("coi/art51A".to_string(), Lost::Retry),
                ("coi/art21".to_string(), Lost::Budget)
            ]
        );
        // A unit lost with one group but sent by a later one is not reported lost.
        let big = build_group(
            &["coi/art22/cl1".into(), "coi/art22/cl2".into()],
            &[],
            &[],
            &idx,
            &links,
            true,
            Via::Search,
            None,
        );
        let small = build_group(
            &["coi/art22/cl1".into()],
            &[],
            &[],
            &idx,
            &links,
            false,
            Via::Search,
            None,
        );
        let fixed = PROMPT_BUDGET_TOKENS - cost(&small);
        let both = [big, small];
        let (sent, lost) = pack(&both, &[], &idx, fixed);
        assert_eq!(sent_addrs(&sent), ["coi/art22/cl1"]);
        assert!(lost.iter().all(|(a, _)| a != "coi/art22/cl1"), "{lost:?}");
        // Retrying without the group that sent 22(1): it was in the first prompt, so it is Retry, once.
        let (_, lost) = pack(&both, &[1], &idx, fixed);
        let cl1: Vec<&Lost> = lost
            .iter()
            .filter(|(a, _)| a == "coi/art22/cl1")
            .map(|(_, w)| w)
            .collect();
        assert_eq!(cl1, [&Lost::Retry], "{lost:?}");
    }

    #[test]
    fn mentioned_rule_keeps_search_found_qualifier_in_flat() {
        let (idx, links) = seed();
        let groups = candidate_groups(
            "What does Article 19(1)(b) say?",
            &[hit("coi/art19/cl3", 0.9)],
            &idx,
            &links,
            false,
        );
        assert_eq!(groups[0].via, Via::Mention);
        let (sent, _) = pack(&groups, &[], &idx, 0);
        assert_eq!(sent_addrs(&sent), ["coi/art19/cl1/b", "coi/art19/cl3"]);
        assert_eq!(sent[0].role, Role::Requested);
        assert_eq!(sent[1].role, Role::Linked);
    }

    #[test]
    fn pack_numbers_in_send_order() {
        let (idx, links) = seed();
        let groups = candidate_groups(
            "q",
            &[hit("coi/art21", 0.9), hit("coi/art19/cl3", 0.8)],
            &idx,
            &links,
            true,
        );
        let (sent, _) = pack(&groups, &[], &idx, 0);
        assert_eq!(
            &sent_addrs(&sent)[..3],
            ["coi/art21", "coi/art19/cl1/b", "coi/art19/cl3"]
        );
        for (i, e) in sent.iter().enumerate() {
            assert_eq!(e.n, i + 1);
            assert!(e.rendered.starts_with(&format!("[{}] ", i + 1)));
        }
    }

    #[test]
    fn shared_member_is_sent_once() {
        let (idx, links) = seed();
        // 22(3) qualifies both rules: a hit on 22(1) and a hit on 22(3) give two groups sharing members.
        let groups = candidate_groups(
            "q",
            &[hit("coi/art22/cl1", 0.9), hit("coi/art22/cl3", 0.8)],
            &idx,
            &links,
            true,
        );
        let (sent, lost) = pack(&groups, &[], &idx, 0);
        let mut seen = std::collections::HashSet::new();
        assert!(
            sent.iter().all(|e| seen.insert(e.addr.clone())),
            "{:?}",
            sent_addrs(&sent)
        );
        assert!(sent_addrs(&sent).contains(&"coi/art22/cl2"));
        assert!(lost.is_empty());
        let q3 = sent.iter().find(|e| e.addr == "coi/art22/cl3").unwrap();
        assert!(
            q3.rendered.contains("[qualifies Art. 22(1), Art. 22(2)]"),
            "{}",
            q3.rendered
        );
    }

    #[test]
    fn heading_and_lead_in_hits_are_dropped() {
        let (idx, links) = seed();
        let groups = candidate_groups(
            "q",
            &[
                hit("coi/art19", 0.95),
                hit("coi/art19/cl1", 0.94),
                hit("coi/art21", 0.5),
            ],
            &idx,
            &links,
            true,
        );
        assert_eq!(groups[0].anchors, ["coi/art21"]);
        assert!(groups.iter().all(|g| {
            !g.anchors
                .iter()
                .any(|a| a == "coi/art19" || a == "coi/art19/cl1")
        }));
    }

    #[test]
    fn search_takes_top_k_substantive_hits() {
        let (idx, links) = seed();
        // TOP_K separate groups, then one more that must not be taken
        let ranking: Vec<Hit> = [
            "coi/art14",
            "coi/art15/cl1",
            "coi/art21",
            "coi/art21A",
            "coi/art17",
            "coi/art24",
            "coi/art39A",
            "coi/art326",
            "coi/art25/cl1",
            "coi/art23/cl1",
            "coi/art300A",
        ]
        .iter()
        .enumerate()
        .map(|(i, a)| hit(a, 0.9 - i as f32 * 0.01))
        .collect();
        let groups = candidate_groups("q", &ranking, &idx, &links, false);
        let search: Vec<&Group> = groups
            .iter()
            .filter(|g| g.via == Via::Search && g.score.unwrap() > 0.8)
            .collect();
        assert_eq!(search.len(), TOP_K);
        assert!(groups.iter().all(|g| g.anchors != ["coi/art300A"]));
    }

    #[test]
    fn coverage_candidates_always_offered() {
        let (idx, links) = seed();
        let mut ranking: Vec<Hit> = ["coi/art14", "coi/art21", "coi/art300A"]
            .iter()
            .map(|a| hit(a, 0.8))
            .collect();
        for (i, c) in [
            "coverage/rent",
            "coverage/divorce",
            "coverage/fir",
            "coverage/consumer",
        ]
        .iter()
        .enumerate()
        {
            ranking.push(hit(c, 0.5 - i as f32 * 0.01));
        }
        let groups = candidate_groups("q", &ranking, &idx, &links, true);
        let cov: Vec<&str> = groups
            .iter()
            .filter(|g| idx.unit(&g.anchors[0]).unwrap().kind == Kind::Coverage)
            .map(|g| g.anchors[0].as_str())
            .collect();
        assert_eq!(cov, ["coverage/rent", "coverage/divorce", "coverage/fir"]);
        let first_cov = groups
            .iter()
            .position(|g| g.anchors[0].starts_with("coverage/"))
            .unwrap();
        assert!(
            groups[..first_cov]
                .iter()
                .all(|g| g.anchors[0].starts_with("coi/")),
            "coverage after law"
        );
        let (sent, _) = pack(&groups, &[], &idx, 0);
        for c in ["coverage/rent", "coverage/divorce", "coverage/fir"] {
            assert!(
                sent_addrs(&sent).contains(&c),
                "{c} sent: the routing gate needs all three"
            );
        }
        let rent = sent.iter().find(|e| e.addr == "coverage/rent").unwrap();
        assert!(
            rent.rendered.contains("[coverage note]"),
            "{}",
            rent.rendered
        );
    }

    /// Dev-tuning probe (dev split only): each gold unit's rank in the merged ranking, and whether its
    /// group is a candidate in Flat. Prints a table; asserts nothing. Run with --nocapture.
    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_dev_gold_ranks() {
        let (_, links) = seed();
        let llm = Llm::from_env().unwrap();
        let idx = crate::index::tests::live_index(llm.embed_model());
        let qs: Vec<crate::eval::EvalQuestion> =
            serde_json::from_str(&std::fs::read_to_string("eval/questions.json").unwrap()).unwrap();
        let (mut hits, mut exp_hits, mut total) = (0, 0, 0);
        let (mut sent_hits, mut exp_sent_hits) = (0, 0);
        let sent_of = |r: &Ranked, q: &str, expanded: bool| -> Vec<String> {
            let mode = if expanded { Mode::Expanded } else { Mode::Flat };
            let fixed = crate::answer::fixed_tokens(&mode, q);
            retrieve_ranked(&idx, &links, q, r.clone(), expanded, fixed)
                .sent
                .into_iter()
                .map(|e| e.addr)
                .collect()
        };
        for q in qs.iter().filter(|q| q.split == "dev" && !q.gold.is_empty()) {
            let r = rank(&idx, &llm, &q.q).await.unwrap();
            let groups = candidate_groups(&q.q, &r.ranking, &idx, &links, false);
            let cands: Vec<&str> = groups
                .iter()
                .flat_map(|g| g.members.iter().map(|m| m.addr.as_str()))
                .collect();
            let exp_groups = candidate_groups(&q.q, &r.ranking, &idx, &links, true);
            let exp_cands: Vec<&str> = exp_groups
                .iter()
                .flat_map(|g| g.members.iter().map(|m| m.addr.as_str()))
                .collect();
            let sent = sent_of(&r, &q.q, false);
            let exp_sent = sent_of(&r, &q.q, true);
            let cells: Vec<String> = q
                .gold
                .iter()
                .map(|g| {
                    let pos = r.ranking.iter().position(|h| &h.addr == g).map(|p| p + 1);
                    let ok = cands.contains(&g.as_str());
                    total += 1;
                    hits += usize::from(ok);
                    exp_hits += usize::from(exp_cands.contains(&g.as_str()));
                    let (s, es) = (sent.contains(g), exp_sent.contains(g));
                    sent_hits += usize::from(s);
                    exp_sent_hits += usize::from(es);
                    format!(
                        "{} #{}{}{}",
                        g.trim_start_matches("coi/"),
                        pos.unwrap_or(0),
                        if ok { "" } else { " MISS" },
                        match (s, es) {
                            (true, true) => "",
                            (false, true) => " unsentF",
                            (true, false) => " unsentE",
                            (false, false) => " UNSENT",
                        }
                    )
                })
                .collect();
            println!("{} | {} | {:?}", q.id, cells.join(", "), r.restated);
        }
        println!("gold units in candidates: Flat {hits}/{total}, Expanded {exp_hits}/{total}");
        println!("gold units sent: Flat {sent_hits}/{total}, Expanded {exp_sent_hits}/{total}");
    }

    #[tokio::test]
    #[ignore = "needs Ollama"]
    async fn live_protest_question() {
        let (_, links) = seed();
        let llm = Llm::from_env().unwrap();
        let idx = crate::index::tests::live_index(llm.embed_model());
        let q = "Can the government stop me from protesting?";
        let exp = retrieve(&idx, &links, &llm, q, true, 400).await.unwrap();
        let flat = retrieve(&idx, &links, &llm, q, false, 400).await.unwrap();
        println!("expanded sent: {:?}", sent_addrs(&exp.sent));
        println!("flat sent:     {:?}", sent_addrs(&flat.sent));
        let b = exp
            .sent
            .iter()
            .find(|e| e.addr == "coi/art19/cl1/b")
            .expect("19(1)(b) sent");
        let q3 = exp
            .sent
            .iter()
            .find(|e| e.addr == "coi/art19/cl3")
            .expect("19(3) sent");
        assert_eq!(b.group, q3.group, "rule and its qualifier in one group");
        assert!(b.rendered.contains("All citizens shall have the right"));
        assert!(
            flat.sent.iter().any(|e| e.addr == "coi/art19/cl1/b"),
            "the restatement helps Flat too"
        );
        // The restatement alone lost the arrest safeguard (22(1): 1st -> 41st); the merge must keep it.
        let q = "The police arrested my son and won't tell us why. What are his rights?";
        for expanded in [false, true] {
            let r = retrieve(&idx, &links, &llm, q, expanded, 400)
                .await
                .unwrap();
            println!(
                "arrest, expanded={expanded}: {:?} (restated: {:?})",
                sent_addrs(&r.sent),
                r.restated
            );
            assert!(
                r.sent.iter().any(|e| e.addr == "coi/art22/cl1"),
                "expanded={expanded}: 22(1) sent"
            );
        }
    }
}
