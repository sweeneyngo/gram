use crate::lexicon::{Lexicon, WordId};
use crate::rules::Rules;
use crate::word::Code;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentId(u32);

/// Undirected word graph in compressed sparse row form: one node per lexicon word, one edge per legal move.
pub struct Graph {
    rules: Rules,
    offsets: Vec<u32>,
    adj: Vec<WordId>,
    component: Vec<ComponentId>,
    component_sizes: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Builder {
    /// For each word, generate every one-move string and look it up in a hash map.
    Generate,
    /// Substitution edges from wildcard buckets (`c*ld`); insert/delete and swap edges by direct lookup.
    Buckets,
    /// Compare every pair of words with the move predicate. Quadratic; for checking only.
    Pairwise,
}

impl Graph {
    pub fn build(lex: &Lexicon, rules: Rules) -> Graph {
        Graph::build_with(lex, rules, Builder::Generate)
    }

    pub fn build_with(lex: &Lexicon, rules: Rules, builder: Builder) -> Graph {
        let lists = match builder {
            Builder::Generate => generate(lex, rules),
            Builder::Buckets => buckets(lex, rules),
            Builder::Pairwise => pairwise(lex, rules),
        };
        let offsets = std::iter::once(0)
            .chain(lists.iter().scan(0u32, |acc, l| {
                *acc += l.len() as u32;
                Some(*acc)
            }))
            .collect();
        let adj = lists.into_iter().flatten().collect();
        let mut g = Graph {
            rules,
            offsets,
            adj,
            component: Vec::new(),
            component_sizes: Vec::new(),
        };
        (g.component, g.component_sizes) = label_components(&g);
        g
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    pub fn ids(&self) -> impl Iterator<Item = WordId> {
        (0..self.n()).map(WordId::from_index)
    }

    pub fn n(&self) -> usize {
        self.offsets.len() - 1
    }

    pub fn edges(&self) -> usize {
        self.adj.len() / 2
    }

    pub fn neighbors(&self, v: WordId) -> &[WordId] {
        &self.adj[self.offsets[v.index()] as usize..self.offsets[v.index() + 1] as usize]
    }

    pub fn degree(&self, v: WordId) -> usize {
        self.neighbors(v).len()
    }

    pub fn component(&self, v: WordId) -> ComponentId {
        self.component[v.index()]
    }

    pub fn connected(&self, a: WordId, b: WordId) -> bool {
        self.component(a) == self.component(b)
    }

    pub fn component_size(&self, c: ComponentId) -> u32 {
        self.component_sizes[c.0 as usize]
    }

    pub fn giant(&self) -> Option<ComponentId> {
        (0..self.component_sizes.len() as u32)
            .map(ComponentId)
            .max_by_key(|&c| self.component_size(c))
    }
}

fn label_components(g: &Graph) -> (Vec<ComponentId>, Vec<u32>) {
    let mut comp: Vec<Option<ComponentId>> = vec![None; g.n()];
    let mut sizes = Vec::new();
    let mut stack = Vec::new();
    for s in g.ids() {
        if comp[s.index()].is_some() {
            continue;
        }
        let id = ComponentId(sizes.len() as u32);
        comp[s.index()] = Some(id);
        stack.push(s);
        let mut size = 0;
        while let Some(v) = stack.pop() {
            size += 1;
            for &w in g.neighbors(v) {
                if comp[w.index()].is_none() {
                    comp[w.index()] = Some(id);
                    stack.push(w);
                }
            }
        }
        sizes.push(size);
    }
    (comp.into_iter().flatten().collect(), sizes)
}

fn finish(mut l: Vec<WordId>) -> Vec<WordId> {
    l.sort_unstable();
    l.dedup();
    l
}

fn generate(lex: &Lexicon, rules: Rules) -> Vec<Vec<WordId>> {
    lex.ids()
        .collect::<Vec<_>>()
        .par_iter()
        .map(|&w| {
            let mut out = Vec::new();
            rules.for_each_move(lex.code(w), |c| out.extend(lex.find(c)));
            finish(out)
        })
        .collect()
}

fn buckets(lex: &Lexicon, rules: Rules) -> Vec<Vec<WordId>> {
    let mut lists: Vec<Vec<WordId>> = vec![Vec::new(); lex.len()];
    let mut add = |a: WordId, b: WordId| {
        lists[a.index()].push(b);
        lists[b.index()].push(a);
    };
    let wildcard = |w: Code, i: usize| w.with_letter(i, 31);
    let mut table: FxHashMap<Code, Vec<WordId>> = FxHashMap::default();
    for id in lex.ids() {
        let w = lex.code(id);
        if rules.sub() {
            (0..w.len()).for_each(|i| table.entry(wildcard(w, i)).or_default().push(id));
        }
        if rules.indel() {
            (0..w.len())
                .filter_map(|i| lex.find(w.delete(i)))
                .for_each(|u| add(id, u));
        }
        if rules.swap() {
            (0..w.len().saturating_sub(1))
                .filter_map(|i| lex.find(w.swap(i)))
                .filter(|&u| u > id)
                .for_each(|u| add(id, u));
        }
    }
    for members in table.values() {
        for (k, &a) in members.iter().enumerate() {
            members[k + 1..].iter().for_each(|&b| add(a, b));
        }
    }
    lists.into_iter().map(finish).collect()
}

fn pairwise(lex: &Lexicon, rules: Rules) -> Vec<Vec<WordId>> {
    let ids: Vec<WordId> = lex.ids().collect();
    ids.par_iter()
        .map(|&a| {
            let out = ids
                .iter()
                .copied()
                .filter(|&b| b != a && rules.is_move(lex.code(a), lex.code(b)))
                .collect();
            finish(out)
        })
        .collect()
}
