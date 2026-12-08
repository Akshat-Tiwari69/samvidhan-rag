//! The vector index: unit segments, their embeddings, save/load, and unit-level search.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::llm::Llm;
use crate::source::{Unit, segments};

#[derive(Serialize, Deserialize)]
pub struct Index {
    pub embed_model: String,
    pub units: Vec<Unit>,
    pub entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub addr: String,
    pub segment: u16,
    pub embedding: Vec<f32>,
}

/// Best segment score per unit.
#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub addr: String,
    pub score: f32,
}

/// 0.0 for a zero vector or mismatched lengths; callers check sizes first (see `top_units`).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let (na, nb) = (norm(a), norm(b));
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

impl Index {
    pub async fn build(units: Vec<Unit>, llm: &Llm) -> anyhow::Result<Index> {
        let mut keys = Vec::new();
        let mut texts = Vec::new();
        for u in &units {
            for (i, s) in segments(u).into_iter().enumerate() {
                keys.push((u.addr.clone(), i as u16)); // a unit is <= 6,000 chars: a handful of segments
                texts.push(s);
            }
        }
        let vectors = llm.embed(&texts).await?;
        let entries = keys
            .into_iter()
            .zip(vectors)
            .map(|((addr, segment), embedding)| Entry {
                addr,
                segment,
                embedding,
            })
            .collect();
        Ok(Index {
            embed_model: llm.embed_model().to_string(),
            units,
            entries,
        })
    }

    pub fn save(&self, p: &Path) -> anyhow::Result<()> {
        std::fs::write(p, serde_json::to_vec(self)?)
            .with_context(|| format!("writing {}", p.display()))
    }

    /// An index built from other units than `current` (an older corpus, links or status list) is refused,
    /// so a struck-down provision can never be served without its reviewed warning.
    pub fn ensure_current(&self, current: &[Unit]) -> anyhow::Result<()> {
        ensure!(
            self.units == current,
            "the index is stale: the corpus or data/status.json changed since it was built. Run `samvidhan-rag index`"
        );
        Ok(())
    }

    pub fn load(p: &Path, expected_embed_model: &str) -> anyhow::Result<Index> {
        if !p.exists() {
            bail!(
                "no index at {}: run `samvidhan-rag index` first",
                p.display()
            );
        }
        let text =
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        let idx: Index =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", p.display()))?;
        let dims = idx.entries.first().map_or(0, |e| e.embedding.len());
        ensure!(
            idx.entries
                .iter()
                .all(|e| e.embedding.len() == dims && dims > 0),
            "the index at {} has missing or mixed-size vectors: re-run `samvidhan-rag index`",
            p.display()
        );
        ensure!(
            idx.embed_model == expected_embed_model,
            "the index at {} was built with {} but EMBED_MODEL is {expected_embed_model}: re-run `samvidhan-rag index`",
            p.display(),
            idx.embed_model
        );
        Ok(idx)
    }

    // ponytail: linear scan over a few thousand units; add a HashMap if profiling says so.
    pub fn unit(&self, addr: &str) -> Option<&Unit> {
        self.units.iter().find(|u| u.addr == addr)
    }

    /// Every segment scored, kept as each unit's best score, highest first.
    /// A query whose size differs from the stored vectors is an error, never a silent score.
    pub fn top_units(&self, q: &[f32], k: usize) -> anyhow::Result<Vec<Hit>> {
        if let Some(e) = self.entries.iter().find(|e| e.embedding.len() != q.len()) {
            bail!(
                "query vector has {} dims but {} has {}: was the index built with another model?",
                q.len(),
                e.addr,
                e.embedding.len()
            );
        }
        let mut best: HashMap<&str, f32> = HashMap::new();
        for e in &self.entries {
            let score = cosine(q, &e.embedding);
            let slot = best.entry(&e.addr).or_insert(f32::MIN);
            *slot = slot.max(score);
        }
        let mut hits: Vec<Hit> = best
            .into_iter()
            .map(|(addr, score)| Hit {
                addr: addr.to_string(),
                score,
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.addr.cmp(&b.addr))
        });
        hits.truncate(k);
        Ok(hits)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::source::tests::{data, sources, tmp_json, unit};
    use crate::source::{load_links, load_sources, load_units};

    /// The built data/index.json for live tests; panics if it was built from other units than the
    /// current corpus, so a stale index never passes or fails a live test for the wrong reason.
    pub(crate) fn live_index(embed_model: &str) -> Index {
        let idx = Index::load(&data("index.json"), embed_model).unwrap();
        let sources = load_sources(&data("sources.json")).unwrap();
        let units = crate::source::load_corpus(&data(""), &sources).unwrap();
        idx.ensure_current(&units).unwrap();
        idx
    }

    #[test]
    fn index_without_current_status_notes_is_stale() {
        let old = vec![unit("coi/art1", None, "x")];
        let idx = Index {
            embed_model: "m".into(),
            units: old.clone(),
            entries: vec![],
        };
        let mut current = old.clone();
        current[0].notes.push(crate::source::Note {
            kind: crate::source::NoteKind::Other,
            text: "Not in force: x.".into(),
        });
        let e = idx.ensure_current(&current).unwrap_err().to_string();
        assert!(
            e.contains("stale") && e.contains("samvidhan-rag index"),
            "{e}"
        );
        idx.ensure_current(&old).unwrap();
    }

