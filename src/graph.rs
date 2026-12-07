use crate::lexicon::Lexicon;
use crate::rules::Rules;
use crate::word::Code;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// Undirected word graph in compressed sparse row form: one node per lexicon word, one edge per legal move.
pub struct Graph {
    pub rules: Rules,
    offsets: Vec<u32>,
    adj: Vec<u32>,
    pub component: Vec<u32>,
    pub component_sizes: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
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
        Graph::from_lists(rules, lists)
    }

    fn from_lists(rules: Rules, lists: Vec<Vec<u32>>) -> Graph {
        let mut offsets = Vec::with_capacity(lists.len() + 1);
        offsets.push(0u32);
        let mut adj = Vec::with_capacity(lists.iter().map(Vec::len).sum());
        for l in &lists {
            adj.extend_from_slice(l);
            offsets.push(adj.len() as u32);
        }
        let mut g = Graph {
            rules,
            offsets,
            adj,
            component: Vec::new(),
            component_sizes: Vec::new(),
        };
        g.label_components();
        g
    }

    pub fn n(&self) -> usize {
        self.offsets.len() - 1
    }

    pub fn edges(&self) -> usize {
        self.adj.len() / 2
    }

    pub fn neighbors(&self, v: u32) -> &[u32] {
        &self.adj[self.offsets[v as usize] as usize..self.offsets[v as usize + 1] as usize]
    }

    pub fn degree(&self, v: u32) -> usize {
        self.neighbors(v).len()
    }

    pub fn connected(&self, a: u32, b: u32) -> bool {
        self.component[a as usize] == self.component[b as usize]
    }

    pub fn component_size(&self, v: u32) -> u32 {
        self.component_sizes[self.component[v as usize] as usize]
    }

    pub fn giant(&self) -> Option<u32> {
        (0..self.component_sizes.len() as u32).max_by_key(|&c| self.component_sizes[c as usize])
    }

    fn label_components(&mut self) {
        let n = self.n();
        let mut comp = vec![u32::MAX; n];
        let mut sizes = Vec::new();
        let mut stack = Vec::new();
        for s in 0..n as u32 {
            if comp[s as usize] != u32::MAX {
                continue;
            }
            let id = sizes.len() as u32;
            comp[s as usize] = id;
            stack.push(s);
            let mut size = 0;
            while let Some(v) = stack.pop() {
                size += 1;
                for &w in self.neighbors(v) {
                    if comp[w as usize] == u32::MAX {
                        comp[w as usize] = id;
                        stack.push(w);
                    }
                }
            }
            sizes.push(size);
        }
        self.component = comp;
        self.component_sizes = sizes;
    }
}

fn finish(mut l: Vec<u32>) -> Vec<u32> {
    l.sort_unstable();
    l.dedup();
    l
}

fn generate(lex: &Lexicon, rules: Rules) -> Vec<Vec<u32>> {
    lex.codes
        .par_iter()
        .map(|&w| {
            let mut out = Vec::new();
            rules.for_each_move(w, |c| out.extend(lex.id(c)));
            finish(out)
        })
        .collect()
}

fn buckets(lex: &Lexicon, rules: Rules) -> Vec<Vec<u32>> {
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); lex.len()];
    let mut add = |a: u32, b: u32| {
        lists[a as usize].push(b);
        lists[b as usize].push(a);
    };
    let wildcard = |w: Code, i: usize| w.with_letter(i, 31);
    if rules.sub {
        let mut table: FxHashMap<Code, Vec<u32>> = FxHashMap::default();
        for (id, &w) in lex.codes.iter().enumerate() {
            (0..w.len()).for_each(|i| table.entry(wildcard(w, i)).or_default().push(id as u32));
        }
        for members in table.values() {
            for (k, &a) in members.iter().enumerate() {
                members[k + 1..].iter().for_each(|&b| add(a, b));
            }
        }
    }
    if rules.indel {
        for (id, &w) in lex.codes.iter().enumerate() {
            for i in 0..w.len() {
                if let Some(u) = lex.id(w.delete(i)) {
                    add(id as u32, u);
                }
            }
        }
    }
    if rules.swap {
        for (id, &w) in lex.codes.iter().enumerate() {
            for i in 0..w.len().saturating_sub(1) {
                match lex.id(w.swap(i)) {
                    Some(u) if u > id as u32 => add(id as u32, u),
                    _ => {}
                }
            }
        }
    }
    lists.into_iter().map(finish).collect()
}

fn pairwise(lex: &Lexicon, rules: Rules) -> Vec<Vec<u32>> {
    (0..lex.len())
        .into_par_iter()
        .map(|a| {
            let wa = lex.codes[a];
            let out = (0..lex.len() as u32)
                .filter(|&b| b as usize != a && rules.is_move(wa, lex.codes[b as usize]))
                .collect();
            finish(out)
        })
        .collect()
}
