use crate::word::Code;
use anyhow::{Context, Result};
use rustc_hash::FxHashMap;
use std::path::Path;

/// Zipf frequency: log10 of occurrences per billion words. 0 means unseen in the corpus.
pub type Zipf = f32;

#[derive(Clone, Default)]
pub struct Lexicon {
    pub codes: Vec<Code>,
    pub zipf: Vec<Zipf>,
    index: FxHashMap<Code, u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Filter {
    pub min_zipf: Zipf,
    pub min_len: usize,
    pub max_len: usize,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            min_zipf: 0.0,
            min_len: 1,
            max_len: crate::word::MAX_LEN,
        }
    }
}

impl Filter {
    fn keeps(&self, code: Code, zipf: Zipf) -> bool {
        zipf >= self.min_zipf && (self.min_len..=self.max_len).contains(&code.len())
    }
}

impl Lexicon {
    pub fn load(dict: &Path, freq: Option<&Path>, filter: Filter) -> Result<Lexicon> {
        let text =
            std::fs::read_to_string(dict).with_context(|| format!("reading {}", dict.display()))?;
        let freqs: FxHashMap<Code, Zipf> = match freq {
            Some(p) => std::fs::read_to_string(p)
                .with_context(|| format!("reading {}", p.display()))?
                .lines()
                .filter_map(|l| {
                    let (w, z) = l.split_once('\t')?;
                    Some((Code::encode(w)?, z.trim().parse().ok()?))
                })
                .collect(),
            None => FxHashMap::default(),
        };
        let entries = text
            .lines()
            .filter_map(|l| Code::encode(l.trim()))
            .map(|c| (c, freqs.get(&c).copied().unwrap_or(0.0)));
        Ok(Lexicon::from_entries(entries, filter))
    }

    pub fn from_entries(
        entries: impl IntoIterator<Item = (Code, Zipf)>,
        filter: Filter,
    ) -> Lexicon {
        let mut kept: Vec<(Code, Zipf)> = entries
            .into_iter()
            .filter(|&(c, z)| filter.keeps(c, z))
            .collect();
        kept.sort_by_key(|&(c, _)| (c.len(), c.to_string()));
        kept.dedup_by_key(|e| e.0);
        let index = kept
            .iter()
            .enumerate()
            .map(|(i, &(c, _))| (c, i as u32))
            .collect();
        let (codes, zipf) = kept.into_iter().unzip();
        Lexicon { codes, zipf, index }
    }

    pub fn from_words(words: &[&str]) -> Lexicon {
        Lexicon::from_entries(
            words.iter().filter_map(|w| Some((Code::encode(w)?, 0.0))),
            Filter::default(),
        )
    }

    pub fn filtered(&self, filter: Filter) -> Lexicon {
        Lexicon::from_entries(
            self.codes.iter().copied().zip(self.zipf.iter().copied()),
            filter,
        )
    }

    pub fn len(&self) -> usize {
        self.codes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    pub fn id(&self, code: Code) -> Option<u32> {
        self.index.get(&code).copied()
    }

    pub fn id_of(&self, word: &str) -> Result<u32> {
        Code::encode(word)
            .and_then(|c| self.id(c))
            .with_context(|| format!("`{word}` is not in the lexicon"))
    }

    pub fn word(&self, id: u32) -> String {
        self.codes[id as usize].to_string()
    }

    pub fn zipf_of(&self, id: u32) -> Zipf {
        self.zipf[id as usize]
    }
}