    fn entry(addr: &str, segment: u16, embedding: Vec<f32>) -> Entry {
        Entry {
            addr: addr.into(),
            segment,
            embedding,
        }
    }

    fn index(entries: Vec<Entry>) -> Index {
        Index {
            embed_model: "m".into(),
            units: vec![],
            entries,
        }
    }

    #[test]
    fn cosine_identical_is_one() {
        assert!((cosine(&[0.3, 0.4, 0.5], &[0.3, 0.4, 0.5]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn cosine_orthogonal_is_zero() {
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0, "zero vector, no NaN");
    }

    #[test]
    fn top_units_orders_and_truncates() {
        let idx = index(vec![
            entry("a", 0, vec![1.0, 0.0]),
            entry("b", 0, vec![0.6, 0.8]),
            entry("c", 0, vec![0.0, 1.0]),
        ]);
        let hits = idx.top_units(&[1.0, 0.1], 2).unwrap();
        let addrs: Vec<&str> = hits.iter().map(|h| h.addr.as_str()).collect();
        assert_eq!(addrs, ["a", "b"]);
        assert!(hits[0].score >= hits[1].score);
    }

    #[test]
    fn split_unit_keeps_canonical_addr() {
        let long = unit("coi/art19/cl2", None, &"restriction ".repeat(375)); // 4,500 chars
        let rule = unit("coi/art19/cl1", None, "the right");
        let segs = segments(&long);
        assert_eq!(segs.len(), 3);
        let mut entries: Vec<Entry> = (0..segs.len())
            .map(|i| entry(&long.addr, i as u16, vec![1.0, i as f32 * 0.1]))
            .collect();
        entries.push(entry(&rule.addr, 0, vec![0.0, 1.0]));
        let idx = Index {
            embed_model: "m".into(),
            units: vec![long.clone(), rule.clone()],
            entries,
        };
        let hits = idx.top_units(&[1.0, 0.0], 5).unwrap();
        assert_eq!(hits.iter().filter(|h| h.addr == "coi/art19/cl2").count(), 1);
        assert_eq!(hits[0].addr, "coi/art19/cl2");
        let units_path = tmp_json("split-units", &idx.units);
        let units = load_units(&[&units_path], &sources()).unwrap();
        let links = tmp_json(
            "split-links",
            &serde_json::json!([{"from": "coi/art19/cl2", "to": "coi/art19/cl1", "why": "w"}]),
        );
        assert_eq!(load_links(&links, &units).unwrap().len(), 1);
    }

    #[test]
    fn dimension_mismatch_is_an_error() {
        let idx = index(vec![entry("a", 0, vec![1.0, 0.0])]);
        let e = idx.top_units(&[1.0, 0.0, 0.0], 5).unwrap_err();
        assert!(format!("{e:#}").contains("3 dims"), "{e:#}");
        assert_eq!(cosine(&[1.0, 0.0], &[1.0, 0.0, 0.0]), 0.0);
        let mixed = index(vec![
            entry("a", 0, vec![1.0, 0.0]),
            entry("b", 0, vec![1.0]),
        ]);
        let p = tmp_json("idx-mixed", &mixed);
        let e = Index::load(&p, "m").err().unwrap();
        assert!(format!("{e:#}").contains("mixed-size"), "{e:#}");
    }

    #[test]
    fn load_missing_says_run_index() {
        let p = std::env::temp_dir().join("samvidhan-no-such-index.json");
        let e = Index::load(&p, "m").err().unwrap();
        assert!(
            format!("{e:#}").contains("run `samvidhan-rag index` first"),
            "{e:#}"
        );
    }

    #[test]
    fn load_wrong_model_says_reindex() {
        let p = tmp_json("idx-model", &index(vec![entry("a", 0, vec![1.0])]));
        let e = Index::load(&p, "other-model").err().unwrap();
        let msg = format!("{e:#}");
        assert!(
            msg.contains("other-model") && msg.contains("samvidhan-rag index"),
            "{msg}"
        );
    }

    #[test]
    fn save_load_roundtrip() {
        let mut idx = index(vec![entry("coi/art21", 0, vec![0.25, -0.5])]);
        idx.units
            .push(unit("coi/art21", None, "No person shall be deprived"));
        let p =
            std::env::temp_dir().join(format!("samvidhan-{}-roundtrip.json", std::process::id()));
        idx.save(&p).unwrap();
        let back = Index::load(&p, "m").unwrap();
        assert_eq!(back.units, idx.units);
        assert_eq!(back.entries[0].embedding, vec![0.25, -0.5]);
        assert_eq!(
            back.unit("coi/art21").map(|u| u.text.as_str()),
            Some("No person shall be deprived")
        );
        assert!(back.unit("coi/art99").is_none());
    }
}
