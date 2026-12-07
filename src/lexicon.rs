use crate::word::{Code, MAX_LEN};
use anyhow::{bail, Context, Result};
use rustc_hash::FxHashMap;
use serde::Serialize;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::Path;
use std::str::FromStr;

/// Index of a word in its `Lexicon`. Only a lexicon hands these out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WordId(u32);

impl WordId {
    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub(crate) fn from_index(i: usize) -> WordId {
        WordId(i as u32)
    }
}

/// Zipf frequency: log10 of occurrences per billion words. 0 means unseen in the corpus.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Default, Serialize)]
#[serde(transparent)]
pub struct Zipf(f32);

impl Zipf {
    pub const UNSEEN: Zipf = Zipf(0.0);
    pub const NEVER: Zipf = Zipf(f32::NEG_INFINITY);

    pub const fn of(x: f32) -> Zipf {
        assert!(!x.is_nan(), "Zipf frequency cannot be NaN");
        Zipf(x)
    }

    pub fn new(x: f32) -> Result<Zipf> {
        match x.is_nan() {
            true => bail!("Zipf frequency cannot be NaN"),
            false => Ok(Zipf(x)),
        }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl FromStr for Zipf {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Zipf> {
        Zipf::new(s.trim().parse()?)
    }
}

impl fmt::Display for Zipf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub min_zipf: Zipf,
    pub lens: RangeInclusive<usize>,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            min_zipf: Zipf::NEVER,
            lens: 1..=MAX_LEN,
        }
    }
}

#[derive(Clone, Default)]
pub struct Lexicon {
    codes: Vec<Code>,
    zipf: Vec<Zipf>,
    index: FxHashMap<Code, WordId>,
}

impl Lexicon {
    pub fn load(dict: &Path, freq: Option<&Path>, filter: &Filter) -> Result<Lexicon> {
        let text =
            std::fs::read_to_string(dict).with_context(|| format!("reading {}", dict.display()))?;
        let freqs: FxHashMap<Code, Zipf> = match freq {
            Some(p) => std::fs::read_to_string(p)
                .with_context(|| format!("reading {}", p.display()))?
                .lines()
                .filter_map(|l| {
                    let (w, z) = l.split_once('\t')?;
                    Some((Code::encode(w)?, z.parse().ok()?))
                })
                .collect(),
            None => FxHashMap::default(),
        };
        let entries = text
            .lines()
            .filter_map(|l| Code::encode(l.trim()))
            .map(|c| (c, freqs.get(&c).copied().unwrap_or(Zipf::UNSEEN)));
        Ok(Lexicon::from_entries(entries, filter))
    }

    /// Parses `word<TAB>zipf` lines; lines that don't parse are skipped.
    pub fn parse_tsv(text: &str, filter: &Filter) -> Lexicon {
        let entries = text.lines().filter_map(|l| {
            let (w, z) = l.split_once('\t')?;
            Some((Code::encode(w)?, z.trim().parse().ok()?))
        });
        Lexicon::from_entries(entries, filter)
    }

    pub fn from_entries(
        entries: impl IntoIterator<Item = (Code, Zipf)>,
        filter: &Filter,
    ) -> Lexicon {
        let mut kept: Vec<(Code, Zipf)> = entries
            .into_iter()
            .filter(|&(c, z)| z >= filter.min_zipf && filter.lens.contains(&c.len()))
            .collect();
        kept.sort_by_key(|&(c, _)| (c.len(), c.to_string()));
        kept.dedup_by_key(|e| e.0);
        let index = kept
            .iter()
            .enumerate()
            .map(|(i, &(c, _))| (c, WordId(i as u32)))
            .collect();
        let (codes, zipf) = kept.into_iter().unzip();
        Lexicon { codes, zipf, index }
    }

    pub fn from_words(words: &[&str]) -> Lexicon {
        Lexicon::from_entries(
            words
                .iter()
                .filter_map(|w| Some((Code::encode(w)?, Zipf::UNSEEN))),
            &Filter::default(),
        )
    }

    pub fn filtered(&self, filter: &Filter) -> Lexicon {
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

    pub fn ids(&self) -> impl Iterator<Item = WordId> {
        (0..self.codes.len()).map(WordId::from_index)
    }

    pub fn find(&self, code: Code) -> Option<WordId> {
        self.index.get(&code).copied()
    }

    pub fn id_of(&self, word: &str) -> Result<WordId> {
        Code::encode(word)
            .and_then(|c| self.find(c))
            .with_context(|| format!("`{word}` is not in the lexicon"))
    }

    pub fn code(&self, id: WordId) -> Code {
        self.codes[id.index()]
    }

    pub fn word(&self, id: WordId) -> String {
        self.code(id).to_string()
    }

    pub fn zipf(&self, id: WordId) -> Zipf {
        self.zipf[id.index()]
    }

    pub fn words_of_len(&self, len: usize, min_zipf: Zipf) -> Vec<WordId> {
        self.ids()
            .filter(|&v| self.code(v).len() == len && self.zipf(v) >= min_zipf)
            .collect()
    }
}
